# Unidone

Unidone tracks tasks for solo founders and teams.

## Language

**Login**

A user's login is unique across the server. It accepts ASCII letters, digits, underscores (`_`), periods (`.`), and hyphens (`-`). Registration and sign-in use the same lowercase form, so `Dev.Ops-1_Test` is stored and looked up as `dev.ops-1_test`.

**Email address**

A user may omit their email address. A supplied address is unique across the server, including deactivated accounts. Addresses that differ only in letter case count as the same address.

**Deactivated user**

A user whose account is inactive across the platform. Past actions remain attributed to that user.

**Space**

A shared place for a team to organize its projects and manage membership. Different spaces can have the same name.

**Project**

A unit of work within a space, with its own tasks and boards. A new project starts with one initial board, optionally populated with starter columns.

**Board**

A section of a project that groups tasks. A task can appear on only one board at a time. Access to boards follows project membership and roles.

**Board column**

A stage of work named by a project administrator on a particular board. A new board starts with zero columns unless starter columns are supplied on creation.

**Column template**

A reusable ordered list of board column definitions (name and completion flag) saved at the space level so members can reuse workflow layouts across projects and boards. Space administrators and active project administrators can create templates; creators and space administrators can delete them.

**Task**

A unit of work in one project, identified within that project by a number. A task can have one assignee, the user responsible for doing the work, or be unassigned. Every task belongs to one column. A parent and its subtasks can occupy different boards within their project.

**Task key**

The project key followed by the task number, such as `WEB-42`. It identifies one task within a space.

**Task attachment**

A file attached to one task. Each attachment records who added it and has its own ID, so two files with the same display name can be managed independently. Attachments follow the task's project permissions.

**Task comment**

A message on a task, written by one project participant. It contains text, files, or both. The task owns its comments. Each comment owns its files and records its author even after project membership changes.

**Comment reaction**

An emoji toggle placed by a project member or administrator on a task comment. Each participant may toggle any non-whitespace emoji up to 32 characters once per comment; observers have read-only access.

**Task activity**

A chronological record of a task's creation and field or attachment changes, attributed to the actor who performed the change and scoped to the task.

**Notification**

A personal inbox item about a change relevant to its recipient or a reminder that has come due. Each recipient has their own read state.

**Personal reminder**

A user's request for an inbox notification at a chosen time. A standalone reminder has its own title and belongs to the account even without any space membership. A reminder linked to a task can use the task's current title and can come due after completion. Deleting the task or revoking project membership removes its pending linked reminders.

**Project membership**

A space member's participation in a specific project as an observer, member, or administrator. Viewing the project and its tasks requires membership in that project.

The creator is the first project administrator. Observers can read, members can also work on tasks, and administrators can also manage the project, its boards and their columns, and its participants. A space observer has read-only access to every project they belong to, including after a change of space role.

**Project key**

A stable code used to refer to a project's tasks, as in `WEB-42`. Input is trimmed and must contain 1–32 ASCII letters or digits, starting with a letter. Keys are stored in uppercase and are unique within their space, including archived projects.

**Space membership**

A user's participation in a specific space. Each membership has one role in that space: observer, member, administrator, or owner.

**Task status**

A task’s current column determines its status. Moving the task to another column on that board changes its status.

**Completion status**

A task status that the team designates as meaning work is complete in its project. Tasks whose current status is a completion status appear in the completed tasks filter.

**Space owner**

A space member who may grant or revoke administrator and owner roles and delete the space. The creator is the first owner. A space can have zero, one, or several active owners.

**OAuth connection**

A user's authorization for one MCP client to work in Unidone either under their own account or under an active service account they manage.
The connection is revocable independently of other connections and uses the selected account's current space and project permissions.

**Task priority**

An urgency level assigned to a task: `none`, `low`, `medium`, `high`, or `urgent`. New tasks default to `none`.

**Project label**

A reusable colored tag scoped to a single project, with a case-insensitively unique name within that project. Tasks can carry zero or more labels from their own project.

**Registration invite**

A secret single-use or multi-use code issued by a server administrator or space owner/administrator so new users can create accounts (required when `REGISTRATION_MODE=invite`, also honored when `REGISTRATION_MODE=open`). An invite may optionally bind to a space, a space role, and starter projects; space-bound invites also allow already registered users to join that space and its starter projects directly. On an empty database, the first registered account bypasses invite and closed restrictions and becomes a server administrator.

**Notification channel**

An external delivery destination (such as a Telegram private chat, group chat, forum topic, channel, or an outgoing HTTPS webhook signed with HMAC-SHA256) attached to either a user's personal inbox or a space/project team feed. Channels are connected either via short-lived one-time pairing codes or direct configuration, and delivered asynchronously through a provider-agnostic outbox with retries.

**Service account**

A non-human user account (`is_bot = true`, shown in the UI as an AI agent) created by a server administrator or space owner/administrator for automated integrations and MCP agents. A service account authenticates with API tokens (`ud_...`) or with OAuth connections explicitly approved for it by a human who manages it; it cannot sign in with a password or browser session, and cannot manage invites or other service accounts. Adding a service account to a space or project lets it work on tasks under its own identity so teammates receive normal notifications for its changes.

**Live event stream**

An authenticated Server-Sent Events stream (`GET /api/events`) that notifies connected browsers of task, project, space, and inbox updates visible to their current memberships.
