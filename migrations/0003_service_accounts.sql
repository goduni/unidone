ALTER TABLE users
    ADD COLUMN is_bot boolean NOT NULL DEFAULT false,
    ADD COLUMN created_by uuid REFERENCES users (id) ON DELETE SET NULL;

CREATE INDEX users_bots_by_creator ON users (created_by, created_at DESC) WHERE is_bot;
