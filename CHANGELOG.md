# Changelog

All notable changes to Unidone are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Instance administration:** Dedicated server administrator section with user management (activation, admin roles, password reset links, per-user S3 storage quotas), live settings (`REGISTRATION_MODE`, attachment upload limit, default storage quota), announcement banner, S3 storage overview with top consumers and manual cleanup sweep, DAU/WAU/MAU activity pulse, system health diagnostics, and an admin audit log.
- **Board column templates and batch setup:** Space-level reusable column templates, starter workflow presets, and batch column setup when creating or initializing projects and boards.
- **Expanded MCP server:**
  - Personal & workspace tools: `whoami`, `list_deadlines`, `search_space_tasks`, `bulk_edit_tasks`, `list_task_activity`, comment reactions, and column template management (`list_column_templates`, `manage_column_template`).
  - Service account (AI agent) management tools (`list_service_accounts`, `manage_service_account`) for human accounts.
  - Compact server admin tools (`admin_get_status`, `admin_list_users`, `admin_manage_user`, `admin_update_settings`, `admin_cleanup_storage`) exposed only to server administrator accounts.
- **Persistent web sessions:** Long-lived browser sessions using `Max-Age` cookies with configurable `SESSION_TTL_DAYS` (`1..365`, default `30`) and automatic sliding refresh past half their lifetime.
- **List view status switcher:** Inline status/column switcher directly in the task list view.

### Changed
- **Board column UX:** Clarified across board settings and empty-board onboarding that board columns define task statuses.

### Fixed
- **Admin UI responsiveness:** Fixed admin panel layout width and responsive breakpoints on narrow viewports.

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
