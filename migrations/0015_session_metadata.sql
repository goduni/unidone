-- Track browser session metadata for listing and revoking active sessions.

ALTER TABLE sessions
    ADD COLUMN created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    ADD COLUMN last_seen_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    ADD COLUMN user_agent text CHECK (user_agent IS NULL OR char_length(user_agent) <= 200);

CREATE INDEX sessions_by_user ON sessions (user_id, last_seen_at DESC, id);
