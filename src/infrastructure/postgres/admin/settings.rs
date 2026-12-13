use super::audit::{self, AuditEvent};
use crate::application::{
    admin::{
        AdminError, AdminSettingsStatus, AdminSettingsUpdate, AnnouncementBanner, BannerDraft,
        BannerTone, MAX_QUOTA_BYTES, PatchField, RuntimeConfig,
    },
    auth::RegistrationMode,
};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

const MIN_UPLOAD_MIB: i64 = 1;
const MAX_UPLOAD_MIB: i64 = 512;

#[derive(FromRow)]
pub(super) struct SettingsRow {
    registration_mode: Option<String>,
    upload_limit_mib: Option<i64>,
    default_user_quota_bytes: Option<i64>,
    banner_message: Option<String>,
    banner_tone: String,
    banner_link_url: Option<String>,
    banner_link_label: Option<String>,
    banner_version: i64,
}

impl SettingsRow {
    pub(super) const fn upload_limit_mib(&self) -> Option<i64> {
        self.upload_limit_mib
    }

    pub(super) const fn default_user_quota_bytes(&self) -> Option<i64> {
        self.default_user_quota_bytes
    }

    pub(super) fn into_banner(self) -> Option<AnnouncementBanner> {
        self.banner_message.map(|message| AnnouncementBanner {
            message,
            tone: BannerTone::parse(&self.banner_tone),
            link_url: self.banner_link_url,
            link_label: self.banner_link_label,
            version: self.banner_version,
        })
    }

    pub(super) fn registration_override(&self) -> Option<RegistrationMode> {
        self.registration_mode
            .as_deref()
            .and_then(RegistrationMode::parse)
    }
}

const LOAD_SETTINGS_SQL: &str = "SELECT
    registration_mode,
    upload_limit_mib,
    default_user_quota_bytes,
    banner_message,
    banner_tone,
    banner_link_url,
    banner_link_label,
    banner_version
FROM instance_settings
WHERE singleton";

const ENSURE_SETTINGS_ROW_SQL: &str = "INSERT INTO instance_settings (singleton)
VALUES (true)
ON CONFLICT (singleton) DO NOTHING";

const LOCK_SETTINGS_SQL: &str = "SELECT
    registration_mode,
    upload_limit_mib,
    default_user_quota_bytes,
    banner_message,
    banner_tone,
    banner_link_url,
    banner_link_label,
    banner_version
FROM instance_settings
WHERE singleton
FOR UPDATE";

struct ValidatedBanner {
    message: String,
    tone: BannerTone,
    link_url: Option<String>,
    link_label: Option<String>,
}

struct ResolvedSettings {
    registration_mode: Option<String>,
    upload_limit_mib: Option<i64>,
    default_user_quota_bytes: Option<i64>,
    banner_message: Option<String>,
    banner_tone: String,
    banner_link_url: Option<String>,
    banner_link_label: Option<String>,
    banner_version: i64,
}

pub(super) async fn load_row(pool: &PgPool) -> Result<Option<SettingsRow>, AdminError> {
    sqlx::query_as(LOAD_SETTINGS_SQL)
        .fetch_optional(pool)
        .await
        .map_err(AdminError::internal("load instance settings"))
}

pub(super) async fn load_active_banner(
    pool: &PgPool,
) -> Result<Option<AnnouncementBanner>, AdminError> {
    Ok(load_row(pool).await?.and_then(SettingsRow::into_banner))
}

pub(super) async fn update(
    pool: &PgPool,
    runtime: RuntimeConfig,
    actor: Uuid,
    patch: AdminSettingsUpdate,
) -> Result<AdminSettingsStatus, AdminError> {
    ensure_non_empty_patch(&patch)?;
    validate_patch(&patch)?;
    let failure = AdminError::internal("update instance settings");
    let mut tx = pool.begin().await.map_err(&failure)?;
    let current = lock_settings_row(&mut tx).await?;
    let next = resolve_settings(&current, &patch)?;
    persist_settings(&mut tx, actor, &next).await?;
    record_settings_audit(&mut tx, actor, &patch, &next).await?;
    tx.commit().await.map_err(failure)?;
    Ok(build_status(runtime, next))
}

const fn ensure_non_empty_patch(patch: &AdminSettingsUpdate) -> Result<(), AdminError> {
    let unchanged = matches!(patch.registration_mode, PatchField::Keep)
        && matches!(patch.upload_limit_mib, PatchField::Keep)
        && matches!(patch.default_user_quota_bytes, PatchField::Keep)
        && matches!(patch.banner, PatchField::Keep);
    if unchanged {
        Err(AdminError::EmptyUpdate)
    } else {
        Ok(())
    }
}

fn validate_patch(patch: &AdminSettingsUpdate) -> Result<(), AdminError> {
    if let PatchField::Set(mib) = patch.upload_limit_mib
        && !(MIN_UPLOAD_MIB..=MAX_UPLOAD_MIB).contains(&mib)
    {
        return Err(AdminError::InvalidInput(
            "upload_limit_mib must be between 1 and 512".to_owned(),
        ));
    }
    if let PatchField::Set(bytes) = patch.default_user_quota_bytes
        && !(0..=MAX_QUOTA_BYTES).contains(&bytes)
    {
        return Err(AdminError::InvalidInput(
            "default_user_quota_bytes must be between 0 bytes and 1 TiB".to_owned(),
        ));
    }
    Ok(())
}

type OptionalText = Result<Option<String>, AdminError>;

struct BannerFields {
    message: Option<String>,
    tone: String,
    link_url: Option<String>,
    link_label: Option<String>,
    version: i64,
}

fn validate_banner(draft: &BannerDraft) -> Result<ValidatedBanner, AdminError> {
    let message = draft.message.trim();
    if message.is_empty() || message.chars().count() > 280 || has_control(message) {
        return Err(AdminError::InvalidInput(
            "banner message must be 1 to 280 printable characters".to_owned(),
        ));
    }
    let link_url = validate_banner_url(draft.link_url.as_deref())?;
    let link_label = validate_banner_label(draft.link_label.as_deref(), link_url.as_deref())?;
    Ok(ValidatedBanner {
        message: message.to_owned(),
        tone: draft.tone,
        link_url,
        link_label,
    })
}

fn validate_banner_url(raw: Option<&str>) -> OptionalText {
    let Some(trimmed) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let Some(normalized) = normalize_http_scheme(trimmed) else {
        return Err(AdminError::InvalidInput(
            "banner link_url must be a valid http(s) URL up to 500 characters".to_owned(),
        ));
    };
    if normalized.chars().count() > 500 || has_control(&normalized) {
        return Err(AdminError::InvalidInput(
            "banner link_url must be a valid http(s) URL up to 500 characters".to_owned(),
        ));
    }
    Ok(Some(normalized))
}

fn normalize_http_scheme(trimmed: &str) -> Option<String> {
    let (scheme, rest) = trimmed.split_once("://")?;
    if scheme.eq_ignore_ascii_case("https") {
        Some(format!("https://{rest}"))
    } else if scheme.eq_ignore_ascii_case("http") {
        Some(format!("http://{rest}"))
    } else {
        None
    }
}

fn validate_banner_label(raw: Option<&str>, link_url: Option<&str>) -> OptionalText {
    let Some(trimmed) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if link_url.is_none() || trimmed.chars().count() > 60 || has_control(trimmed) {
        return Err(AdminError::InvalidInput(
            "banner link_label requires link_url and must be up to 60 printable characters"
                .to_owned(),
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

async fn lock_settings_row(tx: &mut Transaction<'_, Postgres>) -> Result<SettingsRow, AdminError> {
    let failure = AdminError::internal("lock instance settings");
    let _ = sqlx::query(ENSURE_SETTINGS_ROW_SQL)
        .execute(&mut **tx)
        .await
        .map_err(&failure)?;
    sqlx::query_as(LOCK_SETTINGS_SQL)
        .fetch_one(&mut **tx)
        .await
        .map_err(failure)
}

const fn apply_opt<T: Copy>(current: Option<T>, patch: PatchField<T>) -> Option<T> {
    match patch {
        PatchField::Keep => current,
        PatchField::Clear => None,
        PatchField::Set(next) => Some(next),
    }
}

fn resolve_settings(
    current: &SettingsRow,
    patch: &AdminSettingsUpdate,
) -> Result<ResolvedSettings, AdminError> {
    let registration_mode = match patch.registration_mode {
        PatchField::Keep => current.registration_mode.clone(),
        PatchField::Clear => None,
        PatchField::Set(mode) => Some(mode.as_str().to_owned()),
    };
    let banner = resolve_banner(current, &patch.banner)?;
    Ok(ResolvedSettings {
        registration_mode,
        upload_limit_mib: apply_opt(current.upload_limit_mib, patch.upload_limit_mib),
        default_user_quota_bytes: apply_opt(
            current.default_user_quota_bytes,
            patch.default_user_quota_bytes,
        ),
        banner_message: banner.message,
        banner_tone: banner.tone,
        banner_link_url: banner.link_url,
        banner_link_label: banner.link_label,
        banner_version: banner.version,
    })
}

fn resolve_banner(
    current: &SettingsRow,
    banner_patch: &PatchField<BannerDraft>,
) -> Result<BannerFields, AdminError> {
    match banner_patch {
        PatchField::Keep => Ok(BannerFields {
            message: current.banner_message.clone(),
            tone: current.banner_tone.clone(),
            link_url: current.banner_link_url.clone(),
            link_label: current.banner_link_label.clone(),
            version: current.banner_version,
        }),
        PatchField::Clear => Ok(BannerFields {
            message: None,
            tone: BannerTone::Info.as_str().to_owned(),
            link_url: None,
            link_label: None,
            version: current.banner_version.saturating_add(1),
        }),
        PatchField::Set(draft) => set_banner_fields(current.banner_version, draft),
    }
}

fn set_banner_fields(version: i64, draft: &BannerDraft) -> Result<BannerFields, AdminError> {
    let valid = validate_banner(draft)?;
    Ok(BannerFields {
        message: Some(valid.message),
        tone: valid.tone.as_str().to_owned(),
        link_url: valid.link_url,
        link_label: valid.link_label,
        version: version.saturating_add(1),
    })
}

const PERSIST_SETTINGS_SQL: &str = "UPDATE instance_settings
SET registration_mode = $1,
    upload_limit_mib = $2,
    default_user_quota_bytes = $3,
    banner_message = $4,
    banner_tone = $5,
    banner_link_url = $6,
    banner_link_label = $7,
    banner_version = $8,
    updated_at = CURRENT_TIMESTAMP,
    updated_by = $9
WHERE singleton";

async fn persist_settings(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    next: &ResolvedSettings,
) -> Result<(), AdminError> {
    let _ = sqlx::query(PERSIST_SETTINGS_SQL)
        .bind(&next.registration_mode)
        .bind(next.upload_limit_mib)
        .bind(next.default_user_quota_bytes)
        .bind(&next.banner_message)
        .bind(&next.banner_tone)
        .bind(&next.banner_link_url)
        .bind(&next.banner_link_label)
        .bind(next.banner_version)
        .bind(actor)
        .execute(&mut **tx)
        .await
        .map_err(AdminError::internal("persist instance settings"))?;
    Ok(())
}

async fn record_settings_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    patch: &AdminSettingsUpdate,
    next: &ResolvedSettings,
) -> Result<(), AdminError> {
    if !matches!(patch.registration_mode, PatchField::Keep) {
        let details = json!({ "registration_mode": next.registration_mode });
        record_setting_event(tx, actor, "settings.registration_mode", details).await?;
    }
    if !matches!(patch.upload_limit_mib, PatchField::Keep)
        || !matches!(patch.default_user_quota_bytes, PatchField::Keep)
    {
        let details = json!({
            "upload_limit_mib": next.upload_limit_mib,
            "default_user_quota_bytes": next.default_user_quota_bytes,
        });
        record_setting_event(tx, actor, "settings.storage_limits", details).await?;
    }
    record_banner_audit(tx, actor, &patch.banner, next).await
}

async fn record_banner_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    banner_patch: &PatchField<BannerDraft>,
    next: &ResolvedSettings,
) -> Result<(), AdminError> {
    if matches!(banner_patch, PatchField::Keep) {
        return Ok(());
    }
    let details = json!({
        "active": next.banner_message.is_some(),
        "tone": next.banner_tone,
        "version": next.banner_version,
    });
    record_setting_event(tx, actor, "settings.banner_updated", details).await
}

async fn record_setting_event(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    action: &str,
    details: Value,
) -> Result<(), AdminError> {
    audit::record(
        &mut **tx,
        AuditEvent {
            actor,
            action,
            target: None,
            details,
        },
    )
    .await
}

fn build_status(runtime: RuntimeConfig, next: ResolvedSettings) -> AdminSettingsStatus {
    let mode_override = next
        .registration_mode
        .as_deref()
        .and_then(RegistrationMode::parse);
    AdminSettingsStatus {
        effective_registration_mode: mode_override.unwrap_or(runtime.env_registration_mode),
        env_registration_mode: runtime.env_registration_mode,
        registration_mode_overridden: mode_override.is_some(),
        upload_limit_mib: next
            .upload_limit_mib
            .unwrap_or(runtime.env_upload_limit_mib),
        env_upload_limit_mib: runtime.env_upload_limit_mib,
        upload_limit_overridden: next.upload_limit_mib.is_some(),
        default_user_quota_bytes: next.default_user_quota_bytes,
        banner: resolved_banner(next),
    }
}

fn resolved_banner(next: ResolvedSettings) -> Option<AnnouncementBanner> {
    next.banner_message.map(|message| AnnouncementBanner {
        message,
        tone: BannerTone::parse(&next.banner_tone),
        link_url: next.banner_link_url,
        link_label: next.banner_link_label,
        version: next.banner_version,
    })
}
