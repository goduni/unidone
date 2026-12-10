-- Pure relational schema for Unidone on PostgreSQL 19.
-- All application logic, notification dispatch, mention parsing, timer delivery,
-- push device registration, and S3 cleanup queueing live in Rust.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    name text NOT NULL CHECK (name ~ '[^[:space:]]'),
    login text COLLATE "C" NOT NULL UNIQUE CHECK (login ~ '^[a-z0-9_.-]+$'),
    avatar_url text,
    email text,
    password_hash text NOT NULL CHECK (password_hash ~ '[^[:space:]]'),
    is_active boolean NOT NULL DEFAULT true,
    is_admin boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_seen_at timestamptz,
    email_verified_at timestamptz
);

CREATE UNIQUE INDEX users_email_unique ON users (casefold(email COLLATE pg_unicode_fast)) WHERE email IS NOT NULL;

CREATE TABLE registration_invites (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    created_by uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    label text NOT NULL CHECK (
        char_length(label) BETWEEN 1 AND 80 AND
        label ~ '[^[:space:]]' AND label !~ '[[:cntrl:]]'
    ),
    code_hash bytea NOT NULL UNIQUE CHECK (octet_length(code_hash) = 32),
    max_uses integer CHECK (max_uses IS NULL OR max_uses >= 1),
    uses_count integer NOT NULL DEFAULT 0 CHECK (uses_count >= 0),
    expires_at timestamptz,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX registration_invites_by_creator ON registration_invites (created_by, created_at DESC);

CREATE TABLE spaces (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    name text NOT NULL CHECK (name ~ '[^[:space:]]'),
    avatar_url text,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE space_members (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    space_id uuid NOT NULL REFERENCES spaces (id),
    user_id uuid NOT NULL REFERENCES users (id),
    role text NOT NULL CHECK (role IN ('observer', 'member', 'administrator', 'owner')),
    notify_team boolean NOT NULL DEFAULT false,
    joined_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (space_id, user_id)
);

CREATE TABLE projects (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    space_id uuid NOT NULL REFERENCES spaces (id),
    key text COLLATE pg_unicode_fast NOT NULL CHECK (key COLLATE "C" ~ '^[A-Z][A-Z0-9]{0,31}$'),
    name text NOT NULL CHECK (name ~ '[^[:space:]]'),
    avatar_url text,
    description text,
    last_task_number numeric(20,0) NOT NULL DEFAULT 0 CHECK (last_task_number BETWEEN 0 AND 18446744073709551615),
    archived_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (space_id, key),
    UNIQUE (space_id, id)
);

CREATE TABLE project_members (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    space_id uuid NOT NULL,
    project_id uuid NOT NULL,
    user_id uuid NOT NULL,
    role text NOT NULL CHECK (role IN ('observer', 'member', 'administrator')),
    notify_team boolean NOT NULL DEFAULT false,
    joined_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (project_id, user_id),
    FOREIGN KEY (space_id, project_id) REFERENCES projects (space_id, id) ON DELETE CASCADE,
    FOREIGN KEY (space_id, user_id) REFERENCES space_members (space_id, user_id)
);

CREATE TABLE boards (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (name ~ '[^[:space:]]'),
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    is_initial boolean NOT NULL DEFAULT false,
    UNIQUE (project_id, id)
);

CREATE UNIQUE INDEX boards_one_initial_per_project ON boards (project_id) WHERE is_initial;

CREATE TABLE board_columns (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    board_id uuid NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (name ~ '[^[:space:]]'),
    position bigint NOT NULL CHECK (position >= 0),
    is_complete boolean NOT NULL DEFAULT false,
    UNIQUE (board_id, position) DEFERRABLE INITIALLY IMMEDIATE,
    UNIQUE (board_id, id)
);

CREATE TABLE tasks (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    number numeric(20,0) NOT NULL CHECK (number BETWEEN 1 AND 18446744073709551615),
    title text NOT NULL CHECK (title ~ '[^[:space:]]'),
    description text,
    board_id uuid NOT NULL,
    column_id uuid NOT NULL,
    position bigint NOT NULL DEFAULT 0 CHECK (position >= 0),
    priority text NOT NULL DEFAULT 'none' CHECK (priority IN ('none', 'low', 'medium', 'high', 'urgent')),
    parent_id uuid CHECK (parent_id <> id),
    created_by uuid NOT NULL REFERENCES users (id),
    assignee_id uuid REFERENCES users (id),
    due_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (project_id, number),
    UNIQUE (project_id, id),
    FOREIGN KEY (project_id, parent_id) REFERENCES tasks (project_id, id),
    FOREIGN KEY (project_id, board_id) REFERENCES boards (project_id, id),
    FOREIGN KEY (board_id, column_id) REFERENCES board_columns (board_id, id) MATCH FULL
);

CREATE INDEX tasks_by_parent ON tasks (project_id, parent_id) WHERE parent_id IS NOT NULL;
CREATE INDEX tasks_due ON tasks (due_at) WHERE due_at IS NOT NULL;
CREATE INDEX tasks_board_column_order ON tasks (project_id, board_id, column_id, position, number);
CREATE INDEX tasks_title_trgm ON tasks USING gin (lower(title) gin_trgm_ops);
CREATE INDEX tasks_description_trgm ON tasks USING gin (lower(description) gin_trgm_ops) WHERE description IS NOT NULL;

CREATE TABLE project_labels (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (
        char_length(name) BETWEEN 1 AND 40 AND
        name ~ '[^[:space:]]' AND name !~ '[[:cntrl:]]'
    ),
    color text NOT NULL CHECK (color IN ('gray', 'blue', 'green', 'yellow', 'orange', 'red', 'purple', 'pink')),
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (project_id, id)
);

CREATE UNIQUE INDEX project_labels_unique_name ON project_labels (project_id, casefold(name COLLATE pg_unicode_fast));

CREATE TABLE task_labels (
    project_id uuid NOT NULL,
    task_id uuid NOT NULL,
    label_id uuid NOT NULL,
    PRIMARY KEY (task_id, label_id),
    FOREIGN KEY (project_id, task_id) REFERENCES tasks (project_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, label_id) REFERENCES project_labels (project_id, id) ON DELETE CASCADE
);

CREATE INDEX task_labels_by_label ON task_labels (label_id, task_id);

CREATE TABLE task_comments (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    author_id uuid NOT NULL REFERENCES users (id),
    body text CHECK (char_length(body) BETWEEN 1 AND 4000 AND body ~ '[^[:space:]]'),
    reply_to_id uuid,
    mention_ids uuid[] NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    edited_at timestamptz,
    UNIQUE (task_id, id),
    CONSTRAINT comment_reply_same_task FOREIGN KEY (task_id, reply_to_id)
        REFERENCES task_comments (task_id, id) ON DELETE SET NULL (reply_to_id)
);

CREATE INDEX task_comments_timeline ON task_comments (task_id, created_at DESC, id DESC);
CREATE INDEX task_comments_by_task ON task_comments (task_id);

CREATE TABLE task_attachments (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    comment_id uuid,
    file_name text NOT NULL CHECK (file_name ~ '[^[:space:]]'),
    storage_key text NOT NULL CHECK (storage_key ~ '[^[:space:]]'),
    content_type text NOT NULL CHECK (content_type ~ '[^[:space:]]'),
    size_bytes numeric(20,0) NOT NULL CHECK (size_bytes BETWEEN 0 AND 18446744073709551615),
    uploaded_by uuid NOT NULL REFERENCES users (id),
    upload_expires_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (task_id, comment_id) REFERENCES task_comments (task_id, id) ON DELETE CASCADE
);

CREATE INDEX task_attachments_by_storage_key ON task_attachments (storage_key);
CREATE INDEX task_attachments_by_task ON task_attachments (task_id);
CREATE INDEX task_attachments_by_comment ON task_attachments (comment_id, created_at, id)
    WHERE comment_id IS NOT NULL;

CREATE TABLE attachment_cleanup (
    storage_key text PRIMARY KEY,
    due_at timestamptz NOT NULL DEFAULT now(),
    removing boolean NOT NULL DEFAULT false,
    avatar_pending boolean NOT NULL DEFAULT false
);

CREATE INDEX attachment_cleanup_due ON attachment_cleanup (due_at);

CREATE TABLE attachment_uploads (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    uploaded_by uuid NOT NULL REFERENCES users (id),
    storage_key text NOT NULL UNIQUE REFERENCES attachment_cleanup (storage_key) ON DELETE CASCADE,
    file_name text NOT NULL,
    content_type text NOT NULL,
    size_bytes bigint NOT NULL CHECK (size_bytes >= 0),
    expires_at timestamptz NOT NULL,
    purpose text NOT NULL DEFAULT 'task' CHECK (purpose IN ('task', 'comment'))
);

CREATE TABLE sessions (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    user_id uuid NOT NULL REFERENCES users (id),
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    expires_at timestamptz NOT NULL
);

CREATE INDEX sessions_by_expiry ON sessions (expires_at);

CREATE TABLE api_tokens (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (
        char_length(name) BETWEEN 1 AND 80 AND
        name ~ '[^[:space:]]' AND name !~ '[[:cntrl:]]'
    ),
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX api_tokens_by_user ON api_tokens (user_id);

CREATE TABLE oauth_clients (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    name text NOT NULL,
    redirect_uris text[] NOT NULL,
    auth_method text NOT NULL,
    secret_hash bytea,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE oauth_grants (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    client_id text NOT NULL,
    client_name text NOT NULL,
    resource text NOT NULL,
    scope text NOT NULL,
    redirect_uri text NOT NULL,
    challenge text NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '5 minutes',
    access_hash bytea UNIQUE,
    access_expires_at timestamptz
);

CREATE INDEX oauth_grants_by_owner ON oauth_grants (user_id);
CREATE INDEX oauth_grants_expiry ON oauth_grants (expires_at);

CREATE TABLE oauth_grant_secrets (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    grant_id uuid NOT NULL REFERENCES oauth_grants (id) ON DELETE CASCADE,
    hash bytea NOT NULL UNIQUE,
    spent boolean NOT NULL DEFAULT false
);

CREATE INDEX oauth_secrets_by_grant ON oauth_grant_secrets (grant_id);

CREATE TABLE inbox_heads (
    user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    position bigint NOT NULL
);

CREATE TABLE notifications (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    recipient uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    position bigint NOT NULL,
    kind text NOT NULL,
    actor_id uuid REFERENCES users (id),
    space_id uuid,
    project_id uuid,
    details jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    read_at timestamptz,
    UNIQUE (recipient, position),
    FOREIGN KEY (space_id, recipient) REFERENCES space_members (space_id, user_id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, recipient) REFERENCES project_members (project_id, user_id) ON DELETE CASCADE
);

CREATE INDEX inbox_unread ON notifications (recipient, position) WHERE read_at IS NULL;
CREATE INDEX inbox_project ON notifications (project_id, recipient);
CREATE INDEX inbox_space ON notifications (space_id, recipient);

CREATE TABLE task_reminders (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    owner_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    task_id uuid,
    project_id uuid,
    title text CHECK (title IS NULL OR title ~ '[^[:space:]]'),
    remind_at timestamptz NOT NULL,
    note text CHECK (char_length(note) <= 4000),
    CHECK ((task_id IS NULL) = (project_id IS NULL)),
    CHECK (task_id IS NOT NULL OR title IS NOT NULL),
    FOREIGN KEY (project_id, task_id) REFERENCES tasks (project_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, owner_id) REFERENCES project_members (project_id, user_id) ON DELETE CASCADE
);

CREATE INDEX reminders_due ON task_reminders (remind_at, id);
CREATE INDEX reminders_owner ON task_reminders (owner_id, remind_at);

CREATE TABLE task_subscriptions (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    user_id uuid NOT NULL,
    task_id uuid NOT NULL,
    project_id uuid NOT NULL,
    categories text[] NOT NULL,
    warning_minutes integer CHECK (warning_minutes BETWEEN 1 AND 525600),
    UNIQUE (task_id, user_id),
    FOREIGN KEY (project_id, task_id) REFERENCES tasks (project_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, user_id) REFERENCES project_members (project_id, user_id) ON DELETE CASCADE
);

CREATE INDEX task_warning_subscriptions ON task_subscriptions (task_id, user_id)
    WHERE warning_minutes IS NOT NULL;

CREATE TABLE deadline_deliveries (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users (id),
    kind text NOT NULL,
    UNIQUE (task_id, user_id, kind)
);

CREATE TABLE push_devices (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    endpoint text NOT NULL UNIQUE CHECK (octet_length(endpoint) BETWEEN 1 AND 2048),
    delivered_through bigint NOT NULL,
    pending_position bigint,
    available_at timestamptz NOT NULL DEFAULT now(),
    retired_at timestamptz,
    attempts integer NOT NULL DEFAULT 0,
    lease uuid
);

CREATE INDEX push_devices_owner ON push_devices (user_id);
CREATE INDEX push_devices_ready ON push_devices (available_at) WHERE retired_at IS NULL;
CREATE INDEX push_devices_retired ON push_devices (retired_at) WHERE retired_at IS NOT NULL;
