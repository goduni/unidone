CREATE TABLE task_dependencies (
    project_id uuid NOT NULL,
    blocker_id uuid NOT NULL,
    blocked_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (blocker_id, blocked_id),
    CHECK (blocker_id <> blocked_id),
    FOREIGN KEY (project_id, blocker_id) REFERENCES tasks (project_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, blocked_id) REFERENCES tasks (project_id, id) ON DELETE CASCADE
);

CREATE INDEX task_dependencies_by_blocked
    ON task_dependencies (project_id, blocked_id, blocker_id);

CREATE INDEX task_dependencies_by_project_blocker
    ON task_dependencies (project_id, blocker_id, blocked_id);

ALTER TABLE task_activities DROP CONSTRAINT task_activities_kind_check;

ALTER TABLE task_activities ADD CONSTRAINT task_activities_kind_check CHECK (kind IN (
    'created',
    'title_changed',
    'description_changed',
    'status_changed',
    'assignee_changed',
    'priority_changed',
    'due_changed',
    'labels_changed',
    'attachment_added',
    'attachment_removed',
    'dependency_added',
    'dependency_removed'
));
