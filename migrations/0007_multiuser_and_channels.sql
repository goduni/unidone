-- 5.2: Bind registration invites to an optional space, role, and starter projects.
ALTER TABLE registration_invites
    ADD COLUMN space_id uuid REFERENCES spaces (id) ON DELETE CASCADE,
    ADD COLUMN space_role text CHECK (
        space_role IS NULL OR space_role IN ('observer', 'member', 'administrator', 'owner')
    ),
    ADD CONSTRAINT registration_invites_space_role_pair CHECK ((space_id IS NULL) = (space_role IS NULL)),
    ADD CONSTRAINT registration_invites_id_space_unique UNIQUE (id, space_id);

CREATE INDEX registration_invites_by_space
    ON registration_invites (space_id, created_at DESC)
    WHERE space_id IS NOT NULL;

CREATE TABLE registration_invite_projects (
    invite_id uuid NOT NULL,
    space_id uuid NOT NULL,
    project_id uuid NOT NULL,
    project_role text NOT NULL CHECK (project_role IN ('observer', 'member', 'administrator')),
    PRIMARY KEY (invite_id, project_id),
    FOREIGN KEY (invite_id, space_id) REFERENCES registration_invites (id, space_id) ON DELETE CASCADE,
    FOREIGN KEY (space_id, project_id) REFERENCES projects (space_id, id) ON DELETE CASCADE
);

CREATE INDEX registration_invite_projects_by_project
    ON registration_invite_projects (project_id);

-- 5.3: Provider-agnostic external notification channels, link tokens, and delivery outbox.
CREATE TABLE notification_channels (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    kind text NOT NULL CHECK (kind IN ('telegram')),
    owner_user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    space_id uuid REFERENCES spaces (id) ON DELETE CASCADE,
    project_id uuid,
    label text NOT NULL CHECK (
        char_length(label) BETWEEN 1 AND 120 AND
        label ~ '[^[:space:]]' AND label !~ '[[:cntrl:]]'
    ),
    enabled boolean NOT NULL DEFAULT true,
    events text[] NOT NULL DEFAULT '{}',
    config jsonb NOT NULL,
    external_key text NOT NULL,
    last_error text,
    last_delivered_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (project_id IS NULL OR space_id IS NOT NULL),
    FOREIGN KEY (space_id, project_id) REFERENCES projects (space_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX notification_channels_personal_unique
    ON notification_channels (owner_user_id, kind, external_key)
    WHERE space_id IS NULL;

CREATE UNIQUE INDEX notification_channels_space_unique
    ON notification_channels (space_id, kind, external_key)
    WHERE space_id IS NOT NULL AND project_id IS NULL;

CREATE UNIQUE INDEX notification_channels_project_unique
    ON notification_channels (project_id, kind, external_key)
    WHERE project_id IS NOT NULL;

CREATE INDEX notification_channels_by_owner
    ON notification_channels (owner_user_id)
    WHERE space_id IS NULL AND enabled;

CREATE INDEX notification_channels_by_space
    ON notification_channels (space_id, project_id)
    WHERE space_id IS NOT NULL AND enabled;

CREATE INDEX notification_channels_by_kind_key
    ON notification_channels (kind, external_key);

CREATE TABLE channel_link_tokens (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    kind text NOT NULL CHECK (kind IN ('telegram')),
    owner_user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    space_id uuid REFERENCES spaces (id) ON DELETE CASCADE,
    project_id uuid,
    target_kind text NOT NULL CHECK (target_kind IN ('private', 'group', 'channel')),
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (project_id IS NULL OR space_id IS NOT NULL),
    FOREIGN KEY (space_id, project_id) REFERENCES projects (space_id, id) ON DELETE CASCADE
);

CREATE INDEX channel_link_tokens_expiry ON channel_link_tokens (expires_at);

CREATE TABLE channel_deliveries (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    channel_id uuid NOT NULL REFERENCES notification_channels (id) ON DELETE CASCADE,
    event_kind text NOT NULL,
    summary text NOT NULL,
    details jsonb NOT NULL DEFAULT '{}'::jsonb,
    space_id uuid,
    project_id uuid,
    available_at timestamptz NOT NULL DEFAULT now(),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    lease uuid,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX channel_deliveries_ready ON channel_deliveries (available_at, id);
CREATE INDEX channel_deliveries_by_channel ON channel_deliveries (channel_id);

CREATE TABLE telegram_bot_state (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    last_update_id bigint NOT NULL DEFAULT 0,
    updated_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);
