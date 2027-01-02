-- Allow outgoing webhook notification channels alongside Telegram.
ALTER TABLE notification_channels
    DROP CONSTRAINT IF EXISTS notification_channels_kind_check,
    ADD CONSTRAINT notification_channels_kind_check
        CHECK (kind IN ('telegram', 'webhook'));
