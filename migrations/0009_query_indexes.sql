CREATE INDEX IF NOT EXISTS tasks_by_assignee
    ON tasks (assignee_id)
    WHERE assignee_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS space_members_by_user
    ON space_members (user_id, space_id);

DROP INDEX IF EXISTS task_comments_by_task;
