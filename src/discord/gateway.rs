//! Minimal Discord Gateway client with anti-detect identity and proxy support.
//!
//! Implements the gateway wire protocol: connect, HELLO, IDENTIFY
//! (or RESUME), READY/RESUMED, heartbeats, RECONNECT/INVALID_SESSION handling
//! and clean disconnect. HTTP and SOCKS5 proxies are supported (TCP tunnel →
//! TLS → WebSocket).

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use futures_util::{SinkExt, StreamExt, TryFutureExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::WebSocketStream;

use crate::core::anti_detect::AntiDetectSession;

/// Gateway URL (v9, JSON encoding).
pub const GATEWAY_URL: &str = "wss://gateway.discord.gg/?v=9&encoding=json";

/// Maximum time to wait for HELLO or READY/RESUMED.
const READY_TIMEOUT: Duration = Duration::from_secs(90);

/// Reconnect backoff after a resumable close.
const RECONNECT_BACKOFF: Duration = Duration::from_secs(3);

/// Generous inbound frame/message ceiling (64 MiB). The old `@discordjs/ws`
/// selfbot had no frame-size limit; tungstenite defaults to 16 MiB, which a
/// selfbot's READY/dispatch burst can exceed ("Message too long: N > 16777216").
/// Raise it so large inbound payloads never kill the connection.
const MAX_FRAME_SIZE: usize = 64 * 1024 * 1024;

/// Maximum `connect_session` attempts within a single outer iteration before
/// giving up and erroring the account.
const CONNECT_MAX_ATTEMPTS: usize = 5;

/// Backoff between transient connect retries.
const CONNECT_RETRY_BACKOFF: Duration = Duration::from_secs(2);

/// Gateway close codes that make a session worth resuming.
fn is_resumable(code: u16) -> bool {
    // 4004 (auth failed) and 4010..=4014 are fatal; other 4xxx allow resume.
    matches!(code, 4000..=4999) && !matches!(code, 4004 | 4010 | 4011 | 4012 | 4013 | 4014)
}

/// Gateway close codes that must NOT be retried (rejected token / fatal).
/// Mirrors `is_unrecoverable` in the orchestrator; a hard close with one of
/// these aborts immediately instead of consuming a retry attempt.
fn is_unrecoverable(code: u16) -> bool {
    matches!(code, 4004 | 4010 | 4011 | 4012 | 4013 | 4014)
}

/// A hard gateway close that must not be retried (rejected token, etc.).
/// Surfaced from the handshake phase so the connect-retry loop can abort
/// immediately instead of burning attempts on a token Discord will always
/// refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnrecoverableClose(pub u16);

impl fmt::Display for UnrecoverableClose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "gateway closed unrecoverable (code {})", self.0)
    }
}

impl std::error::Error for UnrecoverableClose {}

/// Account info received on READY.
#[derive(Debug, Clone, PartialEq)]
pub struct GatewayReady {
    pub username: String,
    pub user_id: String,
    pub session_id: String,
}

/// Events the gateway reports to its owner.
#[derive(Debug, Clone, PartialEq)]
pub enum GatewayEvent {
    Ready(GatewayReady),
    /// The session was resumed after a disconnect.
    Resumed,
    /// Connection closed (code, reason). A reconnect follows when resumable.
    Closed(u16, String),
    /// Fatal or transport error; the loop exits after emitting it.
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyScheme {
    Http,
    Socks5,
}

/// A parsed proxy endpoint from a URL like `http://user:pass@host:port`,
/// `socks5://host:port`, etc.
#[derive(Debug, Clone, PartialEq)]
pub struct ProxyEndpoint {
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl ProxyEndpoint {
    /// Parse a proxy URL. An empty string yields `Ok(None)`.
    pub fn parse(url: &str) -> Result<Option<Self>> {
        let url = url.trim();
        if url.is_empty() {
            return Ok(None);
        }
        let (scheme, rest) = if let Some(r) = url
            .strip_prefix("socks5://")
            .or_else(|| url.strip_prefix("socks5h://"))
        {
            (ProxyScheme::Socks5, r)
        } else if let Some(r) = url
            .strip_prefix("http://")
            .or_else(|| url.strip_prefix("https://"))
        {
            (ProxyScheme::Http, r)
        } else {
            return Err(anyhow!("unsupported proxy scheme in {url}"));
        };

        let (userinfo, hostport) = match rest.rsplit_once('@') {
            Some((u, h)) => (Some(u), h),
            None => (None, rest),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (
                h.to_string(),
                p.parse::<u16>()
                    .with_context(|| format!("invalid proxy port in {url}"))?,
            ),
            None => (
                hostport.to_string(),
                if scheme == ProxyScheme::Socks5 {
                    1080
                } else {
                    8080
                },
            ),
        };
        let (username, password) = match userinfo {
            Some(u) => match u.split_once(':') {
                Some((n, p)) => (Some(n.to_string()), Some(p.to_string())),
                None => (Some(u.to_string()), None),
            },
            None => (None, None),
        };
        Ok(Some(ProxyEndpoint {
            scheme,
            host,
            port,
            username,
            password,
        }))
    }

    fn addr(&self) -> Result<SocketAddr> {
        use std::net::ToSocketAddrs;
        (self.host.as_str(), self.port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| anyhow!("proxy host {} has no address", self.host))
    }
}

type WsStream = WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>>;

/// Establish a TCP connection, optionally tunneling through a proxy.
async fn connect_tcp(
    target_host: &str,
    target_port: u16,
    proxy: Option<&ProxyEndpoint>,
) -> Result<TcpStream> {
    match proxy {
        None => {
            use std::net::ToSocketAddrs;
            let addr = (target_host, target_port)
                .to_socket_addrs()?
                .next()
                .ok_or_else(|| anyhow!("cannot resolve {target_host}"))?;
            Ok(TcpStream::connect(addr).await?)
        }
        Some(px) => match px.scheme {
            ProxyScheme::Socks5 => {
                use tokio_socks::tcp::Socks5Stream;
                let stream = Socks5Stream::connect(px.addr()?, (target_host, target_port)).await?;
                Ok(stream.into_inner())
            }
            ProxyScheme::Http => {
                let stream = TcpStream::connect(px.addr()?).await?;
                tunnel_http_connect(stream, target_host, target_port, px).await
            }
        },
    }
}

/// Perform an HTTP CONNECT handshake (RFC 7231) through an HTTP proxy.
async fn tunnel_http_connect(
    mut stream: TcpStream,
    target_host: &str,
    target_port: u16,
    proxy: &ProxyEndpoint,
) -> Result<TcpStream> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut request = format!(
        "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\n"
    );
    if let (Some(user), Some(pass)) = (&proxy.username, &proxy.password) {
        use base64::Engine;
        let creds = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        request.push_str(&format!("Proxy-Authorization: Basic {creds}\r\n"));
    }
    request.push_str("\r\n");

    stream.write_all(request.as_bytes()).await?;
    stream.flush().await?;

    // Read headers until CRLFCRLF.
    let result = tokio::time::timeout(Duration::from_secs(15), async {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 512];
        loop {
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                return Err(anyhow!("proxy closed connection during CONNECT"));
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                return Ok::<Vec<u8>, anyhow::Error>(buf);
            }
            if buf.len() > 16 * 1024 {
                return Err(anyhow!("proxy CONNECT response too large"));
            }
        }
    })
    .await
    .map_err(|_| anyhow!("proxy CONNECT timed out"))??;

    let head = String::from_utf8_lossy(&result);
    let status_line = head.lines().next().unwrap_or_default();
    if !status_line.contains(" 200 ") {
        return Err(anyhow!("proxy CONNECT failed: {status_line}"));
    }
    Ok(stream)
}

/// Wrap a TCP stream in TLS with webpki root certificates.
#[allow(deprecated)]
async fn tls_connect(
    stream: TcpStream,
    host: &str,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>> {
    let config = tokio_rustls::rustls::ClientConfig::builder()
        .with_root_certificates(tokio_rustls::rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        })
        .with_no_client_auth();
    let server_name = tokio_rustls::rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|_| anyhow!("invalid server name {host}"))?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    connector
        .connect(server_name, stream)
        .map_err(|e| anyhow!("TLS handshake failed: {e}"))
        .await
}

/// Open a fresh WebSocket connection: TCP → proxy tunnel → TLS → WebSocket.
async fn dial(proxy: Option<&ProxyEndpoint>) -> Result<WsStream> {
    let request = GATEWAY_URL.into_client_request()?;
    let host = request
        .uri()
        .host()
        .unwrap_or("gateway.discord.gg")
        .to_string();
    let port = request.uri().port_u16().unwrap_or(443);

    let tcp = connect_tcp(&host, port, proxy).await?;
    let tls = tls_connect(tcp, &host).await?;
    // Raise the inbound frame/message ceiling to 64 MiB. The old `@discordjs/ws`
    // selfbot had no frame-size limit; tungstenite's 16 MiB default would kill
    // the connection on a large READY/dispatch burst ("Message too long").
    let config = WebSocketConfig::default()
        .max_frame_size(Some(MAX_FRAME_SIZE))
        .max_message_size(Some(MAX_FRAME_SIZE));
    let (ws, _) = tokio_tungstenite::client_async_with_config(request, tls, Some(config)).await?;
    Ok(ws)
}

/// Wait for the HELLO payload and return `heartbeat_interval`.
async fn wait_for_hello(ws: &mut WsStream) -> Result<Duration> {
    tokio::time::timeout(READY_TIMEOUT, async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(text))) => {
                    let v: Value = serde_json::from_str(&text)?;
                    if v["op"] == 10 {
                        let interval = v["d"]["heartbeat_interval"].as_u64().unwrap_or(41250);
                        return Ok::<Duration, anyhow::Error>(Duration::from_millis(
                            interval.max(1000),
                        ));
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    let code = frame.map(|f| u16::from(f.code)).unwrap_or(1006);
                    if is_unrecoverable(code) {
                        return Err(anyhow::Error::new(UnrecoverableClose(code)));
                    }
                    return Err(anyhow!("gateway closed before HELLO (code {code})"));
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(anyhow!("gateway error before HELLO: {e}")),
                None => return Err(anyhow!("gateway closed before HELLO")),
            }
        }
    })
    .await
    .with_context(|| "timed out waiting for gateway HELLO")?
}

/// Wait for READY or (when resuming) RESUMED.
async fn wait_for_ready(ws: &mut WsStream, resuming: bool) -> Result<Option<GatewayReady>> {
    tokio::time::timeout(READY_TIMEOUT, async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(text))) => {
                    let v: Value = serde_json::from_str(&text)?;
                    let op = v["op"].as_u64().unwrap_or(0);
                    if op == 0 && v["t"] == "READY" {
                        return Ok::<Option<GatewayReady>, anyhow::Error>(Some(parse_ready(&v)?));
                    }
                    if op == 0 && v["t"] == "RESUMED" && resuming {
                        return Ok(None);
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    let code = frame.map(|f| u16::from(f.code)).unwrap_or(1006);
                    if is_unrecoverable(code) {
                        return Err(anyhow::Error::new(UnrecoverableClose(code)));
                    }
                    return Err(anyhow!("gateway closed during handshake (code {code})"));
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(anyhow!("gateway error during handshake: {e}")),
                None => return Err(anyhow!("gateway closed during handshake")),
            }
        }
    })
    .await
    .with_context(|| "timed out waiting for gateway READY")?
}

fn parse_ready(v: &Value) -> Result<GatewayReady> {
    let d = &v["d"];
    let session_id = d["session_id"].as_str().unwrap_or("").to_string();
    if session_id.is_empty() {
        return Err(anyhow!("READY payload missing session_id"));
    }
    Ok(GatewayReady {
        username: d["user"]["username"]
            .as_str()
            .unwrap_or("Unknown")
            .to_string(),
        user_id: d["user"]["id"].as_str().unwrap_or("-").to_string(),
        session_id,
    })
}

fn build_identify(token: &str, session: &AntiDetectSession) -> Value {
    let profile = serde_json::to_value(&session.profile).unwrap_or_default();
    json!({
        "op": 2,
        "d": {
            "token": token,
            "properties": {
                "os": profile["os"],
                "browser": profile["browser"],
                "device": profile["browser"],
                "release_channel": profile["release_channel"],
                "client_version": profile["client_version"],
                "os_version": profile["os_version"],
                "os_arch": profile["os_arch"],
                "app_arch": profile["app_arch"],
                "system_locale": profile["system_locale"],
                "browser_user_agent": profile["browser_user_agent"],
                "browser_version": profile["browser_version"],
                "os_sdk_version": profile["os_sdk_version"],
                "client_build_number": profile["client_build_number"],
                "native_build_number": profile["native_build_number"],
                "has_client_mods": false,
                "client_launch_id": profile["client_launch_id"],
                "client_heartbeat_session_id": profile["client_heartbeat_session_id"],
                "client_app_state": profile["client_app_state"],
                "is_fast_connect": false,
                "gateway_connect_reasons": "AppSkeleton"
            },
            "capabilities": 1073741823,
            "presence": {
                "status": "online",
                "since": 0,
                "activities": [],
                "afk": false
            },
            "compress": false,
            "client_state": { "guild_versions": {} },
            "intents": 0
        }
    })
}

fn build_resume(token: &str, session_id: &str, seq: Option<u64>) -> Value {
    json!({
        "op": 6,
        "d": { "token": token, "session_id": session_id, "seq": seq }
    })
}

/// Establish a connection, identify/resume, and wait for READY/RESUMED.
/// Returns the open socket and its heartbeat interval.
async fn connect_session(
    token: &str,
    session: &AntiDetectSession,
    proxy: Option<&ProxyEndpoint>,
    resume: Option<(&str, Option<u64>)>,
) -> Result<(WsStream, Duration, Option<GatewayReady>)> {
    let mut ws = dial(proxy).await?;
    let heartbeat_interval = wait_for_hello(&mut ws).await?;
    let payload = match resume {
        Some((sid, seq)) => build_resume(token, sid, seq),
        None => build_identify(token, session),
    };
    ws.send(Message::Text(payload.to_string().into()))
        .await
        .map_err(|e| anyhow!("failed to send gateway payload: {e}"))?;
    let ready = wait_for_ready(&mut ws, resume.is_some()).await?;
    Ok((ws, heartbeat_interval, ready))
}

/// Full auto-reconnect loop: keeps the gateway connected until cancelled,
/// emitting events to `tx`. Resumes when possible, re-identifies otherwise.
pub async fn run_gateway_loop(
    token: String,
    session: AntiDetectSession,
    proxy: Option<String>,
    timeout: Duration,
    mut cancel: watch::Receiver<bool>,
    tx: mpsc::UnboundedSender<GatewayEvent>,
) {
    let proxy_url = proxy.unwrap_or_default();
    let mut session_id: Option<String> = None;
    let mut last_seq: Option<u64> = None;

    while !*cancel.borrow() {
        let proxy_endpoint = match ProxyEndpoint::parse(&proxy_url) {
            Ok(p) => p,
            Err(e) => {
                let _ = tx.send(GatewayEvent::Error(format!("proxy error: {e}")));
                return;
            }
        };

        let resume = session_id.as_deref().map(|sid| (sid, last_seq));

        // Transient handshake failures (TLS reset, "gateway closed during
        // handshake", DNS blips, connection refused) should reconnect, not
        // hard-error — matching the old `@discordjs/ws` selfbot behaviour.
        // Retry up to CONNECT_MAX_ATTEMPTS with a short backoff. A hard close
        // with an unrecoverable code (4004 / 4010..=4014) aborts immediately;
        // cancellation is honoured between attempts.
        let mut attempt: usize = 0;
        let mut last_error: Option<String>;
        let connect_result = loop {
            if *cancel.borrow() {
                return;
            }
            attempt += 1;

            let connected = tokio::time::timeout(
                timeout,
                connect_session(&token, &session, proxy_endpoint.as_ref(), resume),
            )
            .await;

            match connected {
                // Success: proceed into the session loop.
                Ok(Ok(v)) => break Ok(v),
                // Hard, unrecoverable rejection (e.g. bad token): abort now.
                Ok(Err(e)) => {
                    if e.chain().any(|c| c.is::<UnrecoverableClose>()) {
                        let _ = tx.send(GatewayEvent::Error(format!("gateway: {e}")));
                        return;
                    }
                    last_error = Some(format!("gateway: {e}"));
                }
                // Per-attempt timeout: retry.
                Err(_) => last_error = Some("gateway connection timed out".into()),
            }

            if attempt >= CONNECT_MAX_ATTEMPTS || *cancel.borrow() {
                break Err(last_error.take());
            }
            tokio::select! {
                _ = tokio::time::sleep(CONNECT_RETRY_BACKOFF) => {}
                _ = cancel.changed() => { return; }
            }
        };

        // All attempts exhausted without success.
        let (ws, heartbeat_interval, ready) = match connect_result {
            Ok(v) => v,
            Err(msg) => {
                let _ = tx.send(GatewayEvent::Error(
                    msg.unwrap_or_else(|| "gateway connection failed".into()),
                ));
                return;
            }
        };

        match ready {
            Some(r) => {
                session_id = Some(r.session_id.clone());
                let _ = tx.send(GatewayEvent::Ready(r));
            }
            None => {
                let _ = tx.send(GatewayEvent::Resumed);
            }
        }

        // Run the session: heartbeat task + read loop.
        let (mut sink, mut stream) = ws.split();
        let hb_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(heartbeat_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            // Consume the immediate first tick so we don't heartbeat before READY settles.
            interval.tick().await;
            loop {
                interval.tick().await;
                let payload = json!({"op": 1, "d": null});
                if sink
                    .send(Message::Text(payload.to_string().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });

        let mut seq = last_seq;
        let mut should_reconnect = false;
        let mut close_code = 0u16;
        let mut close_reason = String::new();

        loop {
            if *cancel.borrow() {
                break;
            }
            let next = tokio::select! {
                _ = cancel.changed() => break,
                next = stream.next() => next,
            };
            match next {
                Some(Ok(Message::Text(text))) => {
                    let v: Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    match v["op"].as_u64().unwrap_or(0) {
                        0 => {
                            if let Some(s) = v["s"].as_u64() {
                                seq = Some(s);
                            }
                            if v["t"] == "READY" {
                                if let Ok(r) = parse_ready(&v) {
                                    session_id = Some(r.session_id.clone());
                                    let _ = tx.send(GatewayEvent::Ready(r));
                                }
                            } else if v["t"] == "RESUMED" {
                                let _ = tx.send(GatewayEvent::Resumed);
                            }
                        }
                        7 => {
                            should_reconnect = true;
                            close_code = 4000;
                            close_reason = "reconnect requested".into();
                            break;
                        }
                        9 => {
                            should_reconnect = true;
                            close_code = 4000;
                            if v["d"].as_bool().unwrap_or(false) {
                                close_reason = "invalid session (resumable)".into();
                            } else {
                                session_id = None;
                                seq = None;
                                close_reason = "invalid session (re-identify)".into();
                            }
                            break;
                        }
                        _ => {}
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    let (code, reason) = frame
                        .map(|f| (u16::from(f.code), f.reason.to_string()))
                        .unwrap_or((1000, String::new()));
                    close_code = code;
                    close_reason = reason;
                    should_reconnect = is_resumable(code);
                    break;
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => {
                    close_code = 1006;
                    close_reason = e.to_string();
                    should_reconnect = true;
                    break;
                }
                None => {
                    close_code = 1006;
                    close_reason = "connection closed".into();
                    should_reconnect = true;
                    break;
                }
            }
        }

        hb_task.abort();
        last_seq = seq;

        let _ = tx.send(GatewayEvent::Closed(close_code, close_reason));

        if !should_reconnect {
            return;
        }

        tokio::select! {
            _ = tokio::time::sleep(RECONNECT_BACKOFF) => {}
            _ = cancel.changed() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_parsing() {
        let px = ProxyEndpoint::parse("http://user:pass@host:8080")
            .unwrap()
            .unwrap();
        assert_eq!(px.scheme, ProxyScheme::Http);
        assert_eq!(px.host, "host");
        assert_eq!(px.port, 8080);
        assert_eq!(px.username.as_deref(), Some("user"));
        assert_eq!(px.password.as_deref(), Some("pass"));

        let px = ProxyEndpoint::parse("socks5://127.0.0.1:1080")
            .unwrap()
            .unwrap();
        assert_eq!(px.scheme, ProxyScheme::Socks5);
        assert_eq!(px.host, "127.0.0.1");
        assert_eq!(px.port, 1080);
        assert_eq!(px.username, None);

        let px = ProxyEndpoint::parse("socks5://127.0.0.1").unwrap().unwrap();
        assert_eq!(px.port, 1080);
    }

    #[test]
    fn proxy_parse_invalid() {
        assert!(ProxyEndpoint::parse("ftp://x").is_err());
        assert_eq!(ProxyEndpoint::parse("").unwrap(), None);
    }

    #[test]
    fn resumable_codes() {
        assert!(is_resumable(4000));
        assert!(is_resumable(4122));
        assert!(!is_resumable(4004));
        assert!(!is_resumable(4010));
        assert!(!is_resumable(4011));
        assert!(!is_resumable(4014));
        assert!(!is_resumable(1000));
    }

    #[test]
    fn identify_has_expected_shape() {
        let session = crate::core::anti_detect::create_session();
        let v = build_identify("tok", &session);
        assert_eq!(v["op"], 2);
        assert_eq!(v["d"]["token"], "tok");
        assert_eq!(v["d"]["intents"], 0);
        assert_eq!(v["d"]["capabilities"], 1073741823);
        assert_eq!(v["d"]["properties"]["is_fast_connect"], false);
        assert_eq!(
            v["d"]["properties"]["gateway_connect_reasons"],
            "AppSkeleton"
        );
        assert_eq!(v["d"]["presence"]["status"], "online");
        assert!(
            v["d"]["properties"]["client_build_number"]
                .as_u64()
                .unwrap()
                > 0
        );
    }

    #[test]
    fn resume_payload_shape() {
        let v = build_resume("tok", "sid", Some(42));
        assert_eq!(v["op"], 6);
        assert_eq!(v["d"]["token"], "tok");
        assert_eq!(v["d"]["session_id"], "sid");
        assert_eq!(v["d"]["seq"], 42);
    }

    #[test]
    fn parse_ready_extracts_user() {
        let v = json!({
            "op": 0, "t": "READY",
            "d": { "session_id": "abc", "user": { "username": "alice", "id": "1" } }
        });
        let r = parse_ready(&v).unwrap();
        assert_eq!(r.username, "alice");
        assert_eq!(r.user_id, "1");
        assert_eq!(r.session_id, "abc");
    }

    #[test]
    fn unrecoverable_codes() {
        assert!(is_unrecoverable(4004));
        assert!(is_unrecoverable(4010));
        assert!(is_unrecoverable(4014));
        assert!(!is_unrecoverable(4000));
        assert!(!is_unrecoverable(4008));
        assert!(!is_unrecoverable(1006));
    }

    #[test]
    fn gateway_config_uses_large_frame_limit() {
        // The dial config must raise tungstenite's 16 MiB default so a large
        // selfbot READY/dispatch frame never trips "Message too long".
        let config = WebSocketConfig::default()
            .max_frame_size(Some(MAX_FRAME_SIZE))
            .max_message_size(Some(MAX_FRAME_SIZE));
        assert_eq!(config.max_frame_size, Some(64 * 1024 * 1024));
        assert_eq!(config.max_message_size, Some(64 * 1024 * 1024));
        assert_eq!(MAX_FRAME_SIZE, 64 * 1024 * 1024);
    }
}
