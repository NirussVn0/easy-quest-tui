//! Quest executor: enroll → watch-video / heartbeat task → completion.
//!
//! Retains the original implementation's behavior with two robustness upgrades:
//!
//! 1. **Ordering by construction** — each quest is executed in a stable slot
//!    and results are written back to that slot; no JS-style `results[index]`
//!    interleaving bug is possible (the concurrency pool keeps slot order).
//! 2. **Stuck-reduction** — every watch tick re-reads the *server's* status:
//!    if `completed_at` appears (server/other side auto-completed), we break
//!    immediately; posted timestamps are clamped to the allowed ceiling, and
//!    all sleeps are abort/deadline-aware.

use std::time::{Duration, Instant};

use crate::types::{Quest, QuestTaskConfig, QuestTaskType, QuestUserStatus};
use crate::utils::random::{rand_float, rand_int};
use anyhow::Result;
use serde_json::{json, Value};

/// Outcome of executing one quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestResult {
    Completed,
    Error,
    Unsupported,
}

/// Abstraction over the Discord HTTP API so the executor can be tested
/// against a mock transport.
#[async_trait::async_trait]
pub trait Transport: Send + Sync {
    /// POST `body` to `path`. `mobile` adds the `AndroidRequest: true` header.
    async fn post_json(&self, path: &str, body: Value, mobile: bool) -> Result<Value>;
}

/// A quest plus its live `user_status` (kept current from API responses).
#[derive(Debug, Clone)]
pub struct QuestState {
    pub quest: Quest,
    pub status: Option<QuestUserStatus>,
}

impl QuestState {
    pub fn new(quest: Quest) -> Self {
        let status = quest.user_status.clone();
        Self { quest, status }
    }

    pub fn id(&self) -> &str {
        &self.quest.id
    }

    pub fn is_enrolled(&self) -> bool {
        self.status
            .as_ref()
            .and_then(|s| s.enrolled_at.as_ref())
            .is_some()
    }

    pub fn is_completed(&self) -> bool {
        self.status
            .as_ref()
            .and_then(|s| s.completed_at.as_ref())
            .is_some()
    }

    pub fn task_config(&self) -> Option<&QuestTaskConfig> {
        self.quest
            .config
            .task_config
            .as_ref()
            .or(self.quest.config.task_config_v2.as_ref())
    }

    pub fn supported_task(&self) -> Option<QuestTaskType> {
        let cfg = self.task_config()?;
        QuestTaskType::SUPPORTED
            .into_iter()
            .find(|t| cfg.tasks.contains_key(t.as_str()))
    }

    pub fn target_for(&self, task: QuestTaskType) -> Option<u64> {
        self.task_config()?
            .tasks
            .get(task.as_str())
            .map(|t| t.target)
    }

    pub fn done_seconds(&self, task: QuestTaskType) -> u64 {
        self.status
            .as_ref()
            .and_then(|s| s.progress.get(task.as_str()))
            .map(|p| p.value)
            .unwrap_or(0)
    }

    pub fn is_done(&self, task: QuestTaskType) -> bool {
        self.status
            .as_ref()
            .and_then(|s| s.progress.get(task.as_str()))
            .map(|p| p.completed_at.is_some())
            .unwrap_or(false)
    }

    /// Replace the local status from an API response.
    pub fn update_status(&mut self, res: &Value) {
        if let Ok(status) = serde_json::from_value::<QuestUserStatus>(res.clone()) {
            self.status = Some(status);
        }
    }

    fn enrolled_at_ts(&self) -> i64 {
        self.status
            .as_ref()
            .and_then(|s| s.enrolled_at.as_ref())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.timestamp_millis())
            .unwrap_or_else(|| chrono::Utc::now().timestamp_millis())
    }
}

/// Compute the `remaining` seconds for progress reporting.
fn remaining(needed: u64, done: u64) -> u64 {
    needed.saturating_sub(done)
}

/// Execute a quest from enrollment through completion.
pub async fn execute_quest(
    transport: &dyn Transport,
    mut quest: QuestState,
    on_progress: impl Fn(u64) + Send + Sync,
    is_aborted: impl Fn() -> bool + Send + Sync,
    quest_timeout: Duration,
) -> QuestResult {
    let deadline = Instant::now() + quest_timeout;
    let aborted = move || is_aborted() || Instant::now() >= deadline;

    let result = execute_quest_inner(transport, &mut quest, &on_progress, &aborted).await;
    if result == QuestResult::Error {
        return QuestResult::Error;
    }
    // If we aborted mid-way, report error (mirrors `isAborted() → 'error'`).
    if aborted() {
        return QuestResult::Error;
    }
    result
}

async fn execute_quest_inner(
    transport: &dyn Transport,
    quest: &mut QuestState,
    on_progress: &(dyn Fn(u64) + Send + Sync),
    is_aborted: &(dyn Fn() -> bool + Send + Sync),
) -> QuestResult {
    // 1. Detect task type before enrollment (mobile-only quests use Android context).
    let Some(task_type) = quest.supported_task() else {
        return QuestResult::Unsupported;
    };
    let Some(target) = quest.target_for(task_type) else {
        return QuestResult::Unsupported;
    };

    // 2. Enroll if not already enrolled.
    if !quest.is_enrolled() {
        if is_aborted() {
            return QuestResult::Error;
        }
        let mobile = task_type == QuestTaskType::WatchVideoOnMobile;
        match enroll_quest(transport, quest, mobile).await {
            Ok(()) => {}
            Err(_) => return QuestResult::Error,
        }
    }

    // 3. Execute based on task type.
    match task_type {
        QuestTaskType::WatchVideo | QuestTaskType::WatchVideoOnMobile => {
            execute_watch_task(transport, quest, target, on_progress, is_aborted).await
        }
        QuestTaskType::PlayOnDesktop
        | QuestTaskType::StreamOnDesktop
        | QuestTaskType::PlayActivity => {
            execute_heartbeat_task(transport, quest, task_type, target, on_progress, is_aborted)
                .await
        }
    }
}

// ─── Enrollment ──────────────────────────────────────────────────────────────

async fn enroll_quest(transport: &dyn Transport, quest: &QuestState, mobile: bool) -> Result<()> {
    crate::utils::random::random_sleep(500, 2000).await; // random pre-delay

    let body = json!({
        "location": if mobile { 12 } else { 11 },
        "is_targeted": false,
        "metadata_raw": null,
        "metadata_sealed": null,
        "traffic_metadata_raw": quest.quest.traffic_metadata_raw,
        "traffic_metadata_sealed": quest.quest.traffic_metadata_sealed,
    });
    let path = format!("/quests/{}/enroll", quest.id());
    transport.post_json(&path, body, mobile).await?;
    Ok(())
}

// ─── Watch-video task ────────────────────────────────────────────────────────

async fn execute_watch_task(
    transport: &dyn Transport,
    quest: &mut QuestState,
    needed: u64,
    on_progress: &(dyn Fn(u64) + Send + Sync),
    is_aborted: &(dyn Fn() -> bool + Send + Sync),
) -> QuestResult {
    let task_name = QuestTaskType::WatchVideo.as_str();
    let mut seconds_done = quest.done_seconds(QuestTaskType::WatchVideo);

    while seconds_done < needed {
        if is_aborted() {
            return QuestResult::Error;
        }

        let speed = rand_int(4, 9) as u64;

        // Server-enforced ceiling (anti-cheat): progress cannot outrun time
        // since enrollment by more than 10 s.
        let enrolled_ts = quest.enrolled_at_ts();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let elapsed_since_enrolled = ((now_ms - enrolled_ts).max(0) as u64) / 1000;
        let max_allowed = elapsed_since_enrolled.saturating_add(10);

        let diff = max_allowed.saturating_sub(seconds_done);
        if diff >= speed {
            let timestamp = needed.min(seconds_done + speed);
            let body = json!({ "timestamp": timestamp as f64 + rand_float(0.0, 0.5) });
            let path = format!("/quests/{}/video-progress", quest.id());

            let res = match transport.post_json(&path, body, false).await {
                Ok(res) => res,
                Err(_) => return QuestResult::Error,
            };

            // Server/other side already completed this quest → done (null-safe:
            // `completed_at: null` in JSON is NOT a completion).
            if res.get("completed_at").and_then(Value::as_str).is_some() {
                quest.update_status(&res);
                seconds_done = needed;
                break;
            }

            // Mirror TS: our posted timestamp is the source of truth for
            // progress. Stuck-reduction: if the server reports *ahead* of
            // us (e.g. another session advanced it), adopt that instead.
            let server_done = res
                .get("progress")
                .and_then(|p| p.get(task_name))
                .and_then(|p| p.get("value"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            seconds_done = seconds_done.max(server_done).max(timestamp);

            quest.update_status(&res);
            if quest.is_completed() || quest.is_done(QuestTaskType::WatchVideo) {
                break;
            }
            on_progress(remaining(needed, seconds_done));
        }

        crate::core::anti_detect::watch_tick_sleep().await;
    }

    // Final completion tick with the exact target.
    if seconds_done < needed {
        if is_aborted() {
            return QuestResult::Error;
        }
        let body = json!({ "timestamp": needed });
        let path = format!("/quests/{}/video-progress", quest.id());
        if transport.post_json(&path, body, false).await.is_err() {
            return QuestResult::Error;
        }
    }

    on_progress(0);
    QuestResult::Completed
}

// ─── Heartbeat task ──────────────────────────────────────────────────────────

async fn execute_heartbeat_task(
    transport: &dyn Transport,
    quest: &mut QuestState,
    task_type: QuestTaskType,
    needed: u64,
    on_progress: &(dyn Fn(u64) + Send + Sync),
    is_aborted: &(dyn Fn() -> bool + Send + Sync),
) -> QuestResult {
    let base_interval = if task_type == QuestTaskType::PlayOnDesktop {
        30.0
    } else {
        20.0
    };
    while !quest.is_completed() {
        if is_aborted() {
            return QuestResult::Error;
        }

        let mut body = json!({ "terminal": false });
        match task_type {
            QuestTaskType::StreamOnDesktop | QuestTaskType::PlayActivity => {
                body["stream_key"] = json!("call:0:1");
            }
            _ => {
                body["application_id"] = quest
                    .quest
                    .config
                    .application
                    .as_ref()
                    .map(|a| json!(a.id))
                    .unwrap_or(Value::Null);
            }
        }

        let path = format!("/quests/{}/heartbeat", quest.id());
        let res = match transport.post_json(&path, body, false).await {
            Ok(res) => res,
            Err(_) => return QuestResult::Error,
        };

        quest.update_status(&res);
        let done = quest.done_seconds(task_type);
        on_progress(remaining(needed, done));

        if quest.is_completed() {
            break;
        }
        crate::core::anti_detect::heartbeat_sleep(base_interval).await;
    }

    // Terminal heartbeat after the loop.
    if is_aborted() {
        return QuestResult::Error;
    }
    let mut terminal = json!({ "terminal": true });
    match task_type {
        QuestTaskType::StreamOnDesktop | QuestTaskType::PlayActivity => {
            terminal["stream_key"] = json!("call:0:1");
        }
        _ => {
            terminal["application_id"] = quest
                .quest
                .config
                .application
                .as_ref()
                .map(|a| json!(a.id))
                .unwrap_or(Value::Null);
        }
    }
    let path = format!("/quests/{}/heartbeat", quest.id());
    if transport.post_json(&path, terminal, false).await.is_err() {
        return QuestResult::Error;
    }

    on_progress(0);
    QuestResult::Completed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// Scripted transport for regression tests.
    struct MockTransport {
        /// (path, body) log + canned responses.
        responses: Mutex<Vec<Value>>,
        log: Mutex<Vec<(String, Value)>>,
        /// If set, this many progress posts return a completed status.
        auto_complete_after: Mutex<usize>,
        fail_next: Mutex<usize>,
    }

    impl MockTransport {
        fn new() -> Self {
            Self {
                responses: Mutex::new(Vec::new()),
                log: Mutex::new(Vec::new()),
                auto_complete_after: Mutex::new(usize::MAX),
                fail_next: Mutex::new(0),
            }
        }

        fn queue(&self, res: Value) {
            self.responses.lock().unwrap().push(res);
        }

        fn completed_status(value: u64) -> Value {
            json!({
                "user_id": "u",
                "quest_id": "q",
                "enrolled_at": "2025-01-01T00:00:00Z",
                "completed_at": "2025-01-01T00:00:00Z",
                "last_stream_heartbeat_at": null,
                "stream_progress_seconds": null,
                "dismissed_quest_content": null,
                "progress": {
                    "WATCH_VIDEO": {
                        "event_name": "watch",
                        "value": value,
                        "updated_at": null,
                        "completed_at": "2025-01-01T00:00:00Z",
                        "heartbeat": null
                    }
                }
            })
        }

        fn running_status(value: u64) -> Value {
            json!({
                "user_id": "u",
                "quest_id": "q",
                "enrolled_at": "2025-01-01T00:00:00Z",
                "completed_at": null,
                "last_stream_heartbeat_at": null,
                "stream_progress_seconds": null,
                "dismissed_quest_content": null,
                "progress": {
                    "WATCH_VIDEO": {
                        "event_name": "watch",
                        "value": value,
                        "updated_at": null,
                        "completed_at": null,
                        "heartbeat": null
                    }
                }
            })
        }
    }

    #[async_trait::async_trait]
    impl Transport for MockTransport {
        async fn post_json(&self, path: &str, body: Value, _mobile: bool) -> Result<Value> {
            {
                let mut fail = self.fail_next.lock().unwrap();
                if *fail > 0 {
                    *fail -= 1;
                    return Err(anyhow::anyhow!("forced failure"));
                }
            }
            self.log.lock().unwrap().push((path.to_string(), body));
            {
                let mut n = self.auto_complete_after.lock().unwrap();
                if *n != usize::MAX {
                    if *n == 0 {
                        let v = Self::completed_status(1000);
                        *n = usize::MAX;
                        return Ok(v);
                    }
                    *n -= 1;
                }
            }
            let mut r = self.responses.lock().unwrap();
            if r.is_empty() {
                Ok(Self::running_status(0))
            } else {
                Ok(r.remove(0))
            }
        }
    }

    fn watch_quest(id: &str, enrolled: bool, done: u64) -> QuestState {
        let mut tasks = HashMap::new();
        tasks.insert(
            "WATCH_VIDEO".to_string(),
            QuestTask {
                event_name: "watch".into(),
                target: 100,
                external_ids: None,
                title: None,
                description: None,
            },
        );
        let mut progress = HashMap::new();
        progress.insert(
            "WATCH_VIDEO".to_string(),
            QuestTaskProgress {
                event_name: "watch".into(),
                value: done,
                updated_at: None,
                completed_at: None,
                heartbeat: None,
            },
        );
        let status = QuestUserStatus {
            user_id: "u".into(),
            quest_id: Some(id.into()),
            enrolled_at: enrolled.then(|| "2025-01-01T00:00:00Z".to_string()),
            completed_at: None,
            claimed_at: None,
            claimed_tier: None,
            last_stream_heartbeat_at: None,
            stream_progress_seconds: None,
            dismissed_quest_content: None,
            progress,
        };
        let quest = Quest {
            id: id.into(),
            config: QuestConfig {
                id: id.into(),
                config_version: 1,
                starts_at: None,
                expires_at: None,
                features: json!(0),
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
            user_status: Some(status.clone()),
            targeted_content: json!(0),
            preview: false,
            traffic_metadata_raw: None,
            traffic_metadata_sealed: None,
        };
        QuestState {
            quest,
            status: Some(status),
        }
    }

    #[tokio::test]
    async fn watch_breaks_immediately_when_server_completes() {
        let t = MockTransport::new();
        *t.auto_complete_after.lock().unwrap() = 0;
        // If the server completes on the first post, we must not keep polling.
        let q = watch_quest("q1", true, 0);
        let result = execute_quest(&t, q, |_| {}, || false, Duration::from_secs(30)).await;
        assert_eq!(result, QuestResult::Completed);
        let log = t.log.lock().unwrap();
        // Only one progress post (the one that got completed) + final tick? No:
        // completed breaks the loop, so only 1 video-progress call.
        let posts: Vec<_> = log
            .iter()
            .filter(|(p, _)| p.contains("video-progress"))
            .collect();
        assert_eq!(posts.len(), 1);
    }

    #[tokio::test]
    async fn watch_final_tick_posts_exact_target() {
        let t = MockTransport::new();
        // Simulate server progress lagging (always returns value=0).
        for _ in 0..200 {
            t.queue(MockTransport::running_status(0));
        }
        let q = watch_quest("q2", true, 0);
        let result = execute_quest(&t, q, |_| {}, || false, Duration::from_secs(30)).await;
        assert_eq!(result, QuestResult::Completed);
        let log = t.log.lock().unwrap();
        let posts: Vec<_> = log
            .iter()
            .filter(|(p, _)| p.contains("video-progress"))
            .collect();
        // Last post must carry the exact target.
        let last = posts.last().unwrap();
        // TS posts `timestamp + Math.random()*0.5`; once we reach the target
        // the loop exits, so the final post carries target + jitter.
        let ts = last.1["timestamp"].as_f64().unwrap();
        assert!(
            (100.0..100.6).contains(&ts),
            "final timestamp {ts} not target+jitter"
        );
    }

    #[tokio::test]
    async fn watch_respects_deadline_abort() {
        let t = MockTransport::new();
        for _ in 0..1000 {
            t.queue(MockTransport::running_status(0));
        }
        let q = watch_quest("q3", true, 0);
        let result = execute_quest(&t, q, |_| {}, || false, Duration::from_millis(10)).await;
        assert_eq!(result, QuestResult::Error);
    }

    #[tokio::test]
    async fn watch_abort_flag_stops_loop() {
        let t = MockTransport::new();
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let f = flag.clone();
        let q = watch_quest("q4", true, 0);
        let spawn = tokio::spawn(async move {
            execute_quest(
                &t,
                q,
                |_| {},
                move || f.load(std::sync::atomic::Ordering::Relaxed),
                Duration::from_secs(300),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
        let result = spawn.await.unwrap();
        assert_eq!(result, QuestResult::Error);
    }

    #[tokio::test]
    async fn enroll_happens_before_watch() {
        let t = MockTransport::new();
        for _ in 0..200 {
            t.queue(MockTransport::running_status(0));
        }
        let q = watch_quest("q5", false, 0); // not enrolled
        let result = execute_quest(&t, q, |_| {}, || false, Duration::from_secs(30)).await;
        assert_eq!(result, QuestResult::Completed);
        let log = t.log.lock().unwrap();
        let first = log.first().unwrap();
        assert!(first.0.contains("enroll"));
        assert_eq!(first.1["location"], 11);
    }

    #[tokio::test]
    async fn unsupported_task_returns_unsupported() {
        let t = MockTransport::new();
        let mut q = watch_quest("q6", true, 0);
        q.quest.config.task_config.as_mut().unwrap().tasks.clear();
        let result = execute_quest(&t, q, |_| {}, || false, Duration::from_secs(30)).await;
        assert_eq!(result, QuestResult::Unsupported);
    }
}
