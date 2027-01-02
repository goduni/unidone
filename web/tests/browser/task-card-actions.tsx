import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";
import type { Task } from "../../src/features/tasks/model";
import { setLocale } from "../../src/shared/i18n";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const apiPrefix = "/api" + project;

const boards = [
  {
    id: "b1",
    name: "Основная",
    columns: [
      { id: "c1", name: "План", is_complete: false, position: 0 },
      { id: "c2", name: "Работа", is_complete: false, position: 1 },
    ],
  },
  {
    id: "b2",
    name: "Релиз",
    columns: [
      { id: "c3", name: "Готово", is_complete: false, position: 0 },
      { id: "c4", name: "Выпущено", is_complete: true, position: 1 },
    ],
  },
];

const labels = [
  { id: "l1", project_id: "p", name: "UX", color: "purple" },
  { id: "l2", project_id: "p", name: "Релиз", color: "green" },
];

const people = [
  {
    user_id: "u1",
    name: "Александра",
    login: "alex",
    avatar_url: "/test-avatar.gif",
    is_active: true,
  },
  {
    user_id: "u2",
    name: "Бывший участник",
    login: "former",
    avatar_url: null,
    is_active: false,
  },
];

const tasks = new Map<string, Task>([
  [
    "1",
    {
      id: "1",
      title: "Сделать релиз",
      reference: "DS-1",
      number: 1,
      board_id: "b1",
      column_id: "c2",
      position: 0,
      priority: "high",
      label_ids: ["l1", "l2"],
      comment_count: 0,
      description: "## План\n- [ ] Проверить сборку\n- [x] Написать тесты",
      parent_id: "parent-1",
      assignee_id: "u1",
      due_at: "2027-02-01T10:00:00Z",
      is_complete: false,
    },
  ],
  [
    "parent-1",
    {
      id: "parent-1",
      title: "Эпик",
      reference: "DS-0",
      number: 0,
      board_id: "b1",
      column_id: "c1",
      position: 0,
      priority: "none",
      label_ids: [],
      comment_count: 0,
      description: null,
      parent_id: null,
      assignee_id: null,
      due_at: null,
      is_complete: false,
    },
  ],
  [
    "3",
    {
      id: "3",
      title: "Архивный исполнитель",
      reference: "DS-3",
      number: 3,
      board_id: "b1",
      column_id: "c1",
      position: 1,
      priority: "low",
      label_ids: ["l1"],
      comment_count: 0,
      description: "- [ ] Пункт",
      parent_id: null,
      assignee_id: "u2",
      due_at: null,
      is_complete: false,
    },
  ],
]);

const patches: Array<Record<string, unknown>> = [];
const creates: Array<Record<string, unknown>> = [];
const copiedValues: string[] = [];

Object.defineProperty(navigator, "clipboard", {
  configurable: true,
  value: {
    writeText: async (text: string) => {
      copiedValues.push(text);
    },
  },
});

const originalFetch = window.fetch.bind(window);
const browser: Window = window;
let nextId = 2;

browser.fetch = async (input, init) => {
  const url = String(input);
  if (!url.startsWith(apiPrefix)) return originalFetch(input, init);
  const path = url.slice(apiPrefix.length);
  const method = init?.method ?? "GET";

  if (method === "GET") {
    if (path === "/boards") return Response.json(boards);
    if (path === "/labels") return Response.json(labels);
    if (path === "/members") return Response.json(people);
    if (path === "/tasks") return Response.json([...tasks.values()]);
    const match = /^\/tasks\/([^/]+)(\/attachments|\/comments)?$/u.exec(path);
    if (match) {
      const taskId = match[1]!;
      const sub = match[2];
      if (sub === "/attachments") return Response.json([]);
      if (sub === "/comments")
        return Response.json({
          comments: [],
          next_cursor: null,
          permissions: { create: { allowed: true } },
        });
      const found = tasks.get(taskId);
      if (found) return Response.json(found);
    }
  }

  if (method === "PATCH") {
    const match = /^\/tasks\/([^/]+)$/u.exec(path);
    if (match) {
      const current = tasks.get(match[1]!);
      if (!current) return new Response(null, { status: 404 });
      const body = JSON.parse(String(init?.body ?? "{}")) as Record<
        string,
        unknown
      >;
      patches.push(body);
      if (typeof body.column_id === "string") {
        const destBoard = boards.find((board) =>
          board.columns.some((col) => col.id === body.column_id),
        );
        const destCol = destBoard?.columns.find(
          (col) => col.id === body.column_id,
        );
        if (!destBoard || !destCol) return new Response(null, { status: 422 });
        current.board_id = destBoard.id;
        current.column_id = destCol.id;
        current.is_complete = destCol.is_complete;
      }
      return new Response(null, { status: 204 });
    }
  }

  if (method === "POST" && path === "/tasks") {
    const body = JSON.parse(String(init?.body ?? "{}")) as Record<
      string,
      unknown
    >;
    creates.push(body);
    const id = String(nextId++);
    if (nextId === 3) nextId = 4;
    const destBoard = boards.find((board) => board.id === body.board_id);
    const destCol = destBoard?.columns.find((col) => col.id === body.column_id);
    const created: Task = {
      id,
      title: String(body.title),
      reference: "DS-" + id,
      number: Number(id),
      board_id: String(body.board_id),
      column_id: String(body.column_id),
      position: 10,
      priority: body.priority as Task["priority"],
      label_ids: Array.isArray(body.label_ids)
        ? (body.label_ids as string[])
        : [],
      comment_count: 0,
      description:
        typeof body.description === "string" ? body.description : null,
      parent_id: typeof body.parent_id === "string" ? body.parent_id : null,
      assignee_id:
        typeof body.assignee_id === "string" ? body.assignee_id : null,
      due_at: typeof body.due_at === "string" ? body.due_at : null,
      is_complete: destCol?.is_complete ?? false,
    };
    tasks.set(id, created);
    return Response.json(created, { status: 201 });
  }

  return Response.json(
    { message: "Unexpected " + method + " " + path },
    { status: 400 },
  );
};

async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );
  const opened: string[] = [];
  const render = (taskId: string, writable: boolean) =>
    root.render(
      <TaskDetails
        key={taskId}
        project={project}
        id={taskId}
        writable={writable}
        removed={() => {}}
        duplicated={(nextTaskId) => {
          opened.push(nextTaskId);
          render(nextTaskId, true);
        }}
      />,
    );

  // 1. Read-only mode: copy key & link work, duplicate & delete are hidden.
  render("1", false);
  const keyButton = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Скопировать ключ DS-1"]',
      ),
    "copy key button in RU",
  );
  if (
    document.querySelector('button[aria-label="Дублировать задачу"]') ||
    document.querySelector('button[aria-label="Удалить задачу"]')
  )
    throw Error("Write actions must be hidden in read-only mode");

  keyButton.click();
  await waitFor(
    () =>
      document.querySelector(".issue-copy-status")?.textContent ===
      "Скопировано",
    "RU copied key feedback",
  );
  if (copiedValues.at(-1) !== "DS-1")
    throw Error("Expected DS-1 copied, got " + copiedValues.at(-1));

  const copyLinkButton = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Копировать ссылку"]',
      ),
    "copy link button in RU",
  );
  copyLinkButton.click();
  await waitFor(
    () =>
      document.querySelector(".issue-copy-status")?.textContent ===
      "Ссылка скопирована",
    "RU copied link feedback",
  );
  const expectedUrl = location.origin + project + "/tasks/1";
  if (copiedValues.at(-1) !== expectedUrl)
    throw Error("Expected canonical URL copied, got " + copiedValues.at(-1));

  // 2. EN locale feedback & accessibility labels.
  setLocale("en");
  const enKeyButton = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Copy key DS-1"]',
      ),
    "copy key button in EN",
  );
  enKeyButton.click();
  await waitFor(
    () =>
      document.querySelector(".issue-copy-status")?.textContent === "Copied",
    "EN copied key feedback",
  );
  const enLinkButton = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Copy link"]',
      ),
    "copy link button in EN",
  );
  enLinkButton.click();
  await waitFor(
    () =>
      document.querySelector(".issue-copy-status")?.textContent ===
      "Link copied",
    "EN copied link feedback",
  );
  setLocale("ru");

  // 3. Writable mode: move task to a column on another board directly from properties.
  render("1", true);
  const statusInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'input[role="combobox"][aria-label="Статус"]',
      ),
    "status combobox",
  );
  if (statusInput.value !== "Работа")
    throw Error("Expected clean status caption, got " + statusInput.value);

  statusInput.click();
  const groups = await waitFor(() => {
    const nodes = [...document.querySelectorAll(".picker-group")].map((n) =>
      n.textContent?.trim(),
    );
    return nodes.length === 2 ? nodes : null;
  }, "board group headers");
  if (groups[0] !== "Основная · текущая" || groups[1] !== "Релиз")
    throw Error("Unexpected board groups: " + groups.join(", "));

  const targetOption = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLButtonElement>('[role="option"]')].find(
        (opt) => opt.getAttribute("aria-label") === "Релиз · Выпущено",
      ),
    "target board column option",
  );
  targetOption.click();

  await waitFor(() => {
    const link = document.querySelector<HTMLAnchorElement>(".issue-context a");
    return link?.getAttribute("href") === project + "/boards/b2?view=list"
      ? link
      : null;
  }, "updated board breadcrumb");
  if (patches.length !== 1 || patches[0]?.column_id !== "c4")
    throw Error("Expected PATCH to c4, got " + JSON.stringify(patches));
  await waitFor(() => statusInput.value === "Выпущено", "updated status value");

  // 4. Duplicate task preserves description (checklists), priority, labels, assignee, board/column & opens copy.
  const duplicateButton = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Дублировать задачу"]',
      ),
    "duplicate button in RU",
  );
  duplicateButton.click();
  await waitFor(() => opened[0] === "2", "opened duplicated task id");
  await waitFor(
    () =>
      document.querySelector("h1")?.getAttribute("aria-label") ===
      "Копия: Сделать релиз",
    "duplicated task heading",
  );
  const firstCreate = creates[0];
  if (
    !firstCreate ||
    firstCreate.title !== "Копия: Сделать релиз" ||
    firstCreate.description !==
      "## План\n- [ ] Проверить сборку\n- [x] Написать тесты" ||
    firstCreate.board_id !== "b2" ||
    firstCreate.column_id !== "c4" ||
    firstCreate.priority !== "high" ||
    JSON.stringify(firstCreate.label_ids) !== '["l1","l2"]' ||
    firstCreate.assignee_id !== "u1" ||
    firstCreate.due_at !== null ||
    firstCreate.parent_id !== "parent-1"
  )
    throw Error("Unexpected duplicate payload: " + JSON.stringify(firstCreate));

  // 5. Duplicating a task assigned to an inactive member drops the inactive assignee & respects EN title prefix.
  setLocale("en");
  render("3", true);
  const enDuplicate = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Duplicate task"]',
      ),
    "duplicate button in EN",
  );
  enDuplicate.click();
  await waitFor(() => opened.length === 2, "second duplicate opened");
  const secondCreate = creates[1];
  if (
    !secondCreate ||
    secondCreate.title !== "Copy of Архивный исполнитель" ||
    secondCreate.assignee_id !== null
  )
    throw Error(
      "Expected inactive assignee cleared and EN prefix, got " +
        JSON.stringify(secondCreate),
    );

  return "ok";
}

void check().then(
  (text) => fetch("/result", { method: "POST", body: text }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
