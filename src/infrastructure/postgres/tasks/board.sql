WITH query_terms AS (
    SELECT
        plainto_tsquery('russian', $3)
        || plainto_tsquery('english', $3)
        || CASE
               WHEN $8::text <> '' AND $9::text <> '' THEN
                   plainto_tsquery('russian', $8::text) && plainto_tsquery('english', $9::text)
               ELSE ''::tsquery
           END AS tsq
),
candidates AS (
    SELECT t.id
    FROM tasks t
    WHERE $3 = ''
      AND t.project_id = $1
      AND t.board_id = $2

    UNION

    SELECT t.id
    FROM tasks t
    JOIN projects p ON p.id = t.project_id
    WHERE $3 <> ''
      AND $5::text IS NOT NULL
      AND $6::numeric IS NOT NULL
      AND t.project_id = $1
      AND t.board_id = $2
      AND p.key = $5::text
      AND t.number = $6::numeric

    UNION

    SELECT t.id
    FROM tasks t
    JOIN projects p ON p.id = t.project_id
    WHERE $3 <> ''
      AND $5::text IS NOT NULL
      AND $7::text IS NOT NULL
      AND t.project_id = $1
      AND t.board_id = $2
      AND p.key = $5::text
      AND ($7::text = '%' OR t.number::text LIKE $7::text)

    UNION

    SELECT t.id
    FROM tasks t
    WHERE $3 <> ''
      AND $10::numeric IS NOT NULL
      AND t.project_id = $1
      AND t.board_id = $2
      AND t.number = $10::numeric

    UNION

    SELECT t.id
    FROM tasks t
    WHERE $3 <> ''
      AND t.project_id = $1
      AND t.board_id = $2
      AND (
          t.search_vector @@ (SELECT tsq FROM query_terms)
          OR lower(t.title) LIKE $4 ESCAPE '\'
          OR (t.description IS NOT NULL AND lower(t.description) LIKE $4 ESCAPE '\')
      )

    UNION

    SELECT tc.task_id AS id
    FROM task_comments tc
    JOIN tasks t ON t.id = tc.task_id
    WHERE $3 <> ''
      AND t.project_id = $1
      AND t.board_id = $2
      AND (
          tc.search_vector @@ (SELECT tsq FROM query_terms)
          OR (tc.body IS NOT NULL AND lower(tc.body) LIKE $4 ESCAPE '\')
      )
),
board_tasks AS (
    SELECT t.id, t.title, p.key || '-' || t.number AS reference, t.number, t.board_id,
           t.column_id, t.position, t.priority, t.parent_id, t.assignee_id, t.due_at, c.is_complete
    FROM candidates cand
    JOIN tasks t ON t.id = cand.id
    JOIN projects p ON p.id = t.project_id
    JOIN board_columns c ON c.id = t.column_id
    WHERE t.project_id = $1
      AND t.board_id = $2
),
comment_counts AS (
    SELECT tc.task_id, count(*)::bigint AS total
    FROM task_comments tc
    JOIN board_tasks bt ON bt.id = tc.task_id
    GROUP BY tc.task_id
),
child_counts AS (
    SELECT ch.parent_id AS task_id, count(*)::bigint AS total
    FROM tasks ch
    JOIN board_tasks bt ON bt.id = ch.parent_id
    GROUP BY ch.parent_id
),
task_label_lists AS (
    SELECT tl.task_id, array_agg(tl.label_id ORDER BY tl.label_id) AS label_ids
    FROM task_labels tl
    JOIN board_tasks bt ON bt.id = tl.task_id
    GROUP BY tl.task_id
)
SELECT bt.id, bt.title, bt.reference, bt.number, bt.board_id, bt.column_id,
       bt.position, bt.priority,
       COALESCE(tl.label_ids, '{}') AS label_ids,
       bt.parent_id, bt.assignee_id, bt.due_at, bt.is_complete,
       COALESCE(cc.total, 0) AS comment_count,
       COALESCE(ch.total, 0) AS child_count,
       cover.id AS cover_id, cover.file_name AS cover_name
FROM board_tasks bt
LEFT JOIN comment_counts cc ON cc.task_id = bt.id
LEFT JOIN child_counts ch ON ch.task_id = bt.id
LEFT JOIN task_label_lists tl ON tl.task_id = bt.id
LEFT JOIN LATERAL (
    SELECT id, file_name
    FROM task_attachments
    WHERE task_id = bt.id AND comment_id IS NULL AND size_bytes <= 2097152
      AND content_type IN ('image/jpeg', 'image/png', 'image/webp', 'image/avif')
    ORDER BY created_at, id
    LIMIT 1
) cover ON true
ORDER BY bt.position, bt.number
LIMIT 5000
