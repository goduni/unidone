import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;

const now = new Date();
const overdueDate = new Date(now.getTime() - 2 * 60 * 60 * 1000);
const nextMonthTaskDate = new Date(
  now.getFullYear(),
  now.getMonth() + 1,
  10,
  15,
  0,
  0,
);
const nextMonthEmptyDate = new Date(
  now.getFullYear(),
  now.getMonth() + 1,
  12,
  12,
  0,
  0,
);

const mineTask = {
  id: "task-mine",
  space_id: "space-1",
  project_id: "project-1",
  project_name: "Сайт",
  reference: "EYL-1",
  title: "Написать Лере",
  due_at: overdueDate.toISOString(),
  priority: "high",
  assignee_id: "u-1",
  status_name: "В работе",
};

const futureTask = {
  id: "task-future",
  space_id: "space-1",
  project_id: "project-1",
  project_name: "Сайт",
  reference: "EYL-3",
  title: "Созвон по релизу",
  due_at: nextMonthTaskDate.toISOString(),
  priority: "none",
  assignee_id: "u-1",
  status_name: "Запланировано",
};

const teamTask = {
  id: "task-team",
  space_id: "space-1",
  project_id: "project-1",
  project_name: "Сайт",
  reference: "EYL-2",
  title: "Проверить макет",
  due_at: overdueDate.toISOString(),
  priority: "medium",
  assignee_id: "u-2",
  status_name: "К работе",
};

let unreadNotices = [
  {
    id: "n-1",
    kind: "comment_mentioned",
    created_at: overdueDate.toISOString(),
    read_at: null,
    summary: "Анна упомянула вас",
    actor_is_bot: false,
    space_id: "space-1",
    project_id: "project-1",
    details: {
      task_id: "task-mine",
      title: "Написать Лере",
      task_key: "EYL-1",
      comment_id: null,
      due_at: null,
    },
  },
];

browser.fetch = (url, init) => {
  const parsed = new URL(String(url), location.href);
  if (parsed.pathname === "/api/task-deadlines") {
    const scope = parsed.searchParams.get("scope");
    return Promise.resolve(
      Response.json({
        tasks:
          scope === "all"
            ? [mineTask, teamTask, futureTask]
            : [mineTask, futureTask],
        truncated: false,
      }),
    );
  }
  if (parsed.pathname === "/api/notifications") {
    return Promise.resolve(
      Response.json({
        notifications: unreadNotices,
        unread_count: unreadNotices.length,
        read_through: unreadNotices.length,
        next_before: null,
      }),
    );
  }
  if (
    parsed.pathname === "/api/notifications/read" &&
    init?.method === "POST"
  ) {
    unreadNotices = [];
    return Promise.resolve(Response.json({ marked: 1 }));
  }
  return original(url, init);
};

async function check() {
  history.replaceState(null, "", "/home");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );

  await waitFor(
    () =>
      document
        .querySelector(".home-events")
        ?.textContent?.includes("Написать Лере") &&
      !document
        .querySelector(".home-events")
        ?.textContent?.includes("Проверить макет"),
    "Mine deadlines did not render",
  );

  const allButton = Array.from(
    document.querySelectorAll<HTMLButtonElement>(".scope-toggle button"),
  ).find((btn) => btn.textContent?.trim() === "Все");
  if (!allButton) throw new Error("Missing Все toggle button");
  allButton.click();

  await waitFor(
    () =>
      document
        .querySelector(".home-events")
        ?.textContent?.includes("Проверить макет"),
    "All deadlines did not load",
  );

  const markReadBtn = document.querySelector<HTMLButtonElement>(
    'button[aria-label="Отметить прочитанным"]',
  );
  if (!markReadBtn) throw new Error("Missing mark-read button");
  markReadBtn.click();

  await waitFor(
    () =>
      !document.querySelector('button[aria-label="Отметить прочитанным"]') &&
      document
        .querySelector(".home-events")
        ?.textContent?.includes("Новых событий пока нет."),
    "Unread notice did not clear",
  );

  const nextMonthBtn = document.querySelector<HTMLButtonElement>(
    'button[aria-label="Следующий месяц"]',
  );
  if (!nextMonthBtn) throw new Error("Missing next month button");
  nextMonthBtn.click();

  const taskDayBtn = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        `button[aria-label="Задачи на ${nextMonthTaskDate.toLocaleDateString("ru-RU")}"]`,
      ),
    "Marked task day button missing in next month",
  );
  taskDayBtn.click();

  await waitFor(
    () =>
      document
        .querySelector(".day-reminders")
        ?.textContent?.includes("Созвон по релизу"),
    "Task missing in calendar day agenda",
  );

  const emptyDayBtn = document.querySelector<HTMLButtonElement>(
    `button[aria-label="${nextMonthEmptyDate.toLocaleDateString("ru-RU")}"]`,
  );
  if (!emptyDayBtn) throw new Error("Unmarked day button missing");
  emptyDayBtn.click();

  await waitFor(
    () =>
      document
        .querySelector(".day-agenda-empty")
        ?.textContent?.includes("ничего не запланировано"),
    "Empty day agenda state missing",
  );

  const todayJumpBtn =
    document.querySelector<HTMLButtonElement>(".month-today");
  if (!todayJumpBtn) throw new Error("Missing Сегодня button");
  todayJumpBtn.click();

  await waitFor(
    () =>
      !document.querySelector(".month-today") &&
      document.activeElement?.getAttribute("aria-current") === "date",
    "Today jump did not restore current month and focus",
  );

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
