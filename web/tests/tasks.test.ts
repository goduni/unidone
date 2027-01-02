import { expect, test, spyOn } from "bun:test";
import { boardTasks } from "../src/features/tasks";
import {
  addTaskDependency,
  removeTaskDependency,
  taskDetail,
} from "../src/features/tasks/model";
import { describeActivity } from "../src/features/tasks/activity";
import { ApiError, problem } from "../src/shared/http";
const sample = {
  id: "1",
  child_count: 1,
  cover_id: null,
  cover_name: null,
  board_id: "a",
  column_id: "c",
  position: 0,
  priority: "none" as const,
  label_ids: [],
  title: "Задача",
  reference: "TS-1",
  due_at: null,
  number: 1,
  comment_count: 0,
  parent_id: null,
  assignee_id: null,
  is_complete: false,
  is_blocked: false,
};
for (const malformed of ["", "title", "deadline"])
  test(
    malformed
      ? "rejects an invalid " + malformed
      : "accepts a null deadline and filters another board",
    async () => {
      const request = spyOn(globalThis, "fetch")
        .mockResolvedValueOnce(
          Response.json({
            id: "a",
            name: "A",
            columns: [{ id: "c", name: "C", is_complete: false, position: 0 }],
          }),
        )
        .mockResolvedValueOnce(
          Response.json([
            {
              ...sample,
              title: malformed === "title" ? 3 : sample.title,
              due_at: malformed === "deadline" ? "yesterday" : null,
            },
            { ...sample, id: "2", parent_id: "1", board_id: "b" },
          ]),
        )
        .mockResolvedValueOnce(Response.json([]))
        .mockResolvedValueOnce(Response.json([]));
      try {
        const read = boardTasks(
          "/spaces/s/projects/p",
          "a",
          new AbortController().signal,
        );
        if (malformed) await expect(read).rejects.toThrow("прочитать");
        else {
          const value = await read;
          expect(value.rows).toEqual([sample]);
          expect(value.rows[0]?.child_count).toBe(1);
        }
      } finally {
        request.mockRestore();
      }
    },
  );

test("taskDetail decoder and dependency API helpers handle blocked_by and blocks", async () => {
  const detail = taskDetail({
    ...sample,
    description: null,
    is_blocked: true,
    blocked_by: [
      { id: "10", reference: "TS-10", title: "Blocker", is_complete: false },
    ],
    blocks: [
      { id: "20", reference: "TS-20", title: "Blocked", is_complete: true },
    ],
  });
  expect(detail.is_blocked).toBe(true);
  expect(detail.blocked_by[0]?.reference).toBe("TS-10");
  expect(detail.blocks[0]?.is_complete).toBe(true);

  const request = spyOn(globalThis, "fetch")
    .mockResolvedValueOnce(
      Response.json({
        blocked_by: [
          {
            id: "10",
            reference: "TS-10",
            title: "Blocker",
            is_complete: false,
          },
        ],
        blocks: [],
      }),
    )
    .mockResolvedValueOnce(new Response(null, { status: 204 }));
  try {
    const added = await addTaskDependency("/spaces/s/projects/p", "1", "10");
    expect(added.blocked_by).toHaveLength(1);
    await removeTaskDependency("/spaces/s/projects/p", "1", "10");
    expect(request.mock.calls).toHaveLength(2);
    expect(request.mock.calls[0]?.[0]).toBe(
      "/api/spaces/s/projects/p/tasks/1/dependencies",
    );
    expect(request.mock.calls[0]?.[1]?.method).toBe("POST");
    expect(request.mock.calls[0]?.[1]?.body).toBe(
      JSON.stringify({ blocker_id: "10" }),
    );
    expect(request.mock.calls[1]?.[0]).toBe(
      "/api/spaces/s/projects/p/tasks/1/dependencies/10",
    );
    expect(request.mock.calls[1]?.[1]?.method).toBe("DELETE");
  } finally {
    request.mockRestore();
  }
});

test("dependency cycle error and dependency activities format in RU and EN", () => {
  const err = new ApiError(409, "dependency_cycle", "cycle");
  expect(problem(err)).toMatch(/цикл|cycle/i);
  const base = {
    id: "a1",
    actor: { user_id: "u1", login: "alex", name: "Alex", is_bot: false },
    created_at: "2027-01-02T00:00:00Z",
  };
  expect(
    describeActivity(
      {
        ...base,
        kind: "dependency_added",
        details: {
          direction: "blocked_by",
          task_id: "1",
          reference: "TS-1",
          title: "Setup DB",
        },
      },
      "ru",
    ),
  ).toContain("TS-1");
  expect(
    describeActivity(
      {
        ...base,
        kind: "dependency_removed",
        details: {
          direction: "blocks",
          task_id: "2",
          reference: "TS-2",
          title: "Ship UI",
        },
      },
      "en",
    ),
  ).toContain("removed blocked task TS-2");
});
