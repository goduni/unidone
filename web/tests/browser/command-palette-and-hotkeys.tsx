import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { navigate } from "../../src/app/navigation";
import { setLocale } from "../../src/shared/i18n";
import { waitFor } from "./wait-for";

const space = "/spaces/s";
const writableProject = space + "/projects/p";
const readonlyProject = space + "/projects/q";

const columns = [
  { id: "todo", name: "К выполнению", position: 0, is_complete: false },
  { id: "done", name: "Готово", position: 1, is_complete: true },
];
const pBoards = [
  { id: "first", name: "Основная", columns },
  { id: "sprint", name: "Спринт 2", columns },
];
const qBoards = [{ id: "books", name: "Каталог", columns }];

const originalFetch = window.fetch.bind(window);
const browser: Window = window;
browser.fetch = async (url, init) => {
  const href = String(url);
  if (href === "/api/auth/session") {
    return Response.json({
      id: "u",
      name: "Анна",
      login: "anna",
      avatar_url: null,
      is_admin: true,
    });
  }
  if (href === "/api/spaces") {
    return Response.json([
      { id: "s", name: "Студия", avatar_url: null, role: "owner" },
    ]);
  }
  if (href === "/api/spaces/s") {
    return Response.json({
      id: "s",
      name: "Студия",
      avatar_url: null,
      role: "owner",
    });
  }
  const p = {
    id: "p",
    name: "Печать",
    key: "DS",
    role: "administrator",
    description: null,
    archived_at: null,
    avatar_url: null,
  };
  const q = {
    id: "q",
    name: "Книги",
    key: "BK",
    role: "observer",
    description: null,
    archived_at: null,
    avatar_url: null,
  };
  if (href === "/api/spaces/s/projects") return Response.json([p, q]);
  if (href === "/api" + writableProject) return Response.json(p);
  if (href === "/api" + readonlyProject) return Response.json(q);
  if (href === "/api" + writableProject + "/boards")
    return Response.json(pBoards);
  if (href === "/api" + readonlyProject + "/boards")
    return Response.json(qBoards);
  for (const board of pBoards) {
    if (href === "/api" + writableProject + "/boards/" + board.id)
      return Response.json(board);
    if (
      href.startsWith(
        "/api" + writableProject + "/boards/" + board.id + "/tasks",
      )
    )
      return Response.json([
        {
          id: "t1",
          number: 1,
          reference: "DS-1",
          title: "Подготовить макет",
          description: null,
          board_id: board.id,
          column_id: "todo",
          position: 0,
          priority: "medium",
          label_ids: [],
          is_complete: false,
          assignee_id: null,
          parent_id: null,
          due_at: null,
          comment_count: 0,
          child_count: 0,
          cover_id: null,
          cover_name: null,
        },
      ]);
  }
  if (href === "/api" + readonlyProject + "/boards/books")
    return Response.json(qBoards[0]);
  if (href.startsWith("/api" + readonlyProject + "/boards/books/tasks"))
    return Response.json([]);
  if (href.startsWith("/api/spaces/s/task-search")) {
    const qParam =
      new URL(href, location.href).searchParams.get("q")?.toLowerCase() ?? "";
    const list = [
      {
        project_id: "p",
        project_name: "Печать",
        id: "t1",
        reference: "DS-1",
        title: "Подготовить макет",
        description: "",
      },
    ].filter((t) =>
      [t.title, t.reference].some((v) => v.toLowerCase().includes(qParam)),
    );
    return Response.json(list);
  }
  if (href === "/api/admin/overview") {
    return Response.json({
      counts: { users: 1, active_users: 1, spaces: 1, projects: 2, tasks: 1 },
      registration: {
        mode: "open",
        signup_enabled: true,
        invite_required: false,
      },
      announcement: null,
    });
  }
  if (href === "/api/admin/announcement") return Response.json(null);
  if (href === "/api/account/tokens") return Response.json([]);
  if (href === "/api/account/bots") return Response.json([]);
  if (href === "/api/account/channels") return Response.json([]);
  if (href === "/api/account/invites") return Response.json([]);
  if (href === "/api/account/push-subscriptions")
    return Response.json({ configured: false, public_key: null, devices: [] });
  if (
    href.endsWith("/members") ||
    href.endsWith("/labels") ||
    href.endsWith("/tasks")
  )
    return Response.json([]);
  if (href === "/api/events")
    return new Response("", {
      headers: { "Content-Type": "text/event-stream" },
    });
  if (href === "/api/task-deadlines") return Response.json({ tasks: [] });
  if (href === "/api/task-reminders") return Response.json({ reminders: [] });
  if (href === "/api/notifications")
    return Response.json({
      notifications: [],
      unread_count: 0,
      read_through: 0,
      next_before: null,
    });
  return originalFetch(url, init);
};

function key(
  target: EventTarget,
  name: string,
  modifiers: KeyboardEventInit = {},
) {
  target.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: name,
      bubbles: true,
      cancelable: true,
      ...modifiers,
    }),
  );
}

function input(field: HTMLInputElement, text: string) {
  Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )!.set!.call(field, text);
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

function options() {
  return [
    ...document.querySelectorAll<HTMLElement>('dialog[open] [role="option"]'),
  ];
}

async function openPalette(useRussianKey = false) {
  key(
    window,
    useRussianKey ? "л" : "k",
    useRussianKey
      ? { ctrlKey: true, code: "KeyK" }
      : { metaKey: true, code: "KeyK" },
  );
  return waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'dialog[open][data-layout="search"] input[role="combobox"]',
      ),
    "Command palette did not open",
  );
}

async function check() {
  history.replaceState(null, "", writableProject + "/boards/first?view=list");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  await waitFor(
    () => document.querySelector(".task-list"),
    "Missing list view",
  );

  // 1. Open palette via Russian Ctrl+л and check combobox + sections + arrow nav across sections
  let field = await openPalette(true);
  await waitFor(
    () =>
      options().some((el) => el.textContent?.includes("Создать задачу")) &&
      options().some((el) => el.textContent?.includes("Входящие")) &&
      options().some((el) => el.textContent?.includes("Администрирование")) &&
      options().some((el) => el.textContent?.includes("Спринт 2")) &&
      options().some((el) => el.textContent?.includes("Подготовить макет")),
    "Missing expected palette sections",
  );
  const initialActive = field.getAttribute("aria-activedescendant");
  if (!initialActive || !document.getElementById(initialActive)) {
    throw Error("Missing initial aria-activedescendant");
  }
  const count = options().length;
  for (let i = 0; i < count - 1; i += 1) {
    key(field, "ArrowDown");
  }
  await waitFor(() => {
    const opts = options();
    const last = opts[opts.length - 1];
    return (
      last?.getAttribute("aria-selected") === "true" &&
      field.getAttribute("aria-activedescendant") === last.id
    );
  }, "ArrowDown did not reach last option across sections");
  key(field, "ArrowUp");
  await waitFor(() => {
    const opts = options();
    const prev = opts[opts.length - 2];
    return (
      prev?.getAttribute("aria-selected") === "true" &&
      field.getAttribute("aria-activedescendant") === prev.id
    );
  }, "ArrowUp did not move back across sections");

  // 2. Toggle theme from palette and verify Topbar icon syncs
  input(field, "темная");
  await waitFor(
    () =>
      options().length === 1 &&
      options()[0]!.textContent?.includes("Тёмная тема"),
    "Theme action did not match RU query without yo",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      !document.querySelector("dialog[open]") &&
      document.documentElement.dataset.theme === "dark" &&
      Boolean(document.querySelector('button[aria-label="Светлая тема"]')),
    "Theme toggle did not apply or sync topbar",
  );

  // 3. Switch view from list -> board via EN query in palette
  field = await openPalette();
  input(field, "view board");
  await waitFor(
    () =>
      options().length >= 1 &&
      options()[0]!.textContent?.includes("Вид: Доска"),
    "View switch did not match EN query",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      new URL(location.href).searchParams.get("view") === "board" &&
      Boolean(document.querySelector(".kanban")),
    "View switch to board failed",
  );

  // 4. Jump to another board by name in palette
  field = await openPalette();
  input(field, "спринт");
  await waitFor(
    () =>
      options().length >= 1 && options()[0]!.textContent?.includes("Спринт 2"),
    "Board did not appear in palette search",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      location.pathname === writableProject + "/boards/sprint" &&
      new URL(location.href).searchParams.get("view") === "board",
    "Failed to jump to board",
  );

  // 5. Open Create Task from palette
  field = await openPalette();
  input(field, "создать задачу");
  await waitFor(
    () =>
      options().length === 1 &&
      options()[0]!.textContent?.includes("Создать задачу"),
    "Create task action missing",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      document.querySelector('dialog[open][data-layout="editor"] h2')
        ?.textContent === "Новая задача",
    "Create task action did not open editor",
  );
  // While dialog is open, pressing c / ? / / must NOT replace the dialog
  key(window, "?", { code: "Slash", shiftKey: true });
  key(window, "/", { code: "Slash" });
  if (
    document.querySelector("dialog[open] h2")?.textContent !== "Новая задача"
  ) {
    throw Error("Board shortcut fired while modal was open");
  }
  // Typing c / / / ? inside textarea in editor must NOT trigger shortcuts
  const desc = await waitFor(
    () => document.querySelector<HTMLTextAreaElement>("dialog[open] textarea"),
    "Missing description textarea",
  );
  desc.focus();
  key(desc, "?", { code: "Slash", shiftKey: true });
  key(desc, "/", { code: "Slash" });
  if (
    document.querySelector("dialog[open] h2")?.textContent !== "Новая задача"
  ) {
    throw Error("Board shortcut fired inside textarea");
  }
  document
    .querySelector<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )!
    .click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Create dialog did not close",
  );

  // 6. Test board hotkeys: c (EN and RU), / (EN and RU), ? (EN and RU + EN locale)
  key(window, "c", { code: "KeyC" });
  await waitFor(
    () =>
      document.querySelector('dialog[open][data-layout="editor"] h2')
        ?.textContent === "Новая задача",
    "c shortcut did not open create task dialog",
  );
  document
    .querySelector<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )!
    .click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Dialog did not close",
  );

  key(window, "с", { code: "KeyC" });
  await waitFor(
    () =>
      document.querySelector('dialog[open][data-layout="editor"] h2')
        ?.textContent === "Новая задача",
    "Russian с shortcut did not open create task dialog",
  );
  document
    .querySelector<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )!
    .click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Dialog did not close",
  );

  // Test `/` focuses board filter search input
  key(window, "/", { code: "Slash" });
  const filterSearch = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'dialog[open] input[type="search"]',
      ),
    "/ shortcut did not open board filter dialog",
  );
  if (document.activeElement !== filterSearch) {
    throw Error("/ shortcut did not focus board filter input");
  }
  // Typing c / ? inside filter input must not trigger shortcuts
  key(filterSearch, "c", { code: "KeyC" });
  key(filterSearch, "?", { code: "Slash", shiftKey: true });
  if (document.querySelector("dialog[open] h2")?.textContent !== "Фильтры") {
    throw Error("Shortcut fired inside filter search input");
  }
  document
    .querySelector<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )!
    .click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Filter dialog did not close",
  );

  // Test Russian physical Slash key (produces ".") opens filter dialog too
  key(window, ".", { code: "Slash" });
  await waitFor(
    () =>
      document.querySelector("dialog[open] h2")?.textContent === "Фильтры" &&
      document.activeElement ===
        document.querySelector('dialog[open] input[type="search"]'),
    "Russian physical Slash shortcut did not focus filter input",
  );
  document
    .querySelector<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )!
    .click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Filter dialog did not close",
  );

  // Test contenteditable suppression
  const editable = document.createElement("div");
  editable.contentEditable = "true";
  editable.tabIndex = 0;
  document.body.appendChild(editable);
  editable.focus();
  key(editable, "c", { code: "KeyC" });
  key(editable, "/", { code: "Slash" });
  key(editable, "?", { code: "Slash", shiftKey: true });
  if (document.querySelector("dialog[open]")) {
    throw Error("Shortcut fired inside contenteditable");
  }
  editable.remove();

  // Test `?` opens shortcuts help in RU (via Russian physical Shift+Slash producing ",") and EN
  key(window, ",", { code: "Slash", shiftKey: true });
  await waitFor(
    () =>
      document.querySelector("dialog[open] h2")?.textContent ===
        "Горячие клавиши" &&
      Boolean(document.querySelector(".shortcuts-dialog")),
    "? shortcut did not open shortcuts help in RU",
  );
  setLocale("en");
  await waitFor(
    () =>
      document.querySelector("dialog[open] h2")?.textContent ===
      "Keyboard shortcuts",
    "Shortcuts help did not localize to EN",
  );
  setLocale("ru");
  const closeShortcuts = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'dialog[open] button[aria-label="Закрыть"]',
      ),
    "Shortcuts close button did not return to RU",
  );
  closeShortcuts.click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Shortcuts dialog did not close",
  );

  // 7. Navigate to Inbox, Profile/Connections, Admin, and readonly project via ⌘K
  field = await openPalette();
  input(field, "inbox");
  await waitFor(
    () =>
      options().length === 1 && options()[0]!.textContent?.includes("Входящие"),
    "Inbox not matched by EN query",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      location.pathname === "/inbox" && !document.querySelector("dialog[open]"),
    "Failed to navigate to /inbox",
  );

  field = await openPalette();
  input(field, "профиль");
  await waitFor(
    () =>
      options().length === 1 &&
      options()[0]!.textContent?.includes("Профиль и подключения"),
    "Profile not matched",
  );
  key(field, "Enter");
  await waitFor(
    () => location.pathname === "/account/connections",
    "Failed to navigate to /account/connections",
  );

  field = await openPalette();
  input(field, "admin");
  await waitFor(
    () =>
      options().length === 1 &&
      options()[0]!.textContent?.includes("Администрирование"),
    "Admin not matched for admin user",
  );
  key(field, "Enter");
  await waitFor(
    () => location.pathname === "/admin",
    "Failed to navigate to /admin",
  );

  // 8. Jump to read-only project ("Книги") and verify Create Task is hidden in ⌘K and `c` is disabled
  field = await openPalette();
  input(field, "книги");
  await waitFor(
    () => options().length >= 1 && options()[0]!.textContent?.includes("Книги"),
    "Project Книги not matched",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      location.pathname === readonlyProject + "/boards/books" &&
      Boolean(document.querySelector(".task-list")),
    "Failed to jump to project Книги",
  );
  key(window, "c", { code: "KeyC" });
  if (document.querySelector("dialog[open]")) {
    throw Error("c shortcut opened create dialog on read-only project");
  }
  field = await openPalette();
  input(field, "создать задачу");
  await waitFor(
    () => options().length === 0,
    "Create task action should be hidden on read-only project",
  );
  navigate(writableProject + "/boards/first?view=list");
  return "ok";
}

void check().then(
  (body) => originalFetch("/result", { method: "POST", body }),
  (error: unknown) =>
    originalFetch("/result", { method: "POST", body: String(error) }),
);
