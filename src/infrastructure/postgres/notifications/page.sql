WITH boundary AS (
    SELECT least(coalesce((SELECT position FROM inbox_heads WHERE user_id=$1),0),
                 coalesce($5::bigint,$3::bigint)) AS position
), page AS (
    SELECT n.id,n.position,n.kind,''::text AS summary,n.actor_id,u.login AS actor_login,
           coalesce(u.is_bot,false) AS actor_is_bot,
           n.space_id,n.project_id,n.details,n.created_at,n.read_at
    FROM notifications n LEFT JOIN users u ON u.id=n.actor_id
    WHERE n.recipient=$1 AND (NOT $2 OR n.read_at IS NULL)
        AND n.position <= (SELECT position FROM boundary)
        AND ($3::bigint IS NULL OR n.position<$3)
    ORDER BY n.position DESC LIMIT ($4::bigint+1)
), shown AS (SELECT * FROM page ORDER BY position DESC LIMIT $4)
SELECT jsonb_build_object(
    'notifications',coalesce((SELECT jsonb_agg(to_jsonb(shown) ORDER BY position DESC) FROM shown),'[]'),
    'next_before',CASE WHEN (SELECT count(*) FROM page)>$4 THEN (SELECT min(position) FROM shown) END,
    'unread_count',(SELECT count(*) FROM notifications WHERE recipient=$1 AND read_at IS NULL),
    'read_through',(SELECT position FROM boundary)
)
