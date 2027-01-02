import { createRoot } from "react-dom/client";
import { BoardTasks, TaskDetails, type Task } from "../../src/features/tasks";
import { setLocale } from "../../src/shared/i18n";
import "../../src/app/style.css";
import "../../src/app/workspace.css";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const board = {
  id: "b",
  name: "Основная",
  columns: [
    { id: "done-first", name: "Архив", is_complete: true, position: 0 },
    { id: "todo", name: "К выполнению", is_complete: false, position: 1 },
    { id: "done", name: "Готово", is_complete: true, position: 2 },
  ],
};

const parentTask: Task = {
  id: "1",
  title: "Родительская задача",
  reference: "UN-1",
  number: 1,
  board_id: "b",
  column_id: "todo",
  position: 0,
  priority: "medium",
  label_ids: [],
  comment_count: 0,
  description: null,
  parent_id: null,
  assignee_id: null,
  due_at: null,
  is_complete: false,
};

const siblingTask: Task = {
  ...parentTask,
  id: "2",
  title: "Задача без подзадач",
  reference: "UN-2",
  number: 2,
  position: 1,
};

const tasks: Task[] = [parentTask, siblingTask];
const createdPayloads: Record<string, unknown>[] = [];
let nextNumber = 3;
let failNextCreate = false;

const original = window.fetch.bind(window);
const browser: Window = window;
browser.fetch = async (url, init) => {
  const path = new URL(String(url), location.href).pathname;
  const method = init?.method ?? "GET";
  const prefix = "/api" + project;

  if (method === "POST" && path === prefix + "/tasks") {
    if (failNextCreate) {
      failNextCreate = false;
      return Response.json(
        { message: "Временная ошибка сохранения" },
        { status: 503 },
      );
    }
    const body = JSON.parse(String(init?.body ?? "{}")) as Record<
      string,
      unknown
    >;
    createdPayloads.push(body);
    const columnId = String(body.column_id ?? "");
    const col = board.columns.find((c) => c.id === columnId);
    const created: Task = {
      id: String(nextNumber),
      title: String(body.title ?? ""),
      reference: "UN-" + nextNumber,
      number: nextNumber,
      board_id: String(body.board_id ?? "b"),
      column_id: columnId,
      position: tasks.length,
      priority: "none",
      label_ids: [],
      comment_count: 0,
      description: null,
      parent_id: typeof body.parent_id === "string" ? body.parent_id : null,
      assignee_id: null,
      due_at: null,
      is_complete: Boolean(col?.is_complete),
    };
    nextNumber += 1;
    tasks.push(created);
    return Response.json(created, { status: 201 });
  }

  if (method === "GET") {
    if (path === prefix + "/tasks/1") return Response.json(parentTask);
    if (path === prefix + "/tasks/2") return Response.json(siblingTask);
    if (path === prefix + "/tasks") return Response.json(tasks);
    if (path === prefix + "/boards") return Response.json([board]);
    if (path === prefix + "/boards/b") return Response.json(board);
    if (path === prefix + "/boards/b/tasks") {
      return Response.json(
        tasks
          .filter((t) => t.board_id === "b")
          .map((t) => {
            const kids = tasks.filter((k) => k.parent_id === t.id);
            return {
              ...t,
              child_count: kids.length,
              completed_child_count: kids.filter((k) => k.is_complete).length,
              cover_id: null,
              cover_name: null,
            };
          }),
      );
    }
    if (path === prefix + "/labels" || path === prefix + "/members") {
      return Response.json([]);
    }
    if (path.endsWith("/attachments")) return Response.json([]);
    if (path.endsWith("/comments")) {
      return Response.json({
        comments: [],
        next_cursor: null,
        permissions: { create: { allowed: true } },
      });
    }
  }
  return original(url, init);
};

function setInputValue(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set;
  if (!setter) throw Error("Missing HTMLInputElement value setter");
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

async function check() {
  const page = document.body.appendChild(document.createElement("div"));
  page.className = "page";
  const root = createRoot(page.appendChild(document.createElement("main")));

  // 1. Observer (read-only) with 0 subtasks -> section is hidden.
  root.render(
    <TaskDetails
      project={project}
      id="1"
      writable={false}
      removed={() => {}}
    />,
  );
  await waitFor(
    () => document.querySelector("h1")?.textContent === parentTask.title,
    "read-only task loaded",
  );
  if (document.querySelector(".task-subtasks")) {
    throw Error(
      "Observer with 0 subtasks should not see empty subtasks section",
    );
  }

  // 2. Writable user with 0 subtasks -> compact section + inline add button shown.
  root.render(
    <TaskDetails project={project} id="1" writable removed={() => {}} />,
  );
  const addButton = await waitFor(
    () => document.querySelector<HTMLButtonElement>(".subtask-add-trigger"),
    "add subtask button",
  );
  if (document.querySelector(".subtasks-progress")) {
    throw Error("Progress badge should not render with 0 subtasks");
  }

  // 3. Inline creation picks first non-complete column ("todo", skipping position-0 "done-first").
  addButton.click();
  const input = await waitFor(
    () => document.querySelector<HTMLInputElement>(".subtask-draft input"),
    "subtask title input",
  );
  if (document.activeElement !== input) {
    throw Error("Subtask input should receive focus on open");
  }
  const submitBtn = document.querySelector<HTMLButtonElement>(
    ".subtask-draft-submit",
  );
  if (!submitBtn?.disabled) {
    throw Error("Submit button should be disabled when input is blank");
  }

  setInputValue(input, "Первая подзадача");
  await waitFor(() => !submitBtn.disabled, "submit enabled");
  input.form?.requestSubmit();

  await waitFor(
    () =>
      document
        .querySelector(".subtasks-progress")
        ?.textContent?.includes("0 / 1") ?? false,
    "first subtask created and progress 0 / 1 shown",
  );
  if (
    createdPayloads[0]?.board_id !== "b" ||
    createdPayloads[0]?.column_id !== "todo" ||
    createdPayloads[0]?.parent_id !== "1" ||
    createdPayloads[0]?.title !== "Первая подзадача"
  ) {
    throw Error(
      "Unexpected first subtask payload: " + JSON.stringify(createdPayloads[0]),
    );
  }

  // 4. Error preserves typed input; retry succeeds without closing form.
  failNextCreate = true;
  setInputValue(input, "Вторая подзадача");
  input.form?.requestSubmit();
  await waitFor(
    () =>
      document
        .querySelector('[role="alert"]')
        ?.textContent?.includes("Временная ошибка сохранения") ?? false,
    "subtask create error feedback",
  );
  if (input.value !== "Вторая подзадача") {
    throw Error("Typed subtask title should be preserved after error");
  }
  input.form?.requestSubmit();
  await waitFor(
    () =>
      document
        .querySelector(".subtasks-progress")
        ?.textContent?.includes("0 / 2") ?? false,
    "second subtask created and progress 0 / 2 shown",
  );

  // Escape closes inline form and restores focus to trigger button.
  input.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  await waitFor(
    () => !document.querySelector(".subtask-draft"),
    "inline draft closed on Escape",
  );
  await waitFor(
    () =>
      document.activeElement ===
      document.querySelector<HTMLButtonElement>(".subtask-add-trigger"),
    "focus restored to Add subtask button after Escape",
  );

  // 5. Mark first subtask complete -> progress updates to 1 / 2 and StatusMark reflects done.
  const firstChild = tasks.find((t) => t.title === "Первая подзадача");
  const secondChild = tasks.find((t) => t.title === "Вторая подзадача");
  if (!firstChild || !secondChild) throw Error("Missing created subtasks");
  firstChild.column_id = "done";
  firstChild.is_complete = true;

  root.render(
    <TaskDetails
      key="readonly-with-subtasks"
      project={project}
      id="1"
      writable={false}
      removed={() => {}}
    />,
  );
  await waitFor(
    () =>
      document
        .querySelector(".subtasks-progress")
        ?.textContent?.includes("1 / 2") ?? false,
    "read-only view shows 1 / 2 progress",
  );
  if (document.querySelector(".subtask-add-trigger")) {
    throw Error("Observer should not see Add subtask button");
  }
  if (
    !document.querySelector(".subtask-item[data-complete] .status-mark.done")
  ) {
    throw Error("Completed subtask should show done StatusMark");
  }

  // 6. Verify EN localization on TaskDetails.
  setLocale("en");
  await waitFor(
    () =>
      document
        .querySelector(".task-subtasks h2")
        ?.textContent?.includes("Subtasks") ?? false,
    "EN locale heading",
  );
  setLocale("ru");

  const renderBoard = (view: "board" | "list", key?: string) =>
    root.render(
      <BoardTasks
        key={key}
        project={project}
        projectKey="UN"
        projectAvatar={null}
        projectName="Проект"
        projectAdmin={false}
        boards={[]}
        chooseBoard={() => {}}
        id="b"
        view={view}
        writable
        renderBoardSettings={(_board, _reload, picker) => picker}
      />,
    );

  // 7. Board view shows 1/2 on parent card and hides counter on task with 0 subtasks.
  renderBoard("board");
  const boardCount = await waitFor(
    () =>
      document.querySelector('[data-task-id="1"] .subtask-count')?.textContent,
    "board card subtask count",
  );
  if (!boardCount.includes("1/2")) {
    throw Error("Expected 1/2 on kanban card, got: " + boardCount);
  }
  if (document.querySelector('[data-task-id="2"] .subtask-count')) {
    throw Error("Task without subtasks must not show subtask count on board");
  }

  // 8. Complete second subtask and verify 2/2 with data-complete in List view.
  secondChild.column_id = "done";
  secondChild.is_complete = true;
  renderBoard("list", "list-done");
  const listBadge = await waitFor(
    () =>
      document.querySelector<HTMLElement>(
        '[data-task-id="1"] .list-subtasks.subtask-count[data-complete]',
      ),
    "list view completed 2/2 subtask badge",
  );
  if (!listBadge.textContent?.includes("2/2")) {
    throw Error("Expected 2/2 in list view, got: " + listBadge.textContent);
  }
  if (document.querySelector('[data-task-id="2"] .subtask-count')) {
    throw Error("Task without subtasks must not show subtask count in list");
  }

  // 9. Reopen first subtask -> reverts to 1/2 without data-complete.
  firstChild.column_id = "todo";
  firstChild.is_complete = false;
  renderBoard("board", "reopened");
  const reopenedBadge = await waitFor(() => {
    const badge = document.querySelector<HTMLElement>(
      '.kanban [data-task-id="1"] .subtask-count',
    );
    return badge && badge.textContent?.includes("1/2") ? badge : null;
  }, "reopened subtask count on board");
  if (reopenedBadge.hasAttribute("data-complete")) {
    throw Error("Expected reopened 1/2 without data-complete");
  }

  return "ok";
}

void check().then(
  (text) => fetch("/result", { method: "POST", body: text }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
