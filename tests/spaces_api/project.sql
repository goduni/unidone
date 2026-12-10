WITH project AS (
    INSERT INTO projects(space_id, key, name, archived_at) VALUES ($1, 'WEB', 'Archived project', now())
    RETURNING id, space_id
), participant AS (
    INSERT INTO project_members(space_id, project_id, user_id, role)
    SELECT space_id, id, $2, 'member' FROM project
), board AS (
    INSERT INTO boards(project_id, name) SELECT id, 'Main' FROM project RETURNING id, project_id
), stage AS (
    INSERT INTO board_columns(board_id, name, position) SELECT id, 'Open', 0 FROM board RETURNING id, board_id
), task AS (
    INSERT INTO tasks(project_id, number, title, board_id, column_id, created_by)
    SELECT b.project_id, 1, 'Work', b.id, c.id, $2 FROM board b JOIN stage c ON b.id=c.board_id RETURNING id
)
INSERT INTO task_attachments(task_id, file_name, storage_key, content_type, size_bytes, uploaded_by)
SELECT id, 'readme.txt', id::text, 'text/plain', 1, $2 FROM task RETURNING id
