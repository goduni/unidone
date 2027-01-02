import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { instant } from "../../src/shared/date";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const roProject = "/spaces/s/projects/ro";
const boardPath = project + "/boards/first";
const roBoardPath = roProject + "/boards/first";

const board = {
  id: "first",
  name: "План",
  columns: [
    { id: "open", name: "В работе", position: 0, is_complete: false },
    { id: "done", name: "Готово", position: 1, is_complete: true },
  ],
};

const people = [
  {
    user_id: "u1",
    name: "Яна",
    login: "yana",
    avatar_url: null,
    is_active: true,
    is_bot: false,
  },
  {
    user_id: "u2",
    name: "Агент",
    login: "bot",
    avatar_url: null,
    is_active: true,
    is_bot: true,
  },
  {
    user_id: "u3",
    name: "Старый",
    login: "old",
    avatar_url: null,
    is_active: false,
    is_bot: false,
  },
];

type MockTask = {
  id: string;
  number: number;
  reference: string;
  title: string;
  description: string | null;
  board_id: string;
  column_id: string;
  position: number;
  priority: "none" | "low" | "medium" | "high" | "urgent";
  label_ids: string[];
  parent_id: string | null;
  assignee_id: string | null;
  due_at: string | null;
  is_complete: boolean;
  comment_count: number;
  child_count: number;
  completed_child_count: number;
  cover_id: string | null;
  cover_name: string | null;
};

const tasks: MockTask[] = [
  {
    id: "1",
    number: 1,
    reference: "DS-1",
    title: "Первая задача",
    description: null,
    board_id: "first",
    column_id: "open",
    position: 0,
    priority: "none",
    label_ids: [],
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    comment_count: 0,
    child_count: 0,
    completed_child_count: 0,
    cover_id: null,
    cover_name: null,
  },
];

const patches: Record<string, unknown>[] = [];
let failNextPatch = true;

function assertPatchCount(expected: number) {
  if (patches.length !== expected) {
    throw Error(
      "expected " + expected + " patches, got " + JSON.stringify(patches),
    );
  }
}

const writableProject = {
  id: "p",
  name: "Печать",
  key: "DS",
  role: "member",
  description: null,
  archived_at: null,
  avatar_url: null,
};

const observerProject = {
  id: "ro",
  name: "Только чтение",
  key: "RO",
  role: "observer",
  description: null,
  archived_at: null,
  avatar_url: null,
};

const original = window.fetch.bind(window);
const browser: Window = window;
browser.fetch = async (url, init) => {
  const path = new URL(String(url), location.href).pathname;
  if (path === "/api/spaces/s/projects")
    return Response.json([writableProject, observerProject]);
  if (path === "/api" + project) return Response.json(writableProject);
  if (path === "/api" + roProject) return Response.json(observerProject);
  if (
    path === "/api" + project + "/tasks/1" &&
    init?.method?.toUpperCase() === "PATCH"
  ) {
    const body = JSON.parse(String(init.body)) as Record<string, unknown>;
    if (failNextPatch) {
      failNextPatch = false;
      return Response.json(
        { message: "Сервис временно недоступен" },
        { status: 503 },
      );
    }
    patches.push(body);
    const task = tasks[0]!;
    if ("priority" in body)
      task.priority = body.priority as MockTask["priority"];
    if ("assignee_id" in body)
      task.assignee_id = body.assignee_id as string | null;
    if ("due_at" in body) task.due_at = body.due_at as string | null;
    if ("column_id" in body) {
      task.column_id = body.column_id as string;
      task.is_complete = body.column_id === "done";
    }
    return Response.json(task);
  }
  if (
    path === "/api" + boardPath + "/tasks" ||
    path === "/api" + roBoardPath + "/tasks"
  )
    return Response.json(tasks);
  if (
    path === "/api" + project + "/members" ||
    path === "/api" + roProject + "/members"
  )
    return Response.json(people);
  if (
    path === "/api" + project + "/labels" ||
    path === "/api" + roProject + "/labels"
  )
    return Response.json([]);
  if (
    path === "/api" + project + "/boards" ||
    path === "/api" + roProject + "/boards"
  )
    return Response.json([board]);
  if (path === "/api" + boardPath || path === "/api" + roBoardPath)
    return Response.json(board);
  return original(url, init);
};

async function check() {
  history.replaceState(null, "", boardPath + "?view=list");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );

  // 1. Priority inline edit with transient failure recovery
  const priorityBtn = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        '.task-priority button.row-cell-trigger[aria-label^="Приоритет задачи DS-1"]',
      ),
    "missing priority trigger",
  );
  priorityBtn.click();
  const urgentOption = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          '.row-editor-menu [role="option"]',
        ),
      ].find((el) => el.textContent?.includes("Срочный")),
    "missing urgent priority option",
  );
  urgentOption.click();
  await waitFor(
    () =>
      document
        .querySelector('.row-editor-menu [role="alert"]')
        ?.textContent?.includes("Сервис временно недоступен"),
    "missing inline error in priority popover",
  );
  urgentOption.click();
  await waitFor(
    () =>
      !document.querySelector(".row-editor-menu") &&
      document
        .querySelector(".task-priority .priority-badge")
        ?.textContent?.trim() === "Срочный",
    "priority badge did not update",
  );
  await waitFor(
    () =>
      document.activeElement ===
      document.querySelector(".task-priority button.row-cell-trigger"),
    "focus did not return to priority trigger after save",
  );
  assertPatchCount(1);
  if (patches[0]?.priority !== "urgent")
    throw Error("unexpected priority patch: " + JSON.stringify(patches));

  // Focusing another cell closes the open popover (never two popovers at once)
  document
    .querySelector<HTMLButtonElement>(".task-priority button.row-cell-trigger")!
    .click();
  await waitFor(
    () => document.querySelector(".row-editor-menu"),
    "priority menu did not reopen",
  );
  document
    .querySelector<HTMLButtonElement>(".row-person button.row-cell-trigger")!
    .focus();
  await waitFor(
    () => !document.querySelector(".row-editor-menu"),
    "focusing another cell did not close open priority menu",
  );

  // Selecting the already active priority should close without a network call
  document
    .querySelector<HTMLButtonElement>(".task-priority button.row-cell-trigger")!
    .click();
  const sameOption = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          '.row-editor-menu [role="option"]',
        ),
      ].find((el) => el.textContent?.includes("Срочный")),
    "missing urgent option on reopen",
  );
  sameOption.click();
  await waitFor(
    () => !document.querySelector(".row-editor-menu"),
    "popover did not close on same priority",
  );
  assertPatchCount(1);

  // 2. Assignee inline edit with search, inactive filtering, bot badge, and clear
  const assigneeBtn = document.querySelector<HTMLButtonElement>(
    '.row-person button.row-cell-trigger[aria-label^="Исполнитель задачи DS-1"]',
  )!;
  assigneeBtn.click();
  const search = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        '.row-editor-menu input[role="combobox"]',
      ),
    "missing assignee search input",
  );
  const initialOptions = [
    ...document.querySelectorAll('.row-editor-menu [role="option"]'),
  ].map((el) => el.textContent ?? "");
  if (initialOptions.some((text) => text.includes("Старый")))
    throw Error("inactive member offered for assignment");
  search.focus();
  document.execCommand("insertText", false, "@bot");
  await waitFor(
    () =>
      document.querySelectorAll('.row-editor-menu [role="option"]').length ===
      1,
    "assignee search did not filter to bot",
  );
  search.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    }),
  );
  await waitFor(
    () =>
      !document.querySelector(".row-editor-menu") &&
      document.querySelector(".row-person")?.textContent?.includes("Агент") &&
      document.querySelector(".row-person .bot-badge")?.textContent === "AI",
    "assignee did not update to bot",
  );
  assertPatchCount(2);
  if (patches[1]?.assignee_id !== "u2")
    throw Error("unexpected assignee patch: " + JSON.stringify(patches));

  // Clear assignee back to unassigned
  document
    .querySelector<HTMLButtonElement>(".row-person button.row-cell-trigger")!
    .click();
  const clearAssignee = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          '.row-editor-menu [role="option"]',
        ),
      ].find((el) => el.textContent?.includes("Без исполнителя")),
    "missing unassigned option",
  );
  clearAssignee.click();
  await waitFor(
    () =>
      !document.querySelector(".row-editor-menu") &&
      document
        .querySelector(".row-person")
        ?.textContent?.includes("Без исполнителя"),
    "assignee did not clear",
  );
  assertPatchCount(3);
  if (patches[2]?.assignee_id !== null)
    throw Error("unexpected clear assignee patch: " + JSON.stringify(patches));

  // 3. Deadline inline edit: preset, custom datetime-local, and clear
  const deadlineBtn = document.querySelector<HTMLButtonElement>(
    '.row-date button.row-cell-trigger[aria-label^="Дедлайн задачи DS-1"]',
  )!;
  deadlineBtn.click();
  const tomorrowPreset = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          ".row-deadline-menu .row-deadline-preset",
        ),
      ].find((el) => el.textContent?.includes("Завтра")),
    "missing tomorrow preset",
  );
  tomorrowPreset.click();
  await waitFor(
    () =>
      !document.querySelector(".row-deadline-menu") &&
      Boolean(document.querySelector(".row-date time.deadline")),
    "preset deadline did not save",
  );
  assertPatchCount(4);
  if (typeof patches[3]?.due_at !== "string")
    throw Error("unexpected preset deadline patch: " + JSON.stringify(patches));

  // Custom date & time
  document
    .querySelector<HTMLButtonElement>(".row-date button.row-cell-trigger")!
    .click();
  const dateInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        '.row-deadline-menu input[type="datetime-local"]',
      ),
    "missing datetime-local input",
  );
  const customLocal = "2026-12-20T15:30";
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )!.set!;
  setter.call(dateInput, customLocal);
  dateInput.dispatchEvent(new Event("input", { bubbles: true }));
  dateInput.dispatchEvent(new Event("change", { bubbles: true }));
  dateInput.form!.requestSubmit();
  const expectedIso = instant(customLocal);
  await waitFor(
    () =>
      !document.querySelector(".row-deadline-menu") &&
      document
        .querySelector(".row-date time.deadline")
        ?.getAttribute("datetime") === expectedIso,
    "custom deadline did not save",
  );
  assertPatchCount(5);
  if (patches[4]?.due_at !== expectedIso)
    throw Error("unexpected custom deadline patch: " + JSON.stringify(patches));
  await waitFor(
    () =>
      document.activeElement ===
      document.querySelector(".row-date button.row-cell-trigger"),
    "focus did not return to deadline trigger after save",
  );

  // Unmodified deadline with seconds precision must not trigger a redundant PATCH
  tasks[0]!.due_at = expectedIso!.replace(":00.000Z", ":45.000Z");
  document
    .querySelector<HTMLButtonElement>(".row-date button.row-cell-trigger")!
    .click();
  const reopenInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        '.row-deadline-menu input[type="datetime-local"]',
      ),
    "missing datetime-local on reopen",
  );
  reopenInput.form!.requestSubmit();
  await waitFor(
    () => !document.querySelector(".row-deadline-menu"),
    "unchanged deadline form did not close",
  );
  assertPatchCount(5);

  // Clear deadline
  document
    .querySelector<HTMLButtonElement>(".row-date button.row-cell-trigger")!
    .click();
  const clearDate = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        ".row-deadline-menu .row-deadline-clear",
      ),
    "missing clear deadline button",
  );
  clearDate.click();
  await waitFor(
    () =>
      !document.querySelector(".row-deadline-menu") &&
      !document.querySelector(".row-date time") &&
      document.querySelector(".row-date")?.textContent?.trim() === "—",
    "deadline did not clear",
  );
  assertPatchCount(6);
  if (patches[5]?.due_at !== null)
    throw Error("unexpected clear deadline patch: " + JSON.stringify(patches));

  // Non-admin member must not see create-board action in the board switcher
  const boardSwitcher = document.querySelector<HTMLInputElement>(
    '[role="combobox"][aria-label="Доска проекта"]',
  )!;
  boardSwitcher.click();
  await waitFor(
    () => document.querySelector('[role="listbox"] [role="option"]'),
    "member board switcher did not open",
  );
  if (document.querySelector(".picker-action"))
    throw Error("non-admin member saw create-board button in switcher");
  boardSwitcher.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  await waitFor(
    () => boardSwitcher.getAttribute("aria-expanded") === "false",
    "member board switcher did not close",
  );

  // 4. Inline status change from list row
  const statusBtn = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        '.task-status-cell button.row-cell-trigger[aria-label^="Статус задачи DS-1"]',
      ),
    "missing status trigger in list row",
  );
  statusBtn.click();
  const doneOption = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          '.row-editor-menu [role="option"]',
        ),
      ].find((el) => el.textContent?.includes("Готово")),
    "missing Готово status option",
  );
  doneOption.click();
  await waitFor(
    () =>
      !document.querySelector(".row-editor-menu") &&
      patches.length === 7 &&
      patches[6]?.column_id === "done" &&
      document.querySelector(
        '.task-status-cell button.row-cell-trigger[aria-label="Статус задачи DS-1: Готово"]',
      ) !== null,
    "inline status move did not update task row",
  );

  // 5. Observer (read-only) project must not render interactive row cell editors
  const roLink = await waitFor(
    () =>
      document.querySelector<HTMLAnchorElement>(
        '.nav-projects a[href*="/projects/ro"]',
      ),
    "missing observer project link",
  );
  roLink.click();
  await waitFor(
    () =>
      document.querySelector(".board-project-name")?.textContent ===
        "Только чтение" && document.querySelector(".task-list .task-row"),
    "missing observer task list",
  );
  if (document.querySelector(".task-list .row-cell-trigger"))
    throw Error("read-only observer rendered inline row editors");

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
