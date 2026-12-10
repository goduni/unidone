import { test, expect, spyOn } from "bun:test";
import { preference } from "../src/features/inbox/preferences";
import {
  changeReminder,
  reminderInstant,
} from "../src/features/inbox/reminders";
test("subscription accepts an omitted warning and validates categories and ranges", () => {
  expect(preference({ categories: [] }).warning_minutes).toBeNull();
  for (const warning_minutes of [0, 525601, 0.5])
    expect(() => preference({ categories: [], warning_minutes })).toThrow();
  expect(() => preference({ categories: ["surprise"] })).toThrow();
});
test("reminder commands validate acknowledgments", async () => {
  const mock = spyOn(globalThis, "fetch").mockResolvedValueOnce(
    Response.json({ id: 1 }),
  );
  try {
    await expect(
      changeReminder({ operation: "cancel", reminder_id: "r" }),
    ).rejects.toThrow("прочитать");
  } finally {
    mock.mockRestore();
  }
});
test("nonexistent local time is rejected, unchanged repeated hour keeps its offset", () => {
  const old = process.env.TZ;
  process.env.TZ = "Europe/Berlin";
  try {
    expect(() => reminderInstant("2099-03-29T02:30")).toThrow(
      "местного времени",
    );
    expect(reminderInstant("2099-10-25T02:30", "2099-10-25T01:30:00Z")).toBe(
      "2099-10-25T01:30:00.000Z",
    );
  } finally {
    if (old === undefined) delete process.env.TZ;
    else process.env.TZ = old;
  }
});
