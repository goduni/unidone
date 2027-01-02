import { expect, test } from "bun:test";
import { join } from "node:path";
import { taskApi } from "./browser/task-api";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
const chrome =
  process.env.CHROME_BIN ?? Bun.which("google-chrome") ?? Bun.which("chromium");
for (const [scenario, name, expected] of [
  [
    "onboarding",
    "the welcome guide respects project access and runs its REST example only on request",
    "ok",
  ],
  [
    "deadline-details",
    "adding, changing and removing a deadline shows the transition once on home and inbox",
    "ok",
  ],
  [
    "overview-deadlines",
    "overview shows live task deadlines with mine/all toggle and clickable calendar days",
    "ok",
  ],
  [
    "overview-my-tasks",
    "overview shows assigned open tasks across projects with priority, project, sort, pagination and live SSE updates",
    "ok",
  ],
  [
    "push-device",
    "device opt-out survives lost responses and server configuration changes",
    "ok",
  ],
  [
    "board-drag",
    "dropping a card changes its column once and respects read access",
    "ok",
  ],
  [
    "quick-add",
    "kanban quick-add creates multiple tasks inline with Enter, handles Escape and full form handoff, and hides in read-only mode",
    "ok",
  ],
  [
    "avatar-crop",
    "uploading a photo preserves the chosen crop through the creation form",
    "ok",
  ],
  [
    "task-notifications",
    "task deletion, personal reminders and whole-task subscriptions require their own actions",
    "ok",
  ],
  [
    "list-sort",
    "task columns sort in both directions and board search composes with filters",
    "ok",
  ],
  [
    "board-url-filters",
    "board and list filters, search, sort and hideEmpty sync with URL across reloads and navigation",
    "ok",
  ],
  [
    "list-inline-edit",
    "task list rows edit priority, assignee and deadline inline and respect read access",
    "ok",
  ],
  [
    "space-actions",
    "space actions target the selected space and require consent to delete its contents",
    "ok",
  ],
  [
    "create-space",
    "space creation opens in place and the old directory leads to home",
    "ok",
  ],
  [
    "board-settings",
    "board settings show the columns loaded when opening the board",
    "ok",
  ],
  [
    "project-actions",
    "project deletion requires confirmation and separate consent for contents",
    "ok",
  ],
  [
    "linked-comment",
    "opening an old comment focuses its branch and preserves it after saving",
    "ok",
  ],
  [
    "comment-threads",
    "replies stay with their parent across pages in ascending order",
    "ok",
  ],
  [
    "named-keys",
    "issuing a key requires entering its name and confirming in the dialog",
    "ok",
  ],
  [
    "profile-email-sessions",
    "profile email editing handles validation, conflicts and clearing alongside active session revocation",
    "ok",
  ],
  [
    "project-switch",
    "a late response never replaces the selected project in the mounted reader",
    "current",
  ],
  [
    "edit-task",
    "editing an open task updates the project task resource and refreshes its title",
    "Новое название",
  ],
  [
    "task-details-perf",
    "task details, SSE reloads and parent selection never load all project tasks",
    "ok",
  ],
  [
    "comment-mention",
    "native comment suggestions replace the token at the caret and stay dismissed",
    "ok",
  ],
  [
    "sidebar-navigation",
    "sidebar navigation and browser history leave one current workspace header",
    "ok",
  ],
  [
    "space-directory",
    "the space menu switches between named projects and preserves bookmarked boards",
    "ok",
  ],
  [
    "workspace-search",
    "command search keeps up to fifty matches in the dialog and opens the chosen task",
    "ok",
  ],
  [
    "command-palette-and-hotkeys",
    "command palette navigates across projects, views and actions and board hotkeys respect editable fields and RU layout",
    "ok",
  ],
  [
    "attachment-drafts",
    "comment drafts preview locally before upload and task files upload in one step with cancel",
    "ok",
  ],
  [
    "task-files-parity",
    "task files support multi-upload, drag-and-drop, retry preserving upload_id, cancel and isolated Ctrl+V paste",
    "ok",
  ],
  [
    "people-picker",
    "the task form searches members with pictures, cancels, selects and resets the assignee",
    "ok",
  ],
  [
    "webhook-channels",
    "outgoing webhooks can be created, revealed once, tested, rotated, edited, and deleted without Telegram",
    "ok",
  ],
] as const)
  test.skipIf(!chrome)(
    name,
    async () => {
      const result = Promise.withResolvers<string>();
      const built = await Bun.build({
        entrypoints: [join(import.meta.dir, "browser", scenario + ".tsx")],
        target: "browser",
        define: { "process.env.NODE_ENV": '"production"' },
      });
      if (!built.success || !built.outputs[0])
        throw Error(built.logs.join("\n"));
      const assets = new Map(
        built.outputs.map((asset) => [asset.path.slice(1), asset]),
      );
      const stylesheet = assets.has("/" + scenario + ".css")
        ? '<link rel="stylesheet" href="/' + scenario + '.css">'
        : "";
      const respondToTask = taskApi();
      const createdSpaces: { id: string; name: string; role: string }[] = [];
      let spaceAttempts = 0;
      const server = Bun.serve({
        hostname: "127.0.0.1",
        port: 0,
        async fetch(r) {
          const path = new URL(r.url).pathname;
          if (path === "/test-avatar.gif")
            return new Response(
              Buffer.from(
                "R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==",
                "base64",
              ),
              { headers: { "Content-Type": "image/gif" } },
            );
          if (
            scenario === "sidebar-navigation" ||
            scenario === "onboarding" ||
            scenario === "deadline-details" ||
            scenario === "overview-deadlines" ||
            scenario === "overview-my-tasks" ||
            scenario === "task-notifications" ||
            scenario === "list-sort" ||
            scenario === "board-url-filters" ||
            scenario === "list-inline-edit" ||
            scenario === "space-actions" ||
            scenario === "create-space" ||
            scenario === "board-settings" ||
            scenario === "space-directory" ||
            scenario === "workspace-search"
          ) {
            if (path === "/api/auth/session")
              return Response.json({
                id: "u",
                name: "Анна",
                login: "anna",
                avatar_url: null,
              });
            if (
              scenario === "create-space" &&
              path === "/api/spaces" &&
              r.method === "POST"
            ) {
              const input = await r.json();
              if (input.name !== "Редакция")
                return Response.json(
                  { message: "Unexpected name" },
                  { status: 422 },
                );
              if (++spaceAttempts === 1)
                return Response.json(
                  { message: "Попробуйте ещё раз" },
                  { status: 503 },
                );
              const space = {
                id: createdSpaces.length ? "s" + createdSpaces.length : "s",
                name: input.name,
                avatar_url: null,
                role: "owner",
              };
              createdSpaces.push(space);
              return Response.json(space, { status: 201 });
            }
            const space = createdSpaces[0] ?? {
              id: "s",
              name: "Студия",
              avatar_url: null,
              role: "member",
            };
            if (path === "/api/spaces")
              return Response.json(
                scenario === "create-space"
                  ? createdSpaces
                  : scenario === "sidebar-navigation"
                    ? []
                    : [space],
              );
            if (path === "/api/spaces/s") return Response.json(space);
            const project = {
              id: "p",
              name: "Печать",
              key: "DS",
              role:
                scenario === "board-settings" ? "administrator" : "observer",
              description: null,
              archived_at: null,
              avatar_url: null,
            };
            const secondProject = {
              ...project,
              id: "q",
              name: "Книги",
              key: "BK",
            };
            const projectPath = path.startsWith("/api/spaces/s/projects/q")
              ? "/api/spaces/s/projects/q"
              : "/api/spaces/s/projects/p";
            if (path === "/api/spaces/s/projects")
              return Response.json(
                scenario === "create-space" ? [] : [project, secondProject],
              );
            if (path === projectPath)
              return Response.json(
                path.endsWith("/q") ? secondProject : project,
              );
            if (
              scenario === "workspace-search" &&
              path === projectPath + "/tasks"
            ) {
              const second = projectPath.endsWith("/q");
              return Response.json(
                Array.from({ length: second ? 1 : 51 }, (_, i) => ({
                  id: String(i + 1),
                  number: i + 1,
                  reference: (second ? "BK-" : "DS-") + (i + 1),
                  title: (second ? "Книга " : "Макет ") + (i + 1),
                  description: i < 50 ? "Верстка" : null,
                  board_id: "first",
                  column_id: "a",
                  position: i,
                  priority: "none",
                  label_ids: [],
                  is_complete: false,
                  assignee_id: null,
                  parent_id: null,
                  due_at: null,
                  comment_count: 0,
                })),
              );
            }
            if (
              path === "/api/spaces/s/members" ||
              path === "/api/spaces/s/projects/q/members" ||
              path === "/api/spaces/s/projects/q/tasks" ||
              path.endsWith("/labels")
            )
              return Response.json([]);
            if (path === "/api/events")
              return new Response("", {
                headers: { "Content-Type": "text/event-stream" },
              });
            if (
              path.endsWith("/boards/first/tasks") ||
              path.endsWith("/boards/second/tasks")
            )
              return Response.json([]);
            if (path === "/api/spaces/s/task-search") {
              const params = new URL(r.url).searchParams,
                needle = params.get("q")?.toLowerCase() ?? "";
              const rows = [project, secondProject]
                .filter(
                  (p) =>
                    !params.get("project") || p.id === params.get("project"),
                )
                .flatMap((p) =>
                  Array.from({ length: p.id === "p" ? 51 : 1 }, (_, i) => ({
                    project_id: p.id,
                    project_name: p.name,
                    id: String(i + 1),
                    reference: p.key + "-" + (i + 1),
                    title: (p.id === "p" ? "Макет " : "Книга ") + (i + 1),
                    description: i < 50 ? "Верстка" : "",
                  })),
                )
                .filter((t) =>
                  [t.title, t.reference, t.description].some((value) =>
                    value.toLowerCase().includes(needle),
                  ),
                );
              const offset = Number(params.get("offset") ?? 0);
              return Response.json(
                rows.slice(offset, offset + Number(params.get("limit") ?? 51)),
              );
            }
            const boards = ["first", "second"].map((id) => ({
              id,
              name: id,
              columns: [],
            }));
            if (path === projectPath + "/boards") return Response.json(boards);
            const board = boards.find(
              (b) => path === projectPath + "/boards/" + b.id,
            );
            if (board) return Response.json(board);
            if (path === "/api/task-deadlines")
              return Response.json({ tasks: [] });
            if (path === "/api/my-tasks")
              return Response.json({ tasks: [], has_more: false });
            if (path === "/api/task-reminders")
              return Response.json({ reminders: [] });
            if (path === "/api/notifications")
              return Response.json({
                notifications: [],
                unread_count: 0,
                read_through: 0,
                next_before: null,
              });
          }
          if (path.startsWith("/api/")) return respondToTask(r);
          const asset = assets.get(path);
          if (asset) return new Response(asset);
          if (path === "/result") {
            result.resolve(await r.text());
            return new Response(null, { status: 204 });
          }
          return new Response(
            "<!doctype html><head>" +
              stylesheet +
              '<script>localStorage.setItem("unidone_locale","ru");</script></head><body><script type="module" src="/' +
              scenario +
              '.js"></script></body>',
            { headers: { "Content-Type": "text/html" } },
          );
        },
      });
      const profile = await mkdtemp(join(tmpdir(), "unidone-browser-"));
      const child = Bun.spawn(
        [
          chrome!,
          "--headless",
          "--no-sandbox",
          "--disable-dev-shm-usage",
          "--lang=ru",
          "--user-data-dir=" + profile,
          server.url.href,
        ],
        { stdout: "ignore", stderr: "ignore" },
      );
      try {
        let timer: ReturnType<typeof setTimeout> | undefined;
        const timedOut = new Promise<never>((_, reject) => {
          timer = setTimeout(
            () => reject(Error("Browser did not finish")),
            20000,
          );
        });
        try {
          expect(await Promise.race([result.promise, timedOut])).toBe(expected);
        } finally {
          clearTimeout(timer);
        }
      } finally {
        child.kill();
        await child.exited;
        server.stop(true);
        await rm(profile, { recursive: true, force: true });
      }
    },
    30000,
  );
