import { describe, expect, test } from "bun:test";
import { myTask, type MyTask } from "../src/features/inbox/data";
import {
  mergeProjectOptions,
  mergeUniqueTasks,
} from "../src/features/inbox/my-tasks";

function makeMyTask(overrides: Partial<MyTask> & { id: string }): MyTask {
  return {
    reference: "UNI-" + overrides.id,
    title: "Task " + overrides.id,
    space_id: "space-1",
    project_id: "proj-1",
    project_name: "Alpha",
    board_id: "board-1",
    status_name: "In Progress",
    is_complete: false,
    priority: "medium",
    due_at: null,
    assignee_id: "user-1",
    ...overrides,
  };
}

describe("my tasks helpers", () => {
  test("decodes myTask payloads with and without due_at", () => {
    const undated = myTask({
      id: "t-1",
      reference: "OPS-4",
      title: "Audit alerts",
      space_id: "s-1",
      project_id: "p-1",
      project_name: "Operations",
      board_id: "b-1",
      status_name: "Todo",
      is_complete: false,
      priority: "urgent",
      due_at: null,
      assignee_id: "u-1",
    });
    expect(undated.due_at).toBeNull();
    expect(undated.priority).toBe("urgent");
    expect(undated.status_name).toBe("Todo");

    const dated = myTask({
      ...undated,
      id: "t-2",
      due_at: "2027-01-10T09:00:00Z",
    });
    expect(dated.due_at).toBe("2027-01-10T09:00:00Z");
  });

  test("merges and sorts unique project options without dropping active ones", () => {
    const first = mergeProjectOptions(
      [],
      [
        makeMyTask({ id: "1", project_id: "p2", project_name: "Design" }),
        makeMyTask({ id: "2", project_id: "p1", project_name: "Backend" }),
        makeMyTask({ id: "3", project_id: "p2", project_name: "Design" }),
      ],
      "en-US",
    );
    expect(first).toEqual([
      { id: "p1", name: "Backend" },
      { id: "p2", name: "Design" },
    ]);

    const preserved = mergeProjectOptions(
      first,
      [makeMyTask({ id: "4", project_id: "p3", project_name: "Admin" })],
      "en-US",
    );
    expect(preserved.map((p) => p.name)).toEqual([
      "Admin",
      "Backend",
      "Design",
    ]);
  });

  test("deduplicates tasks across paginated responses while preserving order", () => {
    const a = makeMyTask({ id: "a" });
    const b = makeMyTask({ id: "b" });
    const c = makeMyTask({ id: "c" });
    expect(
      mergeUniqueTasks([
        [a, b],
        [b, c],
      ]).map((t) => t.id),
    ).toEqual(["a", "b", "c"]);
  });
});
