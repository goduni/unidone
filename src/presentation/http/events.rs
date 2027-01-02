use super::session::CurrentAccount;
use crate::{
    application::{
        auth::Auth,
        events::{EventScope, LiveHub, LiveNotice, LiveSignal, MembershipTarget},
        shutdown::Shutdown,
    },
    presentation::problem::Problem,
};
use axum::{
    Extension, Router,
    http::StatusCode,
    response::{
        IntoResponse as _, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::get,
};
use sqlx::PgPool;
use std::{
    collections::{HashMap, HashSet},
    convert::Infallible,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::{broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

const MAX_STREAMS_PER_USER: usize = 8;
const MAX_TOTAL_STREAMS: usize = 512;
const MEMBERSHIP_CACHE_TTL: Duration = Duration::from_secs(60);

type EventSender = mpsc::Sender<Result<Event, Infallible>>;
type ReceivedSignal = Result<LiveSignal, broadcast::error::RecvError>;

#[derive(Default)]
struct ActiveStreams {
    total: usize,
    per_user: HashMap<Uuid, usize>,
}

#[derive(Clone, Default)]
struct StreamSlots {
    active: Arc<Mutex<ActiveStreams>>,
}

struct StreamPermit {
    slots: StreamSlots,
    user_id: Uuid,
}

impl StreamSlots {
    fn try_acquire(
        &self,
        user_id: Uuid,
        per_user_cap: usize,
        total_cap: usize,
    ) -> Option<StreamPermit> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        let current = active.per_user.get(&user_id).copied().unwrap_or(0);
        if active.total >= total_cap || current >= per_user_cap {
            return None;
        }
        active.total = active.total.saturating_add(1);
        let _ = active.per_user.insert(user_id, current.saturating_add(1));
        drop(active);
        Some(StreamPermit {
            slots: self.clone(),
            user_id,
        })
    }

    fn release(&self, user_id: Uuid) {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        active.total = active.total.saturating_sub(1);
        if let Some(count) = active.per_user.get_mut(&user_id) {
            if *count <= 1 {
                let _ = active.per_user.remove(&user_id);
            } else {
                *count = count.saturating_sub(1);
            }
        }
        drop(active);
    }
}

impl Drop for StreamPermit {
    fn drop(&mut self) {
        self.slots.release(self.user_id);
    }
}

#[derive(Clone)]
pub(crate) struct EventsState {
    pub pool: PgPool,
    pub hub: LiveHub,
    pub shutdown: Shutdown,
}

pub(crate) fn routes(state: EventsState) -> Router<Auth> {
    Router::new()
        .route("/api/events", get(stream))
        .layer(Extension(state))
        .layer(Extension(StreamSlots::default()))
}

async fn stream(
    Extension(state): Extension<EventsState>,
    Extension(slots): Extension<StreamSlots>,
    CurrentAccount(user): CurrentAccount,
) -> Response {
    let Some(permit) = slots.try_acquire(user.id, MAX_STREAMS_PER_USER, MAX_TOTAL_STREAMS) else {
        return too_many_streams();
    };
    let (sender, receiver) = mpsc::channel(64);
    let subscription = state.hub.subscribe();
    drop(tokio::spawn(forward_events(
        state,
        permit,
        subscription,
        sender,
    )));
    let keep_alive = KeepAlive::new()
        .interval(Duration::from_secs(25))
        .text("ping");
    Sse::new(ReceiverStream::new(receiver))
        .keep_alive(keep_alive)
        .into_response()
}

fn too_many_streams() -> Response {
    Problem::new(
        StatusCode::TOO_MANY_REQUESTS,
        "too_many_streams",
        "Too many open live-update connections.",
    )
    .into_response()
}

#[derive(Default)]
struct MembershipCache {
    spaces: HashSet<Uuid>,
    projects: HashSet<Uuid>,
    loaded_at: Option<Instant>,
}

impl MembershipCache {
    fn is_stale(&self) -> bool {
        self.loaded_at
            .is_none_or(|stamp| stamp.elapsed() >= MEMBERSHIP_CACHE_TTL)
    }

    fn invalidate(&mut self) {
        self.spaces.clear();
        self.projects.clear();
        self.loaded_at = None;
    }

    async fn handle_lag(&mut self, sender: &EventSender) -> bool {
        self.invalidate();
        send_resync(sender).await
    }

    fn apply_invalidation(&mut self, user_id: Uuid, target: MembershipTarget) {
        let affected = match target {
            MembershipTarget::User(affected_user) => affected_user == user_id,
            MembershipTarget::Space(space_id) => self.spaces.contains(&space_id),
            MembershipTarget::Project(project_id) => self.projects.contains(&project_id),
        };
        if affected {
            self.invalidate();
        }
    }

    async fn refresh_with<F, Fut>(&mut self, loader: F)
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Option<MembershipSets>>,
    {
        if let Some((spaces, projects)) = loader().await {
            self.spaces = spaces;
            self.projects = projects;
            self.loaded_at = Some(Instant::now());
        }
    }

    fn allows(&self, notice: &LiveNotice) -> bool {
        if let Some(project_id) = notice.project_id {
            return self.projects.contains(&project_id);
        }
        notice
            .space_id
            .is_some_and(|space_id| self.spaces.contains(&space_id))
    }

    async fn can_receive_with<F, Fut>(
        &mut self,
        user_id: Uuid,
        notice: &LiveNotice,
        loader: F,
    ) -> bool
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Option<MembershipSets>>,
    {
        if let Some(recipient) = notice.recipient {
            return recipient == user_id;
        }
        if self.is_stale() {
            self.refresh_with(loader).await;
        }
        self.allows(notice)
    }

    async fn can_receive(&mut self, pool: &PgPool, user_id: Uuid, notice: &LiveNotice) -> bool {
        self.can_receive_with(user_id, notice, || load_memberships(pool, user_id))
            .await
    }
}

type MembershipSets = (HashSet<Uuid>, HashSet<Uuid>);

async fn load_memberships(pool: &PgPool, user_id: Uuid) -> Option<MembershipSets> {
    let spaces: Vec<Uuid> =
        sqlx::query_scalar("SELECT space_id FROM space_members WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(pool)
            .await
            .ok()?;
    let projects: Vec<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM project_members WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(pool)
            .await
            .ok()?;
    Some((spaces.into_iter().collect(), projects.into_iter().collect()))
}

struct Subscriber {
    pool: PgPool,
    user_id: Uuid,
    cache: MembershipCache,
}

impl Subscriber {
    async fn handle_received(&mut self, received: ReceivedSignal, sender: &EventSender) -> bool {
        match received {
            Ok(LiveSignal::MembershipChanged(target)) => {
                self.cache.apply_invalidation(self.user_id, target);
                true
            }
            Ok(LiveSignal::Notice(notice)) => self.deliver_notice(&notice, sender).await,
            Err(broadcast::error::RecvError::Lagged(_)) => self.cache.handle_lag(sender).await,
            Err(broadcast::error::RecvError::Closed) => false,
        }
    }

    async fn deliver_notice(&mut self, notice: &LiveNotice, sender: &EventSender) -> bool {
        if !self
            .cache
            .can_receive(&self.pool, self.user_id, notice)
            .await
        {
            return true;
        }
        send_notice(notice, sender).await
    }
}

async fn forward_events(
    mut state: EventsState,
    permit: StreamPermit,
    mut subscription: broadcast::Receiver<LiveSignal>,
    sender: EventSender,
) {
    let mut subscriber = Subscriber {
        pool: state.pool,
        user_id: permit.user_id,
        cache: MembershipCache::default(),
    };
    loop {
        tokio::select! {
            () = state.shutdown.wait() => break,
            () = sender.closed() => break,
            received = subscription.recv() => {
                if !subscriber.handle_received(received, &sender).await {
                    break;
                }
            }
        }
    }
    drop(permit);
}

async fn send_notice(notice: &LiveNotice, sender: &EventSender) -> bool {
    let Ok(payload) = serde_json::to_string(notice) else {
        return true;
    };
    sender
        .send(Ok(Event::default().event("change").data(payload)))
        .await
        .is_ok()
}

async fn send_resync(sender: &EventSender) -> bool {
    let resync = LiveNotice {
        scope: EventScope::Resync,
        space_id: None,
        project_id: None,
        board_id: None,
        task_id: None,
        recipient: None,
    };
    send_notice(&resync, sender).await
}

#[cfg(test)]
mod tests {
    use super::{MEMBERSHIP_CACHE_TTL, MembershipCache, MembershipSets, StreamSlots};
    use crate::application::events::{
        EventScope, LiveHub, LiveNotice, LiveSignal, MembershipTarget,
    };
    use std::{collections::HashSet, time::Instant};
    use tokio::sync::mpsc;
    use uuid::Uuid;

    struct FakeSubscriber {
        user_id: Uuid,
        cache: MembershipCache,
        loads: usize,
        snapshot: Option<MembershipSets>,
    }

    impl FakeSubscriber {
        fn new(user_id: Uuid, spaces: &[Uuid], projects: &[Uuid]) -> Self {
            Self {
                user_id,
                cache: MembershipCache::default(),
                loads: 0,
                snapshot: Some(sets(spaces, projects)),
            }
        }

        fn set_memberships(&mut self, spaces: &[Uuid], projects: &[Uuid]) {
            self.snapshot = Some(sets(spaces, projects));
        }

        fn fail_next_load(&mut self) {
            self.snapshot = None;
        }

        async fn receives(&mut self, notice: &LiveNotice) -> bool {
            let next = self.snapshot.clone();
            let loads = &mut self.loads;
            self.cache
                .can_receive_with(self.user_id, notice, async move || {
                    *loads = loads.saturating_add(1);
                    next
                })
                .await
        }

        fn apply_invalidation(&mut self, target: MembershipTarget) {
            self.cache.apply_invalidation(self.user_id, target);
        }
    }

    fn sets(spaces: &[Uuid], projects: &[Uuid]) -> MembershipSets {
        (
            spaces.iter().copied().collect::<HashSet<_>>(),
            projects.iter().copied().collect::<HashSet<_>>(),
        )
    }

    const fn project_notice(space_id: Uuid, project_id: Uuid) -> LiveNotice {
        LiveNotice {
            scope: EventScope::Project,
            space_id: Some(space_id),
            project_id: Some(project_id),
            board_id: None,
            task_id: None,
            recipient: None,
        }
    }

    const fn space_notice(space_id: Uuid) -> LiveNotice {
        LiveNotice {
            scope: EventScope::Space,
            space_id: Some(space_id),
            project_id: None,
            board_id: None,
            task_id: None,
            recipient: None,
        }
    }

    const fn task_notice(space_id: Uuid, project_id: Uuid, task_id: Uuid) -> LiveNotice {
        LiveNotice {
            scope: EventScope::Task,
            space_id: Some(space_id),
            project_id: Some(project_id),
            board_id: None,
            task_id: Some(task_id),
            recipient: None,
        }
    }

    #[test]
    fn enforces_per_user_and_global_stream_limits() {
        let slots = StreamSlots::default();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let first = slots.try_acquire(alice, 2, 3);
        let second = slots.try_acquire(alice, 2, 3);
        assert!(first.is_some() && second.is_some(), "within user limit");
        assert!(slots.try_acquire(alice, 2, 3).is_none(), "user limit hit");
        let third = slots.try_acquire(bob, 2, 3);
        assert!(third.is_some(), "other user within global limit");
        assert!(slots.try_acquire(bob, 2, 3).is_none(), "global limit hit");
        drop(first);
        assert!(slots.try_acquire(alice, 2, 3).is_some(), "slot released");
    }

    #[tokio::test]
    async fn content_events_do_not_reload_warm_membership_cache() {
        let (space, project) = (Uuid::new_v4(), Uuid::new_v4());
        let (other_space, other_project) = (Uuid::new_v4(), Uuid::new_v4());
        let mut alice = FakeSubscriber::new(Uuid::new_v4(), &[space], &[project]);
        let own_project = project_notice(space, project);
        let foreign_project = project_notice(other_space, other_project);
        assert!(alice.receives(&own_project).await, "initial project warms");
        assert!(alice.receives(&own_project).await, "project reuses cache");
        assert!(!alice.receives(&foreign_project).await, "foreign filtered");
        assert!(alice.receives(&space_notice(space)).await, "space reuses");
        assert!(!alice.receives(&space_notice(other_space)).await, "foreign");
        assert_eq!(alice.loads, 1);
    }

    #[tokio::test]
    async fn user_invalidation_applies_revocation_and_grant_immediately() {
        let (space, project, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut alice = FakeSubscriber::new(Uuid::new_v4(), &[space], &[project]);
        let mut bob = FakeSubscriber::new(Uuid::new_v4(), &[space], &[project]);
        let notice = project_notice(space, project);
        assert!(
            alice.receives(&notice).await && bob.receives(&notice).await,
            "both warm"
        );
        alice.apply_invalidation(MembershipTarget::User(bob.user_id));
        bob.apply_invalidation(MembershipTarget::User(bob.user_id));
        bob.set_memberships(&[space], &[]);
        let task_ev = task_notice(space, project, task);
        assert!(alice.receives(&task_ev).await, "alice stays warm");
        assert!(!bob.receives(&task_ev).await, "bob blocked immediately");
        assert_eq!((alice.loads, bob.loads), (1, 2));
        bob.apply_invalidation(MembershipTarget::User(bob.user_id));
        bob.set_memberships(&[space], &[project]);
        assert!(bob.receives(&task_ev).await, "bob granted immediately");
        assert_eq!(bob.loads, 3);
    }

    #[tokio::test]
    async fn invalidation_fails_closed_when_reload_fails() {
        let (space, project) = (Uuid::new_v4(), Uuid::new_v4());
        let mut sub = FakeSubscriber::new(Uuid::new_v4(), &[space], &[project]);
        let notice = project_notice(space, project);
        assert!(sub.receives(&notice).await, "cache warmed with membership");
        sub.apply_invalidation(MembershipTarget::User(sub.user_id));
        sub.fail_next_load();
        assert!(
            !sub.receives(&notice).await,
            "transient DB failure after invalidation must fail closed"
        );
        assert_eq!(sub.loads, 2);
    }

    #[tokio::test]
    async fn project_invalidation_only_affects_cached_project_members() {
        let (space, project, foreign_space) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut member = FakeSubscriber::new(Uuid::new_v4(), &[space], &[project]);
        let mut outsider = FakeSubscriber::new(Uuid::new_v4(), &[foreign_space], &[]);
        let proj = project_notice(space, project);
        let foreign = space_notice(foreign_space);
        assert!(
            member.receives(&proj).await && outsider.receives(&foreign).await,
            "caches warm"
        );
        member.apply_invalidation(MembershipTarget::Project(project));
        outsider.apply_invalidation(MembershipTarget::Project(project));
        member.set_memberships(&[space], &[]);
        outsider.set_memberships(&[], &[]);
        assert!(
            !member.receives(&proj).await,
            "member reloaded on project invalidation"
        );
        assert!(outsider.receives(&foreign).await, "outsider stays warm");
        assert_eq!((member.loads, outsider.loads), (2, 1));
    }

    #[tokio::test]
    async fn space_invalidation_only_affects_cached_space_members() {
        let (space, foreign_space) = (Uuid::new_v4(), Uuid::new_v4());
        let mut member = FakeSubscriber::new(Uuid::new_v4(), &[space], &[]);
        let mut outsider = FakeSubscriber::new(Uuid::new_v4(), &[foreign_space], &[]);
        let own = space_notice(space);
        let foreign = space_notice(foreign_space);
        assert!(
            member.receives(&own).await && outsider.receives(&foreign).await,
            "caches warm"
        );
        member.apply_invalidation(MembershipTarget::Space(space));
        outsider.apply_invalidation(MembershipTarget::Space(space));
        member.set_memberships(&[], &[]);
        outsider.set_memberships(&[], &[]);
        assert!(
            !member.receives(&own).await,
            "member reloaded on space invalidation"
        );
        assert!(outsider.receives(&foreign).await, "outsider stays warm");
        assert_eq!((member.loads, outsider.loads), (2, 1));
    }

    #[tokio::test]
    async fn lag_and_ttl_expiry_invalidate_membership_cache() {
        let (space, project) = (Uuid::new_v4(), Uuid::new_v4());
        let mut sub = FakeSubscriber::new(Uuid::new_v4(), &[space], &[project]);
        let notice = project_notice(space, project);
        assert!(sub.receives(&notice).await, "initial load succeeds");
        let (sender, mut receiver) = mpsc::channel(1);
        assert!(sub.cache.handle_lag(&sender).await, "resync event enqueued");
        assert!(receiver.recv().await.is_some(), "resync event received");
        sub.set_memberships(&[], &[]);
        assert!(
            !sub.receives(&notice).await,
            "lag forced fail-closed reload"
        );
        sub.set_memberships(&[space], &[project]);
        sub.cache.loaded_at = Instant::now().checked_sub(MEMBERSHIP_CACHE_TTL);
        assert!(
            sub.receives(&notice).await,
            "expired TTL reloads memberships"
        );
        assert_eq!(sub.loads, 3);
    }

    #[test]
    fn hub_orders_invalidation_before_notice_and_keeps_wire_json_clean() {
        let hub = LiveHub::new();
        let mut rx = hub.subscribe();
        let (user, space, project) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hub.user_membership_changed(user);
        hub.project_changed(space, project);
        let first = rx.try_recv().expect("invalidation signal");
        assert!(
            matches!(first, LiveSignal::MembershipChanged(MembershipTarget::User(id)) if id == user),
            "invalidation arrives before project notice"
        );
        let second = rx.try_recv().expect("project notice");
        let LiveSignal::Notice(notice) = second else {
            panic!("expected live notice");
        };
        let encoded = serde_json::to_string(notice.as_ref()).expect("serialize notice");
        assert!(
            encoded.contains("\"scope\":\"project\"") && !encoded.contains("recipient"),
            "wire payload preserves frontend schema"
        );
    }
}
