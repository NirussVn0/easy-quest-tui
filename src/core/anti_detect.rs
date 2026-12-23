//! Anti-detection strategies.
//!
//! Each account gets a unique session profile. HTTP requests are decorated
//! with headers that vary per request so farm traffic looks like a real
//! Discord client navigating the app.

use crate::config::constants::{
    build_properties, ClientProperties, CLIENT_PROFILES, LOCALES, TIMEZONES, USER_AGENTS,
};
use crate::utils::random::{pick, rand_int, sleep, sleep_interruptible};

/// A per-account anti-detect session.
#[derive(Debug, Clone)]
pub struct AntiDetectSession {
    pub profile: ClientProperties,
    pub user_agent: &'static str,
    pub locale: &'static str,
    pub timezone: &'static str,
}

/// Create a new anti-detect session (one per account).
pub fn create_session() -> AntiDetectSession {
    let profile = build_properties(pick(CLIENT_PROFILES));
    AntiDetectSession {
        profile: profile.clone(),
        user_agent: pick(USER_AGENTS),
        locale: pick(LOCALES),
        timezone: pick(TIMEZONES),
    }
}

/// Base64-encode the x-super-properties value.
fn encode_super_properties(profile: &ClientProperties) -> String {
    use base64::Engine;
    let json = serde_json::to_string(profile).unwrap_or_default();
    base64::engine::general_purpose::STANDARD.encode(json.as_bytes())
}

/// The base headers shared by every Discord API request.
pub fn base_headers(session: &AntiDetectSession, method: &str) -> reqwest::header::HeaderMap {
    use reqwest::header::{
        HeaderMap, HeaderValue, ACCEPT_LANGUAGE, ORIGIN, PRAGMA, REFERER, USER_AGENT,
    };

    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(session.user_agent));
    if let Ok(v) = HeaderValue::from_str(session.locale) {
        headers.insert(ACCEPT_LANGUAGE, v.clone());
        headers.insert("x-discord-locale", v);
    }
    if let Ok(v) = HeaderValue::from_str(session.timezone) {
        headers.insert("x-discord-timezone", v);
    }

    // Origin is only sent on state-modifying requests (like POST) in browsers.
    if method != "GET" && rand_int(0, 100) > 30 {
        headers.insert(ORIGIN, HeaderValue::from_static("https://discord.com"));
    }
    if rand_int(0, 100) > 30 {
        headers.insert(
            REFERER,
            HeaderValue::from_static("https://discord.com/channels/@me"),
        );
    }
    if rand_int(0, 100) > 50 {
        headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    }
    if let Ok(v) = HeaderValue::from_str(&encode_super_properties(&session.profile)) {
        headers.insert("x-super-properties", v);
    }
    headers
}

/// Set the Authorization header for a user token (no `Bot ` prefix).
pub fn set_authorization(headers: &mut reqwest::header::HeaderMap, token: &str) {
    use reqwest::header::{HeaderValue, AUTHORIZATION};
    let token = token.trim().strip_prefix("Bot ").unwrap_or(token.trim());
    if let Ok(v) = HeaderValue::from_str(token) {
        headers.insert(AUTHORIZATION, v);
    }
}

/// Sleep with jitter for a watch-progress tick (800–1500 ms).
pub async fn watch_tick_sleep() {
    sleep(rand_int(800, 1500) as u64).await;
}

/// Sleep with jitter for heartbeat intervals, varying around `base_seconds`.
pub async fn heartbeat_sleep(base_seconds: f64) {
    let jittered = base_seconds + (rand::random::<f64>() - 0.5) * 0.4 * base_seconds;
    sleep((jittered.max(1.0) * 1000.0) as u64).await;
}
/// Startup stagger that can be interrupted by an abort flag.
pub async fn startup_stagger_interruptible(is_aborted: impl Fn() -> bool) -> bool {
    sleep_interruptible(rand_int(1000, 8000) as u64, is_aborted).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_is_unique_and_complete() {
        let a = create_session();
        let b = create_session();
        assert!(!a.user_agent.is_empty());
        assert!(!a.locale.is_empty());
        assert!(!a.timezone.is_empty());
        assert!(a.profile.profile.client_build_number > 0);
        // Sessions should differ in at least one dimension usually; the UUIDs always differ.
        assert_ne!(a.profile.client_launch_id, b.profile.client_launch_id);
    }

    #[test]
    fn headers_base_include_anti_detect_headers() {
        let session = create_session();
        let headers = base_headers(&session, "GET");
        assert!(headers.get("user-agent").is_some());
        assert!(headers.get("x-super-properties").is_some());
        assert!(headers.get("x-discord-locale").is_some());
        // GET requests must NOT include Origin.
        assert!(headers.get("origin").is_none());
    }

    #[test]
    fn authorization_strips_bot_prefix() {
        let mut headers = reqwest::header::HeaderMap::new();
        set_authorization(&mut headers, "Bot abc123");
        assert_eq!(
            headers.get("authorization").unwrap().to_str().unwrap(),
            "abc123"
        );
        set_authorization(&mut headers, "  def456  ");
        assert_eq!(
            headers.get("authorization").unwrap().to_str().unwrap(),
            "def456"
        );
    }

    #[tokio::test]
    async fn stagger_interruptible_can_abort() {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let f = flag.clone();
        assert!(
            !startup_stagger_interruptible(move || f.load(std::sync::atomic::Ordering::Relaxed))
                .await
        );
    }
}
