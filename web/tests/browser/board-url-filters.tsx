import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const boardPath = project + "/boards/first";
const board = {
  id: "first",
  name: "План",
  columns: [
    { id: "open", name: "В работе", position: 0, is_complete: false },
    { id: "empty", name: "Резерв", position: 1, is_complete: false },
    { id: "done", name: "Готово", position: 2, is_complete: true },
  ],
};
const people = [
  { user_id: "u1", name: "Яна" },
  { user_id: "u2", name: "Алёна" },
].map((p) => ({ ...p, login: p.user_id, avatar_url: null, is_active: true }));
const labels = [
  { id: "l1", project_id: "p", name: "Срочно", color: "red" },
  { id: "l2", project_id: "p", name: "Бэкенд", color: "blue" },
];
const tasks = [
  {
    id: "1",
    number: 1,
    reference: "DS-1",
    title: "Отчёт по релизу",
    description: "Готовим квартальный отчёт",
    board_id: "first",
    column_id: "open",
    position: 0,
    priority: "high",
    label_ids: ["l1"],
    assignee_id: "u1",
    due_at: "2026-05-10T10:00:00Z",
    is_complete: false,
    parent_id: null,
    comment_count: 1,
    child_count: 0,
    cover_id: null,
    cover_name: null,
  },
  {
    id: "2",
    number: 2,
    reference: "DS-2",
    title: "Отчёт по метрикам",
    description: "Сбор метрик",
    board_id: "first",
    column_id: "open",
    position: 1,
    priority: "high",
    label_ids: ["l1"],
    assignee_id: "u1",
    due_at: "2026-05-01T10:00:00Z",
    is_complete: false,
    parent_id: null,
    comment_count: 0,
    child_count: 0,
    cover_id: null,
    cover_name: null,
  },
  {
    id: "3",
    number: 3,
    reference: "DS-3",
    title: "Рефакторинг API",
    description: null,
    board_id: "first",
    column_id: "open",
    position: 2,
    priority: "low",
    label_ids: ["l2"],
    assignee_id: "u2",
    due_at: null,
    is_complete: false,
    parent_id: null,
    comment_count: 0,
    child_count: 0,
    cover_id: null,
    cover_name: null,
  },
  {
    id: "4",
    number: 4,
    reference: "DS-4",
    title: "Архивный отчёт",
    description: null,
    board_id: "first",
    column_id: "done",
    position: 0,
    priority: "medium",
    label_ids: ["l2"],
    assignee_id: null,
    due_at: null,
    is_complete: true,
    parent_id: null,
    comment_count: 0,
    child_count: 0,
    cover_id: null,
    cover_name: null,
  },
];

const original = window.fetch.bind(window);
const browser: Window = window;
browser.fetch = async (url, init) => {
  const raw = String(url);
  if (raw.startsWith("/api" + boardPath + "/tasks?")) {
    const needle =
      new URL(raw, location.href).searchParams.get("q")?.toLowerCase() ?? "";
    return Response.json(
      tasks.filter((t) =>
        [t.title, t.reference, t.description ?? ""].some((x) =>
          x.toLowerCase().includes(needle),
        ),
      ),
    );
  }
  if (
    raw === "/api" + boardPath + "/tasks" ||
    raw === "/api" + project + "/tasks"
  )
    return Response.json(tasks);
  for (const t of tasks) {
    if (raw === "/api" + project + "/tasks/" + t.id)
      return Response.json({ ...t, parent: null, children: [] });
    if (raw === "/api" + project + "/tasks/" + t.id + "/comments")
      return Response.json({ comments: [], next_cursor: null });
    if (raw === "/api" + project + "/tasks/" + t.id + "/attachments")
      return Response.json([]);
    if (raw === "/api" + project + "/tasks/" + t.id + "/activity")
      return Response.json({ events: [], next_cursor: null });
  }
  if (raw === "/api" + project + "/members") return Response.json(people);
  if (raw === "/api" + project + "/labels") return Response.json(labels);
  if (raw === "/api" + project + "/boards") return Response.json([board]);
  if (raw === "/api" + boardPath) return Response.json(board);
  return original(url, init);
};

const visibleKeys = () =>
  [...document.querySelectorAll(".task-row .task-key")]
    .map((el) => el.textContent?.trim())
    .join(",");

async function pickOption(pickerLabel: string, optionText: string) {
  const input = document.querySelector<HTMLInputElement>(
    `dialog [role="combobox"][aria-label="${pickerLabel}"]`,
  );
  if (!input) throw Error("missing picker " + pickerLabel);
  input.click();
  const option = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
        (el) => el.textContent?.includes(optionText),
      ),
    "missing picker option " + optionText,
  );
  option.click();
}

async function check() {
  const container = document.body.appendChild(document.createElement("div"));

  // 1. Direct link with filters, sort, and hideEmpty applies immediately.
  history.replaceState(
    null,
    "",
    boardPath +
      "?view=list&priority=high&assignee=u1&label=l1&deadline=1&q=" +
      encodeURIComponent("Отчёт") +
      "&sort=due&dir=desc&hideEmpty=1",
  );
  let root = createRoot(container);
  root.render(<App />);
  await waitFor(
    () => visibleKeys() === "DS-1,DS-2",
    "direct link did not filter and sort tasks by due desc",
  );
  const groupTitles = () =>
    [...document.querySelectorAll(".task-group h2 b")].map((el) =>
      el.textContent?.trim(),
    );
  if (groupTitles().includes("Резерв") || groupTitles().includes("Готово"))
    throw Error("hideEmpty=1 did not hide empty columns");
  const filterBadge = document.querySelector(".filter-count");
  if (!filterBadge?.textContent?.includes("5"))
    throw Error("expected 5 active filters from direct link");
  const dueSortBtn = [
    ...document.querySelectorAll<HTMLButtonElement>(".list-head button"),
  ].find((b) => b.getAttribute("aria-label")?.startsWith("Дедлайн"));
  if (
    dueSortBtn?.getAttribute("aria-pressed") !== "true" ||
    !dueSortBtn.getAttribute("aria-label")?.includes("по убыванию")
  )
    throw Error("direct link sort=due&dir=desc did not activate sort header");

  // 2. Navigating to a task card and returning via Browser Back restores everything.
  document
    .querySelector<HTMLAnchorElement>('.task-row a[href$="/tasks/1"]')!
    .click();
  await waitFor(
    () =>
      location.pathname === project + "/tasks/1" &&
      document.querySelector("article.issue"),
    "did not open task details",
  );
  const backLink =
    document.querySelector<HTMLAnchorElement>(".issue-context a");
  if (
    !backLink ||
    !backLink.getAttribute("href")?.includes("priority=high") ||
    !backLink.getAttribute("href")?.includes("sort=due")
  )
    throw Error("back-to-board link lost query parameters");
  history.back();
  await waitFor(
    () =>
      location.pathname === boardPath &&
      visibleKeys() === "DS-1,DS-2" &&
      new URLSearchParams(location.search).get("priority") === "high" &&
      new URLSearchParams(location.search).get("hideEmpty") === "1",
    "browser Back did not restore board filters and sort",
  );

  // 3. Returning via in-page "К доске" link also restores filters, sort, and view.
  document
    .querySelector<HTMLAnchorElement>('.view-tabs a[href*="view=board"]')!
    .click();
  await waitFor(
    () =>
      document.querySelector(".kanban") &&
      new URLSearchParams(location.search).get("view") === "board" &&
      visibleKeys() === "DS-1,DS-2",
    "switching to board view lost filters",
  );
  document
    .querySelector<HTMLAnchorElement>('.kanban a[href$="/tasks/1"]')!
    .click();
  await waitFor(
    () => document.querySelector("article.issue"),
    "did not reopen task details from board view",
  );
  document.querySelector<HTMLAnchorElement>(".issue-context a")!.click();
  await waitFor(
    () =>
      location.pathname === boardPath &&
      new URLSearchParams(location.search).get("view") === "board" &&
      new URLSearchParams(location.search).get("assignee") === "u1" &&
      new URLSearchParams(location.search).get("priority") === "high" &&
      new URLSearchParams(location.search).get("label") === "l1" &&
      new URLSearchParams(location.search).get("deadline") === "1" &&
      new URLSearchParams(location.search).get("hideEmpty") === "1" &&
      visibleKeys() === "DS-1,DS-2",
    "in-page back-to-board link did not restore board view and filters",
  );

  // 4. Simulated reload (fresh root mount at current URL) restores full state.
  root.unmount();
  root = createRoot(container);
  root.render(<App />);
  await waitFor(
    () =>
      document.querySelector(".kanban") &&
      visibleKeys() === "DS-1,DS-2" &&
      document.querySelector(".filter-count")?.textContent?.includes("5"),
    "reload did not restore filters from URL",
  );

  // 5. Resetting filters clears filter query params while keeping view=board.
  document.querySelector<HTMLButtonElement>('button[title="Фильтры"]')!.click();
  const resetBtn = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLButtonElement>("dialog button")].find(
        (b) => b.textContent === "Сбросить",
      ),
    "missing reset button",
  );
  resetBtn.click();
  await waitFor(() => {
    const params = new URLSearchParams(location.search);
    return (
      params.get("view") === "board" &&
      !params.has("q") &&
      !params.has("assignee") &&
      !params.has("priority") &&
      !params.has("label") &&
      !params.has("deadline") &&
      visibleKeys() === "DS-1,DS-2,DS-3,DS-4"
    );
  }, "reset filters did not clear filter query params while keeping view");

  // 6. Typing search and toggling filters uses history.replaceState (no history bloat).
  const historyBefore = history.length;
  const searchInput = document.querySelector<HTMLInputElement>(
    'dialog input[type="search"]',
  )!;
  searchInput.focus();
  document.execCommand("insertText", false, "Отч");
  document.execCommand("insertText", false, "ёт");
  await pickOption("Исполнитель", "Яна");
  await pickOption("Приоритет", "Высокий");
  await pickOption("Метка", "Срочно");
  await waitFor(() => {
    const params = new URLSearchParams(location.search);
    return (
      params.get("q") === "Отчёт" &&
      params.get("assignee") === "u1" &&
      params.get("priority") === "high" &&
      params.get("label") === "l1"
    );
  }, "interactive filter edits did not sync to URL");
  if (history.length !== historyBefore)
    throw Error(
      `expected history.length ${historyBefore}, got ${history.length}`,
    );
  searchInput
    .closest("dialog")!
    .dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "filters dialog did not close",
  );

  // 7. Display dialog hideEmpty toggle syncs via replaceState without adding history entries.
  const historyBeforeDisplay = history.length;
  document
    .querySelector<HTMLButtonElement>('button[title="Отображение"]')!
    .click();
  const hideEmptyBox = await waitFor(
    () =>
      [...document.querySelectorAll<HTMLLabelElement>("dialog label")]
        .find((label) => label.textContent?.includes("Скрыть пустые колонки"))
        ?.querySelector<HTMLInputElement>('input[type="checkbox"]'),
    "missing hideEmpty checkbox",
  );
  hideEmptyBox.click();
  await waitFor(
    () => !new URLSearchParams(location.search).has("hideEmpty"),
    "unchecking hideEmpty did not remove hideEmpty param",
  );
  hideEmptyBox.click();
  await waitFor(
    () => new URLSearchParams(location.search).get("hideEmpty") === "1",
    "checking hideEmpty did not add hideEmpty=1 param",
  );
  if (history.length !== historyBeforeDisplay)
    throw Error("hideEmpty toggle polluted browser history");
  hideEmptyBox
    .closest("dialog")!
    .dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "display dialog did not close",
  );

  // 8. Browser Back while BoardTasks stays mounted restores previous view + filters (popstate).
  document
    .querySelector<HTMLAnchorElement>('.view-tabs a[href*="view=list"]')!
    .click();
  await waitFor(
    () =>
      document.querySelector(".task-list") &&
      new URLSearchParams(location.search).get("view") === "list" &&
      new URLSearchParams(location.search).get("priority") === "high",
    "switching to list view lost filters",
  );
  // Trigger empty state with an unmatched search, then clear via empty-state "Сбросить фильтры".
  document.querySelector<HTMLButtonElement>('button[title="Фильтры"]')!.click();
  const listSearch = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>('dialog input[type="search"]'),
    "missing list search input",
  );
  listSearch.select();
  document.execCommand("insertText", false, "несуществующая");
  listSearch
    .closest("dialog")!
    .dispatchEvent(new Event("cancel", { cancelable: true }));
  const emptyReset = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(".board-empty button"),
      ].find((b) => b.textContent === "Сбросить фильтры"),
    "missing empty-state reset filters button",
  );
  emptyReset.click();
  await waitFor(() => {
    const params = new URLSearchParams(location.search);
    return (
      params.get("view") === "list" &&
      !params.has("q") &&
      !params.has("priority") &&
      !params.has("assignee") &&
      !params.has("label") &&
      visibleKeys() === "DS-1,DS-2,DS-3,DS-4"
    );
  }, "empty-state reset filters did not preserve view=list");
  history.back();
  await waitFor(() => {
    const params = new URLSearchParams(location.search);
    return (
      Boolean(document.querySelector(".kanban")) &&
      params.get("view") === "board" &&
      params.get("priority") === "high" &&
      params.get("assignee") === "u1" &&
      params.get("label") === "l1" &&
      params.get("q") === "Отчёт" &&
      visibleKeys() === "DS-1,DS-2"
    );
  }, "in-board history.back() did not restore previous view and filters");

  // 9. Unknown and stale query parameters degrade safely without crashing.
  root.unmount();
  history.replaceState(
    null,
    "",
    boardPath +
      "?view=list&priority=invalid&sort=__proto__&dir=sideways&deadline=nope&hideEmpty=maybe&assignee=deleted-user&label=deleted-label",
  );
  root = createRoot(container);
  root.render(<App />);
  await waitFor(
    () =>
      visibleKeys() === "DS-1,DS-2,DS-3,DS-4" &&
      !document.querySelector(".applied-filters") &&
      location.search === "?view=list",
    "stale or invalid query params were not safely normalized",
  );

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
