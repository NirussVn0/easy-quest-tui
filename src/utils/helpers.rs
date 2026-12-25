//! Formatting and display helpers.

use crate::config::quest_db;
use crate::types::{Quest, QuestTaskConfig, QuestTaskType};

/// Format seconds into a human-readable duration string, e.g. `3661` → "1h 1m 1s".
pub fn format_time(seconds: u64) -> String {
    if seconds == 0 {
        return "0s".to_string();
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    let mut parts = Vec::new();
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes}m"));
    }
    parts.push(format!("{secs}s"));
    parts.join(" ")
}

/// Completion percentage (0–100) from remaining/total.
pub fn get_progress_percentage(remaining: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    let pct = (1.0 - remaining as f64 / total as f64) * 100.0;
    pct.round().clamp(0.0, 100.0) as u8
}

/// Truncate a token for display (first 12 chars + "…").
/// Mirrors TS `maskToken` exactly: JS string length counts UTF-16 code
/// units, and `slice(0, n)` may end mid-surrogate-pair; we truncate on a
/// character boundary without exceeding `n` UTF-16 units.
pub fn mask_token(token: &str) -> String {
    let units = token.encode_utf16().count();
    let max = if units <= 16 { 8 } else { 12 };
    let mut taken = 0;
    let mut out = String::new();
    for ch in token.chars() {
        if taken + ch.len_utf16() > max {
            break;
        }
        taken += ch.len_utf16();
        out.push(ch);
    }
    format!("{out}...")
}

/// Truncate a proxy URL for display, hiding credentials.
pub fn mask_proxy(proxy_url: &str) -> String {
    if proxy_url.is_empty() {
        return "none".to_string();
    }
    // Keep scheme + host:port only.
    let trimmed = proxy_url.trim();
    for scheme in ["socks5h", "socks5"] {
        if let Some(rest) = trimmed.strip_prefix(&format!("{scheme}://")) {
            let host = rest.split('/').next().unwrap_or(rest);
            let host = host.rsplit('@').next().unwrap_or(host);
            return format!("{scheme}://{host}");
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
    {
        let host = rest.split('/').next().unwrap_or(rest);
        let host = host.rsplit('@').next().unwrap_or(host);
        let scheme = if trimmed.starts_with("https://") {
            "https"
        } else {
            "http"
        };
        return format!("{scheme}://{host}");
    }
    proxy_url.to_string()
}

/// Find the first supported task type for a quest.
pub fn find_supported_task(
    tasks: &std::collections::HashMap<String, crate::types::QuestTask>,
) -> Option<QuestTaskType> {
    QuestTaskType::SUPPORTED
        .into_iter()
        .find(|task_type| tasks.get(task_type.as_str()).is_some())
}

/// Extract the effective task config (task_config or task_config_v2).
pub fn task_config_of(quest: &Quest) -> Option<&QuestTaskConfig> {
    quest
        .config
        .task_config
        .as_ref()
        .or(quest.config.task_config_v2.as_ref())
}

/// Display data derived from a quest.
#[derive(Debug, Clone)]
pub struct QuestDisplayData {
    pub name: String,
    /// Seconds remaining to complete; `None` if unsupported.
    pub remaining: Option<u64>,
    /// Total seconds (target).
    pub total: u64,
    pub reward: String,
}

/// Extract display data from a quest object.
/// Uses the hardcoded quest DB for known quest names, falls back to API metadata.
pub fn get_quest_data(quest: &Quest) -> QuestDisplayData {
    let quest_id = if !quest.id.is_empty() {
        &quest.id
    } else {
        &quest.config.id
    };
    let name = quest_db::quest_name(quest_id)
        .map(str::to_string)
        .or_else(|| {
            quest
                .config
                .messages
                .as_ref()
                .map(|m| m.quest_name.trim().to_string())
                .filter(|n| !n.is_empty())
        })
        .unwrap_or_else(|| quest_id.clone());

    let Some(task_config) = task_config_of(quest) else {
        return QuestDisplayData {
            name,
            remaining: None,
            total: 0,
            reward: "Unsupported".to_string(),
        };
    };

    let Some(supported) = find_supported_task(&task_config.tasks) else {
        return QuestDisplayData {
            name,
            remaining: None,
            total: 0,
            reward: "Unsupported".to_string(),
        };
    };

    let Some(task) = task_config.tasks.get(supported.as_str()) else {
        return QuestDisplayData {
            name,
            remaining: None,
            total: 0,
            reward: "Unsupported".to_string(),
        };
    };

    let target = task.target;
    let progress = quest
        .user_status
        .as_ref()
        .and_then(|s| s.progress.get(supported.as_str()))
        .map(|p| p.value)
        .unwrap_or(0);
    let remaining = target.saturating_sub(progress);

    let reward = quest
        .config
        .rewards_config
        .as_ref()
        .and_then(|r| r.rewards.first())
        .map(|reward| {
            reward
                .messages
                .as_ref()
                .map(|m| m.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| reward.orb_quantity.map(|q| format!("{q} Orbs")))
                .unwrap_or_else(|| "Unknown".to_string())
        })
        .unwrap_or_else(|| "Unknown".to_string());

    QuestDisplayData {
        name,
        remaining: Some(remaining),
        total: target,
        reward,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;
    use std::collections::HashMap;

    #[test]
    fn helpers_parity_corpus() {
        // Corpus and expected outputs from the original implementation guard
        // exact output parity.
        let corpus: serde_json::Value = serde_json::from_str(r##"{"formatTime":[0,1,59,60,61,3599,3600,3661,7200,86400,86461,99999],"maskToken":["a","abcdefghijklmnop","abcdefghijklmnopq","abcdefghijkl","abcdefghijklmnopqrstuvwxyz","e","","\ud83d\ude80\ud83d\ude80\ud83d\ude80\ud83d\ude80\ud83d\ude80"],"maskProxy":["","http://user:pass@host:8080","https://u:p@sub.example.com:8443/path?q=1","socks5://u:p@127.0.0.1:1080","http://host:8080/","not a url","socks5h://127.0.0.1:1080","http://[::1]:8080","http://","https://user@host"],"progressPercentage":[[0,0],[50,100],[0,100],[150,120],[0,120],[75,100],[120,100],[100,100],[1,3],[2,3],[33,100]]}"##).unwrap();
        let expected: serde_json::Value = serde_json::from_str(r##"{"formatTime":["0s","1s","59s","1m 0s","1m 1s","59m 59s","1h 0s","1h 1m 1s","2h 0s","24h 0s","24h 1m 1s","27h 46m 39s"],"maskToken":["a...","abcdefgh...","abcdefghijkl...","abcdefgh...","abcdefghijkl...","e...","...","\ud83d\ude80\ud83d\ude80\ud83d\ude80\ud83d\ude80..."],"maskProxy":["none","http://host:8080","https://sub.example.com:8443","socks5://127.0.0.1:1080","http://host:8080","not a url","socks5h://127.0.0.1:1080","http://[::1]:8080","http://","https://host"],"progressPercentage":[0,50,100,0,100,25,0,0,67,33,67]}"##).unwrap();

        let fmt: Vec<String> = corpus["formatTime"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| format_time(v.as_u64().unwrap()))
            .collect();
        assert_eq!(
            fmt,
            expected["formatTime"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        );

        let mask: Vec<String> = corpus["maskToken"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| mask_token(v.as_str().unwrap()))
            .collect();
        assert_eq!(
            mask,
            expected["maskToken"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        );

        let maskp: Vec<String> = corpus["maskProxy"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| mask_proxy(v.as_str().unwrap()))
            .collect();
        assert_eq!(
            maskp,
            expected["maskProxy"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        );

        let pct: Vec<u8> = corpus["progressPercentage"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| {
                get_progress_percentage(pair[0].as_u64().unwrap(), pair[1].as_u64().unwrap())
            })
            .collect();
        assert_eq!(
            pct,
            expected["progressPercentage"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn get_quest_data_ts_parity_corpus() {
        // Quest fixture corpus + expected outputs from the original TS
        // `getQuestData` (helpers.ts) — guards exact parity including
        // fallback name, unsupported-task, rewards and v2 config paths.
        let corpus: serde_json::Value = serde_json::from_str(r##"[{"id":"quest_1","targeted_content":0,"preview":false,"user_status":{"user_id":"u1","enrolled_at":"2026-01-01T00:00:00.000Z","completed_at":null,"claimed_at":null,"progress":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","value":40,"updated_at":"2026-01-01T00:00:00.000Z","completed_at":null}}},"config":{"id":"quest_1","config_version":1,"starts_at":"2026-01-01T00:00:00.000Z","expires_at":"2026-12-31T00:00:00.000Z","features":0,"application":{"id":"app_1","name":"Demo App","link":"https://discord.com"},"assets":{"hero":"","hero_video":null,"quest_bar_hero":"","quest_bar_hero_video":null,"game_tile":"","logotype":""},"colors":{"primary":"#000000","secondary":"#ffffff"},"messages":{"quest_name":"Demo Quest","game_title":"Demo Game","game_publisher":"Demo Publisher"},"task_config":{"type":1,"join_operator":"and","tasks":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","target":100}}},"rewards_config":{"assignment_method":1,"rewards_expire_at":null,"platforms":0,"rewards":[{"type":1,"sku_id":"sku_1","messages":{"name":"Demo Reward","name_with_article":"a Demo Reward"}}]}}},{"id":"1432436088508780675","user_status":{"progress":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","value":100,"completed_at":null}}},"config":{"id":"1432436088508780675","task_config":{"tasks":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","target":900}}},"rewards_config":{"rewards":[{"orb_quantity":42}]}}},{"id":"quest_3","user_status":null,"config":{"id":"quest_3","task_config":{"tasks":{"PLAY_ACTIVITY":{"event_name":"PLAY_ACTIVITY","target":50}}},"rewards_config":{"rewards":[{"messages":{"name":""}}]}}},{"id":"quest_4","user_status":null,"config":{"id":"quest_4","task_config":{"tasks":{}},"rewards_config":{"rewards":[]}}},{"id":"quest_5","user_status":{"progress":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","value":0,"completed_at":null}}},"config":{"id":"quest_5","task_config_v2":{"tasks":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","target":100}}}}},{"id":"","user_status":null,"config":{"id":"config-only-id","task_config":{"tasks":{"STREAM_ON_DESKTOP":{"event_name":"STREAM_ON_DESKTOP","target":30}}}}},{"id":"quest_7","user_status":{"progress":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","value":300,"completed_at":null}}},"config":{"id":"quest_7","task_config":{"tasks":{"WATCH_VIDEO":{"event_name":"WATCH_VIDEO","target":100}}}}}]"##).unwrap();
        let expected: serde_json::Value = serde_json::from_str(r##"[{"name":"Demo Quest","remaining":60,"total":100,"reward":"Demo Reward"},{"name":"R.E.P.O. Monster","remaining":800,"total":900,"reward":"42 Orbs"},{"name":"quest_3","remaining":50,"total":50,"reward":"Unknown"},{"name":"quest_4","remaining":-1,"total":0,"reward":"Unsupported"},{"name":"quest_5","remaining":100,"total":100,"reward":"Unknown"},{"name":"config-only-id","remaining":30,"total":30,"reward":"Unknown"},{"name":"quest_7","remaining":0,"total":100,"reward":"Unknown"}]"##).unwrap();
        let quests: Vec<Quest> = serde_json::from_value(corpus).unwrap();
        for (i, quest) in quests.iter().enumerate() {
            let d = get_quest_data(quest);
            let got = serde_json::json!({
                "name": d.name,
                "remaining": d.remaining.map(|r| r as i64).unwrap_or(-1),
                "total": d.total,
                "reward": d.reward,
            });
            assert_eq!(got, expected[i], "quest #{i} mismatch");
        }
    }

    #[test]
    fn format_time_works() {
        assert_eq!(format_time(0), "0s");
        assert_eq!(format_time(59), "59s");
        assert_eq!(format_time(61), "1m 1s");
        assert_eq!(format_time(3661), "1h 1m 1s");
        assert_eq!(format_time(7200), "2h 0s");
    }

    #[test]
    fn progress_percentage_clamped() {
        assert_eq!(get_progress_percentage(0, 0), 0);
        assert_eq!(get_progress_percentage(50, 100), 50);
        assert_eq!(get_progress_percentage(0, 100), 100);
        assert_eq!(get_progress_percentage(150, 100), 0);
    }

    #[test]
    fn mask_token_truncates() {
        let long = "abcdefghijklmnopqrstuvwxyz";
        assert_eq!(mask_token(long), "abcdefghijkl...");
        assert_eq!(mask_token("short"), "short...");
    }

    #[test]
    fn mask_proxy_hides_credentials() {
        assert_eq!(mask_proxy(""), "none");
        assert_eq!(mask_proxy("http://user:pass@host:8080"), "http://host:8080");
        assert_eq!(
            mask_proxy("socks5://user:pass@127.0.0.1:1080"),
            "socks5://127.0.0.1:1080"
        );
        assert_eq!(mask_proxy("https://host:443"), "https://host:443");
        assert_eq!(mask_proxy("socks5://host:1080"), "socks5://host:1080");
    }

    fn sample_quest() -> Quest {
        let mut tasks = HashMap::new();
        tasks.insert(
            "WATCH_VIDEO".to_string(),
            QuestTask {
                event_name: "watch".into(),
                target: 42,
                external_ids: None,
                title: None,
                description: None,
            },
        );
        Quest {
            id: "123".into(),
            config: QuestConfig {
                id: "123".into(),
                config_version: 1,
                starts_at: None,
                expires_at: None,
                features: serde_json::json!(0),
                application: None,
                assets: None,
                colors: None,
                messages: None,
                task_config: Some(QuestTaskConfig {
                    r#type: 0,
                    join_operator: None,
                    tasks,
                    enrollment_url: None,
                    developer_application_id: None,
                }),
                task_config_v2: None,
                rewards_config: Some(QuestRewardsConfig {
                    assignment_method: 0,
                    rewards: vec![QuestReward {
                        r#type: 0,
                        sku_id: "s".into(),
                        asset: None,
                        asset_video: None,
                        messages: Some(QuestRewardMessages {
                            name: "Orb Bundle".into(),
                            name_with_article: "".into(),
                            reward_redemption_instructions_by_platform: None,
                        }),
                        approximate_count: None,
                        redemption_link: None,
                        expires_at: None,
                        expires_at_premium: None,
                        expiration_mode: None,
                        orb_quantity: None,
                        quantity: None,
                    }],
                    rewards_expire_at: None,
                    platforms: serde_json::json!(0),
                }),
                video_metadata: None,
                cosponsor_metadata: None,
                extra: HashMap::new(),
            },
            user_status: None,
            targeted_content: serde_json::json!(0),
            preview: false,
            traffic_metadata_raw: None,
            traffic_metadata_sealed: None,
        }
    }

    #[test]
    fn get_quest_data_uses_api_metadata() {
        let data = get_quest_data(&sample_quest());
        assert_eq!(data.name, "123");
        assert_eq!(data.remaining, Some(42));
        assert_eq!(data.total, 42);
        assert_eq!(data.reward, "Orb Bundle");
    }

    #[test]
    fn get_quest_data_unsupported_when_no_tasks() {
        let mut q = sample_quest();
        q.config.task_config = Some(QuestTaskConfig {
            r#type: 0,
            join_operator: None,
            tasks: HashMap::new(),
            enrollment_url: None,
            developer_application_id: None,
        });
        let data = get_quest_data(&q);
        assert_eq!(data.remaining, None);
        assert_eq!(data.reward, "Unsupported");
    }

    #[test]
    fn get_quest_data_uses_known_db_name() {
        let mut q = sample_quest();
        q.id = "1440059727005614090".into();
        q.config.id = "1440059727005614090".into();
        let data = get_quest_data(&q);
        assert_eq!(data.name, "Opera GX");
    }

    #[test]
    fn get_quest_data_subtracts_existing_progress() {
        let mut q = sample_quest();
        let mut progress = HashMap::new();
        progress.insert(
            "WATCH_VIDEO".to_string(),
            QuestTaskProgress {
                event_name: "watch".into(),
                value: 10,
                updated_at: None,
                completed_at: None,
                heartbeat: None,
            },
        );
        q.user_status = Some(QuestUserStatus {
            user_id: "u".into(),
            quest_id: None,
            enrolled_at: None,
            completed_at: None,
            claimed_at: None,
            claimed_tier: None,
            last_stream_heartbeat_at: None,
            stream_progress_seconds: None,
            dismissed_quest_content: None,
            progress,
        });
        let data = get_quest_data(&q);
        assert_eq!(data.remaining, Some(32));
    }
}
