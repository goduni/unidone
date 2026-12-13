-- Instance-level runtime overrides and administrator-issued password reset tokens.

CREATE TABLE instance_settings (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    singleton boolean NOT NULL UNIQUE DEFAULT true CHECK (singleton),
    registration_mode text CHECK (registration_mode IN ('open', 'invite', 'closed')),
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by uuid REFERENCES users (id) ON DELETE SET NULL
);

CREATE TABLE password_reset_tokens (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_by uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX password_reset_tokens_by_user ON password_reset_tokens (user_id, created_at DESC);
CREATE INDEX password_reset_tokens_by_expiry ON password_reset_tokens (expires_at);
