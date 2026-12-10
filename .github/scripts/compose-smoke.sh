#!/usr/bin/env bash
# Exercise the isolated CI stack through its public HTTPS entry point.
set -euo pipefail
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
docker compose cp web:/data/caddy/pki/authorities/local/root.crt "$fixture/ca.crt"
http=(curl --fail --silent --show-error --cacert "$fixture/ca.crt"
  --connect-to "localhost:443:127.0.0.1:${1:-443}" --cookie "$fixture/cookies")
origin=https://localhost
touch "$fixture/cookies"
"${http[@]}" "$origin/home" > "$fixture/index"
grep -q 'id="root"' "$fixture/index"
"${http[@]}" "$origin/.well-known/oauth-protected-resource/mcp" | jq -e '.resource == "https://localhost/mcp"' >/dev/null
identity=$(jq -nc --arg suffix "$(openssl rand -hex 10)" '{name:"Compose test", login:("compose."+ $suffix), password:$suffix}')
account=$("${http[@]}" --json "$identity" "$origin/api/auth/register" | jq -er .id)
"${http[@]}" --cookie-jar "$fixture/cookies" --json "$(jq -c 'del(.name)' <<<"$identity")" "$origin/api/auth/login" >/dev/null
avatar=$("${http[@]}" -X PUT -H "Origin: $origin" -H "X-Unidone-Account: $account" \
  -H 'Content-Type: image/png' --data-binary @web/public/icon-192.png "$origin/api/auth/avatar" | jq -er .avatar_url)
[[ "$avatar" == /api/* ]]
"${http[@]}" "$origin$avatar" > "$fixture/avatar.png"
test -s "$fixture/avatar.png"
vapid=$("${http[@]}" "$origin/api/push" | jq -er '.public_key | select(type == "string" and length > 40)')
docker compose up -d --force-recreate --no-build --wait --wait-timeout 180
"${http[@]}" "$origin/api/auth/session" | jq -e --arg id "$account" '.id == $id' >/dev/null
"${http[@]}" "$origin/api/push" | jq -e --arg key "$vapid" '.public_key == $key' >/dev/null
"${http[@]}" "$origin$avatar" | cmp - "$fixture/avatar.png"
echo "HTTPS, SPA, MCP discovery, login, S3 avatar, Web Push VAPID and persistence passed"
