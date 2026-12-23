//! Client profile constants used for anti-detection (mirrors the TypeScript
//! `src/config/constants.ts`).

use serde::Serialize;
use uuid::Uuid;

/// A single Discord client profile. Each account picks one at random so that
/// fingerprint correlation between accounts is reduced.
#[derive(Debug, Clone, Serialize)]
pub struct ClientProfile {
    pub os: &'static str,
    pub browser: &'static str,
    pub release_channel: &'static str,
    pub client_version: &'static str,
    pub os_version: &'static str,
    pub os_arch: &'static str,
    pub app_arch: &'static str,
    pub system_locale: &'static str,
    pub browser_user_agent: &'static str,
    pub browser_version: &'static str,
    pub os_sdk_version: &'static str,
    pub client_build_number: u64,
    pub native_build_number: u64,
}

/// Rotating list of realistic Discord client properties.
pub const CLIENT_PROFILES: &[ClientProfile] = &[
    ClientProfile {
        os: "Windows",
        browser: "Discord Client",
        release_channel: "stable",
        client_version: "1.0.9215",
        os_version: "10.0.19045",
        os_arch: "x64",
        app_arch: "x64",
        system_locale: "en-US",
        browser_user_agent:
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             discord/1.0.9215 Chrome/138.0.7204.251 Electron/37.6.0 Safari/537.36",
        browser_version: "37.6.0",
        os_sdk_version: "19045",
        client_build_number: 573410,
        native_build_number: 72186,
    },
    ClientProfile {
        os: "Windows",
        browser: "Discord Client",
        release_channel: "ptb",
        client_version: "1.0.9216",
        os_version: "10.0.22621",
        os_arch: "x64",
        app_arch: "x64",
        system_locale: "en-GB",
        browser_user_agent:
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             discord/1.0.9216 Chrome/138.0.7204.321 Electron/37.6.0 Safari/537.36",
        browser_version: "37.6.0",
        os_sdk_version: "22621",
        client_build_number: 573410,
        native_build_number: 72201,
    },
    ClientProfile {
        os: "Windows",
        browser: "Discord Client",
        release_channel: "stable",
        client_version: "1.0.9214",
        os_version: "10.0.19045",
        os_arch: "x64",
        app_arch: "x64",
        system_locale: "ja",
        browser_user_agent:
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             discord/1.0.9214 Chrome/137.0.7204.188 Electron/37.5.0 Safari/537.36",
        browser_version: "37.5.0",
        os_sdk_version: "19045",
        client_build_number: 573410,
        native_build_number: 72145,
    },
];

/// Rotating user-agent list for HTTP requests.
pub const USER_AGENTS: &[&str] = &[
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
     discord/1.0.9215 Chrome/138.0.7204.251 Electron/37.6.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
     discord/1.0.9216 Chrome/138.0.7204.321 Electron/37.6.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
     discord/1.0.9214 Chrome/137.0.7204.188 Electron/37.5.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) \
     discord/1.0.9215 Chrome/138.0.7204.251 Electron/37.6.0 Safari/537.36",
];

/// Rotating locale/language list.
pub const LOCALES: &[&str] = &["en-US", "en-GB", "ja", "vi", "ko", "zh-CN", "fr", "de", "es"];

/// Rotating timezones.
pub const TIMEZONES: &[&str] = &[
    "Asia/Saigon",
    "Asia/Tokyo",
    "America/New_York",
    "Europe/London",
    "Asia/Seoul",
    "Australia/Sydney",
    "Europe/Berlin",
];

/// The full `properties` object sent in the gateway Identify payload.
#[derive(Debug, Clone, Serialize)]
pub struct ClientProperties {
    #[serde(flatten)]
    pub profile: ClientProfile,
    pub has_client_mods: bool,
    pub client_launch_id: String,
    pub client_event_source: Option<()>,
    pub launch_signature: String,
    pub client_heartbeat_session_id: String,
    pub client_app_state: &'static str,
    #[serde(rename = "is_fast_connect")]
    pub is_fast_connect: bool,
    #[serde(rename = "gateway_connect_reasons")]
    pub gateway_connect_reasons: &'static str,
}

/// Build client properties from a profile with per-session random UUIDs.
pub fn build_properties(profile: &ClientProfile) -> ClientProperties {
    ClientProperties {
        profile: profile.clone(),
        has_client_mods: false,
        client_launch_id: Uuid::new_v4().to_string(),
        client_event_source: None,
        launch_signature: Uuid::new_v4().to_string(),
        client_heartbeat_session_id: Uuid::new_v4().to_string(),
        client_app_state: "focused",
        is_fast_connect: false,
        gateway_connect_reasons: "AppSkeleton",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_unique_and_valid() {
        let mut names = std::collections::HashSet::new();
        for p in CLIENT_PROFILES {
            assert!(names.insert((p.client_version, p.release_channel)));
            assert!(p.browser_user_agent.starts_with("Mozilla/5.0"));
            assert!(p.client_build_number > 0);
            assert!(!p.os.is_empty());
            assert!(!p.browser.is_empty());
        }
    }

    #[test]
    fn build_properties_includes_dynamic_uuids() {
        let a = build_properties(&CLIENT_PROFILES[0]);
        let b = build_properties(&CLIENT_PROFILES[0]);
        assert_ne!(a.client_launch_id, b.client_launch_id);
        assert_ne!(a.launch_signature, b.launch_signature);
        assert_eq!(a.client_app_state, "focused");
        assert!(!a.has_client_mods);
        assert_eq!(a.profile.client_build_number, 573410);
    }
}
