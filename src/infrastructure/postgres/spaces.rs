pub(super) mod access;
mod deletion;
mod members;
mod rows;

use self::rows::{VisibleMember, VisibleSpace};
use crate::{
    Space, SpaceMember, SpaceRole,
    application::{
        events::LiveHub,
        spaces::{
            BatchAddOutcome, BatchAddition, Deletion, MemberCandidate, MemberView, SpaceAccess,
            SpaceFailure, SpaceStore, SpaceView,
        },
    },
};
use async_trait::async_trait;
use sqlx::{PgPool, types::time::OffsetDateTime};
use uuid::Uuid;

pub(crate) struct PgSpaces {
    pool: PgPool,
    events: LiveHub,
}

impl PgSpaces {
    pub(crate) const fn new(pool: PgPool, events: LiveHub) -> Self {
        Self { pool, events }
    }
}

const CREATE: &str = "WITH created AS (
    INSERT INTO spaces (id, name, created_at, updated_at, avatar_url) VALUES ($1,$2,$3,$3,$7) RETURNING *
), owner AS (
    INSERT INTO space_members (id, space_id, user_id, role, joined_at)
    SELECT $4, id, $5, $6, created_at FROM created RETURNING space_id, role
) SELECT s.*, m.role FROM created s JOIN owner m ON m.space_id=s.id";

#[async_trait]
impl SpaceStore for PgSpaces {
    async fn insert(
        &self,
        space: &Space,
        owner: &SpaceMember,
        avatar_url: Option<&str>,
    ) -> Result<SpaceView, SpaceFailure> {
        let failed = |error| SpaceFailure::storage("create space and owner membership")(error);
        let mut tx = self.pool.begin().await.map_err(failed)?;
        claim_new_space_avatar(&mut tx, space.id(), avatar_url).await?;
        let created = insert_space_row(&mut tx, space, owner, avatar_url).await?;
        tx.commit().await.map_err(failed)?;
        self.events.user_membership_changed(owner.user_id());
        self.events.space_changed(space.id());
        Ok(created)
    }

    async fn list(&self, actor: Uuid) -> Result<Vec<SpaceView>, SpaceFailure> {
        let rows = sqlx::query_as::<_, VisibleSpace>(
            "SELECT s.*, m.role FROM spaces s JOIN space_members m ON m.space_id=s.id
            WHERE m.user_id=$1 ORDER BY s.created_at, s.id",
        )
        .bind(actor)
        .fetch_all(&self.pool)
        .await
        .map_err(SpaceFailure::storage("list spaces"))?;
        Ok(rows.into_iter().map(VisibleSpace::into_view).collect())
    }

    async fn get(&self, access: SpaceAccess) -> Result<SpaceView, SpaceFailure> {
        sqlx::query_as::<_, VisibleSpace>(
            "SELECT s.*, m.role FROM spaces s JOIN space_members m ON m.space_id=s.id
            WHERE s.id=$1 AND m.user_id=$2",
        )
        .bind(access.space)
        .bind(access.actor)
        .fetch_optional(&self.pool)
        .await
        .map_err(SpaceFailure::storage("get space"))?
        .map(VisibleSpace::into_view)
        .ok_or(SpaceFailure::NotFound)
    }

    async fn rename(&self, access: SpaceAccess, name: &str) -> Result<(), SpaceFailure> {
        let (mut tx, _) = access::management(&self.pool, access).await?;
        let _ = sqlx::query(
            "UPDATE spaces SET name=$2, updated_at=greatest(updated_at, statement_timestamp())
            WHERE id=$1 AND name<>$2",
        )
        .bind(access.space)
        .bind(name)
        .execute(&mut *tx)
        .await
        .map_err(SpaceFailure::storage("rename space"))?;
        tx.commit()
            .await
            .map_err(SpaceFailure::storage("commit space rename"))?;
        self.events.space_changed(access.space);
        Ok(())
    }

    async fn delete(&self, access: SpaceAccess, deletion: Deletion) -> Result<(), SpaceFailure> {
        let (mut tx, role) = access::management(&self.pool, access).await?;
        if !role.can_delete_space() {
            return Err(SpaceFailure::OwnerRequired);
        }
        delete_space_in_tx(&mut tx, access, deletion).await?;
        tx.commit()
            .await
            .map_err(SpaceFailure::storage("commit space deletion"))?;
        self.events.space_membership_invalidated(access.space);
        self.events.space_changed(access.space);
        Ok(())
    }

    async fn members(&self, access: SpaceAccess) -> Result<Vec<MemberView>, SpaceFailure> {
        let rows = sqlx::query_as::<_, VisibleMember>(
            "SELECT m.*, u.name, u.login, u.avatar_url, u.is_active, u.is_bot
             FROM space_members m JOIN users u ON u.id = m.user_id
             WHERE m.space_id = $1 AND EXISTS (
                 SELECT FROM space_members WHERE space_id = $1 AND user_id = $2
             ) ORDER BY m.joined_at, m.id",
        )
        .bind(access.space)
        .bind(access.actor)
        .fetch_all(&self.pool)
        .await
        .map_err(SpaceFailure::storage("list space members"))?;
        if rows.is_empty() {
            return Err(SpaceFailure::NotFound);
        }
        Ok(rows.into_iter().map(VisibleMember::into_view).collect())
    }

    async fn member_candidates(
        &self,
        access: SpaceAccess,
        query: Option<&str>,
        limit: u8,
    ) -> Result<Vec<MemberCandidate>, SpaceFailure> {
        members::candidates(&self.pool, access, query, limit).await
    }

    async fn add(
        &self,
        access: SpaceAccess,
        login: &str,
        role: SpaceRole,
    ) -> Result<(), SpaceFailure> {
        let user = members::add(&self.pool, access, login, role).await?;
        self.events.user_membership_changed(user);
        self.events.space_changed(access.space);
        Ok(())
    }

    async fn add_batch(
        &self,
        access: SpaceAccess,
        batch: BatchAddition<'_>,
    ) -> Result<BatchAddOutcome, SpaceFailure> {
        let outcome = members::add_batch(&self.pool, access, &batch).await?;
        for &user in &outcome.added {
            self.events.user_membership_changed(user);
        }
        self.events.space_changed(access.space);
        for project in batch.projects {
            self.events
                .project_changed(access.space, project.project_id);
        }
        for &user in &outcome.added {
            self.events.inbox_changed(user);
        }
        Ok(outcome)
    }

    async fn change_role(
        &self,
        access: SpaceAccess,
        user: Uuid,
        role: SpaceRole,
    ) -> Result<(), SpaceFailure> {
        members::change(&self.pool, access, user, role).await?;
        self.events.space_changed(access.space);
        Ok(())
    }

    async fn remove(&self, access: SpaceAccess, user: Uuid) -> Result<(), SpaceFailure> {
        members::remove(&self.pool, access, user).await?;
        self.events.user_membership_changed(user);
        self.events.space_changed(access.space);
        self.events.inbox_changed(user);
        Ok(())
    }
}

async fn claim_new_space_avatar(
    tx: &mut access::Write,
    space_id: Uuid,
    avatar_url: Option<&str>,
) -> Result<(), SpaceFailure> {
    let failed = |error| SpaceFailure::storage("create space and owner membership")(error);
    if let Some(key) = super::cleanup_queue::managed_avatar_key(
        super::cleanup_queue::AvatarKind::Space,
        space_id,
        avatar_url,
    ) && !super::cleanup_queue::claim_avatar_reservation(tx, &key)
        .await
        .map_err(failed)?
    {
        return Err(failed(sqlx::Error::Protocol(String::from(
            "avatar upload unavailable",
        ))));
    }
    Ok(())
}

async fn insert_space_row(
    tx: &mut access::Write,
    space: &Space,
    owner: &SpaceMember,
    avatar_url: Option<&str>,
) -> Result<SpaceView, SpaceFailure> {
    sqlx::query_as::<_, VisibleSpace>(CREATE)
        .bind(space.id())
        .bind(space.name())
        .bind(OffsetDateTime::from(space.created_at()))
        .bind(owner.id())
        .bind(owner.user_id())
        .bind(owner.role().as_str())
        .bind(avatar_url)
        .fetch_one(&mut **tx)
        .await
        .map(VisibleSpace::into_view)
        .map_err(SpaceFailure::storage("create space and owner membership"))
}

async fn delete_space_in_tx(
    tx: &mut access::Write,
    access: SpaceAccess,
    deletion: Deletion,
) -> Result<(), SpaceFailure> {
    deletion::notify_members(tx, access).await?;
    deletion::clear_projects(tx, access.space, deletion).await?;
    super::cleanup_queue::enqueue_space_cleanup(tx, access.space)
        .await
        .map_err(SpaceFailure::storage("queue space media cleanup"))?;
    let _ = sqlx::query("DELETE FROM space_members WHERE space_id=$1")
        .bind(access.space)
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("delete space memberships"))?;
    let _ = sqlx::query("DELETE FROM spaces WHERE id=$1")
        .bind(access.space)
        .execute(&mut **tx)
        .await
        .map_err(SpaceFailure::storage("delete space"))?;
    Ok(())
}
