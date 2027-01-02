SELECT
    t.id,
    p.key || '-' || t.number AS reference,
    t.title,
    p.space_id,
    p.id AS project_id,
    p.name AS project_name,
    t.board_id,
    c.name AS status_name,
    c.is_complete,
    t.priority,
    t.due_at,
    t.assignee_id
FROM tasks t
JOIN projects p ON p.id = t.project_id AND p.archived_at IS NULL
JOIN project_members pm ON pm.project_id = p.id AND pm.user_id = $1
JOIN board_columns c ON c.board_id = t.board_id AND c.id = t.column_id
WHERE t.assignee_id = $1
  AND ($2::uuid IS NULL OR p.id = $2)
  AND ($3::text IS NULL OR t.priority = $3)
  AND ($4::boolean IS NULL OR c.is_complete = $4)
ORDER BY
  CASE WHEN $5 = 'priority' THEN
    CASE t.priority
      WHEN 'urgent' THEN 4
      WHEN 'high' THEN 3
      WHEN 'medium' THEN 2
      WHEN 'low' THEN 1
      ELSE 0
    END
  END DESC NULLS LAST,
  CASE WHEN $5 = 'due_at' THEN t.due_at END ASC NULLS LAST,
  CASE WHEN $5 = 'updated_at' THEN t.updated_at END DESC NULLS LAST,
  CASE WHEN $5 = 'priority' THEN t.due_at END ASC NULLS LAST,
  CASE WHEN $5 IN ('due_at', 'updated_at') THEN
    CASE t.priority
      WHEN 'urgent' THEN 4
      WHEN 'high' THEN 3
      WHEN 'medium' THEN 2
      WHEN 'low' THEN 1
      ELSE 0
    END
  END DESC NULLS LAST,
  CASE WHEN $5 IN ('priority', 'due_at') THEN t.updated_at END DESC NULLS LAST,
  CASE WHEN $5 = 'default' THEN p.created_at END ASC NULLS LAST,
  CASE WHEN $5 = 'default' THEN p.id END ASC NULLS LAST,
  CASE WHEN $5 = 'default' THEN t.number END ASC NULLS LAST,
  t.id ASC
LIMIT $6 OFFSET $7
