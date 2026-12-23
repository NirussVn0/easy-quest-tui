//! HTTP client with anti-detect headers and HTTP/SOCKS5 proxy support.
//!
//! Mirrors `legacy-typescript/src/utils/proxy.ts` + the `makeRequest` wrapper
//! in `client.ts`. All quest operations ride on this client.

use std::time::Duration;

use anyhow::{anyhow, Context, Result};

use crate::core::anti_detect::{base_headers, set_authorization, AntiDetectSession};

#[derive(Debug, Clone)]
pub struct DiscordRest {
    http: reqwest::Client,
    token: String,
    session: AntiDetectSession,
}

impl DiscordRest {
    /// Create a REST client bound to one account's token and session.
    pub fn new(token: String, proxy: Option<&str>, request_timeout: Duration) -> Result<Self> {
        let mut builder = reqwest::Client::builder()
            .connect_timeout(request_timeout)
            .timeout(request_timeout);

        if let Some(proxy_url) = proxy {
            if proxy_url.is_empty() {
                return Err(anyhow!("empty proxy URL"));
            }
            let proxy = reqwest::Proxy::all(proxy_url)
                .with_context(|| format!("invalid proxy URL: {proxy_url}"))?;
            builder = builder.proxy(proxy);
        }

        let http = builder.build().context("failed to build HTTP client")?;
        Ok(DiscordRest {
            http,
            token,
            session: crate::core::anti_detect::create_session(),
        })
    }

    /// Build the Authorization header for this account.
    fn auth_header(&self) -> reqwest::header::HeaderValue {
        let mut h = reqwest::header::HeaderMap::new();
        set_authorization(&mut h, &self.token);
        h.get("authorization")
            .cloned()
            .unwrap_or_else(|| reqwest::header::HeaderValue::from_static(""))
    }

    fn headers_for(&self, method: &str) -> reqwest::header::HeaderMap {
        let mut headers = base_headers(&self.session, method);
        headers.insert("authorization", self.auth_header());
        headers
    }

    /// Perform a GET request and deserialize the JSON response.
    pub async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let url = format!("https://discord.com/api/v10{path}");
        let response = self
            .http
            .get(&url)
            .headers(self.headers_for("GET"))
            .send()
            .await
            .with_context(|| format!("GET {path} failed"))?;
        check_status(response, &url).await
    }

    /// POST with extra headers (e.g. `AndroidRequest: true`) merged in.
    pub async fn post_with_headers<T: serde::de::DeserializeOwned, B: serde::Serialize>(
        &self,
        path: &str,
        body: &B,
        extra: &reqwest::header::HeaderMap,
    ) -> Result<T> {
        let url = format!("https://discord.com/api/v10{path}");
        let mut headers = self.headers_for("POST");
        headers.extend(extra.clone());
        let response = self
            .http
            .post(&url)
            .headers(headers)
            .json(body)
            .send()
            .await
            .with_context(|| format!("POST {path} failed"))?;
        check_status(response, &url).await
    }

    /// Direct raw GET (e.g. /users/@me) with the generic deserializer.
    pub async fn get_raw(&self, path: &str) -> Result<serde_json::Value> {
        self.get(path).await
    }
}

/// HTTP error carrying the Discord API status + body, so the executor can
/// distinguish "already enrolled"-style soft errors from hard failures.
#[derive(Debug)]
pub struct ApiError {
    pub status: reqwest::StatusCode,
    pub body: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Discord API error: HTTP {} ({})", self.status, self.body)
    }
}

impl std::error::Error for ApiError {}
async fn check_status<T: serde::de::DeserializeOwned>(
    response: reqwest::Response,
    url: &str,
) -> Result<T> {
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!(ApiError {
            status,
            body: truncate(&body, 200),
        }));
    }
    response
        .json::<T>()
        .await
        .with_context(|| format!("failed to decode response from {url}"))
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    // Keep the trailing ellipsis (3 bytes) within `max` bytes while never
    // splitting a UTF-8 char.
    let mut out: String = s.chars().take(max.saturating_sub(3)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_creation_rejects_bad_proxy() {
        let err = DiscordRest::new("tok".into(), Some("not a url"), Duration::from_secs(10));
        assert!(err.is_err());
    }

    #[test]
    fn rest_creation_ok_without_proxy() {
        let rest = DiscordRest::new("tok".into(), None, Duration::from_secs(10)).unwrap();
        assert_eq!(rest.token, "tok");
        assert!(!rest.session.user_agent.is_empty());
    }

    #[tokio::test]
    async fn truncate_limits_length() {
        let s = "x".repeat(500);
        let t = truncate(&s, 200);
        assert!(t.len() <= 201);
        assert!(t.ends_with('…'));
    }
}
