//! Quest manager: fetch, filter and annotate quests from the Discord API.

use anyhow::Result;

use crate::types::{AllQuestsResponse, Quest, QuestTaskType};

pub const EXCLUDED_QUEST_ID: &str = "1412491570820812933";

/// Wrap the underlying REST client.
pub struct QuestManager {
    rest: crate::discord::rest::DiscordRest,
}

impl QuestManager {
    pub fn new(rest: crate::discord::rest::DiscordRest) -> Self {
        Self { rest }
    }

    /// GET /quests/@me with exclusions applied.
    pub async fn list_quests(&self) -> Result<Vec<Quest>> {
        let response: AllQuestsResponse = self
            .rest
            .get("/quests/@me")
            .await
            .map_err(|e| anyhow::anyhow!("failed to fetch quests: {e}"))?;

        let excluded: std::collections::HashSet<&str> = response
            .excluded_quests
            .iter()
            .filter_map(|q| q.id.as_deref())
            .collect();

        let quests = response
            .quests
            .into_iter()
            .filter(|q| q.id != EXCLUDED_QUEST_ID && !excluded.contains(q.id.as_str()))
            .collect();
        Ok(quests)
    }

    /// Return only farmable quests (non-preview, has a supported task type).
    pub fn get_farmeable(&self, quests: &[Quest]) -> Vec<Quest> {
        quests
            .iter()
            .filter(|q| !q.preview && self.find_supported_task(q).is_some())
            .cloned()
            .collect()
    }

    /// Return quests with valid progress (remaining != -1 semantics).
    pub fn get_valid_progress(&self, quests: &[Quest]) -> Vec<Quest> {
        quests
            .iter()
            .filter(|q| {
                q.user_status
                    .as_ref()
                    .map(|s| s.progress.values().all(|p| p.value != u64::MAX))
                    .unwrap_or(true)
            })
            .cloned()
            .collect()
    }

    /// Find the first task type we can act on for a quest.
    fn find_supported_task(&self, quest: &Quest) -> Option<QuestTaskType> {
        let task_config = quest
            .config
            .task_config
            .as_ref()
            .or(quest.config.task_config_v2.as_ref())?;
        QuestTaskType::SUPPORTED
            .into_iter()
            .find(|t| task_config.tasks.contains_key(t.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;
    use std::collections::HashMap;
    use std::time::Duration;

    fn make_quest(id: &str, task_type: Option<QuestTaskType>, preview: bool) -> Quest {
        let mut tasks = HashMap::new();
        if let Some(tt) = task_type {
            tasks.insert(
                tt.as_str().to_string(),
                QuestTask {
                    event_name: "e".into(),
                    target: 100,
                    external_ids: None,
                    title: None,
                    description: None,
                },
            );
        }
        Quest {
            id: id.to_string(),
            config: QuestConfig {
                id: id.to_string(),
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
                rewards_config: None,
                video_metadata: None,
                cosponsor_metadata: None,
                extra: HashMap::new(),
            },
            user_status: None,
            targeted_content: serde_json::json!(0),
            preview,
            traffic_metadata_raw: None,
            traffic_metadata_sealed: None,
        }
    }

    #[test]
    fn farmeable_filters_preview_and_unsupported() {
        // Build a manager with a dummy rest so we can call the pure methods.
        let rest =
            crate::discord::rest::DiscordRest::new("tok".into(), None, Duration::from_secs(5))
                .unwrap();
        let mgr = QuestManager::new(rest);
        let quests = vec![
            make_quest("1", Some(QuestTaskType::WatchVideo), false),
            make_quest("2", None, false),
            make_quest("3", Some(QuestTaskType::PlayOnDesktop), true),
        ];
        let farmeable = mgr.get_farmeable(&quests);
        assert_eq!(farmeable.len(), 1);
        assert_eq!(farmeable[0].id, "1");
    }

    #[test]
    fn valid_progress_filters_max_value() {
        let rest =
            crate::discord::rest::DiscordRest::new("tok".into(), None, Duration::from_secs(5))
                .unwrap();
        let mgr = QuestManager::new(rest);
        let mut q = make_quest("1", Some(QuestTaskType::WatchVideo), false);
        let mut progress = HashMap::new();
        progress.insert(
            "WATCH_VIDEO".to_string(),
            QuestTaskProgress {
                event_name: "e".into(),
                value: u64::MAX,
                updated_at: None,
                completed_at: None,
                heartbeat: None,
            },
        );
        q.user_status = Some(QuestUserStatus {
            user_id: "u".into(),
            quest_id: Some("1".into()),
            enrolled_at: None,
            completed_at: None,
            claimed_at: None,
            claimed_tier: None,
            last_stream_heartbeat_at: None,
            stream_progress_seconds: None,
            dismissed_quest_content: None,
            progress,
        });
        let valid = mgr.get_valid_progress(&[q]);
        assert!(valid.is_empty());
    }
}
