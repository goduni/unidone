import { expect, test, spyOn } from "bun:test";
import {
  isDeadlineNotice,
  inboxPage,
  reminders,
} from "../src/features/inbox/data";
const stamp = "2025-01-01T00:00:00Z";
test("inbox accepts historical entries without targets and preserves pagination boundaries", async () => {
  const page = {
    notifications: [
      {
        id: "n",
        kind: "team",
        summary: "team",
        created_at: stamp,
        read_at: null,
        space_id: null,
        project_id: null,
        details: {},
      },
    ],
    read_through: 4,
    next_before: null,
    unread_count: 1,
  };
  const mock = spyOn(globalThis, "fetch");
  try {
    mock.mockResolvedValueOnce(Response.json(page));
    expect(
      (await inboxPage(true, 4, 2, 20)).notifications[0]?.details.task_id,
    ).toBeNull();
    expect(String(mock.mock.calls[0]?.[0])).toContain(
      "read_through=4&before=2",
    );
    mock.mockResolvedValueOnce(Response.json({ ...page, unread_count: -1 }));
    await expect(inboxPage(false, null, null, 20)).rejects.toThrow("прочитать");
  } finally {
    mock.mockRestore();
  }
});
test("personal reminders accept null notes and reject invalid times", async () => {
  const r = {
    id: "r",
    space_id: "s",
    task_id: "t",
    task_key: "PR-1",
    title: "T",
    remind_at: stamp,
    note: null,
  };
  const mock = spyOn(globalThis, "fetch"),
    signal = new AbortController().signal;
  try {
    const personal = {
      ...r,
      space_id: null,
      task_id: null,
      task_key: null,
      title: "Позвонить",
    };
    mock.mockResolvedValueOnce(Response.json({ reminders: [r, personal] }));
    expect(await reminders("", signal)).toEqual([r, personal]);
    mock.mockResolvedValueOnce(
      Response.json({ reminders: [{ ...r, remind_at: "soon" }] }),
    );
    await expect(reminders("", signal)).rejects.toThrow("прочитать");
  } finally {
    mock.mockRestore();
  }
});

test("group home events by their principal notification reason", () => {
  expect(isDeadlineNotice("task_assigned")).toBe(false);
  expect(isDeadlineNotice("deadline_changed")).toBe(true);
  expect(isDeadlineNotice("task_overdue")).toBe(true);
});
