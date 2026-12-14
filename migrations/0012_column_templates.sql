CREATE TABLE board_column_templates (
    id uuid PRIMARY KEY DEFAULT uuidv4(),
    space_id uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> '' AND char_length(name) <= 80),
    created_by uuid REFERENCES users(id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE UNIQUE INDEX board_column_templates_space_name_idx
    ON board_column_templates (space_id, lower(btrim(name)));

CREATE TABLE board_column_template_columns (
    template_id uuid NOT NULL REFERENCES board_column_templates(id) ON DELETE CASCADE,
    position integer NOT NULL CHECK (position >= 0),
    name text NOT NULL CHECK (btrim(name) <> '' AND char_length(name) <= 80),
    is_complete boolean NOT NULL DEFAULT false,
    PRIMARY KEY (template_id, position)
);
