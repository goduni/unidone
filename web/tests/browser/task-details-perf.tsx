import { createRoot } from "react-dom/client";
import { CreateTask, TaskDetails } from "../../src/features/tasks";
import { waitFor } from "./wait-for";

const originalFetch = window.fetch.bind(window);
const browser: Window = window;

type Listener = (event: MessageEvent) => void;
const sseListeners = new Set<Listener>();
class MockEventSource {
  addEventListener(type: string, listener: Listener) {
    if (type === "change") sseListeners.add(listener);
  }
  close() {
    sseListeners.clear();
  }
}
Object.defineProperty(window, "EventSource", {
  value: MockEventSource,
  configurable: true,
});

function emitSse(payload: Record<string, unknown>) {
  const message = new MessageEvent("change", {
    data: JSON.stringify(payload),
  });
  for (const listener of sseListeners) listener(message);
}

let fullTaskListCalls = 0;
const referenceBatches: string[] = [];
const parentSearches: string[] = [];
let createdPayload: Record<string, unknown> | null = null;
let detailVersion = 1;

const project = "/spaces/s/projects/p";
const apiProject = "/api" + project;

browser.fetch = async (url, init) => {
  const parsed = new URL(String(url), location.href);
  const path = parsed.pathname;
  const method = init?.method ?? "GET";

  if (path === apiProject + "/tasks" && method === "GET") {
    fullTaskListCalls++;
    return Response.json({ message: "Forbidden full list" }, { status: 500 });
  }
  if (path === apiProject + "/tasks" && method === "POST") {
    createdPayload = JSON.parse(String(init?.body)) as Record<string, unknown>;
    return Response.json({ id: "created-1" }, { status: 201 });
  }
  if (path === apiProject + "/tasks/1" && method === "GET") {
    return Response.json({
      id: "1",
      title: detailVersion === 1 ? "Карточка задачи" : "Карточка после SSE",
      reference: "DS-1",
      number: 1,
      board_id: "b",
      column_id: "c",
      position: 0,
      priority: "medium",
      label_ids: [],
      comment_count: 1,
      description:
        "Связано с DS-10, DS-20, DS-42, OTH-7 и стандартом UTF-8 (и DS-9999999999999999999999999).",
      parent_id: "10",
      assignee_id: null,
      due_at: null,
      is_complete: false,
      parent: {
        id: "10",
        reference: "DS-10",
        title: "Родительский эпик",
        column_id: "a",
        is_complete: false,
      },
      children: [
        {
          id: "20",
          reference: "DS-20",
          title: "Первая подзадача",
          column_id: "c",
          is_complete: false,
        },
        ...(detailVersion > 1
          ? [
              {
                id: "21",
                reference: "DS-21",
                title: "Новая подзадача",
                column_id: "a",
                is_complete: false,
              },
            ]
          : []),
      ],
    });
  }
  if (path === apiProject + "/tasks/1/comments" && method === "GET") {
    return Response.json({
      comments: [
        {
          id: "cm-1",
          body: "Также проверь DS-43 и OTH-7.",
          mention_ids: [],
          author: { user_id: "u", name: "Александра", login: "alex" },
          created_at: "2027-01-01T10:00:00Z",
          edited_at: null,
          reply_to_id: null,
          attachments: [],
          reactions: [],
          permissions: {
            update: { allowed: false },
            delete: { allowed: false },
          },
        },
      ],
      next_cursor: null,
      permissions: { create: { allowed: true } },
    });
  }
  if (path === "/api/spaces/s/task-references" && method === "GET") {
    const keys = parsed.searchParams.get("keys") ?? "";
    referenceBatches.push(keys);
    const catalog = [
      {
        id: "42",
        project_id: "p",
        reference: "DS-42",
        title: "Соседняя задача",
        status_name: "Работа",
        is_complete: false,
      },
      {
        id: "43",
        project_id: "p",
        reference: "DS-43",
        title: "Задача из комментария",
        status_name: "Готово",
        is_complete: true,
      },
      {
        id: "7",
        project_id: "q",
        reference: "OTH-7",
        title: "Кросс-проектная задача",
        status_name: "Открыта",
        is_complete: false,
      },
    ];
    const requested = new Set(keys.split(",").map((k) => k.toUpperCase()));
    return Response.json(
      catalog.filter((entry) => requested.has(entry.reference)),
    );
  }
  if (path === "/api/spaces/s/task-search" && method === "GET") {
    const q = (parsed.searchParams.get("q") ?? "").toLowerCase();
    const projectParam = parsed.searchParams.get("project");
    if (projectParam !== "p")
      return Response.json({ message: "Expected project=p" }, { status: 400 });
    parentSearches.push(q);
    const pool = [
      {
        id: "10",
        reference: "DS-10",
        title: "Родительский эпик",
        project_id: "p",
        project_name: "Проект",
      },
      {
        id: "42",
        reference: "DS-42",
        title: "Соседняя задача",
        project_id: "p",
        project_name: "Проект",
      },
    ];
    return Response.json(
      pool.filter((entry) =>
        [entry.title, entry.reference].some((text) =>
          text.toLowerCase().includes(q),
        ),
      ),
    );
  }
  return originalFetch(url, init);
};

async function check() {
  Object.defineProperty(HTMLElement.prototype, "showPopover", {
    value: undefined,
    configurable: true,
  });
  const host = document.body.appendChild(document.createElement("main"));
  const root = createRoot(host);
  root.render(
    <TaskDetails project={project} id="1" writable removed={() => {}} />,
  );

  await waitFor(
    () =>
      document.querySelector(
        'a.task-reference[href="/spaces/s/projects/p/tasks/10"]',
      ) &&
      document.querySelector(
        'a.task-reference[href="/spaces/s/projects/p/tasks/20"]',
      ),
    "Parent and subtask links did not render",
  );
  await waitFor(
    () =>
      document.querySelector(
        'a.task-key-chip[href="/spaces/s/projects/p/tasks/42"]',
      ) &&
      document.querySelector(
        'a.task-key-chip[href="/spaces/s/projects/p/tasks/43"]',
      ) &&
      document.querySelector(
        'a.task-key-chip[href="/spaces/s/projects/q/tasks/7"]',
      ),
    "Batched same-project and cross-project task chips did not resolve",
  );
  if (
    document.querySelector('a.task-key-chip[title*="UTF-8"]') ||
    !document.body.textContent.includes("UTF-8")
  )
    throw Error("Non-task token UTF-8 was not left as plain text");
  if (
    referenceBatches.some((keys) => keys.includes("9999999999999999999999999"))
  )
    throw Error("Overflowing numeric token should not be sent to backend");
  if (
    referenceBatches.some(
      (keys) => keys.includes("DS-10") || keys.includes("DS-20"),
    )
  )
    throw Error(
      "Known parent/child references should resolve locally without API calls",
    );
  if (fullTaskListCalls !== 0)
    throw Error("TaskDetails called GET .../projects/p/tasks");

  detailVersion = 2;
  emitSse({ scope: "task", project_id: "p", task_id: "1" });
  await waitFor(
    () =>
      document.querySelector("h1")?.getAttribute("aria-label") ===
        "Карточка после SSE" &&
      document.querySelector(
        'a.task-reference[href="/spaces/s/projects/p/tasks/21"]',
      ),
    "SSE reload did not refresh task detail and subtasks",
  );
  if (fullTaskListCalls !== 0)
    throw Error("SSE reload called GET .../projects/p/tasks");

  root.render(
    <CreateTask
      project={project}
      board="b"
      column="c"
      close={() => {}}
      reload={() => {}}
    />,
  );
  const parentInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'input[role="combobox"][aria-label="Родительская задача"]',
      ),
    "Parent picker did not mount in CreateTask",
  );
  if (parentSearches.length !== 0)
    throw Error("Parent picker searched before being opened");
  parentInput.focus();
  parentInput.click();
  await waitFor(
    () => document.querySelectorAll('[role="option"]').length === 3,
    "Parent picker did not load initial search results",
  );
  document.execCommand("insertText", false, "эпик");
  await waitFor(
    () =>
      parentSearches.includes("эпик") &&
      document.querySelectorAll('[role="option"]').length === 2,
    "Parent picker did not filter via server task-search",
  );
  const epicOption = [
    ...document.querySelectorAll<HTMLButtonElement>('[role="option"]'),
  ].find((opt) => opt.textContent?.includes("Родительский эпик"));
  if (!epicOption) throw Error("Epic option missing");
  epicOption.click();
  const form = parentInput.form!;
  await waitFor(
    () => new FormData(form).get("parent") === "10",
    "Selected parent id was not stored in form",
  );
  form.querySelector<HTMLInputElement>('[name="title"]')!.value = "Подзадача";
  form.requestSubmit();
  await waitFor(
    () => createdPayload?.parent_id === "10",
    "CreateTask did not submit selected parent_id",
  );
  if (fullTaskListCalls !== 0)
    throw Error("CreateTask called GET .../projects/p/tasks");

  return "ok";
}

void check().then(
  (body) => originalFetch("/result", { method: "POST", body }),
  (error: unknown) =>
    originalFetch("/result", { method: "POST", body: String(error) }),
);
