CREATE INDEX project_members_by_user ON project_members (user_id, project_id);
CREATE INDEX tasks_project_due ON tasks (project_id, due_at) WHERE due_at IS NOT NULL;
