import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;

const now = new Date();
const tomorrow = new Date(now.getTime() + 24 * 60 * 60 * 1000);

const alphaUndated = {
  id: "task-alpha-1",
  reference: "ALP-1",
  title: "Подготовить план релиза",
  space_id: "space-1",
  project_id: "proj-alpha",
  project_name: "Альфа",
  board_id: "board-1",
  status_name: "В работе",
  is_complete: false,
  priority: "urgent",
  due_at: null,
  assignee_id: "u-1",
};

const betaDated = {
  id: "task-beta-2",
  reference: "BET-2",
  title: "Проверить интеграцию",
  space_id: "space-2",
  project_id: "proj-beta",
  project_name: "Бета",
  board_id: "board-2",
  status_name: "К работе",
  is_complete: false,
  priority: "low",
  due_at: tomorrow.toISOString(),
  assignee_id: "u-1",
};

const pageTwoTask = {
  id: "task-alpha-3",
  reference: "ALP-3",
  title: "Обновить документацию",
  space_id: "space-1",
  project_id: "proj-alpha",
  project_name: "Альфа",
  board_id: "board-1",
  status_name: "Бэклог",
  is_complete: false,
  priority: "medium",
  due_at: null,
  assignee_id: "u-1",
};

let allAssigned = [alphaUndated, betaDated];
let sendSseEvent: ((chunk: string) => void) | null = null;
const requestedUrls: string[] = [];

class FakeEventSource {
  listeners = new Map<string, ((event: MessageEvent<string>) => void)[]>();
  constructor() {
    sendSseEvent = (payload: string) => {
      const event = new MessageEvent("change", { data: payload });
      for (const listener of this.listeners.get("change") ?? []) {
        listener(event);
      }
    };
  }
  addEventListener(
    name: string,
    listener: (event: MessageEvent<string>) => void,
  ) {
    const list = this.listeners.get(name) ?? [];
    list.push(listener);
    this.listeners.set(name, list);
  }
  close() {}
}

Reflect.set(browser, "EventSource", FakeEventSource);

browser.fetch = (url, init) => {
  const parsed = new URL(String(url), location.href);
  if (parsed.pathname === "/api/my-tasks") {
    requestedUrls.push(parsed.search);
    const project = parsed.searchParams.get("project");
    const priority = parsed.searchParams.get("priority");
    const offset = Number(parsed.searchParams.get("offset") ?? "0");
    const filtered = allAssigned.filter(
      (task) =>
        (!project || task.project_id === project) &&
        (!priority || task.priority === priority),
    );
    if (!project && !priority && offset === 0) {
      return Promise.resolve(
        Response.json({ tasks: filtered, has_more: true }),
      );
    }
    if (!project && !priority && offset > 0) {
      return Promise.resolve(
        Response.json({ tasks: [pageTwoTask], has_more: false }),
      );
    }
    return Promise.resolve(Response.json({ tasks: filtered, has_more: false }));
  }
  return original(url, init);
};

async function chooseOption(input: HTMLInputElement, label: string) {
  input.click();
  const option = await waitFor(
    () =>
      Array.from(
        document.querySelectorAll<HTMLElement>('[role="option"]'),
      ).find((el) => el.textContent?.includes(label)),
    `Missing picker option ${label}`,
  );
  option.click();
}

async function check() {
  history.replaceState(null, "", "/home");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );

  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Подготовить план релиза") &&
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Проверить интеграцию"),
    "My tasks across projects (including undated) did not render",
  );

  const link = document.querySelector<HTMLAnchorElement>(
    '.my-tasks-list a[href="/spaces/space-1/projects/proj-alpha/tasks/task-alpha-1"]',
  );
  if (!link) throw new Error("Missing task card link in My Tasks");

  const loadMoreBtn = document.querySelector<HTMLButtonElement>(
    ".my-tasks-more button",
  );
  if (!loadMoreBtn) throw new Error("Missing Load More button");
  loadMoreBtn.click();

  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Обновить документацию") &&
      !document.querySelector(".my-tasks-more button"),
    "Load more page did not append",
  );

  const priorityInput = document.querySelector<HTMLInputElement>(
    '.my-tasks-filters input[aria-label="Приоритет"]',
  );
  if (!priorityInput) throw new Error("Missing Priority filter input");
  await chooseOption(priorityInput, "Срочный");

  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Подготовить план релиза") &&
      !document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Проверить интеграцию"),
    "Priority filter did not narrow tasks",
  );

  const resetBtn = document.querySelector<HTMLButtonElement>(".my-tasks-reset");
  if (!resetBtn) throw new Error("Missing Reset filter button");
  resetBtn.click();

  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Проверить интеграцию"),
    "Reset did not restore all projects",
  );

  const projectInput = document.querySelector<HTMLInputElement>(
    '.my-tasks-filters input[aria-label="Проект"]',
  );
  if (!projectInput) throw new Error("Missing Project filter input");
  await chooseOption(projectInput, "Бета");

  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Проверить интеграцию") &&
      !document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Подготовить план релиза"),
    "Project filter did not narrow tasks",
  );

  const sortInput = document.querySelector<HTMLInputElement>(
    '.my-tasks-filters input[aria-label="Сортировка"]',
  );
  if (!sortInput) throw new Error("Missing Sort picker input");
  await chooseOption(sortInput, "По сроку");

  await waitFor(
    () => requestedUrls.some((q) => q.includes("sort=due_at")),
    "Sort change did not request sort=due_at",
  );

  document.querySelector<HTMLButtonElement>(".my-tasks-reset")?.click();
  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Подготовить план релиза"),
    "Reset after sort did not reload tasks",
  );

  allAssigned = [
    ...allAssigned,
    {
      ...alphaUndated,
      id: "task-live-9",
      reference: "ALP-9",
      title: "Живое обновление задачи",
    },
  ];
  sendSseEvent?.(JSON.stringify({ scope: "task", space_id: "space-1" }));

  await waitFor(
    () =>
      document
        .querySelector(".my-tasks-list")
        ?.textContent?.includes("Живое обновление задачи"),
    "SSE task event did not refresh My Tasks",
  );

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
