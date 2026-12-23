//! Orchestrator: coordinates multiple accounts for concurrent quest farming.
//!
//! Each account runs its
//! own anti-detect session, connects to the gateway, fetches quests, then
//! farms them with a worker pool that preserves input order (the ordering fix).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio::sync::mpsc;

use crate::config::AccountConfig;
use crate::discord::executor::{self, QuestResult, QuestState, Transport};
use crate::discord::gateway::{run_gateway_loop, GatewayEvent};
use crate::discord::quest_manager::QuestManager;
use crate::discord::rest::DiscordRest;
use crate::types::{AccountState, AccountStatus, QuestProgress, QuestStatus};
use crate::utils::helpers::{get_quest_data, mask_proxy, mask_token};

/// Events emitted by the orchestrator to the UI.
#[derive(Debug, Clone)]
pub enum OrchestratorEvent {
    /// Accounts changed (caller should snapshot).
    Update(Vec<AccountState>),
    /// All accounts finished.
    Done(Vec<AccountState>),
}

/// Task for the concurrency pool: executes one quest and returns its slot
/// result. The pool writes results back into the same slot index, so the
/// reported order always matches the stable quest list order.
type QuestTask = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

/// Shared state between orchestrator and its spawned tasks.
struct Inner {
    accounts_config: Vec<AccountConfig>,
    accounts: Arc<std::sync::Mutex<Vec<AccountState>>>,
    aborted: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<OrchestratorEvent>,
    concurrency: usize,
    request_timeout: Duration,
    gateway_timeout: Duration,
    quest_timeout: Duration,
}

impl Inner {
    fn snapshot(&self) -> Vec<AccountState> {
        self.accounts.lock().unwrap().clone()
    }

    fn emit_update(&self) {
        let _ = self
            .event_tx
            .send(OrchestratorEvent::Update(self.snapshot()));
    }

    fn set_account(&self, index: usize, f: impl FnOnce(&mut AccountState)) {
        let mut accounts = self.accounts.lock().unwrap();
        if let Some(acc) = accounts.get_mut(index) {
            f(acc);
        }
    }
}

/// Ordered concurrency pool that preserves input order (mirrors
/// `runWithConcurrency` from `utils/async.ts`).
async fn run_with_concurrency<F>(tasks: Vec<F>, concurrency: usize)
where
    F: FnOnce() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + 'static,
{
    let total = tasks.len();
    if total == 0 {
        return;
    }
    let worker_count = concurrency.min(total).max(1);
    let tasks: Vec<std::sync::Mutex<Option<F>>> = tasks
        .into_iter()
        .map(|f| std::sync::Mutex::new(Some(f)))
        .collect();
    let tasks = Arc::new(tasks);
    let next_index = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut workers = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let tasks = tasks.clone();
        let next_index = next_index.clone();
        workers.push(tokio::spawn(async move {
            loop {
                let index = next_index.fetch_add(1, Ordering::SeqCst);
                if index >= total {
                    break;
                }
                let task = tasks[index].lock().unwrap().take();
                if let Some(task) = task {
                    task().await;
                }
            }
        }));
    }
    for w in workers {
        let _ = w.await;
    }
}

/// A live connection for one account.
struct AccountConnection {
    /// The HTTP client.
    rest: DiscordRest,
    /// Cancels the gateway loop when the account is done.
    gateway_cancel: tokio::sync::watch::Sender<bool>,
}

/// A quest fetched for an account, with its pool task already built.
struct FetchedQuests {
    quests: Vec<QuestProgress>,
    tasks: Vec<QuestTask>,
}

pub struct Orchestrator {
    inner: Arc<Inner>,
}

impl Orchestrator {
    pub fn new(
        accounts_config: Vec<AccountConfig>,
        options: OrchestratorOptions,
    ) -> (
        std::sync::Arc<Self>,
        mpsc::UnboundedReceiver<OrchestratorEvent>,
    ) {
        let concurrency = options.concurrency.unwrap_or(3).clamp(1, 10);
        let request_timeout = options.request_timeout.unwrap_or(Duration::from_secs(30));
        let gateway_timeout = options.gateway_timeout.unwrap_or(Duration::from_secs(90));
        let quest_timeout = options
            .quest_timeout
            .unwrap_or(Duration::from_secs(30 * 60));

        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let initial: Vec<AccountState> = accounts_config
            .iter()
            .enumerate()
            .map(|(index, acc)| AccountState {
                index,
                token_preview: mask_token(&acc.token),
                username: "Connecting...".to_string(),
                user_id: "-".to_string(),
                status: AccountStatus::Initializing,
                quests: Vec::new(),
                started_at: chrono::Utc::now(),
                error_message: None,
                completed_count: 0,
                failed_count: 0,
                proxy: acc
                    .proxy
                    .as_deref()
                    .map(mask_proxy)
                    .unwrap_or_else(|| "none".to_string()),
            })
            .collect();

        let aborted = Arc::new(AtomicBool::new(false));
        let inner = Arc::new(Inner {
            accounts_config,
            accounts: Arc::new(std::sync::Mutex::new(initial)),
            aborted,
            event_tx,
            concurrency,
            request_timeout,
            gateway_timeout,
            quest_timeout,
        });
        (Arc::new(Self { inner }), event_rx)
    }
    /// Abort all farming (sets flag; running tasks exit on next check).
    pub fn abort(&self) {
        self.inner.aborted.store(true, Ordering::SeqCst);
    }

    /// Run all accounts to completion.
    pub async fn run(&self) {
        self.inner.emit_update();
        let mut handles = Vec::new();
        for index in 0..self.inner.accounts_config.len() {
            let inner = self.inner.clone();
            handles.push(tokio::spawn(async move {
                farm_account(inner, index).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
        let _ = self
            .inner
            .event_tx
            .send(OrchestratorEvent::Done(self.inner.snapshot()));
    }
}

pub struct OrchestratorOptions {
    pub concurrency: Option<usize>,
    pub request_timeout: Option<Duration>,
    pub gateway_timeout: Option<Duration>,
    pub quest_timeout: Option<Duration>,
}

impl Default for OrchestratorOptions {
    fn default() -> Self {
        Self {
            concurrency: Some(3),
            request_timeout: Some(Duration::from_secs(30)),
            gateway_timeout: Some(Duration::from_secs(90)),
            quest_timeout: Some(Duration::from_secs(30 * 60)),
        }
    }
}

async fn farm_account(inner: Arc<Inner>, index: usize) {
    if inner.aborted.load(Ordering::SeqCst) {
        return;
    }

    // Stagger startup to avoid mass-connect detection.
    crate::core::anti_detect::startup_stagger_interruptible(|| {
        inner.aborted.load(Ordering::SeqCst)
    })
    .await;
    if inner.aborted.load(Ordering::SeqCst) {
        return;
    }

    inner.set_account(index, |a| {
        a.status = AccountStatus::Connecting;
        a.error_message = None;
    });
    inner.emit_update();

    // ── Phase 1: Connect ──────────────────────────────────────────────
    let (token, proxy) = {
        let cfg = &inner.accounts_config[index];
        (cfg.token.clone(), cfg.proxy.clone())
    };

    let conn = match connect_account(inner.clone(), index, &token, proxy.as_deref()).await {
        Ok(c) => c,
        Err(e) => {
            inner.set_account(index, |a| {
                a.status = AccountStatus::Error;
                a.error_message = Some(e.to_string());
            });
            inner.emit_update();
            return;
        }
    };

    // ── Phase 2: Fetch Quests ─────────────────────────────────────────
    inner.set_account(index, |a| {
        a.status = AccountStatus::FetchingQuests;
        a.error_message = None;
    });
    inner.emit_update();

    let fetched = match fetch_quests(inner.clone(), index, &conn).await {
        Ok(f) => f,
        Err(e) => {
            let _ = conn.gateway_cancel.send(true);
            inner.set_account(index, |a| {
                a.status = AccountStatus::Error;
                a.error_message = Some(e.to_string());
            });
            inner.emit_update();
            return;
        }
    };

    if fetched.quests.is_empty() {
        let _ = conn.gateway_cancel.send(true);
        inner.set_account(index, |a| {
            a.status = AccountStatus::Completed;
            a.error_message = None;
        });
        inner.emit_update();
        return;
    }

    inner.set_account(index, |a| {
        a.quests = fetched.quests.clone();
        a.status = AccountStatus::Farming;
        a.error_message = None;
    });
    inner.emit_update();

    // ── Phase 3: Execute Quests Concurrently ──────────────────────────
    run_with_concurrency(fetched.tasks, inner.concurrency).await;

    // Farming finished: stop this account's gateway loop.
    let _ = conn.gateway_cancel.send(true);

    inner.set_account(index, |a| {
        a.status = AccountStatus::Completed;
        a.error_message = None;
    });
    inner.emit_update();
}

async fn connect_account(
    inner: Arc<Inner>,
    index: usize,
    token: &str,
    proxy: Option<&str>,
) -> Result<AccountConnection> {
    let rest = DiscordRest::new(token.to_string(), proxy, inner.request_timeout)?;
    let (mut gateway_events, gateway_cancel) = connect_gateway(inner.clone(), token, proxy).await?;

    // Wait for Ready / Resumed with a timeout. The gateway loop reconnects
    // internally on resumable closes; we just keep listening until one of the
    // terminal states arrives.
    let deadline = tokio::time::Instant::now() + inner.gateway_timeout;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(anyhow::anyhow!("Gateway timeout"));
        }
        let event = tokio::time::timeout(remaining, gateway_events.recv()).await;
        match event {
            Ok(Some(GatewayEvent::Ready(ready))) => {
                inner.set_account(index, |a| {
                    a.username = ready.username.clone();
                    a.user_id = ready.user_id.clone();
                    a.error_message = None;
                });
                return Ok(AccountConnection {
                    rest,
                    gateway_cancel: gateway_cancel.clone(),
                });
            }
            Ok(Some(GatewayEvent::Resumed)) => {
                // Session resumed: fetch profile lazily if still placeholder.
                if let Ok(me) = rest.get_raw("/users/@me").await {
                    if let (Some(u), Some(id)) = (
                        me.get("username").and_then(|v| v.as_str()),
                        me.get("id").and_then(|v| v.as_str()),
                    ) {
                        inner.set_account(index, |a| {
                            a.username = u.to_string();
                            a.user_id = id.to_string();
                            a.error_message = None;
                        });
                    }
                }
                return Ok(AccountConnection {
                    rest,
                    gateway_cancel,
                });
            }
            Ok(Some(GatewayEvent::Error(e))) => {
                return Err(anyhow::anyhow!("Gateway error: {e}"));
            }
            Ok(Some(GatewayEvent::Closed(code, _))) => {
                if is_unrecoverable(code) {
                    return Err(anyhow::anyhow!(
                        "Gateway closed unrecoverable (code {code})"
                    ));
                }
                // Resumable close: the loop reconnects; keep waiting.
            }
            Ok(None) => {
                return Err(anyhow::anyhow!("Gateway closed"));
            }
            Err(_) => {
                return Err(anyhow::anyhow!("Gateway timeout"));
            }
        }
    }
}

fn is_unrecoverable(code: u16) -> bool {
    matches!(code, 4004 | 4010 | 4011 | 4012 | 4013 | 4014)
}

async fn connect_gateway(
    inner: Arc<Inner>,
    token: &str,
    proxy: Option<&str>,
) -> Result<(
    mpsc::UnboundedReceiver<GatewayEvent>,
    tokio::sync::watch::Sender<bool>,
)> {
    let (tx, rx) = mpsc::unbounded_channel();
    let session = crate::core::anti_detect::create_session();
    let token = token.to_string();
    let proxy = proxy.map(str::to_string);
    let timeout = inner.gateway_timeout;
    let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        run_gateway_loop(token, session, proxy, timeout, cancel_rx, tx).await;
    });
    Ok((rx, cancel_tx))
}

async fn fetch_quests(
    inner: Arc<Inner>,
    index: usize,
    conn: &AccountConnection,
) -> Result<FetchedQuests> {
    let manager = QuestManager::new(conn.rest.clone());
    let all = manager.list_quests().await?;
    let quests = manager.get_farmeable(&all);
    let quests = manager.get_valid_progress(&quests);

    let mut progress_list = Vec::with_capacity(quests.len());
    let mut tasks: Vec<QuestTask> = Vec::with_capacity(quests.len());

    for quest in quests {
        let data = get_quest_data(&quest);
        let Some(remaining) = data.remaining else {
            continue;
        };
        progress_list.push(QuestProgress {
            id: quest.id.clone(),
            name: data.name.clone(),
            reward: data.reward.clone(),
            remaining,
            total: data.total,
            status: QuestStatus::Pending,
            error_message: None,
        });

        let quest_id = quest.id.clone();
        let state = QuestState::new(quest);
        let rest = conn.rest.clone();
        let inner = inner.clone();
        tasks.push(Box::new(move || {
            let quest_id = quest_id.clone();
            let state = state.clone();
            let rest = rest.clone();
            let inner = inner.clone();
            Box::pin(async move {
                // Locate our slot in account.quests (stable order).
                let slot = {
                    let accounts = inner.accounts.lock().unwrap();
                    accounts
                        .get(index)
                        .and_then(|a| a.quests.iter().position(|q| q.id == quest_id))
                };
                let Some(slot) = slot else {
                    return;
                };
                inner.set_account(index, |a| {
                    if let Some(q) = a.quests.get_mut(slot) {
                        q.status = QuestStatus::Running;
                        q.error_message = None;
                    }
                });
                inner.emit_update();

                let result = executor::execute_quest(
                    &RealTransport(rest),
                    state,
                    |remaining| {
                        inner.set_account(index, |a| {
                            if let Some(q) = a.quests.get_mut(slot) {
                                q.remaining = remaining;
                            }
                        });
                        inner.emit_update();
                    },
                    || inner.aborted.load(Ordering::SeqCst),
                    inner.quest_timeout,
                )
                .await;

                match result {
                    QuestResult::Completed => {
                        inner.set_account(index, |a| {
                            if let Some(q) = a.quests.get_mut(slot) {
                                q.status = QuestStatus::Done;
                                q.remaining = 0;
                            }
                            a.completed_count += 1;
                        });
                        inner.emit_update();
                    }
                    QuestResult::Unsupported => {
                        inner.set_account(index, |a| {
                            if let Some(q) = a.quests.get_mut(slot) {
                                q.status = QuestStatus::Error;
                                q.error_message = Some("Unsupported task".to_string());
                            }
                            a.failed_count += 1;
                        });
                        inner.emit_update();
                    }
                    QuestResult::Error => {
                        inner.set_account(index, |a| {
                            if let Some(q) = a.quests.get_mut(slot) {
                                q.status = QuestStatus::Error;
                                q.error_message = Some("Execution failed or timed out".to_string());
                            }
                            a.failed_count += 1;
                        });
                        inner.emit_update();
                    }
                }
            })
        }));
    }

    Ok(FetchedQuests {
        quests: progress_list,
        tasks,
    })
}

/// Transport adapter wrapping the real REST client.
struct RealTransport(DiscordRest);

#[async_trait::async_trait]
impl Transport for RealTransport {
    async fn post_json(
        &self,
        path: &str,
        body: serde_json::Value,
        mobile: bool,
    ) -> Result<serde_json::Value> {
        let mut extra = reqwest::header::HeaderMap::new();
        if mobile {
            extra.insert(
                reqwest::header::HeaderName::from_static("androidrequest"),
                reqwest::header::HeaderValue::from_static("true"),
            );
        }
        self.0.post_with_headers(path, &body, &extra).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pool_preserves_order_under_concurrency() {
        // 6 tasks with staggered sleeps; results land in their stable slots
        // (mirrors `runWithConcurrency`: results[index] = await tasks[index]()).
        let results = Arc::new(tokio::sync::Mutex::new(vec![None; 6]));
        let mut tasks: Vec<QuestTask> = Vec::new();
        for i in 0..6usize {
            let results = results.clone();
            tasks.push(Box::new(move || {
                let results = results.clone();
                Box::pin(async move {
                    tokio::time::sleep(Duration::from_millis(50 - (i as u64 * 5))).await;
                    results.lock().await[i] = Some(i);
                })
            }));
        }
        run_with_concurrency(tasks, 3).await;
        let results = results.lock().await;
        assert_eq!(
            *results,
            vec![Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)]
        );
    }

    #[tokio::test]
    async fn pool_with_more_workers_than_tasks() {
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut tasks: Vec<QuestTask> = Vec::new();
        for _ in 0..2usize {
            let count = count.clone();
            tasks.push(Box::new(move || {
                let count = count.clone();
                Box::pin(async move {
                    count.fetch_add(1, Ordering::SeqCst);
                })
            }));
        }
        run_with_concurrency(tasks, 8).await;
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn pool_empty_is_noop() {
        run_with_concurrency(Vec::<QuestTask>::new(), 3).await;
    }

    #[test]
    fn unrecoverable_codes() {
        assert!(is_unrecoverable(4004));
        assert!(is_unrecoverable(4014));
        assert!(!is_unrecoverable(1000));
        assert!(!is_unrecoverable(4000));
    }
}
