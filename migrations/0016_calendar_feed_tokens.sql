-- Revocable per-user iCalendar (.ics) read-only subscription tokens.
CREATE TABLE calendar_feed_tokens (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    scope text NOT NULL DEFAULT 'mine' CHECK (scope IN ('mine', 'all')),
    include_reminders boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revoked_at timestamptz
);

CREATE UNIQUE INDEX calendar_feed_tokens_one_active_per_user
    ON calendar_feed_tokens (user_id)
    WHERE revoked_at IS NULL;
