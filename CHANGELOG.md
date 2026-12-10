# Changelog

All notable changes to Unidone are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-10

Initial open-source release of Unidone under the MIT License.

### Added
- **Workspaces and access control:** Spaces, projects, four roles (`owner`, `administrator`, `member`, `observer`), member picker, and invite links scoped to spaces and starter projects (`REGISTRATION_MODE=invite|open|closed`).
- **Task management views:** Kanban board, table/list view, deadline calendar/timeline, drag-and-drop for cards and columns, inline column settings, bulk task editing, live updates over SSE, and `⌘K` / `Ctrl+K` quick search.
- **Rich task cards:** Markdown editor with shortcuts and interactive checklists, automatic clickable task reference chips (`WEB-42`), subtasks, private S3 file attachments and avatars, threaded comments with reactions and `@mentions`, and task activity history.
- **Built-in MCP & AI agents:** Streamable HTTP MCP server (`/mcp`) with OAuth 2.1 consent (including personal vs. AI agent account selection), dedicated service accounts (AI agents) with custom avatars, revocable Bearer tokens, and REST API (`/api`).
- **Notifications:** Unified inbox, personal reminders, browser Web Push / PWA (with persistent auto-generated VAPID keys and delivery test), and Telegram notification channels for DMs, group chats, forum topics, and channels.
- **Internationalization:** Full English and Russian (`en` / `ru`) support across the web UI, landing page, inbox summaries, Telegram bot, Web Push, and OAuth screens, with browser auto-detection and per-account persistence.
- **Self-hosted deployment:** Prebuilt Docker Compose stack (`PostgreSQL 19`, Rust API, React 19 + Caddy with automatic HTTPS), automatic migrations, and `/health` + `/ready` probes.

[Unreleased]: https://github.com/goduni/unidone/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/goduni/unidone/releases/tag/v0.1.0
