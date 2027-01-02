SELECT
    r.id,
    p.space_id,
    r.project_id,
    r.task_id,
    CASE
        WHEN t.id IS NOT NULL THEN p.key || '-' || t.number
        ELSE NULL
    END AS task_key,
    coalesce(r.title, t.title) AS title,
    r.remind_at,
    r.note
FROM task_reminders r
LEFT JOIN tasks t ON t.id = r.task_id
LEFT JOIN projects p ON p.id = r.project_id
WHERE r.owner_id = $1
  AND (
    r.project_id IS NULL
    OR (
      p.archived_at IS NULL
      AND EXISTS (
        SELECT 1
        FROM project_members pm
        WHERE pm.project_id = r.project_id
          AND pm.user_id = $1
      )
    )
  )
ORDER BY r.remind_at ASC, r.id ASC
LIMIT $2
