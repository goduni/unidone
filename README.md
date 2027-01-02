<div align="center">

  <a href="https://github.com/goduni/unidone">
    <img src="assets/logo.svg" alt="Unidone logo" width="76" height="76" />
  </a>

  <h1>Unidone</h1>

  <p><strong>Self-hosted task tracker for personal workflows, product teams, and AI assistants.</strong></p>

  <p>
    <a href="https://github.com/goduni/unidone/actions/workflows/check.yml"><img src="https://github.com/goduni/unidone/actions/workflows/check.yml/badge.svg" alt="CI" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-5b4acb?style=flat-square" alt="License: MIT" /></a>
    <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20React%2019-18181b?style=flat-square" alt="Rust + React 19" />
    <img src="https://img.shields.io/badge/MCP-Built--in-5b4acb?style=flat-square" alt="MCP Built-in" />
    <a href="https://github.com/goduni/unidone/pkgs/container/unidone-api"><img src="https://img.shields.io/badge/Docker-GHCR-0db7ed?style=flat-square&logo=docker&logoColor=white" alt="Docker GHCR" /></a>
  </p>

  <p>
    <a href="#quick-start">Quick Start</a> &middot;
    <a href="#features">Features</a> &middot;
    <a href="#work-with-ai-assistants-mcp">AI &amp; MCP</a> &middot;
    <a href="#built-with">Built With</a> &middot;
    <a href="CHANGELOG.md">Changelog</a> &middot;
    <strong>English</strong> / <a href="README.ru.md">Русский</a>
  </p>

  <br />

  <a href="assets/board-preview.webp">
    <img src="assets/board-preview.webp" alt="Unidone Kanban board showing tasks across workflow columns" width="100%" />
  </a>

</div>

---

## Why Unidone

Most task trackers force a trade-off between heavyweight suites that need a dozen containers to self-host and cloud SaaS tools that hold your tasks and discussions on someone else's servers. Unidone puts personal work, team boards, and AI agents into one fast app you own end to end.

| | What you get with Unidone |
| --- | --- |
| **True MIT, no paywalls** | Every feature is open-source under the [MIT License](LICENSE) — no Pro tier, no seat limits, no AGPL surprises. |
| **Lightweight 3-container stack** | Prebuilt `linux/amd64` and `linux/arm64` Docker images: PostgreSQL 19, a compiled Rust API, and a React 19 + Caddy web container with automatic HTTPS. No Redis, RabbitMQ, or Elasticsearch. |
| **Native MCP for AI agents** | Connect Claude, Codex, Cursor, or ChatGPT directly to your boards via OAuth 2.1 or named Bearer tokens — under your own account or dedicated team AI agent accounts. |
| **Built-in notifications & i18n** | Unified inbox, personal reminders, browser Web Push / PWA, Telegram notifications, and full English + Russian support out of the box. |

## Features

| Area | What's in the box |
| --- | --- |
| **Views & Workflow** | Switch instantly between **Kanban board**, **sortable list**, and **deadline calendar**. Drag cards and columns, run **bulk edits** (status, priority, due date, assignee), and jump anywhere with `⌘K` / `Ctrl+K` by task key (`WEB-42`), title, or description. Real-time updates arrive over SSE. |
| **Focused Task Cards** | Markdown editor with keyboard shortcuts and interactive checklists, automatic clickable task reference chips (`WEB-42`), subtasks, private S3 file attachments, threaded comments with reactions and `@mentions`, and full activity history. |
| **AI Assistants (MCP)** | Built-in Streamable HTTP MCP server (`/mcp`) with OAuth 2.1 and revocable Bearer tokens. Supports both personal workflows under your account and dedicated **AI agent service accounts** with custom avatars, project-level access, and full audit trail. |
| **Notifications** | Unified inbox for assignments, mentions, replies, and deadlines. Pair it with personal reminders, browser **Web Push / PWA** (VAPID keys auto-generated in PostgreSQL, with a built-in test button), and **Telegram** channels for DMs, group chats, forum topics, and channels. |
| **Access Control** | Four roles (`owner`, `administrator`, `member`, `observer`), isolated spaces and projects, targeted invites scoped to a space and starter projects, and invite-only registration by default (`REGISTRATION_MODE=invite`). |
| **English & Russian** | Auto-detects browser language, switches live on any screen, and syncs per account across UI copy, inbox summaries, Telegram bot messages, Web Push, and OAuth pages. |

## Work with AI Assistants (MCP)

Open **Connect AI assistant** from the overview or your profile and choose your client (**Claude**, **Codex**, **Cursor**, or **ChatGPT**): Unidone generates a ready-to-paste config.

- **Personal tasks alongside your agent:** Connect an assistant under your own account, ask *"What's on my plate today?"*, and work through your list together — it reads tasks and deadlines, creates cards, moves statuses, leaves notes, and closes completed work.
- **Scoped team AI agents:** Create dedicated service accounts for bots and coding agents with their own avatars and access limited to specific projects. Every change they make shows up in task history and your inbox just like a teammate's.

### Endpoints

| Endpoint | Purpose |
| --- | --- |
| `https://<your-domain>/mcp` | Streamable HTTP MCP server (OAuth 2.1 or named Bearer token) |
| `https://<your-domain>/api` | REST API (session cookies) |
| `GET /health` · `GET /ready` | Liveness and PostgreSQL readiness probes |

## Quick Start

Requires a `linux/amd64` or `linux/arm64` server with **Docker** and **Compose v2**, open ports `80` and `443`, and a private S3 bucket for attachments and avatars (Cloudflare R2, AWS S3, MinIO, or any S3-compatible store).

### 1. Download Compose files and generate database passwords

```sh
mkdir -p unidone && cd unidone
curl -fsSLO https://raw.githubusercontent.com/goduni/unidone/main/compose.yaml
umask 077
curl -fsSL https://raw.githubusercontent.com/goduni/unidone/main/.env.compose.example \
  | sed "s/^POSTGRES_PASSWORD=$/POSTGRES_PASSWORD=$(openssl rand -hex 32)/; s/^UNIDONE_DB_PASSWORD=$/UNIDONE_DB_PASSWORD=$(openssl rand -hex 32)/" \
  > .env
```

### 2. Configure your domain and S3 bucket in `.env`

| Variable | What to set |
| --- | --- |
| `UNIDONE_HOST` | Public hostname without `https://`, e.g. `tasks.example.org` (keep `localhost` for local testing) |
| `AWS_BUCKET`, `AWS_REGION` | Private S3 bucket name and region (required on startup) |
| `AWS_ENDPOINT_URL_S3` | HTTPS endpoint for Cloudflare R2, MinIO, etc.; leave commented out for AWS S3 |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | Bucket credentials (leave empty if using an IAM instance role) |
| `TELEGRAM_BOT_TOKEN` | Optional: bot token from `@BotFather` for Telegram notifications |
| `REGISTRATION_MODE` | `invite` (default), `open`, or `closed` |

In your bucket CORS rules, allow your domain origin, `GET` and `PUT` methods, and signed request headers.

### 3. Start Unidone

```sh
docker compose up -d --wait
```

Database migrations run automatically on startup. Open your domain (or `https://localhost`) and register — the first account on an empty database automatically becomes server admin.

> [!TIP]
> **Behind an existing reverse proxy?** The bundled [deploy/Caddyfile](deploy/Caddyfile) automatically provisions TLS on ports `80` and `443`. If Nginx, Traefik, or another Caddy already terminates TLS in front of Unidone, mount your own HTTP Caddyfile at `/etc/caddy/Caddyfile` and proxy `/api/events` and `/mcp` without response buffering (`flush_interval -1`).

### Upgrading

```sh
docker compose exec -T db pg_dump -U postgres -d unidone -Fc > unidone.dump
docker compose pull && docker compose up -d --wait
```

<details>
<summary>Advanced: local HTTPS and building from source</summary>

- **Local HTTPS.** With `UNIDONE_HOST=localhost`, Caddy issues a local certificate. Copy the root CA via `docker compose cp web:/data/caddy/pki/authorities/local/root.crt ./unidone-local-ca.crt` and trust it on your machine.
- **Building from source.** From the repository root, run `docker compose -f compose.yaml -f compose.build.yaml up -d --build --wait`.

</details>

## Built With

<p>
  <img src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Axum-18181b?style=flat-square" alt="Axum" />
  <img src="https://img.shields.io/badge/PostgreSQL%2019-4169E1?style=flat-square&logo=postgresql&logoColor=white" alt="PostgreSQL 19" />
  <img src="https://img.shields.io/badge/React%2019-20232a?style=flat-square&logo=react&logoColor=61dafb" alt="React 19" />
  <img src="https://img.shields.io/badge/TypeScript-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="TypeScript" />
  <img src="https://img.shields.io/badge/Caddy-1F88C0?style=flat-square&logo=caddy&logoColor=white" alt="Caddy" />
  <img src="https://img.shields.io/badge/MCP-5b4acb?style=flat-square" alt="Model Context Protocol" />
</p>

All application rules live in Rust (`Axum` + `SQLx`), while PostgreSQL holds tables, indexes, and integrity constraints. Domain terms are defined in [GLOSSARY.md](GLOSSARY.md).

<details>
<summary>Local development without Docker and test suite</summary>

Requires **rustup** (Rust 1.100.1), CMake, **just**, **Bun 1.4.5**, **Node.js 26.14.0**, **OpenSSL**, **PostgreSQL 19**, and a private S3 bucket. See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

```sh
cargo install --locked sqlx-cli@0.9.1 --no-default-features --features postgres,rustls
cp -n .env.example .env
# Fill DATABASE_URL, AWS_*, and MCP_PUBLIC_HOST=localhost:5173
createdb unidone
sqlx migrate run
cargo run --locked
# In a second terminal: just web-dev (opens at https://localhost:5173)
```

Checks and integration tests:

```sh
just tools        # pinned Cargo tools (Graphviz is required for just check)
just check        # Rust: formatting, Clippy, unit tests, docs, module graph, audit + licenses
just web-check    # Web: formatting, TypeScript, Oxlint, module boundaries, tests, production build

# Integration tests (requires a dedicated AUTH_TEST_DATABASE_URL and empty S3 bucket)
sqlx migrate run --database-url "$AUTH_TEST_DATABASE_URL"
cargo nextest run --locked --workspace --all-features --run-ignored ignored-only --test-threads 2
```

Release archives (`unidone-linux-x86_64.tar.gz`, `unidone-linux-arm64.tar.gz`, `unidone-web.tar.gz`, `SHA256SUMS`) are built on `v*` tags and served behind one HTTPS origin (`/health`, `/ready`, `/api`, `/mcp`, `/oauth`, `/.well-known` to Rust; everything else to `index.html`).

</details>

## Security, Contributing, and License

- Report security vulnerabilities privately via [SECURITY.md](SECURITY.md).
- File bugs and feature requests in [GitHub Issues](https://github.com/goduni/unidone/issues); see [CONTRIBUTING.md](CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for guidelines.
- Released under the [MIT License](LICENSE).
