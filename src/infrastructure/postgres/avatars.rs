use super::cleanup_queue::{AvatarKind, AvatarUrls, sync_avatar_change};
use crate::{
    application::{
        auth::{AccountSummary, AuthError},
        avatars::{AvatarOwner, Avatars, Thumbnail},
        projects::{ProjectAccess, ProjectFailure},
        spaces::{SpaceAccess, SpaceFailure},
    },
    infrastructure::storage::Files,
};
use async_trait::async_trait;
use sqlx::PgPool;
use std::io;
use uuid::Uuid;

pub(crate) struct PgAvatars {
    pool: PgPool,
    files: Files,
}

impl PgAvatars {
    pub(crate) const fn new(pool: PgPool, files: Files) -> Self {
        Self { pool, files }
    }

    async fn writable_project(&self, access: ProjectAccess) -> Result<(), ProjectFailure> {
        let (tx, visible) = super::projects::access::management(&self.pool, access).await?;
        visible.project.require_active()?;
        super::projects::access::commit(tx).await
    }
}

#[async_trait]
impl Avatars for PgAvatars {
    async fn stage(&self, owner: AvatarOwner, image: Thumbnail) -> Result<String, AuthError> {
        let key = owner.key(Uuid::new_v4());
        let _ = sqlx::query("INSERT INTO attachment_cleanup(storage_key,due_at,avatar_pending) VALUES($1,now()+interval '1 day',true)")
            .bind(&key).execute(&self.pool).await.map_err(AuthError::internal("reserve avatar object"))?;
        self.files
            .put_avatar(&key, image.into_bytes())
            .await
            .map_err(AuthError::internal("upload avatar to S3"))?;
        Ok(format!("/api/{key}"))
    }
    async fn replace_project(
        &self,
        access: ProjectAccess,
        image: Thumbnail,
    ) -> Result<(), ProjectFailure> {
        self.writable_project(access).await?;
        let url = self
            .stage(AvatarOwner::Project(access.project), image)
            .await
            .map_err(ProjectFailure::storage("stage project avatar"))?;
        let (mut tx, visible) = super::projects::access::management(&self.pool, access).await?;
        visible.project.require_active()?;
        let urls = AvatarUrls {
            previous: visible.project.avatar_url(),
            next: Some(&url),
        };
        if !sync_avatar_change(&mut tx, AvatarKind::Project, access.project, urls)
            .await
            .map_err(ProjectFailure::storage("sync project avatar"))?
        {
            return Err(ProjectFailure::AvatarUnavailable);
        }
        let _ = sqlx::query("UPDATE projects SET avatar_url=$2, updated_at=greatest(updated_at,statement_timestamp()) WHERE id=$1")
            .bind(access.project).bind(url).execute(&mut *tx).await.map_err(ProjectFailure::storage("publish project avatar"))?;
        super::projects::access::commit(tx).await
    }
    async fn change_space(
        &self,
        access: SpaceAccess,
        image: Option<Thumbnail>,
    ) -> Result<(), SpaceFailure> {
        let failed = |error| SpaceFailure::storage("publish space avatar")(error);
        let url = stage_space_photo(self, access, image).await?;
        let (mut tx, _) = super::spaces::access::management(&self.pool, access).await?;
        publish_space_avatar(&mut tx, access.space, url.as_deref()).await?;
        tx.commit().await.map_err(failed)
    }
    async fn replace(&self, owner: Uuid, image: Thumbnail) -> Result<AccountSummary, AuthError> {
        let url = self.stage(AvatarOwner::User(owner), image).await?;
        let failure = AuthError::internal("publish profile avatar");
        let mut tx = self.pool.begin().await.map_err(&failure)?;
        let account = publish_user_avatar(&mut tx, owner, &url).await?;
        tx.commit().await.map_err(failure)?;
        Ok(account)
    }
    async fn change_bot(
        &self,
        actor: Uuid,
        bot: Uuid,
        image: Option<Thumbnail>,
    ) -> Result<(), AuthError> {
        let owner = super::accounts::bot_owner_filter(&self.pool, actor).await?;
        let url = stage_bot_photo(self, bot, owner, image).await?;
        let failure = AuthError::internal("publish service account avatar");
        let mut tx = self.pool.begin().await.map_err(&failure)?;
        publish_bot_avatar(&mut tx, bot, owner, url.as_deref()).await?;
        tx.commit().await.map_err(failure)
    }
    async fn read(
        &self,
        viewer: Uuid,
        owner: AvatarOwner,
        version: Uuid,
    ) -> Result<Option<Vec<u8>>, AuthError> {
        let key = owner.key(version);
        let (id, query) = match owner {
            AvatarOwner::User(id) => (id, USER_VISIBLE),
            AvatarOwner::Space(id) => (id, SPACE_VISIBLE),
            AvatarOwner::Project(id) => (id, PROJECT_VISIBLE),
        };
        let visible: bool = sqlx::query_scalar(query)
            .bind(id)
            .bind(viewer)
            .bind(format!("/api/{key}"))
            .fetch_one(&self.pool)
            .await
            .map_err(AuthError::internal("check avatar access"))?;
        if !visible {
            return Ok(None);
        }
        self.files
            .get_avatar(&key)
            .await
            .map_err(AuthError::internal("read avatar from S3"))
    }
}

async fn stage_space_photo(
    store: &PgAvatars,
    access: SpaceAccess,
    image: Option<Thumbnail>,
) -> Result<Option<String>, SpaceFailure> {
    let Some(thumbnail) = image else {
        return Ok(None);
    };
    let (tx, _) = super::spaces::access::management(&store.pool, access).await?;
    tx.commit()
        .await
        .map_err(SpaceFailure::storage("publish space avatar"))?;
    store
        .stage(AvatarOwner::Space(access.space), thumbnail)
        .await
        .map(Some)
        .map_err(SpaceFailure::storage("stage space avatar"))
}

async fn publish_space_avatar(
    tx: &mut super::cleanup_queue::Tx,
    space: Uuid,
    next: Option<&str>,
) -> Result<(), SpaceFailure> {
    let previous = load_space_avatar(tx, space).await?;
    let urls = AvatarUrls {
        previous: previous.as_deref(),
        next,
    };
    if !sync_avatar_change(tx, AvatarKind::Space, space, urls)
        .await
        .map_err(SpaceFailure::storage("publish space avatar"))?
    {
        return Err(SpaceFailure::storage("claim space avatar")(
            io::Error::other("avatar upload unavailable"),
        ));
    }
    update_space_avatar(tx, space, next).await
}

async fn load_space_avatar(
    tx: &mut super::cleanup_queue::Tx,
    space: Uuid,
) -> Result<Option<String>, SpaceFailure> {
    sqlx::query_scalar("SELECT avatar_url FROM spaces WHERE id=$1")
        .bind(space)
        .fetch_optional(&mut **tx)
        .await
        .map(Option::flatten)
        .map_err(SpaceFailure::storage("publish space avatar"))
}

async fn update_space_avatar(
    tx: &mut super::cleanup_queue::Tx,
    space: Uuid,
    next: Option<&str>,
) -> Result<(), SpaceFailure> {
    let _ = sqlx::query(
        "UPDATE spaces SET avatar_url=$2, updated_at=greatest(updated_at,statement_timestamp()) WHERE id=$1",
    )
    .bind(space)
    .bind(next)
    .execute(&mut **tx)
    .await
    .map_err(SpaceFailure::storage("publish space avatar"))?;
    Ok(())
}

async fn publish_user_avatar(
    tx: &mut super::cleanup_queue::Tx,
    owner: Uuid,
    url: &str,
) -> Result<AccountSummary, AuthError> {
    let old_url = load_user_avatar(tx, owner).await?;
    let urls = AvatarUrls {
        previous: old_url.as_deref(),
        next: Some(url),
    };
    if !sync_avatar_change(tx, AvatarKind::User, owner, urls)
        .await
        .map_err(AuthError::internal("publish profile avatar"))?
    {
        return Err(AuthError::InvalidAvatar);
    }
    update_user_avatar(tx, owner, url).await
}

async fn load_user_avatar(
    tx: &mut super::cleanup_queue::Tx,
    owner: Uuid,
) -> Result<Option<String>, AuthError> {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT avatar_url FROM users WHERE id=$1 AND is_active FOR UPDATE",
    )
    .bind(owner)
    .fetch_optional(&mut **tx)
    .await
    .map_err(AuthError::internal("publish profile avatar"))?
    .ok_or(AuthError::Unauthorized)
}

async fn update_user_avatar(
    tx: &mut super::cleanup_queue::Tx,
    owner: Uuid,
    url: &str,
) -> Result<AccountSummary, AuthError> {
    sqlx::query_as(
        "UPDATE users SET avatar_url=$2,updated_at=greatest(updated_at,statement_timestamp())
         WHERE id=$1 AND is_active RETURNING id,name,login,avatar_url,locale,is_admin",
    )
    .bind(owner)
    .bind(url)
    .fetch_optional(&mut **tx)
    .await
    .map_err(AuthError::internal("publish profile avatar"))?
    .ok_or(AuthError::Unauthorized)
}

async fn stage_bot_photo(
    store: &PgAvatars,
    bot: Uuid,
    owner: Option<Uuid>,
    image: Option<Thumbnail>,
) -> Result<Option<String>, AuthError> {
    let Some(thumbnail) = image else {
        return Ok(None);
    };
    let exists: bool = sqlx::query_scalar(BOT_EXISTS)
        .bind(bot)
        .bind(owner)
        .fetch_one(&store.pool)
        .await
        .map_err(AuthError::internal("check service account for avatar"))?;
    if !exists {
        return Err(AuthError::BotNotFound);
    }
    store
        .stage(AvatarOwner::User(bot), thumbnail)
        .await
        .map(Some)
}

async fn publish_bot_avatar(
    tx: &mut super::cleanup_queue::Tx,
    bot: Uuid,
    owner: Option<Uuid>,
    next: Option<&str>,
) -> Result<(), AuthError> {
    let old_url = load_bot_avatar(tx, bot, owner).await?;
    let urls = AvatarUrls {
        previous: old_url.as_deref(),
        next,
    };
    if !sync_avatar_change(tx, AvatarKind::User, bot, urls)
        .await
        .map_err(AuthError::internal("sync service account avatar"))?
    {
        return Err(AuthError::InvalidAvatar);
    }
    update_bot_avatar(tx, bot, next).await
}

async fn load_bot_avatar(
    tx: &mut super::cleanup_queue::Tx,
    bot: Uuid,
    owner: Option<Uuid>,
) -> Result<Option<String>, AuthError> {
    sqlx::query_scalar(LOCK_BOT_AVATAR)
        .bind(bot)
        .bind(owner)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AuthError::internal("lock service account avatar"))?
        .ok_or(AuthError::BotNotFound)
}

async fn update_bot_avatar(
    tx: &mut super::cleanup_queue::Tx,
    bot: Uuid,
    next: Option<&str>,
) -> Result<(), AuthError> {
    let _ = sqlx::query(
        "UPDATE users SET avatar_url=$2, updated_at=greatest(updated_at,statement_timestamp())
         WHERE id=$1",
    )
    .bind(bot)
    .bind(next)
    .execute(&mut **tx)
    .await
    .map_err(AuthError::internal("publish service account avatar"))?;
    Ok(())
}

const BOT_EXISTS: &str = "SELECT EXISTS(SELECT FROM users
    WHERE id=$1 AND is_bot AND is_active AND ($2::uuid IS NULL OR created_by=$2))";

const LOCK_BOT_AVATAR: &str = "SELECT avatar_url FROM users
    WHERE id=$1 AND is_bot AND is_active AND ($2::uuid IS NULL OR created_by=$2) FOR UPDATE";

const USER_VISIBLE: &str = "SELECT EXISTS(SELECT FROM users u WHERE u.id=$1 AND u.avatar_url=$3 AND
    (u.id=$2
     OR EXISTS(SELECT FROM space_members a JOIN space_members b USING(space_id) WHERE a.user_id=u.id AND b.user_id=$2)
     OR (u.is_bot AND (
         EXISTS(SELECT FROM users a WHERE a.id=$2 AND a.is_active AND NOT a.is_bot AND a.is_admin)
         OR (u.created_by=$2 AND EXISTS(SELECT FROM space_members sm WHERE sm.user_id=$2 AND sm.role IN ('owner','administrator')))
     ))))";
const SPACE_VISIBLE: &str = "SELECT EXISTS(SELECT FROM spaces s JOIN space_members m ON m.space_id=s.id WHERE s.id=$1 AND m.user_id=$2 AND s.avatar_url=$3)";
const PROJECT_VISIBLE: &str = "SELECT EXISTS(SELECT FROM projects p JOIN project_members m ON m.project_id=p.id JOIN space_members s ON s.space_id=p.space_id AND s.user_id=m.user_id WHERE p.id=$1 AND m.user_id=$2 AND p.avatar_url=$3)";
