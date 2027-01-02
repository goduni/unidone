use super::registry::ChannelRegistry;
use crate::{
    application::{
        channels::{ChannelConfig, ChannelKind, ChannelMessage, DeliveryOutcome},
        shutdown::Shutdown,
    },
    domain::locale::Locale,
    infrastructure::postgres::inbox_dispatch::summary,
};
use async_trait::async_trait;
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use std::{collections::BTreeMap, time::Duration};
use tokio::{
    task::{self, JoinError, JoinSet},
    time::sleep,
};
use uuid::Uuid;

type TaskOutcome = Result<(task::Id, ()), JoinError>;

const MAX_ATTEMPTS: i32 = 6;
const MAX_CONCURRENT_DELIVERIES: usize = 8;
const IDLE_POLL_INTERVAL: Duration = Duration::from_secs(2);

const CLAIM_DELIVERY: &str = "WITH stale AS (
        DELETE FROM channel_deliveries
        WHERE created_at < now() - interval '3 days'
           OR channel_id IN (SELECT id FROM notification_channels WHERE NOT enabled)
    ), candidate AS (
        SELECT d.id
        FROM channel_deliveries d
        JOIN notification_channels c ON c.id = d.channel_id
        WHERE c.enabled
          AND c.kind = ANY($2::text[])
          AND d.available_at <= now()
          AND NOT (d.channel_id = ANY($1::uuid[]))
        ORDER BY d.available_at, d.id
        LIMIT 1
        FOR UPDATE OF d SKIP LOCKED
    ), claimed AS (
        UPDATE channel_deliveries d
        SET lease = uuidv4(),
            available_at = now() + interval '1 minute'
        FROM candidate
        WHERE d.id = candidate.id
        RETURNING d.id, d.channel_id, d.event_kind, d.summary, d.details,
                  d.space_id, d.project_id, d.attempts, d.lease
    )
    SELECT cl.id, cl.channel_id, cl.event_kind, cl.summary, cl.details,
           cl.space_id, cl.project_id, cl.attempts, cl.lease,
           c.kind, c.config, c.owner_user_id, c.space_id AS channel_space_id,
           owner.locale AS owner_locale
    FROM claimed cl
    JOIN notification_channels c ON c.id = cl.channel_id
    JOIN users owner ON owner.id = c.owner_user_id";

#[derive(FromRow)]
struct ClaimedDelivery {
    id: Uuid,
    channel_id: Uuid,
    event_kind: String,
    summary: String,
    details: Value,
    space_id: Option<Uuid>,
    project_id: Option<Uuid>,
    attempts: i32,
    lease: Uuid,
    kind: String,
    config: Value,
    owner_user_id: Uuid,
    channel_space_id: Option<Uuid>,
    owner_locale: String,
}

#[derive(Clone, Copy)]
struct WorkerOptions {
    max_concurrent: usize,
    poll_interval: Duration,
}

#[derive(Clone, Copy)]
enum WaitOutcome {
    Continue,
    Stop,
}

#[async_trait]
trait DeliveryBackend: Clone + Send + Sync + 'static {
    type Job: Send + 'static;

    fn is_closed(&self) -> bool;
    fn channel_id(job: &Self::Job) -> Uuid;
    async fn claim_next(&self, excluded: &[Uuid]) -> Result<Option<Self::Job>, String>;
    async fn process(self, job: Self::Job);
}

#[derive(Clone)]
struct PgDeliveryBackend {
    pool: PgPool,
    registry: ChannelRegistry,
    public_base_url: Option<String>,
}

#[async_trait]
impl DeliveryBackend for PgDeliveryBackend {
    type Job = ClaimedDelivery;

    fn is_closed(&self) -> bool {
        self.pool.is_closed()
    }

    fn channel_id(job: &Self::Job) -> Uuid {
        job.channel_id
    }

    async fn claim_next(&self, excluded: &[Uuid]) -> Result<Option<Self::Job>, String> {
        let kinds = self.registry.configured_kinds();
        if kinds.is_empty() {
            return Ok(None);
        }
        sqlx::query_as::<_, ClaimedDelivery>(CLAIM_DELIVERY)
            .bind(excluded)
            .bind(kinds)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())
    }

    async fn process(self, job: Self::Job) {
        let outcome = dispatch(&job, &self.registry, self.public_base_url.as_deref()).await;
        if let Err(error) = finish(&self.pool, &job, outcome).await {
            tracing::error!(error = %error, "finish external notification channel delivery failed");
        }
    }
}

struct InFlightTracker {
    active: BTreeMap<task::Id, Uuid>,
    tasks: JoinSet<()>,
}

impl InFlightTracker {
    fn new() -> Self {
        Self {
            active: BTreeMap::new(),
            tasks: JoinSet::new(),
        }
    }

    fn len(&self) -> usize {
        self.tasks.len()
    }

    fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    fn excluded_channels(&self) -> Vec<Uuid> {
        self.active.values().copied().collect()
    }

    fn spawn<Fut>(&mut self, channel_id: Uuid, future: Fut)
    where
        Fut: Future<Output = ()> + Send + 'static,
    {
        let task_id = self.tasks.spawn(future).id();
        let _ = self.active.insert(task_id, channel_id);
    }

    async fn join_one(&mut self) {
        if let Some(outcome) = self.tasks.join_next_with_id().await {
            self.release_completed(outcome);
        }
    }

    fn release_completed(&mut self, outcome: TaskOutcome) {
        match outcome {
            Ok((task_id, ())) => {
                let _ = self.active.remove(&task_id);
            }
            Err(error) => {
                let _ = self.active.remove(&error.id());
                if !error.is_cancelled() {
                    tracing::error!(error = %error, "channel delivery task panicked");
                }
            }
        }
    }

    async fn shutdown(&mut self) {
        self.tasks.shutdown().await;
        self.active.clear();
    }
}

pub(super) async fn run(
    pool: PgPool,
    registry: ChannelRegistry,
    public_base_url: Option<String>,
    shutdown: Shutdown,
) {
    let backend = PgDeliveryBackend {
        pool,
        registry,
        public_base_url,
    };
    let options = WorkerOptions {
        max_concurrent: MAX_CONCURRENT_DELIVERIES,
        poll_interval: IDLE_POLL_INTERVAL,
    };
    run_loop(backend, options, shutdown).await;
}

async fn run_loop<Backend: DeliveryBackend>(
    backend: Backend,
    options: WorkerOptions,
    mut shutdown: Shutdown,
) {
    let mut tracker = InFlightTracker::new();
    while !backend.is_closed() && !shutdown.is_triggered() {
        fill_slots(&backend, &mut tracker, options.max_concurrent, &shutdown).await;
        if matches!(
            wait_for_next(&mut tracker, options, &mut shutdown).await,
            WaitOutcome::Stop
        ) {
            break;
        }
    }
    tracker.shutdown().await;
}

async fn fill_slots<Backend: DeliveryBackend>(
    backend: &Backend,
    tracker: &mut InFlightTracker,
    max_concurrent: usize,
    shutdown: &Shutdown,
) {
    while tracker.len() < max_concurrent && !shutdown.is_triggered() {
        let excluded = tracker.excluded_channels();
        match backend.claim_next(&excluded).await {
            Ok(Some(job)) => {
                let channel_id = Backend::channel_id(&job);
                let worker = backend.clone();
                tracker.spawn(channel_id, async move { worker.process(job).await });
            }
            Ok(None) => break,
            Err(error) => {
                tracing::error!(error = %error, "process external notification channel queue failed");
                break;
            }
        }
    }
}

async fn wait_for_next(
    tracker: &mut InFlightTracker,
    options: WorkerOptions,
    shutdown: &mut Shutdown,
) -> WaitOutcome {
    if tracker.is_empty() {
        return wait_when_idle(options.poll_interval, shutdown).await;
    }
    if tracker.len() >= options.max_concurrent {
        return wait_when_full(tracker, shutdown).await;
    }
    wait_when_partial(tracker, options.poll_interval, shutdown).await
}

async fn wait_when_idle(poll_interval: Duration, shutdown: &mut Shutdown) -> WaitOutcome {
    if shutdown.sleep(poll_interval).await {
        WaitOutcome::Stop
    } else {
        WaitOutcome::Continue
    }
}

async fn wait_when_full(tracker: &mut InFlightTracker, shutdown: &mut Shutdown) -> WaitOutcome {
    tokio::select! {
        biased;
        () = shutdown.wait() => WaitOutcome::Stop,
        () = tracker.join_one() => WaitOutcome::Continue,
    }
}

async fn wait_when_partial(
    tracker: &mut InFlightTracker,
    poll_interval: Duration,
    shutdown: &mut Shutdown,
) -> WaitOutcome {
    tokio::select! {
        biased;
        () = shutdown.wait() => WaitOutcome::Stop,
        () = tracker.join_one() => WaitOutcome::Continue,
        () = sleep(poll_interval) => WaitOutcome::Continue,
    }
}

async fn dispatch(
    job: &ClaimedDelivery,
    registry: &ChannelRegistry,
    public_base_url: Option<&str>,
) -> DeliveryOutcome {
    let Some(sender) = resolve_sender(&job.kind, registry) else {
        return DeliveryOutcome::PermanentFailure(String::from(
            "Channel provider is not configured on this server.",
        ));
    };
    let Ok(config) = serde_json::from_value::<ChannelConfig>(job.config.clone()) else {
        return DeliveryOutcome::PermanentFailure(String::from(
            "Stored channel config is invalid.",
        ));
    };
    let message = build_message(job, public_base_url);
    sender.send(&config, &message).await
}

fn resolve_sender(kind: &str, registry: &ChannelRegistry) -> Option<super::registry::SharedSender> {
    ChannelKind::parse(kind)
        .and_then(|parsed| registry.get(parsed))
        .filter(|provider| provider.is_configured())
}

fn build_message(job: &ClaimedDelivery, public_base_url: Option<&str>) -> ChannelMessage {
    let locale = Locale::from_db(&job.owner_locale);
    ChannelMessage {
        delivery_id: job.id,
        event_kind: job.event_kind.clone(),
        summary: localized_summary(job, locale),
        details: job.details.clone(),
        space_id: job.space_id,
        project_id: job.project_id,
        public_base_url: public_base_url.map(str::to_owned),
        locale,
    }
}

fn localized_summary(job: &ClaimedDelivery, locale: Locale) -> String {
    let recipient = if job.channel_space_id.is_none() {
        job.owner_user_id
    } else {
        Uuid::nil()
    };
    let localized = summary::format(recipient, &job.event_kind, &job.details, locale);
    if localized.is_empty() {
        job.summary.clone()
    } else {
        localized
    }
}

async fn finish(
    pool: &PgPool,
    job: &ClaimedDelivery,
    outcome: DeliveryOutcome,
) -> Result<(), sqlx::Error> {
    match outcome {
        DeliveryOutcome::Sent => {
            delete_delivery(pool, job).await?;
            mark_channel_success(pool, job.channel_id).await
        }
        DeliveryOutcome::PermanentFailure(reason) => {
            delete_delivery(pool, job).await?;
            mark_channel_error(pool, job.channel_id, &reason).await
        }
        DeliveryOutcome::Retry(reason) => handle_retry(pool, job, &reason).await,
    }
}

async fn handle_retry(
    pool: &PgPool,
    job: &ClaimedDelivery,
    reason: &str,
) -> Result<(), sqlx::Error> {
    let next_attempts = job.attempts.saturating_add(1);
    if next_attempts >= MAX_ATTEMPTS {
        delete_delivery(pool, job).await?;
    } else {
        reschedule(pool, job, next_attempts).await?;
    }
    mark_channel_error(pool, job.channel_id, reason).await
}

async fn delete_delivery(pool: &PgPool, job: &ClaimedDelivery) -> Result<(), sqlx::Error> {
    let _ = sqlx::query("DELETE FROM channel_deliveries WHERE id = $1 AND lease = $2")
        .bind(job.id)
        .bind(job.lease)
        .execute(pool)
        .await?;
    Ok(())
}

async fn reschedule(
    pool: &PgPool,
    job: &ClaimedDelivery,
    next_attempts: i32,
) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE channel_deliveries
         SET attempts = $3,
             lease = NULL,
             available_at = now() + (interval '15 seconds' * (1 << least($3, 6)))
         WHERE id = $1 AND lease = $2",
    )
    .bind(job.id)
    .bind(job.lease)
    .bind(next_attempts)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_channel_success(pool: &PgPool, channel_id: Uuid) -> Result<(), sqlx::Error> {
    let _ = sqlx::query(
        "UPDATE notification_channels
         SET last_delivered_at = now(), last_error = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(channel_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn mark_channel_error(
    pool: &PgPool,
    channel_id: Uuid,
    reason: &str,
) -> Result<(), sqlx::Error> {
    let truncated: String = reason.chars().take(300).collect();
    let _ = sqlx::query(
        "UPDATE notification_channels
         SET last_error = $2, updated_at = now()
         WHERE id = $1",
    )
    .bind(channel_id)
    .bind(truncated)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{DeliveryBackend, WorkerOptions, run_loop};
    use crate::application::shutdown::Shutdown;
    use async_trait::async_trait;
    use std::{
        collections::VecDeque,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };
    use tokio::{
        sync::{Mutex, Notify, watch},
        task::JoinHandle,
        time::{sleep, timeout},
    };
    use uuid::Uuid;

    type JobQueue = Arc<Mutex<VecDeque<FakeJob>>>;
    type CompletedLog = Arc<Mutex<Vec<&'static str>>>;
    type WorkerHandle = (watch::Sender<bool>, JoinHandle<()>);

    struct FakeJob {
        id: &'static str,
        channel_id: Uuid,
        gate: Option<Arc<Notify>>,
        started: Option<Arc<Notify>>,
    }

    #[derive(Clone)]
    struct FakeBackend {
        queue: JobQueue,
        completed: CompletedLog,
        completed_signal: Arc<Notify>,
        active_per_job: Arc<AtomicUsize>,
        peak_concurrency: Arc<AtomicUsize>,
    }

    impl FakeBackend {
        fn with_jobs(jobs: Vec<FakeJob>) -> Self {
            Self {
                queue: Arc::new(Mutex::new(jobs.into())),
                completed: Arc::new(Mutex::new(Vec::new())),
                completed_signal: Arc::new(Notify::new()),
                active_per_job: Arc::new(AtomicUsize::new(0)),
                peak_concurrency: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    #[async_trait]
    impl DeliveryBackend for FakeBackend {
        type Job = FakeJob;

        fn is_closed(&self) -> bool {
            false
        }

        fn channel_id(job: &Self::Job) -> Uuid {
            job.channel_id
        }

        async fn claim_next(&self, excluded: &[Uuid]) -> Result<Option<Self::Job>, String> {
            Ok(pop_eligible(&mut *self.queue.lock().await, excluded))
        }

        async fn process(self, job: Self::Job) {
            let current = self
                .active_per_job
                .fetch_add(1, Ordering::SeqCst)
                .saturating_add(1);
            let _ = self.peak_concurrency.fetch_max(current, Ordering::SeqCst);
            if let Some(started) = job.started {
                started.notify_one();
            }
            if let Some(gate) = job.gate {
                gate.notified().await;
            }
            let _ = self.active_per_job.fetch_sub(1, Ordering::SeqCst);
            self.completed.lock().await.push(job.id);
            self.completed_signal.notify_waiters();
        }
    }

    fn pop_eligible(pending: &mut VecDeque<FakeJob>, excluded: &[Uuid]) -> Option<FakeJob> {
        let idx = pending
            .iter()
            .position(|job| !excluded.contains(&job.channel_id))?;
        pending.remove(idx)
    }

    fn test_options() -> WorkerOptions {
        WorkerOptions {
            max_concurrent: 4,
            poll_interval: Duration::from_millis(15),
        }
    }

    fn gated_job(
        id: &'static str,
        channel_id: Uuid,
        gate: &Arc<Notify>,
        started: &Arc<Notify>,
    ) -> FakeJob {
        FakeJob {
            id,
            channel_id,
            gate: Some(Arc::clone(gate)),
            started: Some(Arc::clone(started)),
        }
    }

    const fn instant_job(id: &'static str, channel_id: Uuid) -> FakeJob {
        FakeJob {
            id,
            channel_id,
            gate: None,
            started: None,
        }
    }

    async fn wait_until_completed(backend: &FakeBackend, expected: usize) {
        while backend.completed.lock().await.len() < expected {
            backend.completed_signal.notified().await;
        }
    }

    async fn wait_for_completed_count(backend: &FakeBackend, expected: usize) {
        timeout(
            Duration::from_secs(2),
            wait_until_completed(backend, expected),
        )
        .await
        .expect("timed out waiting for completions");
    }

    async fn stop_worker(stop_tx: watch::Sender<bool>, worker: JoinHandle<()>) {
        let _ = stop_tx.send(true);
        timeout(Duration::from_secs(2), worker)
            .await
            .expect("worker stopped")
            .expect("worker joined");
    }

    fn spawn_worker(backend: FakeBackend) -> WorkerHandle {
        let (stop_tx, stop_rx) = watch::channel(false);
        let worker = tokio::spawn(run_loop(
            backend,
            test_options(),
            Shutdown::from_receiver(stop_rx),
        ));
        (stop_tx, worker)
    }

    #[tokio::test]
    async fn fast_channel_completes_without_waiting_for_slow_channel() {
        let slow_gate = Arc::new(Notify::new());
        let slow_started = Arc::new(Notify::new());
        let backend = FakeBackend::with_jobs(vec![
            gated_job("slow", Uuid::new_v4(), &slow_gate, &slow_started),
            instant_job("fast", Uuid::new_v4()),
        ]);
        let (stop_tx, worker) = spawn_worker(backend.clone());
        timeout(Duration::from_secs(2), slow_started.notified())
            .await
            .expect("slow job started");
        wait_for_completed_count(&backend, 1).await;
        assert_eq!(*backend.completed.lock().await, vec!["fast"]);
        slow_gate.notify_one();
        wait_for_completed_count(&backend, 2).await;
        assert_eq!(*backend.completed.lock().await, vec!["fast", "slow"]);
        stop_worker(stop_tx, worker).await;
    }

    #[tokio::test]
    async fn enforces_single_inflight_delivery_per_channel() {
        let same_channel = Uuid::new_v4();
        let first_gate = Arc::new(Notify::new());
        let first_started = Arc::new(Notify::new());
        let backend = FakeBackend::with_jobs(vec![
            gated_job("first", same_channel, &first_gate, &first_started),
            instant_job("second", same_channel),
        ]);
        let (stop_tx, worker) = spawn_worker(backend.clone());
        timeout(Duration::from_secs(2), first_started.notified())
            .await
            .expect("first job started");
        sleep(Duration::from_millis(40)).await;
        assert_eq!(backend.peak_concurrency.load(Ordering::SeqCst), 1);
        first_gate.notify_one();
        wait_for_completed_count(&backend, 2).await;
        assert_eq!(backend.peak_concurrency.load(Ordering::SeqCst), 1);
        stop_worker(stop_tx, worker).await;
    }

    #[tokio::test]
    async fn shutdown_aborts_inflight_delivery_cleanly() {
        let blocked_gate = Arc::new(Notify::new());
        let started = Arc::new(Notify::new());
        let backend = FakeBackend::with_jobs(vec![gated_job(
            "stuck",
            Uuid::new_v4(),
            &blocked_gate,
            &started,
        )]);
        let (stop_tx, worker) = spawn_worker(backend);
        timeout(Duration::from_secs(2), started.notified())
            .await
            .expect("stuck job started");
        stop_worker(stop_tx, worker).await;
    }
}
