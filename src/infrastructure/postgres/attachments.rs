mod cleanup;
mod comments;
mod queries;
mod uploads;
use super::activity;
use super::cleanup_queue;
use super::inbox_dispatch::tasks::{self as task_notices, AttachmentNotice};
use super::models::task_attachment::TaskAttachmentRow;
use super::projects::{
    access::{self, Write},
    read,
};
use crate::{
    TaskAttachment,
    application::{
        attachments::{
            Attachment, Attachments, TaskAccess, UploadDetails, UploadPurpose, UploadTicket,
        },
        events::LiveHub,
        projects::ProjectFailure,
        shutdown::Shutdown,
        tasks::{ActivityEvent, require_writer},
    },
    infrastructure::storage::Files,
};
use async_trait::async_trait;
use sqlx::{FromRow, PgPool};
use std::sync::Arc;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) struct AttachmentConfig {
    pub files: Files,
    pub size_limit: i64,
    pub events: LiveHub,
    pub shutdown: Shutdown,
}

pub(crate) struct PgAttachments {
    pool: PgPool,
    files: Files,
    size_limit: i64,
    events: LiveHub,
}
const BYTES_PER_MIB: i64 = 1024 * 1024;

impl PgAttachments {
    pub(crate) async fn run_cleanup_now(&self, max_items: usize) -> Result<u64, sqlx::Error> {
        cleanup::sweep_due(self, max_items).await
    }

    async fn effective_size_limit(&self) -> Result<i64, ProjectFailure> {
        let overridden: Option<Option<i64>> =
            sqlx::query_scalar("SELECT upload_limit_mib FROM instance_settings WHERE singleton")
                .fetch_optional(&self.pool)
                .await
                .map_err(ProjectFailure::storage("load upload size limit"))?;
        Ok(overridden
            .flatten()
            .map_or(self.size_limit, |mib| mib.saturating_mul(BYTES_PER_MIB)))
    }
    async fn verify_size(&self, pending: &uploads::Pending) -> Result<(), ProjectFailure> {
        let size = self
            .files
            .object_size(&pending.storage_key)
            .await
            .map_err(ProjectFailure::storage("verify uploaded attachment"))?;
        match size {
            None => Err(ProjectFailure::UploadIncomplete(pending.id)),
            Some(actual) if actual != pending.size_bytes => Err(ProjectFailure::UploadMismatch {
                id: pending.id,
                expected: pending.size_bytes,
                actual,
            }),
            Some(_) => Ok(()),
        }
    }
    async fn publish(&self, scope: TaskAccess, id: Uuid) -> Result<Attachment, ProjectFailure> {
        let mut tx = self.writer(scope).await?;
        if let Some(file) = uploads::completed(&mut tx, scope, id).await? {
            return Ok(file);
        }
        let file = uploads::publish(&mut tx, scope, id, None).await?;
        let change = AttachmentChange::Added {
            id: file.id,
            file_name: &file.file_name,
        };
        record_and_notify(&mut tx, scope, &change).await?;
        queries::touch(&mut tx, scope.task).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(scope.project.scope.space, scope.project.project, scope.task);
        Ok(file)
    }
    pub(crate) fn new(pool: PgPool, config: AttachmentConfig) -> Arc<Self> {
        let store = Arc::new(Self {
            pool,
            files: config.files,
            size_limit: config.size_limit,
            events: config.events,
        });
        cleanup::start(Arc::downgrade(&store), config.shutdown);
        store
    }

    async fn writer(&self, scope: TaskAccess) -> Result<Write, ProjectFailure> {
        let mut tx = access::shared(&self.pool, scope.project).await?;
        require_writer(&read::one(&mut tx, scope.project).await?)?;
        queries::lock(
            &mut tx,
            scope,
            "SELECT id FROM tasks WHERE project_id=$1 AND id=$2 FOR UPDATE",
        )
        .await?;
        Ok(tx)
    }

    async fn reader(&self, scope: TaskAccess) -> Result<Write, ProjectFailure> {
        let mut tx = access::shared(&self.pool, scope.project).await?;
        queries::lock(
            &mut tx,
            scope,
            "SELECT id FROM tasks WHERE project_id=$1 AND id=$2 FOR SHARE",
        )
        .await?;
        Ok(tx)
    }

    async fn metadata(
        &self,
        scope: TaskAccess,
        id: Uuid,
    ) -> Result<TaskAttachmentRow, ProjectFailure> {
        let mut tx = self.reader(scope).await?;
        let row = queries::one(&mut tx, scope.task, id).await?;
        access::commit(tx).await?;
        Ok(row)
    }
}

#[async_trait]
impl Attachments for PgAttachments {
    async fn begin(
        &self,
        scope: TaskAccess,
        details: UploadDetails,
    ) -> Result<UploadTicket, ProjectFailure> {
        let limit = self.effective_size_limit().await?;
        let size = details.size(limit)?;
        let purpose = details.purpose;
        let file = details.prepare(scope)?;
        let signed = self
            .files
            .sign_put(file.storage_key(), size)
            .await
            .map_err(ProjectFailure::storage("sign attachment upload"))?;
        let mut tx = self.writer(scope).await?;
        uploads::reserve(&mut tx, &file, (size, signed.expires_at), purpose).await?;
        access::commit(tx).await?;
        Ok(UploadTicket {
            id: file.id(),
            url: signed.url,
            headers: signed.headers,
            expires_at: signed.expires_at,
        })
    }

    async fn complete(&self, scope: TaskAccess, id: Uuid) -> Result<Attachment, ProjectFailure> {
        let mut tx = self.writer(scope).await?;
        if let Some(file) = uploads::completed(&mut tx, scope, id).await? {
            return Ok(file);
        }
        let pending = uploads::pending(&mut tx, scope, id, UploadPurpose::Task).await?;
        access::commit(tx).await?;
        self.verify_size(&pending).await?;
        self.publish(scope, id).await
    }

    async fn list(&self, scope: TaskAccess) -> Result<Vec<Attachment>, ProjectFailure> {
        let mut tx = self.reader(scope).await?;
        let files = queries::list(&mut tx, scope.task).await?;
        access::commit(tx).await?;
        Ok(files)
    }

    async fn download(&self, scope: TaskAccess, id: Uuid) -> Result<String, ProjectFailure> {
        let row = self.metadata(scope, id).await?;
        self.files
            .sign_get(&row.storage_key, &row.file_name)
            .await
            .map_err(ProjectFailure::storage("sign attachment download"))
    }

    async fn remove(&self, scope: TaskAccess, id: Uuid) -> Result<(), ProjectFailure> {
        let mut tx = self.writer(scope).await?;
        let removed = delete_direct_attachment(&mut tx, scope.task, id).await?;
        cleanup_queue::enqueue_attachment(&mut tx, &removed.storage_key, removed.upload_expires_at)
            .await
            .map_err(ProjectFailure::storage("queue removed attachment cleanup"))?;
        let change = AttachmentChange::Removed {
            id,
            file_name: &removed.file_name,
        };
        record_and_notify(&mut tx, scope, &change).await?;
        queries::touch(&mut tx, scope.task).await?;
        access::commit(tx).await?;
        self.events
            .task_changed(scope.project.scope.space, scope.project.project, scope.task);
        Ok(())
    }
}

enum AttachmentChange<'name> {
    Added { id: Uuid, file_name: &'name str },
    Removed { id: Uuid, file_name: &'name str },
}

impl<'name> AttachmentChange<'name> {
    const fn parts(&self) -> (Uuid, &'name str, ActivityEvent<'name>) {
        match *self {
            Self::Added { id, file_name } => {
                (id, file_name, ActivityEvent::AttachmentAdded { file_name })
            }
            Self::Removed { id, file_name } => (
                id,
                file_name,
                ActivityEvent::AttachmentRemoved { file_name },
            ),
        }
    }
}

async fn record_and_notify(
    tx: &mut Write,
    scope: TaskAccess,
    change: &AttachmentChange<'_>,
) -> Result<(), ProjectFailure> {
    let (attachment_id, file_name, event) = change.parts();
    activity::record_event(tx, scope.task, scope.project.scope.actor, &event).await?;
    let notice = AttachmentNotice {
        actor: scope.project.scope.actor,
        task_id: scope.task,
        attachment_id,
        event: event.kind(),
        file_name,
    };
    task_notices::attachment_changed(tx, &notice)
        .await
        .map_err(ProjectFailure::storage("notify attachment change"))
}

#[derive(FromRow)]
struct RemovedFile {
    file_name: String,
    storage_key: String,
    upload_expires_at: Option<OffsetDateTime>,
}

async fn delete_direct_attachment(
    tx: &mut Write,
    task: Uuid,
    id: Uuid,
) -> Result<RemovedFile, ProjectFailure> {
    sqlx::query_as(
        "DELETE FROM task_attachments WHERE task_id=$1 AND id=$2 AND comment_id IS NULL
         RETURNING file_name, storage_key, upload_expires_at",
    )
    .bind(task)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(ProjectFailure::storage("remove attachment"))?
    .ok_or(ProjectFailure::DirectAttachmentRequired(id))
}
