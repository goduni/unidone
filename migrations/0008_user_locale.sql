ALTER TABLE users
    ADD COLUMN locale TEXT NOT NULL DEFAULT 'ru'
    CHECK (locale IN ('ru', 'en'));
