import { createRoot } from "react-dom/client";
import { BoardTasks } from "../../src/features/tasks";
import "../../src/app/style.css";
import "../../src/app/workspace.css";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const original = window.fetch.bind(window);

type CreatedPayload = {
  title: string;
  board_id: string;
  column_id: string;
  priority: string;
};

type BoardRow = {
  id: string;
  title: string;
  reference: string;
  number: number;
  board_id: string;
  column_id: string;
  position: number;
  priority: "none";
  label_ids: string[];
  comment_count: number;
  parent_id: null;
  assignee_id: null;
  due_at: null;
  is_complete: false;
  child_count: number;
  cover_id: null;
  cover_name: null;
};

const rows: BoardRow[] = [
  {
    id: "1",
    title: "Первое название",
    reference: "DS-1",
    number: 1,
    board_id: "b",
    column_id: "c",
    position: 0,
    priority: "none",
    label_ids: [],
    comment_count: 0,
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    child_count: 0,
    cover_id: null,
    cover_name: null,
  },
];

const createdPayloads: CreatedPayload[] = [];
let projectTasksFetches = 0;
let failNextPost = false;

const browser: Window = window;
browser.fetch = async (url, init) => {
  const path = typeof url === "string" ? url : url.toString();
  if (path === "/api" + project + "/tasks" && init?.method === "POST") {
    if (failNextPost) {
      failNextPost = false;
      return Response.json({ message: "Ошибка сервера" }, { status: 500 });
    }
    const payload = JSON.parse(String(init.body)) as CreatedPayload;
    createdPayloads.push(payload);
    const number = rows.length + 1;
    const id = String(number);
    rows.push({
      id,
      title: payload.title,
      reference: "DS-" + number,
      number,
      board_id: payload.board_id,
      column_id: payload.column_id,
      position: rows.filter((r) => r.column_id === payload.column_id).length,
      priority: "none",
      label_ids: [],
      comment_count: 0,
      parent_id: null,
      assignee_id: null,
      due_at: null,
      is_complete: false,
      child_count: 0,
      cover_id: null,
      cover_name: null,
    });
    return Response.json({ id }, { status: 201 });
  }
  if (
    path === "/api" + project + "/tasks" &&
    (!init?.method || init.method === "GET")
  ) {
    projectTasksFetches++;
  }
  if (path === "/api" + project + "/boards/b/tasks") {
    return Response.json(rows);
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

function submitWithEnter(input: HTMLInputElement) {
  const form = input.form;
  if (!form) throw Error("Quick-add input is not inside a form");
  const keydown = new KeyboardEvent("keydown", {
    key: "Enter",
    bubbles: true,
    cancelable: true,
  });
  if (input.dispatchEvent(keydown)) {
    form.requestSubmit();
  }
}

async function check() {
  const page = document.body.appendChild(document.createElement("div"));
  page.className = "page";
  const root = createRoot(page.appendChild(document.createElement("main")));

  const render = (writable: boolean) =>
    root.render(
      <BoardTasks
        project={project}
        projectKey="DS"
        projectAvatar={null}
        projectName="Печать"
        projectAdmin={writable}
        boards={[]}
        chooseBoard={() => {}}
        id="b"
        view="board"
        writable={writable}
        renderBoardSettings={(_board, _reload, picker) => picker}
      />,
    );

  render(true);

  const planColumn = await waitFor(
    () =>
      document.querySelector<HTMLElement>(
        '.kanban .task-group[data-column-id="a"]',
      ),
    "Missing plan column",
  );
  const workColumn = document.querySelector<HTMLElement>(
    '.kanban .task-group[data-column-id="c"]',
  )!;

  // 1. Open quick-add in column "a" without opening modal or fetching projectData()
  const addTrigger = planColumn.querySelector<HTMLButtonElement>(".add-row");
  if (!addTrigger) throw Error("Missing quick-add trigger in plan column");
  addTrigger.click();

  const input = await waitFor(
    () => planColumn.querySelector<HTMLInputElement>(".quick-add-input"),
    "Quick-add input did not open",
  );
  if (document.querySelector("dialog[open]"))
    throw Error("Quick-add should not open modal dialog");
  if (document.activeElement !== input)
    throw Error("Quick-add input was not focused on open");

  const createdCount = () => createdPayloads.length;
  // 2. Whitespace-only input does not submit
  setInputValue(input, "   ");
  submitWithEnter(input);
  await new Promise((resolve) => setTimeout(resolve, 40));
  if (createdCount() !== 0)
    throw Error("Whitespace-only title should not create a task");

  // 3. Create 3 tasks consecutively via Enter, keeping focus in the same input
  for (const title of [
    "Собрать бриф",
    "Нарисовать макет",
    "Проверить вёрстку",
  ]) {
    setInputValue(input, title);
    await waitFor(
      () => input.value === title,
      "Input value did not update for " + title,
    );
    submitWithEnter(input);
    await waitFor(
      () =>
        [...planColumn.querySelectorAll(".card-link")].some(
          (el) => el.getAttribute("aria-label") === title,
        ),
      "Created task did not appear in plan column: " + title,
    );
    await waitFor(
      () => input.value === "" && !input.readOnly,
      "Input did not reset after creating " + title,
    );
    if (document.activeElement !== input)
      throw Error("Focus left quick-add input after creating " + title);
  }

  if (createdCount() !== 3)
    throw Error("Expected 3 created tasks, got " + createdCount());
  for (const payload of createdPayloads) {
    if (
      payload.board_id !== "b" ||
      payload.column_id !== "a" ||
      payload.priority !== "none"
    )
      throw Error("Unexpected quick-add payload: " + JSON.stringify(payload));
  }
  if (projectTasksFetches !== 0)
    throw Error("Quick-add should not fetch projectData() /tasks");

  // 4. Error keeps draft & focus, and retry succeeds
  failNextPost = true;
  setInputValue(input, "Повторить после сбоя");
  await waitFor(
    () => input.value === "Повторить после сбоя",
    "Retry draft not set",
  );
  submitWithEnter(input);
  await waitFor(
    () => planColumn.querySelector(".quick-add-form .feedback-error"),
    "Error feedback did not appear",
  );
  if (input.value !== "Повторить после сбоя")
    throw Error("Draft was cleared on error");
  if (document.activeElement !== input)
    throw Error("Focus left input on error");
  submitWithEnter(input);
  await waitFor(
    () =>
      [...planColumn.querySelectorAll(".card-link")].some(
        (el) => el.getAttribute("aria-label") === "Повторить после сбоя",
      ),
    "Retried task did not appear",
  );

  // 5. Escape closes inline form and restores focus to trigger
  input.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Escape",
      bubbles: true,
      cancelable: true,
    }),
  );
  const restoredTrigger = await waitFor(
    () => planColumn.querySelector<HTMLButtonElement>(".add-row"),
    "Escape did not close quick-add form",
  );
  if (document.activeElement !== restoredTrigger)
    throw Error("Escape did not restore focus to quick-add trigger");

  // 6. Cancel button also closes inline form and restores focus
  restoredTrigger.click();
  const cancelButton = await waitFor(
    () => planColumn.querySelector<HTMLButtonElement>(".quick-add-cancel"),
    "Missing cancel button",
  );
  cancelButton.click();
  const triggerAfterCancel = await waitFor(
    () => planColumn.querySelector<HTMLButtonElement>(".add-row"),
    "Cancel did not close quick-add form",
  );
  if (document.activeElement !== triggerAfterCancel)
    throw Error("Cancel did not restore focus to quick-add trigger");

  // 7. "Full form..." opens CreateTask with prefilled title and selected column
  const workTrigger = workColumn.querySelector<HTMLButtonElement>(".add-row")!;
  workTrigger.click();
  const workInput = await waitFor(
    () => workColumn.querySelector<HTMLInputElement>(".quick-add-input"),
    "Quick-add did not open in work column",
  );
  setInputValue(workInput, "Детальная задача");
  await waitFor(
    () => workInput.value === "Детальная задача",
    "Work draft not set",
  );
  const expandButton =
    workColumn.querySelector<HTMLButtonElement>(".quick-add-expand")!;
  expandButton.click();

  const dialog = await waitFor(
    () => document.querySelector<HTMLDialogElement>("dialog[open]"),
    "Full form dialog did not open",
  );
  const titleField = await waitFor(
    () => dialog.querySelector<HTMLInputElement>('input[name="title"]'),
    "Missing title field in full CreateTask dialog",
  );
  if (titleField.value !== "Детальная задача")
    throw Error("Full form did not prefill title: " + titleField.value);
  const form = titleField.form;
  if (!form || new FormData(form).get("column") !== "c")
    throw Error(
      "Full form did not preselect column c: " +
        String(form ? new FormData(form).get("column") : null),
    );
  if (workColumn.querySelector(".quick-add-form"))
    throw Error("Inline quick-add stayed open behind full form dialog");

  const closeDialogBtn = dialog.querySelector<HTMLButtonElement>(
    ".dialog-head button",
  )!;
  closeDialogBtn.click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "CreateTask dialog did not close",
  );

  // Reopening CreateTask from the top button should have a clean empty title
  const topNewTaskBtn = document.querySelector<HTMLButtonElement>(".new-task")!;
  topNewTaskBtn.click();
  const freshDialog = await waitFor(
    () => document.querySelector<HTMLDialogElement>("dialog[open]"),
    "Top New task dialog did not open",
  );
  const freshTitleField = await waitFor(
    () => freshDialog.querySelector<HTMLInputElement>('input[name="title"]'),
    "Missing title field in reopened CreateTask dialog",
  );
  if (freshTitleField.value !== "")
    throw Error(
      "Reopened CreateTask kept stale title: " + freshTitleField.value,
    );
  freshDialog.querySelector<HTMLButtonElement>(".dialog-head button")!.click();
  await waitFor(
    () => !document.querySelector("dialog[open]"),
    "Reopened CreateTask dialog did not close",
  );

  // 8. Read-only mode hides quick-add trigger and form completely
  render(false);
  await waitFor(
    () =>
      !document.querySelector(".kanban .add-row") &&
      !document.querySelector(".kanban .quick-add-form"),
    "Quick-add controls remained visible in read-only mode",
  );

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
