import {
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type DragEvent,
} from "react";
import { problem } from "../../shared/http";
import { moveTask, type TaskSummary } from "./model";
import { bindTouchDrag } from "./touch-drag";

const taskType = "application/x-unidone-task";
const columnType = "application/x-unidone-column";

export type DropTarget = {
  column: string;
  taskId?: string | undefined;
  place?: "before" | "after" | undefined;
};

export type ColumnDropTarget = {
  column: string;
  place: "before" | "after";
};

type DragSource =
  { kind: "task"; task: TaskSummary } | { kind: "column"; id: string };

export function computeTaskPosition(
  tasks: readonly TaskSummary[],
  task: Pick<TaskSummary, "id" | "column_id">,
  drop: DropTarget,
): number {
  const columnTasks = tasks
    .filter((item) => item.column_id === drop.column)
    .toSorted((a, b) => a.position - b.position || a.number - b.number);
  const others = columnTasks.filter((item) => item.id !== task.id);
  if (!drop.taskId) return others.length;
  const idx = others.findIndex((item) => item.id === drop.taskId);
  if (idx === -1) return others.length;
  return drop.place === "after" ? idx + 1 : idx;
}

export function computeColumnPosition(
  columns: readonly { id: string }[],
  sourceId: string,
  targetId: string,
  place: "before" | "after",
): number {
  const others = columns.filter((col) => col.id !== sourceId);
  const idx = others.findIndex((col) => col.id === targetId);
  if (idx === -1) return columns.findIndex((col) => col.id === sourceId);
  return place === "after" ? idx + 1 : idx;
}

function columnPlace(
  event: DragEvent,
  horizontal: boolean,
  fallback?: "before" | "after",
): "before" | "after" {
  if (fallback && event.clientX === 0 && event.clientY === 0) return fallback;
  const bounds = event.currentTarget.getBoundingClientRect();
  if (horizontal) {
    return event.clientX < bounds.left + bounds.width / 2 ? "before" : "after";
  }
  return event.clientY < bounds.top + bounds.height / 2 ? "before" : "after";
}

type BoardDragOptions = {
  project: string;
  boardView: boolean;
  canDragTasks: boolean;
  canDragColumns: boolean;
  tasks: readonly TaskSummary[];
  columns: readonly { id: string }[];
  moveColumn?: ((id: string, position: number) => Promise<void>) | undefined;
  onColumnMoved?: (() => void) | undefined;
  reload: () => void;
};

export function useBoardDrag({
  project,
  boardView,
  canDragTasks,
  canDragColumns,
  tasks,
  columns,
  moveColumn,
  onColumnMoved,
  reload,
}: BoardDragOptions) {
  const source = useRef<DragSource | null>(null);
  const board = useRef<HTMLElement>(null);
  const [target, setTarget] = useState<DropTarget | null>(null);
  const [columnTarget, setColumnTarget] = useState<ColumnDropTarget | null>(
    null,
  );
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [draggedColumnId, setDraggedColumnId] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");

  function end() {
    source.current = null;
    setTarget(null);
    setColumnTarget(null);
    setDraggedId(null);
    setDraggedColumnId(null);
  }

  function beginTask(task: TaskSummary) {
    if (!canDragTasks || pending || source.current) return false;
    source.current = { kind: "task", task };
    setError("");
    setDraggedId(task.id);
    return true;
  }

  function start(event: DragEvent, task: TaskSummary) {
    if (
      !boardView &&
      event.target instanceof Element &&
      event.target.closest(
        "dialog, input, textarea, select, button, .row-select-cell",
      )
    ) {
      return;
    }
    if (!beginTask(task)) {
      event.preventDefault();
      return;
    }
    event.stopPropagation();
    event.dataTransfer.clearData();
    event.dataTransfer.setData(taskType, task.id);
    event.dataTransfer.effectAllowed = "move";
    const bounds = event.currentTarget.getBoundingClientRect();
    event.dataTransfer.setDragImage(
      event.currentTarget,
      Math.max(0, event.clientX - bounds.left),
      Math.max(0, event.clientY - bounds.top),
    );
  }

  function startColumn(event: DragEvent, columnId: string) {
    if (
      event.target instanceof Element &&
      event.target.closest(
        "dialog, input, textarea, select, form, .col-actions, .group-select-cell",
      )
    ) {
      return;
    }
    if (!canDragColumns || !moveColumn || pending || source.current) {
      event.preventDefault();
      return;
    }
    source.current = { kind: "column", id: columnId };
    setError("");
    setDraggedColumnId(columnId);
    event.stopPropagation();
    event.dataTransfer.clearData();
    event.dataTransfer.setData(columnType, columnId);
    event.dataTransfer.effectAllowed = "move";
    const preview = boardView
      ? (event.currentTarget.closest(".task-group") ?? event.currentTarget)
      : event.currentTarget;
    const bounds = preview.getBoundingClientRect();
    event.dataTransfer.setDragImage(
      preview,
      Math.max(0, event.clientX - bounds.left),
      Math.max(0, event.clientY - bounds.top),
    );
  }

  function hover(event: DragEvent, column: string) {
    const active = source.current;
    if (!active) return;
    if (active.kind === "task") {
      if (!canDragTasks) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = "move";
      setTarget((prev) =>
        prev?.column === column && prev.taskId ? prev : { column },
      );
      return;
    }
    if (!canDragColumns) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    if (active.id === column) {
      setColumnTarget(null);
      return;
    }
    const place = columnPlace(event, boardView);
    setColumnTarget((prev) =>
      prev?.column === column && prev.place === place
        ? prev
        : { column, place },
    );
  }

  function hoverCard(event: DragEvent, column: string, taskId: string) {
    const active = source.current;
    if (!active || active.kind !== "task" || !canDragTasks) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = "move";
    if (active.task.id === taskId) {
      setTarget({ column });
      return;
    }
    const bounds = event.currentTarget.getBoundingClientRect();
    const place =
      event.clientY < bounds.top + bounds.height / 2 ? "before" : "after";
    setTarget({ column, taskId, place });
  }

  async function finishTask(drop: DropTarget | null) {
    const active = source.current;
    const task = active?.kind === "task" ? active.task : null;
    end();
    if (!task || !drop || !canDragTasks || pending) return;
    const position = computeTaskPosition(tasks, task, drop);
    if (task.column_id === drop.column) {
      const columnTasks = tasks
        .filter((item) => item.column_id === drop.column)
        .toSorted((a, b) => a.position - b.position || a.number - b.number);
      const currentIndex = columnTasks.findIndex((item) => item.id === task.id);
      if (currentIndex === position) return;
    }
    setPending(true);
    try {
      await moveTask(project, task.id, drop.column, position);
      reload();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setPending(false);
    }
  }

  async function finishColumn(drop: ColumnDropTarget | null) {
    const active = source.current;
    const columnId = active?.kind === "column" ? active.id : null;
    end();
    if (!columnId || !drop || !canDragColumns || !moveColumn || pending) return;
    if (columnId === drop.column) return;
    const currentIndex = columns.findIndex((col) => col.id === columnId);
    const position = computeColumnPosition(
      columns,
      columnId,
      drop.column,
      drop.place,
    );
    if (currentIndex === -1 || position < 0 || currentIndex === position)
      return;
    setPending(true);
    try {
      await moveColumn(columnId, position);
      onColumnMoved?.();
      reload();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setPending(false);
    }
  }

  function dropOnColumn(event: DragEvent, column: string) {
    const active = source.current;
    if (!active) return;
    event.preventDefault();
    if (active.kind === "task") {
      const valid = event.dataTransfer.getData(taskType) === active.task.id;
      const resolved =
        valid && target?.column === column ? target : valid ? { column } : null;
      void finishTask(resolved);
      return;
    }
    const valid = event.dataTransfer.getData(columnType) === active.id;
    if (!valid || active.id === column) {
      end();
      return;
    }
    const fallback =
      columnTarget?.column === column ? columnTarget.place : undefined;
    const place = columnPlace(event, boardView, fallback);
    void finishColumn({ column, place });
  }

  function dropOnCard(event: DragEvent, column: string, taskId: string) {
    const active = source.current;
    if (!active || active.kind !== "task") return;
    event.preventDefault();
    event.stopPropagation();
    const valid = event.dataTransfer.getData(taskType) === active.task.id;
    if (!valid) {
      end();
      return;
    }
    const bounds = event.currentTarget.getBoundingClientRect();
    const place =
      event.clientY < bounds.top + bounds.height / 2 ? "before" : "after";
    void finishTask(
      active.task.id === taskId ? { column } : { column, taskId, place },
    );
  }

  const touchEnabled = boardView && canDragTasks;
  const beginTouch = useEffectEvent((id: string) => {
    const task = tasks.find((t) => t.id === id);
    return !!task && beginTask(task);
  });
  const hoverTouch = useEffectEvent((column: string | null) =>
    setTarget(
      column &&
        source.current?.kind === "task" &&
        column !== source.current.task.column_id
        ? { column }
        : null,
    ),
  );
  const finishTouch = useEffectEvent(
    (column: string | null) => void finishTask(column ? { column } : null),
  );
  useEffect(() => {
    if (touchEnabled && board.current)
      return bindTouchDrag(board.current, beginTouch, hoverTouch, finishTouch);
  }, [touchEnabled]);

  function leave(event: DragEvent, column: string) {
    if (
      !(event.relatedTarget instanceof Node) ||
      !event.currentTarget.contains(event.relatedTarget)
    ) {
      setTarget((prev) => (prev?.column === column ? null : prev));
      setColumnTarget((prev) => (prev?.column === column ? null : prev));
    }
  }

  return {
    board,
    start,
    startColumn,
    hover,
    hoverCard,
    drop: dropOnColumn,
    dropCard: dropOnCard,
    leave,
    end,
    over: target?.column ?? null,
    dropTarget: target,
    columnDropTarget: columnTarget,
    draggedId,
    draggedColumnId,
    pending,
    error,
  };
}
