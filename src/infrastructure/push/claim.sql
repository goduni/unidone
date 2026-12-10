WITH purge AS (DELETE FROM push_devices WHERE retired_at < now()-interval '1 day'), candidate AS (
SELECT d.id, n.position FROM push_devices d JOIN users u ON u.id=d.user_id AND u.is_active
JOIN LATERAL (SELECT position FROM notifications
  WHERE recipient=d.user_id AND position>d.delivered_through AND (read_at IS NULL OR position=d.pending_position)
  AND created_at>now()-interval '1 day' ORDER BY position DESC LIMIT 1) n ON true
WHERE d.retired_at IS NULL AND d.available_at<=now() ORDER BY d.available_at,d.id LIMIT 1 FOR UPDATE OF d SKIP LOCKED)
UPDATE push_devices d SET pending_position=c.position, available_at=now()+interval '1 minute',lease=uuidv4()
FROM candidate c WHERE c.id=d.id RETURNING d.id,d.endpoint,c.position,d.lease
