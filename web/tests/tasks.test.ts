import { expect, test, spyOn } from "bun:test";
import { boardTasks } from "../src/features/tasks";
import {
  projectMeta,
  searchProjectTasks,
  taskDetail,
} from "../src/features/tasks/model";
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

test("projectMeta loads members, boards, and labels without fetching all project tasks", async () => {
  const urls: string[] = [];
  const request = spyOn(globalThis, "fetch").mockImplementation(
    Object.assign(
      (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : input.toString();
        urls.push(url);
        return Promise.resolve(Response.json([]));
      },
      { preconnect: globalThis.fetch.preconnect },
    ),
  );
  try {
    const meta = await projectMeta(
      "/spaces/s/projects/p",
      new AbortController().signal,
    );
    expect(meta).toEqual({ people: [], boards: [], labels: [] });
    expect(urls.sort()).toEqual([
      "/api/spaces/s/projects/p/boards",
      "/api/spaces/s/projects/p/labels",
      "/api/spaces/s/projects/p/members",
    ]);
  } finally {
    request.mockRestore();
  }
});

test("taskDetail decodes compact parent and children summaries", () => {
  const decoded = taskDetail({
    id: "1",
    board_id: "a",
    column_id: "c",
    position: 0,
    priority: "medium",
    label_ids: [],
    title: "Задача",
    description: "Описание",
    reference: "TS-1",
    due_at: null,
    number: 1,
    comment_count: 0,
    parent_id: "10",
    assignee_id: null,
    is_complete: false,
    parent: {
      id: "10",
      reference: "TS-10",
      title: "Эпик",
      column_id: "c",
      is_complete: false,
    },
    children: [
      {
        id: "20",
        reference: "TS-20",
        title: "Подзадача",
        column_id: "c",
        is_complete: true,
      },
    ],
  });
  expect(decoded.parent?.reference).toBe("TS-10");
  expect(decoded.children).toHaveLength(1);
  expect(decoded.children[0]?.is_complete).toBe(true);
});

test("searchProjectTasks queries space task-search scoped to the project", async () => {
  let requestedUrl = "";
  const request = spyOn(globalThis, "fetch").mockImplementation(
    Object.assign(
      (input: RequestInfo | URL) => {
        requestedUrl = typeof input === "string" ? input : input.toString();
        return Promise.resolve(
          Response.json([
            {
              id: "10",
              reference: "TS-10",
              title: "Эпик",
              project_id: "p",
              project_name: "Проект",
            },
          ]),
        );
      },
      { preconnect: globalThis.fetch.preconnect },
    ),
  );
  try {
    const hits = await searchProjectTasks(
      "/spaces/s/projects/p",
      " эпик ",
      new AbortController().signal,
      25,
    );
    expect(requestedUrl).toBe(
      "/api/spaces/s/task-search?project=p&q=%D1%8D%D0%BF%D0%B8%D0%BA&limit=25",
    );
    expect(hits).toEqual([{ id: "10", reference: "TS-10", title: "Эпик" }]);
  } finally {
    request.mockRestore();
  }
});
