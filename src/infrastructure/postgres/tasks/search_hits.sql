SELECT t.id, t.title, p.key || '-' || t.number AS reference, p.id AS project_id, p.name AS project_name,
       EXISTS (
           SELECT 1
           FROM task_dependencies d
           JOIN tasks blocker ON blocker.project_id = d.project_id AND blocker.id = d.blocker_id
           JOIN board_columns bc ON bc.board_id = blocker.board_id AND bc.id = blocker.column_id
           WHERE d.project_id = t.project_id
             AND d.blocked_id = t.id
             AND NOT bc.is_complete
       ) AS is_blocked
FROM projects p
JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
JOIN tasks t ON t.project_id = p.id
WHERE p.space_id = $1
  AND ($3::uuid IS NULL OR p.id = $3)
  AND ($4 = ''
       OR lower(t.title) LIKE $5 ESCAPE '\'
       OR lower(COALESCE(t.description, '')) LIKE $5 ESCAPE '\'
       OR lower(p.key || '-' || t.number) LIKE $5 ESCAPE '\')
ORDER BY p.created_at, p.id, t.number
LIMIT $6 OFFSET $7
