CREATE TABLE task_activities (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    actor_id uuid NOT NULL REFERENCES users (id),
    kind text NOT NULL CHECK (kind IN (
        'created',
        'title_changed',
        'description_changed',
        'status_changed',
        'assignee_changed',
        'priority_changed',
        'due_changed',
        'labels_changed',
        'attachment_added',
        'attachment_removed'
    )),
    details jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE INDEX task_activities_timeline ON task_activities (task_id, created_at DESC, id DESC);
