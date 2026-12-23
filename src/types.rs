//! Shared data model for the app (mirrors `legacy-typescript/src/types/index.ts`).
//!
//! Many fields exist only to fully deserialize Discord API responses (parity
//! with the TS type definitions); they are intentionally never read.

#![allow(dead_code)]

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub type Snowflake = String;

// ─── Discord API response types ───────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct AllQuestsResponse {
    pub quests: Vec<Quest>,
    #[serde(default)]
    pub excluded_quests: Vec<PartialQuest>,
    #[serde(default)]
    pub quest_enrollment_blocked_until: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PartialQuest {
    pub id: Option<Snowflake>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Quest {
    pub id: Snowflake,
    pub config: QuestConfig,
    #[serde(default)]
    pub user_status: Option<QuestUserStatus>,
    #[serde(default)]
    pub targeted_content: u64,
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub traffic_metadata_raw: Option<String>,
    #[serde(default)]
    pub traffic_metadata_sealed: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestConfig {
    pub id: Snowflake,
    #[serde(default)]
    pub config_version: u64,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub features: u64,
    #[serde(default)]
    pub application: Option<QuestApplication>,
    #[serde(default)]
    pub assets: Option<QuestAssets>,
    #[serde(default)]
    pub colors: Option<QuestGradient>,
    #[serde(default)]
    pub messages: Option<QuestMessages>,
    #[serde(default)]
    pub task_config: Option<QuestTaskConfig>,
    #[serde(default, rename = "task_config_v2")]
    pub task_config_v2: Option<QuestTaskConfig>,
    #[serde(default)]
    pub rewards_config: Option<QuestRewardsConfig>,
    #[serde(default)]
    pub video_metadata: Option<QuestVideoMetadata>,
    #[serde(default)]
    pub cosponsor_metadata: Option<QuestCosponsorMetadata>,
    // Unknown fields (e.g. per-quest extras) are ignored.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestUserStatus {
    #[serde(default)]
    pub user_id: Snowflake,
    #[serde(default)]
    pub quest_id: Option<Snowflake>,
    #[serde(default)]
    pub enrolled_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub claimed_at: Option<String>,
    #[serde(default)]
    pub claimed_tier: Option<u64>,
    #[serde(default)]
    pub last_stream_heartbeat_at: Option<String>,
    #[serde(default)]
    pub stream_progress_seconds: Option<String>,
    #[serde(default)]
    pub dismissed_quest_content: Option<u64>,
    #[serde(default)]
    pub progress: HashMap<String, QuestTaskProgress>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestTaskProgress {
    #[serde(default)]
    pub event_name: String,
    #[serde(default)]
    pub value: u64,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub heartbeat: Option<QuestTaskHeartbeat>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestTaskHeartbeat {
    #[serde(default)]
    pub last_beat_at: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestApplication {
    pub id: Snowflake,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub link: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestAssets {
    #[serde(default)]
    pub hero: String,
    #[serde(default)]
    pub hero_video: Option<String>,
    #[serde(default)]
    pub quest_bar_hero: String,
    #[serde(default)]
    pub quest_bar_hero_video: Option<String>,
    #[serde(default)]
    pub game_tile: String,
    #[serde(default)]
    pub logotype: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestGradient {
    #[serde(default)]
    pub primary: String,
    #[serde(default)]
    pub secondary: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestMessages {
    #[serde(default)]
    pub quest_name: String,
    #[serde(default)]
    pub game_title: String,
    #[serde(default)]
    pub game_publisher: String,
}

/// Quest task types, ordered by preference (first supported wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QuestTaskType {
    WatchVideo,
    PlayOnDesktop,
    StreamOnDesktop,
    PlayActivity,
    WatchVideoOnMobile,
}

impl QuestTaskType {
    pub const SUPPORTED: [QuestTaskType; 5] = [
        QuestTaskType::WatchVideo,
        QuestTaskType::PlayOnDesktop,
        QuestTaskType::StreamOnDesktop,
        QuestTaskType::PlayActivity,
        QuestTaskType::WatchVideoOnMobile,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            QuestTaskType::WatchVideo => "WATCH_VIDEO",
            QuestTaskType::PlayOnDesktop => "PLAY_ON_DESKTOP",
            QuestTaskType::StreamOnDesktop => "STREAM_ON_DESKTOP",
            QuestTaskType::PlayActivity => "PLAY_ACTIVITY",
            QuestTaskType::WatchVideoOnMobile => "WATCH_VIDEO_ON_MOBILE",
        }
    }

    /// Parse a task key back into its enum variant (test-only roundtrip).
    #[cfg(test)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "WATCH_VIDEO" => Some(QuestTaskType::WatchVideo),
            "PLAY_ON_DESKTOP" => Some(QuestTaskType::PlayOnDesktop),
            "STREAM_ON_DESKTOP" => Some(QuestTaskType::StreamOnDesktop),
            "PLAY_ACTIVITY" => Some(QuestTaskType::PlayActivity),
            "WATCH_VIDEO_ON_MOBILE" => Some(QuestTaskType::WatchVideoOnMobile),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestTaskConfig {
    #[serde(default)]
    pub r#type: u64,
    #[serde(default)]
    pub join_operator: Option<String>,
    #[serde(default)]
    pub tasks: HashMap<String, QuestTask>,
    #[serde(default)]
    pub enrollment_url: Option<String>,
    #[serde(default)]
    pub developer_application_id: Option<Snowflake>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestTask {
    #[serde(default)]
    pub event_name: String,
    #[serde(default)]
    pub target: u64,
    #[serde(default)]
    pub external_ids: Option<Vec<String>>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestRewardsConfig {
    #[serde(default)]
    pub assignment_method: u64,
    #[serde(default)]
    pub rewards: Vec<QuestReward>,
    #[serde(default)]
    pub rewards_expire_at: Option<String>,
    #[serde(default)]
    pub platforms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestReward {
    #[serde(default)]
    pub r#type: u64,
    #[serde(default)]
    pub sku_id: Snowflake,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub asset_video: Option<String>,
    #[serde(default)]
    pub messages: Option<QuestRewardMessages>,
    #[serde(default)]
    pub approximate_count: Option<u64>,
    #[serde(default)]
    pub redemption_link: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub expires_at_premium: Option<String>,
    #[serde(default)]
    pub expiration_mode: Option<u64>,
    #[serde(default)]
    pub orb_quantity: Option<u64>,
    #[serde(default)]
    pub quantity: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestRewardMessages {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_with_article: String,
    #[serde(default)]
    pub reward_redemption_instructions_by_platform: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestVideoMetadata {
    #[serde(default)]
    pub messages: Option<QuestVideoMessages>,
    #[serde(default)]
    pub assets: Option<QuestVideoAssets>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestVideoAssets {
    #[serde(default)]
    pub video_player_video_hls: Option<String>,
    #[serde(default)]
    pub video_player_video: String,
    #[serde(default)]
    pub video_player_thumbnail: Option<String>,
    #[serde(default)]
    pub video_player_video_low_res: String,
    #[serde(default)]
    pub video_player_caption: String,
    #[serde(default)]
    pub video_player_transcript: String,
    #[serde(default)]
    pub quest_bar_preview_video: Option<String>,
    #[serde(default)]
    pub quest_bar_preview_thumbnail: Option<String>,
    #[serde(default)]
    pub quest_home_video: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestVideoMessages {
    #[serde(default)]
    pub video_title: String,
    #[serde(default)]
    pub video_end_cta_title: String,
    #[serde(default)]
    pub video_end_cta_subtitle: String,
    #[serde(default)]
    pub video_end_cta_button_label: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestCosponsorMetadata {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub logotype: String,
    #[serde(default)]
    pub redemption_instructions: String,
}

// ─── Application-level types ─────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestStatus {
    Pending,
    Running,
    Done,
    Error,
}

#[derive(Debug, Clone)]
pub struct QuestProgress {
    pub id: String,
    pub name: String,
    pub reward: String,
    /// Seconds remaining (estimated).
    pub remaining: u64,
    /// Total seconds needed.
    pub total: u64,
    pub status: QuestStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountStatus {
    Initializing,
    Connecting,
    FetchingQuests,
    Farming,
    Completed,
    Error,
}

impl AccountStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            AccountStatus::Initializing => "initializing",
            AccountStatus::Connecting => "connecting",
            AccountStatus::FetchingQuests => "fetching_quests",
            AccountStatus::Farming => "farming",
            AccountStatus::Completed => "completed",
            AccountStatus::Error => "error",
        }
    }

    /// Whether the account is still doing active work (test-only).
    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        matches!(
            self,
            AccountStatus::Initializing
                | AccountStatus::Connecting
                | AccountStatus::FetchingQuests
                | AccountStatus::Farming
        )
    }
}

#[derive(Debug, Clone)]
pub struct AccountState {
    pub index: usize,
    pub token_preview: String,
    pub username: String,
    pub user_id: String,
    pub status: AccountStatus,
    pub quests: Vec<QuestProgress>,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub error_message: Option<String>,
    pub completed_count: u64,
    pub failed_count: u64,
    pub proxy: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_type_roundtrip() {
        for t in QuestTaskType::SUPPORTED {
            assert_eq!(QuestTaskType::from_str(t.as_str()), Some(t));
        }
        assert_eq!(QuestTaskType::from_str("NOPE"), None);
    }

    #[test]
    fn account_status_running_semantics() {
        assert!(AccountStatus::Farming.is_running());
        assert!(AccountStatus::Connecting.is_running());
        assert!(!AccountStatus::Completed.is_running());
        assert!(!AccountStatus::Error.is_running());
    }

    #[test]
    fn quest_unknown_field_parsed_via_extra() {
        let q: Quest = serde_json::from_str(
            r#"{
                "id": "1", "config": {"id": "1", "task_config": null, "foo": 42}
            }"#,
        )
        .unwrap();
        assert_eq!(q.config.extra.get("foo"), Some(&serde_json::json!(42)));
        assert_eq!(q.id, "1");
    }
}
