#!/bin/sh
set -eu

TEMPLATE="/srv/index.html.template"
TARGET="/srv/index.html"
HOST="${UNIDONE_HOST:-}"

case "$HOST" in
  ""|*[!A-Za-z0-9.:-]*)
    cp "$TEMPLATE" "$TARGET"
    ;;
  *)
    sed -e "s|property=\"og:url\" content=\"/\"|property=\"og:url\" content=\"https://${HOST}/\"|g" \
        -e "s|content=\"/og-preview.png\"|content=\"https://${HOST}/og-preview.png\"|g" \
        "$TEMPLATE" > "${TARGET}.tmp"
    mv "${TARGET}.tmp" "$TARGET"
    ;;
esac

exec caddy run --config /etc/caddy/Caddyfile --adapter caddyfile
