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
FROM projects p
JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
JOIN tasks t ON t.project_id = p.id
JOIN board_columns c ON c.board_id = t.board_id AND c.id = t.column_id
WHERE p.space_id = $1
  AND ($3::uuid IS NULL OR p.id = $3)
  AND ($4 = ''
       OR lower(t.title) LIKE $5 ESCAPE '\'
       OR lower(COALESCE(t.description, '')) LIKE $5 ESCAPE '\'
       OR lower(p.key || '-' || t.number) LIKE $5 ESCAPE '\')
  AND ($6::uuid IS NULL OR t.assignee_id = $6)
  AND ($7::text IS NULL OR t.priority = $7)
  AND ($8::boolean IS NULL OR c.is_complete = $8)
ORDER BY
  CASE WHEN $9 = 'priority' THEN
    CASE t.priority
      WHEN 'urgent' THEN 4
      WHEN 'high' THEN 3
      WHEN 'medium' THEN 2
      WHEN 'low' THEN 1
      ELSE 0
    END
  END DESC NULLS LAST,
  CASE WHEN $9 = 'due_at' THEN t.due_at END ASC NULLS LAST,
  CASE WHEN $9 = 'updated_at' THEN t.updated_at END DESC NULLS LAST,
  CASE WHEN $9 = 'priority' THEN t.due_at END ASC NULLS LAST,
  CASE WHEN $9 IN ('due_at', 'updated_at') THEN
    CASE t.priority
      WHEN 'urgent' THEN 4
      WHEN 'high' THEN 3
      WHEN 'medium' THEN 2
      WHEN 'low' THEN 1
      ELSE 0
    END
  END DESC NULLS LAST,
  CASE WHEN $9 IN ('priority', 'due_at') THEN t.updated_at END DESC NULLS LAST,
  CASE WHEN $9 = 'default' THEN p.created_at END ASC NULLS LAST,
  CASE WHEN $9 = 'default' THEN p.id END ASC NULLS LAST,
  CASE WHEN $9 = 'default' THEN t.number END ASC NULLS LAST,
  t.id ASC
LIMIT $10 OFFSET $11
