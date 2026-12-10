CREATE TABLE web_push_vapid_keys (
    id uuid PRIMARY KEY DEFAULT uuidv4() CHECK (uuid_extract_version(id) IS NOT DISTINCT FROM 4),
    singleton boolean NOT NULL UNIQUE DEFAULT true CHECK (singleton),
    private_key_pkcs8 bytea NOT NULL CHECK (octet_length(private_key_pkcs8) BETWEEN 64 AND 512),
    created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
);
