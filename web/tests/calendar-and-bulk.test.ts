import { expect, spyOn, test } from "bun:test";
import {
  buildTimeline,
  dayKey,
  groupTasksByDay,
  monthGrid,
  rescheduleDueAt,
} from "../src/features/tasks/calendar-model";
import { bulkEditTasks, type TaskSummary } from "../src/features/tasks/model";

function makeTask(
  overrides: Partial<TaskSummary> & { id: string; number: number },
): TaskSummary {
  return {
    title: "Задача " + overrides.number,
    reference: "PR-" + overrides.number,
    board_id: "board-1",
    column_id: "col-1",
    position: overrides.number - 1,
    priority: "none",
    label_ids: [],
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    is_blocked: false,
    comment_count: 0,
    ...overrides,
  };
}

test("monthGrid starts on Monday and marks weekends and today", () => {
  // May 2026: May 1 is Friday (index 4), 31 days -> 5 weeks = 35 cells
  const grid = monthGrid(2026, 4, "2026-05-12");
  expect(grid).toHaveLength(35);
  expect(grid[0]?.key).toBe("2026-04-27");
  expect(grid[0]?.inMonth).toBe(false);
  expect(grid[4]?.key).toBe("2026-05-01");
  expect(grid[4]?.inMonth).toBe(true);
  expect(grid[5]?.isWeekend).toBe(true);
  expect(grid[6]?.isWeekend).toBe(true);
  const today = grid.find((cell) => cell.key === "2026-05-12");
  expect(today?.isToday).toBe(true);
  expect(grid.at(-1)?.key).toBe("2026-05-31");
});

test("groupTasksByDay groups scheduled tasks by local day and separates unscheduled", () => {
  const morning = new Date(2026, 4, 15, 9, 0, 0).toISOString();
  const evening = new Date(2026, 4, 15, 18, 30, 0).toISOString();
  const tasks = [
    makeTask({ id: "t1", number: 1, due_at: evening }),
    makeTask({ id: "t2", number: 2, due_at: null }),
    makeTask({ id: "t3", number: 3, due_at: morning }),
  ];
  const { byDay, unscheduled } = groupTasksByDay(tasks);
  expect(unscheduled.map((task) => task.id)).toEqual(["t2"]);
  expect(byDay.get("2026-05-15")?.map((task) => task.id)).toEqual(["t3", "t1"]);
});

test("buildTimeline separates overdue open tasks from completed and upcoming days", () => {
  const now = new Date(2026, 4, 15, 12, 0, 0).getTime();
  const tasks = [
    makeTask({
      id: "overdue-open",
      number: 1,
      due_at: new Date(2026, 4, 14, 18, 0, 0).toISOString(),
    }),
    makeTask({
      id: "past-done",
      number: 2,
      is_complete: true,
      due_at: new Date(2026, 4, 14, 10, 0, 0).toISOString(),
    }),
    makeTask({
      id: "today-later",
      number: 3,
      due_at: new Date(2026, 4, 15, 18, 0, 0).toISOString(),
    }),
    makeTask({
      id: "tomorrow",
      number: 4,
      due_at: new Date(2026, 4, 16, 11, 0, 0).toISOString(),
    }),
  ];
  const timeline = buildTimeline(tasks, now, 7);
  expect(timeline.overdue.map((task) => task.id)).toEqual(["overdue-open"]);
  expect(timeline.days.map((group) => group.key)).toEqual([
    "2026-05-14",
    "2026-05-15",
    "2026-05-16",
  ]);
  expect(timeline.days[1]?.isToday).toBe(true);
  expect(timeline.horizon).toHaveLength(7);
  expect(timeline.horizon[0]?.key).toBe("2026-05-15");
  expect(timeline.horizon[0]?.count).toBe(1);
  expect(timeline.horizon[1]?.count).toBe(1);
});

test("rescheduleDueAt preserves local time or defaults to 18:00", () => {
  const existing = new Date(2026, 4, 10, 14, 45, 0).toISOString();
  const moved = new Date(rescheduleDueAt(existing, "2026-05-20"));
  expect(dayKey(moved)).toBe("2026-05-20");
  expect(moved.getHours()).toBe(14);
  expect(moved.getMinutes()).toBe(45);

  const scheduled = new Date(rescheduleDueAt(null, "2026-05-21"));
  expect(dayKey(scheduled)).toBe("2026-05-21");
  expect(scheduled.getHours()).toBe(18);
  expect(scheduled.getMinutes()).toBe(0);
});

test("bulkEditTasks posts payload and decodes updated count", async () => {
  const spy = spyOn(globalThis, "fetch").mockResolvedValueOnce(
    Response.json({ updated: 3 }),
  );
  try {
    const outcome = await bulkEditTasks("/spaces/s1/projects/p1", {
      task_ids: ["a", "b", "c"],
      priority: "high",
      add_label_ids: ["l1"],
    });
    expect(outcome).toEqual({ updated: 3 });
    expect(spy).toHaveBeenCalledTimes(1);
    const [url, init] = spy.mock.calls[0]!;
    expect(url).toBe("/api/spaces/s1/projects/p1/tasks/bulk");
    expect(init?.method).toBe("POST");
    expect(JSON.parse(String(init?.body))).toEqual({
      task_ids: ["a", "b", "c"],
      priority: "high",
      add_label_ids: ["l1"],
    });
  } finally {
    spy.mockRestore();
  }
});
