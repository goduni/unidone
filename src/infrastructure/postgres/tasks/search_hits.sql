WITH query_terms AS (
    SELECT
        plainto_tsquery('russian', $4)
        || plainto_tsquery('english', $4)
        || CASE
               WHEN $9::text <> '' AND $10::text <> '' THEN
                   plainto_tsquery('russian', $9::text) && plainto_tsquery('english', $10::text)
               ELSE ''::tsquery
           END AS tsq
),
candidates AS (
    SELECT t.id
    FROM projects p
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    JOIN tasks t ON t.project_id = p.id
    WHERE $4 = ''
      AND p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)

    UNION

    SELECT t.id
    FROM projects p
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    JOIN tasks t ON t.project_id = p.id
    WHERE $4 <> ''
      AND $6::text IS NOT NULL
      AND $7::numeric IS NOT NULL
      AND p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)
      AND p.key = $6::text
      AND t.number = $7::numeric

    UNION

    SELECT t.id
    FROM projects p
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    JOIN tasks t ON t.project_id = p.id
    WHERE $4 <> ''
      AND $6::text IS NOT NULL
      AND $8::text IS NOT NULL
      AND p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)
      AND p.key = $6::text
      AND ($8::text = '%' OR t.number::text LIKE $8::text)

    UNION

    SELECT t.id
    FROM projects p
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    JOIN tasks t ON t.project_id = p.id
    WHERE $4 <> ''
      AND $11::numeric IS NOT NULL
      AND p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)
      AND t.number = $11::numeric

    UNION

    SELECT t.id
    FROM tasks t
    JOIN projects p ON p.id = t.project_id
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    WHERE $4 <> ''
      AND p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)
      AND (
          t.search_vector @@ (SELECT tsq FROM query_terms)
          OR lower(t.title) LIKE $5 ESCAPE '\'
          OR (t.description IS NOT NULL AND lower(t.description) LIKE $5 ESCAPE '\')
      )

    UNION

    SELECT tc.task_id AS id
    FROM task_comments tc
    JOIN tasks t ON t.id = tc.task_id
    JOIN projects p ON p.id = t.project_id
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    WHERE $4 <> ''
      AND p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)
      AND (
          tc.search_vector @@ (SELECT tsq FROM query_terms)
          OR (tc.body IS NOT NULL AND lower(tc.body) LIKE $5 ESCAPE '\')
      )
),
matched AS (
    SELECT
        t.id,
        t.title,
        p.key || '-' || t.number AS reference,
        p.id AS project_id,
        p.name AS project_name,
        p.created_at AS project_created_at,
        t.number AS task_number,
        t.description,
        t.search_vector,
        ($6::text IS NOT NULL AND $7::numeric IS NOT NULL AND p.key = $6::text AND t.number = $7::numeric) AS is_exact_key,
        ($6::text IS NOT NULL AND $8::text IS NOT NULL AND p.key = $6::text AND ($8::text = '%' OR t.number::text LIKE $8::text)) AS is_prefix_key
    FROM candidates c
    JOIN tasks t ON t.id = c.id
    JOIN projects p ON p.id = t.project_id
    JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
    WHERE p.space_id = $1
      AND ($3::uuid IS NULL OR p.id = $3)
)
SELECT m.id, m.title, m.reference, m.project_id, m.project_name
FROM matched m
CROSS JOIN query_terms q
LEFT JOIN LATERAL (
    SELECT COALESCE(MAX(ts_rank(tc.search_vector, q.tsq)), 0.0::real) AS max_rank
    FROM task_comments tc
    WHERE $4 <> ''
      AND tc.task_id = m.id
      AND (
          tc.search_vector @@ q.tsq
          OR (tc.body IS NOT NULL AND lower(tc.body) LIKE $5 ESCAPE '\')
      )
) cr ON true
ORDER BY
    CASE
        WHEN $4 = '' THEN 0
        WHEN m.is_exact_key THEN 5
        WHEN m.is_prefix_key THEN 4
        WHEN ts_filter(m.search_vector, '{a}') @@ q.tsq OR lower(m.title) LIKE $5 ESCAPE '\' THEN 3
        WHEN m.search_vector @@ q.tsq
             OR (m.description IS NOT NULL AND lower(m.description) LIKE $5 ESCAPE '\')
             OR ($11::numeric IS NOT NULL AND m.task_number = $11::numeric) THEN 2
        ELSE 1
    END DESC,
    CASE
        WHEN $4 = '' THEN 0.0::real
        ELSE GREATEST(ts_rank(m.search_vector, q.tsq), COALESCE(cr.max_rank, 0.0::real))
    END DESC,
    m.project_created_at,
    m.project_id,
    m.task_number
LIMIT $12 OFFSET $13
