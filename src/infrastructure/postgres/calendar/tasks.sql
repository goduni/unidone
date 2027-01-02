SELECT
    t.id,
    p.space_id,
    p.id AS project_id,
    p.name AS project_name,
    p.key || '-' || t.number AS reference,
    t.title,
    t.description,
    t.due_at,
    t.updated_at,
    t.priority,
    c.name AS status_name
FROM tasks t
JOIN projects p ON p.id = t.project_id AND p.archived_at IS NULL
JOIN project_members pm ON pm.project_id = p.id AND pm.user_id = $1
JOIN board_columns c ON c.id = t.column_id AND NOT c.is_complete
WHERE t.due_at IS NOT NULL
  AND (
    $2
    OR t.assignee_id = $1
    OR (
      t.assignee_id IS NULL
      AND NOT EXISTS (
        SELECT FROM project_members other_pm
        JOIN users other_u
          ON other_u.id = other_pm.user_id
         AND other_u.is_active
         AND NOT other_u.is_bot
        WHERE other_pm.project_id = p.id
          AND other_pm.user_id <> $1
      )
    )
  )
ORDER BY t.due_at ASC, t.id ASC
LIMIT $3
