# Security Policy

## Supported Versions

Security fixes are applied to `main` (currently `0.1.x`) and published as updated container images (`ghcr.io/goduni/unidone-api:latest`, `ghcr.io/goduni/unidone-web:latest`) and tagged releases.

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

Instead, report them privately using GitHub Private Vulnerability Reporting:

- https://github.com/goduni/unidone/security/advisories/new

Please include as much of the following as you can:

- Affected component (API, Web UI, OAuth/MCP, Web Push, Telegram channel, Docker/Caddy config)
- Steps to reproduce or a minimal proof of concept
- Expected vs. actual behavior and potential impact

### What to Expect

- **Acknowledgement:** within 72 hours.
- **Triage & fix plan:** once reproduced, we will work on a patch and coordinate disclosure timing with you.
- **Credit:** reporters are credited in the advisory and changelog unless they prefer to remain anonymous.

## Scope

In scope: authentication and session handling, OAuth 2.1 / MCP authorization, multi-tenant access controls, S3 upload/download handling, XSS/CSRF/SSRF, Telegram/Web Push delivery, and default deployment configurations (`compose.yaml`, `deploy/Caddyfile`).
