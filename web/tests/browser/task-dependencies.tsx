import { createRoot } from "react-dom/client";
import { BoardTasks, TaskDetails } from "../../src/features/tasks";
import "../../src/app/style.css";
import "../../src/app/workspace.css";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p";
const boardId = "b";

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
};

const board = {
  id: boardId,
  name: "Основная",
  columns: [
    { id: "open", name: "В работе", is_complete: false, position: 0 },
    { id: "done", name: "Готово", is_complete: true, position: 1 },
  ],
};

const tasks: MockTask[] = [
  {
    id: "t1",
    number: 1,
    reference: "DS-1",
    title: "Подготовить схему БД",
    description: null,
    board_id: boardId,
    column_id: "open",
    position: 0,
    priority: "high",
    label_ids: [],
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    comment_count: 0,
  },
  {
    id: "t2",
    number: 2,
    reference: "DS-2",
    title: "Реализовать API",
    description: null,
    board_id: boardId,
    column_id: "open",
    position: 1,
    priority: "medium",
    label_ids: [],
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    comment_count: 0,
  },
  {
    id: "t3",
    number: 3,
    reference: "DS-3",
    title: "Собрать UI",
    description: null,
    board_id: boardId,
    column_id: "open",
    position: 2,
    priority: "none",
    label_ids: [],
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    comment_count: 0,
  },
];

// Directed edges: [blockerId, blockedId]
let edges: [string, string][] = [["t1", "t2"]];

function summaryFor(id: string) {
  const found = tasks.find((task) => task.id === id)!;
  return {
    id: found.id,
    reference: found.reference,
    title: found.title,
    is_complete: found.is_complete,
  };
}

function isBlocked(id: string) {
  return edges.some(([blockerId, blockedId]) => {
    if (blockedId !== id) return false;
    const blocker = tasks.find((task) => task.id === blockerId);
    return Boolean(blocker && !blocker.is_complete);
  });
}

function wouldCycle(blockerId: string, blockedId: string) {
  if (blockerId === blockedId) return true;
  const visited = new Set<string>([blockedId]);
  const stack = [blockedId];
  while (stack.length > 0) {
    const current = stack.pop()!;
    for (const [from, to] of edges) {
      if (from === current) {
        if (to === blockerId) return true;
        if (!visited.has(to)) {
          visited.add(to);
          stack.push(to);
        }
      }
    }
  }
  return false;
}

function taskJson(task: MockTask) {
  return {
    ...task,
    is_blocked: isBlocked(task.id),
  };
}

function taskDetailJson(task: MockTask) {
  return {
    ...taskJson(task),
    blocked_by: edges
      .filter(([, blockedId]) => blockedId === task.id)
      .map(([blockerId]) => summaryFor(blockerId)),
    blocks: edges
      .filter(([blockerId]) => blockerId === task.id)
      .map(([, blockedId]) => summaryFor(blockedId)),
  };
}

const original = window.fetch.bind(window);
const browser: Window = window;
browser.fetch = async (input, init) => {
  const url = String(input);
  const method = init?.method ?? "GET";
  const path = new URL(url, location.href).pathname;

  if (path === "/api" + project + "/boards") return Response.json([board]);
  if (path === "/api" + project + "/boards/" + boardId)
    return Response.json(board);
  if (path === "/api" + project + "/boards/" + boardId + "/tasks")
    return Response.json(
      tasks.map((task) => ({
        ...taskJson(task),
        child_count: 0,
        cover_id: null,
        cover_name: null,
      })),
    );
  if (path === "/api" + project + "/tasks")
    return Response.json(tasks.map(taskJson));
  if (path === "/api" + project + "/members") return Response.json([]);
  if (path === "/api" + project + "/labels") return Response.json([]);

  const depAddMatch =
    /^\/api\/spaces\/s\/projects\/p\/tasks\/([^/]+)\/dependencies$/.exec(path);
  if (depAddMatch && method === "POST") {
    const blockedId = depAddMatch[1]!;
    const body = JSON.parse(String(init?.body)) as { blocker_id: string };
    if (wouldCycle(body.blocker_id, blockedId)) {
      return Response.json(
        { code: "dependency_cycle", message: "cycle" },
        { status: 409 },
      );
    }
    if (!edges.some(([b, d]) => b === body.blocker_id && d === blockedId)) {
      edges = [...edges, [body.blocker_id, blockedId]];
    }
    const target = tasks.find((task) => task.id === blockedId)!;
    const detail = taskDetailJson(target);
    return Response.json({
      blocked_by: detail.blocked_by,
      blocks: detail.blocks,
    });
  }

  const depDelMatch =
    /^\/api\/spaces\/s\/projects\/p\/tasks\/([^/]+)\/dependencies\/([^/]+)$/.exec(
      path,
    );
  if (depDelMatch && method === "DELETE") {
    const [, blockedId, blockerId] = depDelMatch;
    edges = edges.filter(([b, d]) => !(b === blockerId && d === blockedId));
    return new Response(null, { status: 204 });
  }

  const taskMatch = /^\/api\/spaces\/s\/projects\/p\/tasks\/([^/]+)$/.exec(
    path,
  );
  if (taskMatch && method === "GET") {
    const found = tasks.find((task) => task.id === taskMatch[1]);
    if (found) return Response.json(taskDetailJson(found));
  }
  if (path.endsWith("/attachments")) return Response.json([]);
  if (path.endsWith("/comments"))
    return Response.json({
      comments: [],
      next_cursor: null,
      permissions: { create: { allowed: true } },
    });

  return original(input, init);
};

async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );

  // 1. Board view shows BlockedBadge on DS-2 and not on DS-1
  root.render(
    <BoardTasks
      project={project}
      projectName="Демо"
      projectAdmin={false}
      projectKey="DS"
      projectAvatar={null}
      id={boardId}
      boards={[board]}
      writable
      view="board"
      chooseBoard={() => {}}
      renderBoardSettings={(_current, _reload, selector) => selector}
    />,
  );

  await waitFor(
    () => document.querySelector('[data-task-id="t2"] .blocked-badge'),
    "board blocked badge on DS-2",
  );
  if (document.querySelector('[data-task-id="t1"] .blocked-badge')) {
    throw Error("DS-1 should not be blocked on board view");
  }

  // 2. List view also shows BlockedBadge on DS-2
  root.render(
    <BoardTasks
      project={project}
      projectName="Демо"
      projectAdmin={false}
      projectKey="DS"
      projectAvatar={null}
      id={boardId}
      boards={[board]}
      writable
      view="list"
      chooseBoard={() => {}}
      renderBoardSettings={(_current, _reload, selector) => selector}
    />,
  );
  const listBadge = await waitFor(
    () => document.querySelector('[data-task-id="t2"] .blocked-badge'),
    "list blocked badge on DS-2",
  );
  if (!listBadge.textContent?.includes("Заблокирована")) {
    throw Error("Unexpected list badge copy: " + listBadge.textContent);
  }

  // 3. TaskDetails shows dependencies, handles cycle error, adds blocks, removes blocker
  root.render(
    <TaskDetails project={project} id="t2" writable removed={() => {}} />,
  );

  await waitFor(() => {
    const section = document.querySelector(".dependencies-section");
    return section?.textContent?.includes("DS-1") ? section : null;
  }, "dependencies section with DS-1 blocker");

  // Attempt to make DS-2 block DS-1 (would create cycle DS-1 -> DS-2 -> DS-1)
  const addBlocksInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'input[aria-label="Добавить блокируемую задачу"]',
      ),
    "add blocks picker input",
  );
  addBlocksInput.focus();
  addBlocksInput.click();
  const ds1Option = await waitFor(
    () =>
      Array.from(
        document.querySelectorAll<HTMLElement>('[role="option"]'),
      ).find((el) => el.textContent?.includes("DS-1")) ?? null,
    "DS-1 option in blocks picker",
  );
  ds1Option.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  ds1Option.click();
  const cycleAlert = await waitFor(
    () => document.querySelector('.dependencies-section [role="alert"]'),
    "cycle error alert",
  );
  if (!cycleAlert.textContent?.includes("цикл")) {
    throw Error(
      "Expected localized cycle error, got: " + cycleAlert.textContent,
    );
  }

  // Add valid blocked task DS-3
  addBlocksInput.focus();
  addBlocksInput.click();
  const ds3Option = await waitFor(
    () =>
      Array.from(
        document.querySelectorAll<HTMLElement>('[role="option"]'),
      ).find((el) => el.textContent?.includes("DS-3")) ?? null,
    "DS-3 option in blocks picker",
  );
  ds3Option.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  ds3Option.click();
  await waitFor(() => {
    const section = document.querySelector(".dependencies-section");
    return section?.textContent?.includes("DS-3") ? section : null;
  }, "DS-3 added to blocks list");

  // Remove blocker DS-1 -> DS-2 becomes unblocked (badge disappears)
  const removeBlocker = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Убрать блокер DS-1"]',
      ),
    "remove blocker button",
  );
  removeBlocker.click();
  await waitFor(
    () => !document.querySelector(".issue-context .blocked-badge"),
    "blocked badge cleared after removing blocker",
  );

  // 4. Read-only mode hides dependency pickers and remove buttons
  root.render(
    <TaskDetails
      project={project}
      id="t2"
      writable={false}
      removed={() => {}}
    />,
  );
  await waitFor(() => {
    const section = document.querySelector(".dependencies-section");
    return section?.textContent?.includes("DS-3") &&
      !section.querySelector(".dependency-remove") &&
      !section.querySelector(".dependency-picker")
      ? section
      : null;
  }, "read-only dependencies section");

  return "ok";
}

void check().then(
  (text) => fetch("/result", { method: "POST", body: text }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
