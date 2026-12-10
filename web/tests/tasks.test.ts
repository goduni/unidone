import { expect, test, spyOn } from "bun:test";
import { boardTasks } from "../src/features/tasks";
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
