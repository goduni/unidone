import { describe, expect, test } from "bun:test";
import {
  computeColumnPosition,
  computeTaskPosition,
} from "../src/features/tasks/board-drag";
import { moveColumn } from "../src/features/spaces/data";
import type { TaskSummary } from "../src/features/tasks/model";

function makeTask(
  id: string,
  column_id: string,
  position: number,
  number: number,
): TaskSummary {
  return {
    id,
    number,
    reference: `DS-${number}`,
    title: `Task ${number}`,
    board_id: "b",
    column_id,
    position,
    priority: "none",
    label_ids: [],
    is_complete: false,
    is_blocked: false,
    assignee_id: null,
    parent_id: null,
    due_at: null,
    comment_count: 0,
  };
}

describe("computeColumnPosition", () => {
  const columns = [{ id: "a" }, { id: "b" }, { id: "c" }];

  test("moves first column after last column", () => {
    expect(computeColumnPosition(columns, "a", "c", "after")).toBe(2);
  });

  test("moves first column before last column (middle slot)", () => {
    expect(computeColumnPosition(columns, "a", "c", "before")).toBe(1);
  });

  test("keeps first column in place when dropped before its right neighbor", () => {
    expect(computeColumnPosition(columns, "a", "b", "before")).toBe(0);
  });

  test("moves last column before first column", () => {
    expect(computeColumnPosition(columns, "c", "a", "before")).toBe(0);
  });

  test("moves last column after first column (middle slot)", () => {
    expect(computeColumnPosition(columns, "c", "a", "after")).toBe(1);
  });

  test("keeps last column in place when dropped after its left neighbor", () => {
    expect(computeColumnPosition(columns, "c", "b", "after")).toBe(2);
  });

  test("returns current index when target is unknown", () => {
    expect(computeColumnPosition(columns, "b", "missing", "before")).toBe(1);
  });
});

describe("computeTaskPosition", () => {
  const tasks = [
    makeTask("t1", "a", 0, 1),
    makeTask("t2", "a", 1, 2),
    makeTask("t3", "b", 0, 3),
    makeTask("t4", "b", 1, 4),
  ];

  test("appends to empty or unindexed column drop", () => {
    expect(computeTaskPosition(tasks, tasks[0]!, { column: "b" })).toBe(2);
    expect(computeTaskPosition(tasks, tasks[0]!, { column: "c" })).toBe(0);
  });

  test("inserts before or after a specific task in another column", () => {
    expect(
      computeTaskPosition(tasks, tasks[0]!, {
        column: "b",
        taskId: "t3",
        place: "before",
      }),
    ).toBe(0);
    expect(
      computeTaskPosition(tasks, tasks[0]!, {
        column: "b",
        taskId: "t3",
        place: "after",
      }),
    ).toBe(1);
  });

  test("reorders tasks within the same column", () => {
    expect(
      computeTaskPosition(tasks, tasks[0]!, {
        column: "a",
        taskId: "t2",
        place: "after",
      }),
    ).toBe(1);
    expect(
      computeTaskPosition(tasks, tasks[1]!, {
        column: "a",
        taskId: "t1",
        place: "before",
      }),
    ).toBe(0);
  });
});

describe("moveColumn", () => {
  test("sends PUT to column position endpoint", async () => {
    const calls: { url: string; method: string; body: string }[] = [];
    const originalFetch = globalThis.fetch;
    globalThis.fetch = (async (
      input: string | URL | Request,
      init?: RequestInit,
    ) => {
      calls.push({
        url: String(input),
        method: init?.method ?? "GET",
        body: String(init?.body ?? ""),
      });
      return new Response(null, { status: 204 });
    }) as typeof fetch;
    try {
      await moveColumn("/spaces/s/projects/p/boards/b", "col-2", 0);
      expect(calls).toEqual([
        {
          url: "/api/spaces/s/projects/p/boards/b/columns/col-2/position",
          method: "PUT",
          body: JSON.stringify({ position: 0 }),
        },
      ]);
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
