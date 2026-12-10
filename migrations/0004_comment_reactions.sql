CREATE TABLE comment_reactions (
    comment_id uuid NOT NULL REFERENCES task_comments (id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    emoji text NOT NULL CHECK (
        char_length(emoji) BETWEEN 1 AND 32 AND
        emoji ~ '[^[:space:]]' AND
        emoji !~ '[[:cntrl:]]'
    ),
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (comment_id, user_id, emoji)
);

CREATE INDEX comment_reactions_by_comment ON comment_reactions (comment_id, created_at);
