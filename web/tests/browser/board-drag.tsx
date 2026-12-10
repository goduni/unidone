import { createRoot } from "react-dom/client";
import { BoardTasks } from "../../src/features/tasks";
import "../../src/app/style.css";
import "../../src/app/workspace.css";
import { waitFor } from "./wait-for";

const project = "/spaces/s/projects/p",
  path = "/api" + project + "/tasks/1";
const original = window.fetch.bind(window);
const state = {
  taskColumn: "c",
  writes: 0,
  columnsOrder: [
    { id: "a", name: "План", is_complete: false, position: 0 },
    { id: "c", name: "Работа", is_complete: false, position: 1 },
  ],
};
const columnMoves: { id: string; position: number }[] = [];
const browser: Window = window;
browser.fetch = async (url, init) => {
  if (url === path && init?.method === "PATCH") {
    state.writes++;
    const body = JSON.parse(String(init.body)) as { column_id?: string };
    if (!body.column_id) return new Response(null, { status: 400 });
    state.taskColumn = body.column_id;
    return new Response(null, { status: 204 });
  }
  const response = await original(url, init);
  if (url === "/api" + project + "/boards/b") {
    const details = await response.json();
    return Response.json({ ...details, columns: state.columnsOrder });
  }
  if (url === "/api" + project + "/boards/b/tasks") {
    const rows = await response.json();
    return Response.json([{ ...rows[0], column_id: state.taskColumn }]);
  }
  return response;
};

async function check() {
  const page = document.body.appendChild(document.createElement("div"));
  page.className = "page";
  const root = createRoot(page.appendChild(document.createElement("main")));
  const columnActions = {
    create: async () => "new",
    rename: async () => {},
    move: async (id: string, position: number) => {
      columnMoves.push({ id, position });
      const idx = state.columnsOrder.findIndex((c) => c.id === id);
      if (idx !== -1) {
        const next = [...state.columnsOrder];
        const [movedCol] = next.splice(idx, 1);
        if (movedCol) {
          next.splice(position, 0, movedCol);
          state.columnsOrder = next.map((c, i) => ({ ...c, position: i }));
        }
      }
    },
  };
  const render = (
    writable: boolean,
    view: "board" | "list" = "board",
    withColumns = writable,
  ) =>
    root.render(
      <BoardTasks
        project={project}
        projectKey="DS"
        projectAvatar={null}
        projectName="Печать"
        projectAdmin={withColumns}
        boards={[]}
        chooseBoard={() => {}}
        id="b"
        view={view}
        writable={writable}
        columnActions={withColumns ? columnActions : undefined}
        renderBoardSettings={(_board, _reload, picker) => picker}
      />,
    );
  render(true, "board");
  const card = await waitFor(
    () => document.querySelector<HTMLAnchorElement>(".kanban .card-link"),
    "Missing card",
  );
  const destination = document.querySelector<HTMLElement>(
    ".kanban .task-group",
  )!;
  const drag = (
    el: Element,
    type: string,
    transfer: DataTransfer,
    coords?: { clientX?: number; clientY?: number },
  ) =>
    el.dispatchEvent(
      new DragEvent(type, {
        bubbles: true,
        cancelable: true,
        dataTransfer: transfer,
        ...coords,
      }),
    );

  // 1. Kanban card drag
  const cardTransfer = new DataTransfer();
  if (!card.draggable || destination.contains(card))
    throw Error("Invalid drag source");
  drag(card, "dragstart", cardTransfer);
  drag(card.closest(".task-group")!, "drop", cardTransfer);
  if (state.writes) throw Error("Dropping in place changed the task");
  const contentTop = destination
    .querySelector("h2")!
    .getBoundingClientRect().top;
  const lastAction = destination.querySelector(".add-row")!;
  const contentBottom = lastAction.getBoundingClientRect().bottom;
  drag(card, "dragstart", cardTransfer);
  drag(destination, "dragover", cardTransfer);
  if (!destination.hasAttribute("data-drop-target"))
    await waitFor(
      () => destination.hasAttribute("data-drop-target"),
      "Drop target missing",
    );
  const outline = [destination, ...destination.querySelectorAll("*")].find(
    (el) => getComputedStyle(el).outlineStyle === "dashed",
  );
  const box = outline?.getBoundingClientRect();
  if (!box || Math.abs(box.top - contentTop) > 1)
    throw Error("Drop outline must start at the column heading");
  if (box.bottom < contentBottom || box.bottom > contentBottom + 10)
    throw Error(
      `Drop outline ends at ${box.bottom}, column content ends at ${contentBottom}`,
    );
  const below = document.elementFromPoint(
    box.x + box.width / 2,
    box.bottom + 15,
  );
  if (!below || !destination.contains(below))
    throw Error("Cannot drop in the space below a short column");
  drag(below, "drop", cardTransfer);
  await waitFor(
    () => destination.querySelector(".card-link"),
    "Moved card did not appear in target",
  );
  if (state.writes !== 1) throw Error("Expected one move");

  // 2. Kanban column drag: move column "c" before column "a"
  const colGroups = [...document.querySelectorAll<HTMLElement>(".task-group")];
  const firstCol = colGroups[0]!;
  const secondColHeader = colGroups[1]!.querySelector<HTMLElement>("h2")!;
  if (!secondColHeader.draggable)
    throw Error("Kanban column header not draggable");
  const colTransfer = new DataTransfer();
  const firstRect = firstCol.getBoundingClientRect();
  drag(secondColHeader, "dragstart", colTransfer);
  drag(firstCol, "dragover", colTransfer, {
    clientX: firstRect.left + 4,
    clientY: firstRect.top + 10,
  });
  await waitFor(
    () => firstCol.getAttribute("data-column-drop") === "before",
    "Kanban column drop indicator missing",
  );
  drag(firstCol, "drop", colTransfer, {
    clientX: firstRect.left + 4,
    clientY: firstRect.top + 10,
  });
  await waitFor(
    () =>
      document
        .querySelector<HTMLElement>(".kanban .task-group")
        ?.getAttribute("data-column-id") === "c",
    "Kanban columns did not reorder",
  );
  const movedCount = () => columnMoves.length;
  if (
    movedCount() !== 1 ||
    columnMoves[0]?.id !== "c" ||
    columnMoves[0]?.position !== 0
  )
    throw Error("Unexpected kanban column move");

  // 3. List view task drag: move task from "a" back to "c"
  render(true, "list");
  const listRow = await waitFor(
    () => document.querySelector<HTMLLIElement>(".task-list .task-row"),
    "Missing list task row",
  );
  if (!listRow.draggable) throw Error("List task row not draggable");
  const listTargetGroup = document.querySelector<HTMLElement>(
    '.task-list .task-group[data-column-id="c"]',
  )!;
  const listTaskTransfer = new DataTransfer();
  drag(listRow, "dragstart", listTaskTransfer);
  drag(listTargetGroup, "dragover", listTaskTransfer);
  await waitFor(
    () => listTargetGroup.hasAttribute("data-drop-target"),
    "List task drop target missing",
  );
  drag(listTargetGroup, "drop", listTaskTransfer);
  await waitFor(
    () => listTargetGroup.querySelector(".task-row"),
    "Moved list task did not appear in target column",
  );
  if (Number(state.writes) !== 2 || state.taskColumn !== "c")
    throw Error("Expected list task move to column c");

  // 4. List view column drag: move column "a" (index 1) before column "c" (index 0)
  const listGroups = [
    ...document.querySelectorAll<HTMLElement>(".task-list .task-group"),
  ];
  const topGroup = listGroups[0]!;
  const bottomHeader = listGroups[1]!.querySelector<HTMLElement>("h2")!;
  if (!bottomHeader.draggable) throw Error("List column header not draggable");
  const listColTransfer = new DataTransfer();
  const topRect = topGroup.getBoundingClientRect();
  drag(bottomHeader, "dragstart", listColTransfer);
  drag(topGroup, "dragover", listColTransfer, {
    clientX: topRect.left + 20,
    clientY: topRect.top + 4,
  });
  await waitFor(
    () => topGroup.getAttribute("data-column-drop") === "before",
    "List column drop indicator missing",
  );
  drag(topGroup, "drop", listColTransfer, {
    clientX: topRect.left + 20,
    clientY: topRect.top + 4,
  });
  await waitFor(
    () =>
      document
        .querySelector<HTMLElement>(".task-list .task-group")
        ?.getAttribute("data-column-id") === "a",
    "List columns did not reorder",
  );
  if (
    movedCount() !== 2 ||
    columnMoves[1]?.id !== "a" ||
    columnMoves[1]?.position !== 0
  )
    throw Error("Unexpected list column move");

  // 5. Read-only mode disables both task and column drags
  render(false, "board", false);
  await waitFor(
    () =>
      document.querySelector<HTMLAnchorElement>(".kanban .card-link")
        ?.draggable === false &&
      document.querySelector<HTMLElement>(".kanban .task-group h2")
        ?.draggable === false,
    "Read-only card or column is draggable",
  );
  render(false, "list", false);
  await waitFor(
    () =>
      document.querySelector<HTMLLIElement>(".task-list .task-row")
        ?.draggable === false &&
      document.querySelector<HTMLElement>(".task-list .task-group h2")
        ?.draggable === false,
    "Read-only list row or column is draggable",
  );
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
