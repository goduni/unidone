import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const boardPath = project + "/boards/first";
const board = {
  id: "first",
  name: "План",
  columns: [
    { id: "done", name: "Готово", position: 0, is_complete: true },
    { id: "open", name: "В работе", position: 1, is_complete: false },
  ],
};
const people = [
  { user_id: "u1", name: "Яна" },
  { user_id: "u2", name: "Алёна" },
].map((p) => ({ ...p, login: p.user_id, avatar_url: null, is_active: true }));
const tasks = [
  {
    number: 10,
    title: "Задача 10",
    assignee_id: "u2",
    due_at: "2026-04-08T07:30:00.123001Z",
    comment_count: 21,
  },
  {
    number: 2,
    title: "Задача 2",
    assignee_id: null,
    due_at: null,
    comment_count: 0,
  },
  {
    number: 7,
    title: "Архив",
    assignee_id: "u1",
    due_at: "2026-04-08T09:30:00.123999+02:00",
    comment_count: 3,
  },
  {
    number: 9,
    title: "Итог",
    assignee_id: null,
    due_at: null,
    comment_count: 0,
  },
].map((t, index) => ({
  ...t,
  child_count: 0,
  completed_child_count: 0,
  cover_id: null,
  cover_name: null,
  id: String(t.number),
  reference: "DS-" + t.number,
  board_id: "first",
  column_id: t.number === 9 ? "done" : "open",
  position: index,
  priority: "none",
  label_ids: [],
  is_complete: t.number === 9,
  parent_id: null,
  description: t.number !== 7 ? "Обзор & план" : null,
}));
const original = window.fetch.bind(window);
const browser: Window = window;
browser.fetch = async (url, init) => {
  if (String(url).startsWith("/api" + boardPath + "/tasks?")) {
    const needle =
      new URL(String(url), location.href).searchParams
        .get("q")
        ?.toLowerCase() ?? "";
    return Response.json(
      tasks.filter((t) =>
        [t.title, t.reference, t.description ?? ""].some((x) =>
          x.toLowerCase().includes(needle),
        ),
      ),
    );
  }
  if (
    url === "/api" + boardPath + "/tasks" ||
    url === "/api" + project + "/tasks"
  )
    return Response.json([
      ...tasks,
      {
        ...tasks[0],
        number: 42,
        reference: "DS-42",
        id: "42",
        board_id: "other",
        title: "Другая доска",
      },
    ]);
  if (url === "/api" + project + "/members") return Response.json(people);
  if (url === "/api" + project + "/labels") return Response.json([]);
  if (url === "/api" + project + "/boards") return Response.json([board]);
  if (url === "/api" + boardPath) return Response.json(board);
  return original(url, init);
};
const button = (selector: string) =>
  document.querySelector<HTMLButtonElement>(selector);
const groups = () => [...document.querySelectorAll(".task-list .task-group")];
const order = () =>
  [
    ...(groups()
      .find((g) => g.querySelector("h2")?.textContent?.includes("В работе"))
      ?.querySelectorAll(".task-key") ?? []),
  ]
    .map((el) => el.textContent)
    .join();

async function check() {
  history.replaceState(null, "", boardPath + "?view=list");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  const checkOrder = (expected: string) =>
    waitFor(() => order() === expected, "expected order " + expected);
  await checkOrder("DS-2,DS-7,DS-10");
  async function sort(label: string, expected: string) {
    const control = [
      ...document.querySelectorAll<HTMLButtonElement>(".list-head button"),
    ].find((b) => b.getAttribute("aria-label")?.split(",")[0] === label);
    if (!control) throw Error("missing sort action " + label);
    control.click();
    await checkOrder(expected);
    await waitFor(
      () => control.getAttribute("aria-pressed") === "true",
      "missing active sort",
    );
  }
  await sort("Номер", "DS-10,DS-7,DS-2");
  await sort("Название", "DS-7,DS-2,DS-10");
  await sort("Название", "DS-10,DS-2,DS-7");
  await sort("Обсуждение", "DS-2,DS-7,DS-10");
  await sort("Обсуждение", "DS-10,DS-7,DS-2");
  await sort("Исполнитель", "DS-10,DS-7,DS-2");
  await sort("Исполнитель", "DS-7,DS-10,DS-2");
  await sort("Дедлайн", "DS-10,DS-7,DS-2");
  await sort("Дедлайн", "DS-7,DS-10,DS-2");
  const complete = button('.list-head button[aria-label="Завершённость"]')!;
  complete.click();
  await waitFor(
    () => groups()[0]?.textContent?.includes("В работе"),
    "open group did not sort first",
  );
  complete.click();
  await waitFor(
    () => groups()[0]?.textContent?.includes("Готово"),
    "completed group did not sort first",
  );
  button('button[title="Фильтры"]')!.click();
  const search = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>('dialog input[type="search"]'),
    "missing board search",
  );
  search.focus();
  document.execCommand("insertText", false, "ОБЗОР & план");
  await checkOrder("DS-2,DS-10");
  const dialog = search.closest("dialog")!;
  dialog.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
  await checkOrder("DS-10");
  const link = dialog.querySelector("a")!;
  if (
    new URL(link.href).searchParams.get("q") !== "ОБЗОР & план" ||
    new URL(link.href).pathname !== project + "/search"
  )
    throw Error("project search lost the term or scope");
  const reset = [...dialog.querySelectorAll("button")].find(
    (b) => b.textContent === "Сбросить",
  )!;
  reset.click();
  await checkOrder("DS-2,DS-7,DS-10");
  if (search.value || document.querySelector(".applied-filters"))
    throw Error("reset left active filters");
  dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
  document
    .querySelector<HTMLAnchorElement>('.view-tabs a[href$="view=board"]')!
    .click();
  await waitFor(
    () => document.querySelector(".kanban .task-row"),
    "missing kanban",
  );
  const kanban = [...document.querySelectorAll(".kanban .task-group")];
  if (
    !kanban[0]?.querySelector("h2")?.textContent?.includes("Готово") ||
    [...kanban[1]!.querySelectorAll(".task-key")]
      .map((el) => el.textContent)
      .join() !== "DS-10,DS-2,DS-7"
  )
    throw Error("list sort changed kanban");
  button('button[title="Фильтры"]')!.click();
  const text = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>('dialog input[type="search"]'),
    "missing board filter",
  );
  text.focus();
  document.execCommand("insertText", false, "Другая доска");
  await waitFor(
    () => !document.querySelector(".kanban .task-row"),
    "board search included an outside task",
  );
  text.closest("dialog")!.querySelector("a")!.click();
  const outside = await waitFor(
    () => document.querySelector('main a[href$="/tasks/42"]'),
    "project search excluded the other board",
  );
  if (
    !outside.textContent?.includes("Другая доска") ||
    document.querySelector<HTMLInputElement>('main input[type="search"]')
      ?.value !== "Другая доска"
  )
    throw Error("project search did not carry over the board query");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
