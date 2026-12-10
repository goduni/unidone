use super::session::CurrentAccount;
use crate::{
    application::{
        auth::Auth,
        events::{EventScope, LiveHub, LiveNotice},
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
type ReceivedNotice = Result<LiveNotice, broadcast::error::RecvError>;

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

    async fn refresh(&mut self, pool: &PgPool, user_id: Uuid) {
        if let Some((spaces, projects)) = load_memberships(pool, user_id).await {
            self.spaces = spaces;
            self.projects = projects;
            self.loaded_at = Some(Instant::now());
        }
    }

    async fn can_receive(&mut self, pool: &PgPool, user_id: Uuid, notice: &LiveNotice) -> bool {
        if let Some(recipient) = notice.recipient {
            return recipient == user_id;
        }
        if matches!(notice.scope, EventScope::Space | EventScope::Project) || self.is_stale() {
            self.refresh(pool, user_id).await;
        }
        if let Some(project_id) = notice.project_id {
            return self.projects.contains(&project_id);
        }
        notice
            .space_id
            .is_some_and(|space_id| self.spaces.contains(&space_id))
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
    async fn handle_received(&mut self, received: ReceivedNotice, sender: &EventSender) -> bool {
        match received {
            Ok(notice) => {
                if !self
                    .cache
                    .can_receive(&self.pool, self.user_id, &notice)
                    .await
                {
                    return true;
                }
                send_notice(&notice, sender).await
            }
            Err(broadcast::error::RecvError::Lagged(_)) => send_resync(sender).await,
            Err(broadcast::error::RecvError::Closed) => false,
        }
    }
}

async fn forward_events(
    mut state: EventsState,
    permit: StreamPermit,
    mut subscription: broadcast::Receiver<LiveNotice>,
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
    use super::StreamSlots;
    use uuid::Uuid;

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
}
