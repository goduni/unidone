WITH query_terms AS (
    SELECT
        plainto_tsquery('russian', $2)
        || plainto_tsquery('english', $2)
        || CASE
               WHEN $7::text <> '' AND $8::text <> '' THEN
                   plainto_tsquery('russian', $7::text) && plainto_tsquery('english', $8::text)
               ELSE ''::tsquery
           END AS tsq
),
candidates AS (
    SELECT t.id
    FROM tasks t
    JOIN projects p ON p.id = t.project_id
    WHERE $2 <> ''
      AND $4::text IS NOT NULL
      AND $5::numeric IS NOT NULL
      AND t.project_id = $1
      AND p.key = $4::text
      AND t.number = $5::numeric

    UNION

    SELECT t.id
    FROM tasks t
    JOIN projects p ON p.id = t.project_id
    WHERE $2 <> ''
      AND $4::text IS NOT NULL
      AND $6::text IS NOT NULL
      AND t.project_id = $1
      AND p.key = $4::text
      AND ($6::text = '%' OR t.number::text LIKE $6::text)

    UNION

    SELECT t.id
    FROM tasks t
    WHERE $2 <> ''
      AND $9::numeric IS NOT NULL
      AND t.project_id = $1
      AND t.number = $9::numeric

    UNION

    SELECT t.id
    FROM tasks t
    WHERE $2 <> ''
      AND t.project_id = $1
      AND (
          t.search_vector @@ (SELECT tsq FROM query_terms)
          OR lower(t.title) LIKE $3 ESCAPE '\'
          OR (t.description IS NOT NULL AND lower(t.description) LIKE $3 ESCAPE '\')
      )

    UNION

    SELECT tc.task_id AS id
    FROM task_comments tc
    JOIN tasks t ON t.id = tc.task_id
    WHERE $2 <> ''
      AND t.project_id = $1
      AND (
          tc.search_vector @@ (SELECT tsq FROM query_terms)
          OR (tc.body IS NOT NULL AND lower(tc.body) LIKE $3 ESCAPE '\')
      )
),
matched AS (
    SELECT
        t.id, t.project_id, t.number, t.title, t.description, t.board_id,
        t.column_id, t.position, t.priority, t.parent_id, t.created_by,
        t.assignee_id, t.due_at, t.created_at, t.updated_at, t.search_vector,
        p.key, c.is_complete,
        p.key || '-' || parent.number::text AS parent_reference,
        ($4::text IS NOT NULL AND $5::numeric IS NOT NULL AND p.key = $4::text AND t.number = $5::numeric) AS is_exact_key,
        ($4::text IS NOT NULL AND $6::text IS NOT NULL AND p.key = $4::text AND ($6::text = '%' OR t.number::text LIKE $6::text)) AS is_prefix_key
    FROM candidates cand
    JOIN tasks t ON t.id = cand.id
    JOIN projects p ON p.id = t.project_id
    JOIN board_columns c ON c.id = t.column_id
    LEFT JOIN tasks parent ON parent.id = t.parent_id
    LEFT JOIN task_labels fl ON fl.task_id = t.id AND fl.label_id = $15
    WHERE t.project_id = $1
      AND ($10::uuid IS NULL OR t.assignee_id = $10)
      AND ($11::boolean IS NULL OR c.is_complete = $11)
      AND ($12::uuid IS NULL OR t.column_id = $12)
      AND ($13::uuid IS NULL OR t.parent_id = $13)
      AND ($14::text IS NULL OR t.priority = $14)
      AND ($15::uuid IS NULL OR fl.task_id IS NOT NULL)
      AND ($16::uuid IS NULL OR t.board_id = $16)
)
SELECT
    m.id, m.project_id, m.number, m.title, m.description, m.board_id,
    m.column_id, m.position, m.priority, m.parent_id, m.created_by,
    m.assignee_id, m.due_at, m.created_at, m.updated_at,
    m.key, m.is_complete,
    (SELECT count(*) FROM task_comments WHERE task_id = m.id) AS comment_count,
    COALESCE((SELECT array_agg(tl.label_id ORDER BY tl.label_id)
              FROM task_labels tl WHERE tl.task_id = m.id), '{}') AS label_ids,
    m.parent_reference
FROM matched m
CROSS JOIN query_terms q
LEFT JOIN LATERAL (
    SELECT COALESCE(MAX(ts_rank(tc.search_vector, q.tsq)), 0.0::real) AS max_rank
    FROM task_comments tc
    WHERE $2 <> ''
      AND tc.task_id = m.id
      AND (
          tc.search_vector @@ q.tsq
          OR (tc.body IS NOT NULL AND lower(tc.body) LIKE $3 ESCAPE '\')
      )
) cr ON true
ORDER BY
    CASE
        WHEN m.is_exact_key THEN 5
        WHEN m.is_prefix_key THEN 4
        WHEN ts_filter(m.search_vector, '{a}') @@ q.tsq OR lower(m.title) LIKE $3 ESCAPE '\' THEN 3
        WHEN m.search_vector @@ q.tsq
             OR (m.description IS NOT NULL AND lower(m.description) LIKE $3 ESCAPE '\')
             OR ($9::numeric IS NOT NULL AND m.number = $9::numeric) THEN 2
        ELSE 1
    END DESC,
    GREATEST(ts_rank(m.search_vector, q.tsq), COALESCE(cr.max_rank, 0.0::real)) DESC,
    m.number
LIMIT $17 OFFSET $18
