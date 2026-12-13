-- Extended server admin controls: live upload limits, per-user S3 quotas,
-- global announcement banner, and administrator audit log.

ALTER TABLE instance_settings
    ADD COLUMN upload_limit_mib bigint
        CHECK (upload_limit_mib IS NULL OR upload_limit_mib BETWEEN 1 AND 512),
    ADD COLUMN default_user_quota_bytes bigint
        CHECK (default_user_quota_bytes IS NULL OR default_user_quota_bytes >= 0),
    ADD COLUMN banner_message text CHECK (
        banner_message IS NULL OR (
            char_length(banner_message) BETWEEN 1 AND 280
            AND banner_message ~ '[^[:space:]]'
            AND banner_message !~ '[[:cntrl:]]'
        )
    ),
    ADD COLUMN banner_tone text NOT NULL DEFAULT 'info'
        CHECK (banner_tone IN ('info', 'warning')),
    ADD COLUMN banner_link_url text CHECK (
        banner_link_url IS NULL OR (
            char_length(banner_link_url) BETWEEN 1 AND 500
            AND banner_link_url ~ '^https?://'
        )
    ),
    ADD COLUMN banner_link_label text CHECK (
        banner_link_label IS NULL OR (
            char_length(banner_link_label) BETWEEN 1 AND 60
            AND banner_link_label ~ '[^[:space:]]'
            AND banner_link_label !~ '[[:cntrl:]]'
        )
    ),
    ADD COLUMN banner_version bigint NOT NULL DEFAULT 0 CHECK (banner_version >= 0);

ALTER TABLE users
    ADD COLUMN storage_quota_bytes bigint
        CHECK (storage_quota_bytes IS NULL OR storage_quota_bytes >= 0),
    ADD COLUMN storage_quota_unlimited boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT users_storage_quota_mode_valid
        CHECK (NOT (storage_quota_unlimited AND storage_quota_bytes IS NOT NULL));

CREATE TABLE admin_audit_log (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    actor_id uuid REFERENCES users (id) ON DELETE SET NULL,
    action text NOT NULL CHECK (char_length(action) BETWEEN 1 AND 64),
    target_user_id uuid REFERENCES users (id) ON DELETE SET NULL,
    details jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX admin_audit_log_recent ON admin_audit_log (created_at DESC, id DESC);
