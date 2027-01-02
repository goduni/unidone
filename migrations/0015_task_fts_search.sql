-- PostgreSQL 19 full-text search with Russian & English morphology,
-- weighted task vectors (title=A, description=B), comment search (body=C),
-- and trigram indexing on comment bodies.

ALTER TABLE tasks
    ADD COLUMN search_vector tsvector GENERATED ALWAYS AS (
        setweight(to_tsvector('russian', title), 'A')
        || setweight(to_tsvector('english', title), 'A')
        || setweight(to_tsvector('russian', COALESCE(description, '')), 'B')
        || setweight(to_tsvector('english', COALESCE(description, '')), 'B')
    ) STORED;

CREATE INDEX tasks_search_fts ON tasks USING gin (search_vector);

ALTER TABLE task_comments
    ADD COLUMN search_vector tsvector GENERATED ALWAYS AS (
        setweight(to_tsvector('russian', COALESCE(body, '')), 'C')
        || setweight(to_tsvector('english', COALESCE(body, '')), 'C')
    ) STORED;

CREATE INDEX task_comments_search_fts ON task_comments USING gin (search_vector);

CREATE INDEX task_comments_body_trgm ON task_comments USING gin (lower(body) gin_trgm_ops)
    WHERE body IS NOT NULL;
