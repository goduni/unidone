import { describe, expect, test } from "bun:test";
import {
  agendaForDay,
  bucketDeadlines,
  calendarDayMarks,
  formatDeadlineBadge,
  localDayKey,
  pluralTasksLater,
} from "../src/features/inbox/deadlines";
import type { DeadlineTask, Reminder } from "../src/features/inbox/data";

function makeTask(id: string, due: Date): DeadlineTask {
  return {
    id,
    space_id: "space-1",
    project_id: "proj-1",
    project_name: "Site",
    reference: "EYL-" + id,
    title: "Task " + id,
    due_at: due.toISOString(),
    priority: "none",
    assignee_id: "u-1",
    status_name: "В работе",
  };
}

function makeReminder(id: string, at: Date): Reminder {
  return {
    id,
    space_id: null,
    task_id: null,
    task_key: null,
    title: "Reminder " + id,
    remind_at: at.toISOString(),
    note: null,
  };
}

describe("overview deadlines helpers", () => {
  const now = new Date(2026, 11, 6, 12, 0, 0).getTime();

  test("buckets overdue, today, upcoming 7 days, and later tasks", () => {
    const overdueYesterday = makeTask("1", new Date(2026, 11, 5, 18, 0, 0));
    const overdueToday = makeTask("2", new Date(2026, 11, 6, 10, 0, 0));
    const dueToday = makeTask("3", new Date(2026, 11, 6, 18, 0, 0));
    const dueSoon = makeTask("4", new Date(2026, 11, 8, 14, 0, 0));
    const dueSeventhDay = makeTask("5", new Date(2026, 11, 13, 23, 0, 0));
    const dueLater = makeTask("6", new Date(2026, 11, 14, 9, 0, 0));

    const result = bucketDeadlines(
      [
        overdueYesterday,
        overdueToday,
        dueToday,
        dueSoon,
        dueSeventhDay,
        dueLater,
      ],
      now,
    );
    expect(result.overdue.map((t) => t.id)).toEqual(["1", "2"]);
    expect(result.today.map((t) => t.id)).toEqual(["3"]);
    expect(result.upcoming.map((t) => t.id)).toEqual(["4", "5"]);
    expect(result.laterCount).toBe(1);
    expect(result.visibleCount).toBe(5);
  });

  test("marks calendar days for overdue tasks, upcoming tasks, and reminders", () => {
    const overdue = makeTask("1", new Date(2026, 11, 5, 10, 0, 0));
    const future = makeTask("2", new Date(2026, 11, 8, 16, 0, 0));
    const rem = makeReminder("r1", new Date(2026, 11, 8, 9, 0, 0));

    const marks = calendarDayMarks([overdue, future], [rem], now);
    expect(marks.get("2026-12-05")).toEqual({
      hasTask: true,
      hasOverdue: true,
      hasReminder: false,
    });
    expect(marks.get("2026-12-08")).toEqual({
      hasTask: true,
      hasOverdue: false,
      hasReminder: true,
    });
    expect(marks.has("2026-12-09")).toBe(false);
  });

  test("returns chronologically sorted tasks and reminders for a selected day", () => {
    const lateTask = makeTask("1", new Date(2026, 11, 8, 18, 0, 0));
    const earlyTask = makeTask("2", new Date(2026, 11, 8, 9, 30, 0));
    const otherDayTask = makeTask("3", new Date(2026, 11, 9, 9, 0, 0));
    const rem = makeReminder("r1", new Date(2026, 11, 8, 11, 0, 0));

    const agenda = agendaForDay(
      localDayKey(new Date(2026, 11, 8)),
      [lateTask, earlyTask, otherDayTask],
      [rem],
    );
    expect(agenda.tasks.map((t) => t.id)).toEqual(["2", "1"]);
    expect(agenda.reminders.map((r) => r.id)).toEqual(["r1"]);
  });

  test("formats deadline badges for overdue, today, tomorrow, and later", () => {
    const overdueToday = formatDeadlineBadge(
      new Date(2026, 11, 6, 10, 15, 0).toISOString(),
      now,
    );
    expect(overdueToday.overdue).toBe(true);
    expect(overdueToday.text).toContain("Просрочено");
    expect(overdueToday.text).toContain("10:15");

    const overdueYesterday = formatDeadlineBadge(
      new Date(2026, 11, 5, 10, 0, 0).toISOString(),
      now,
    );
    expect(overdueYesterday).toEqual({
      text: "Просрочено · вчера",
      overdue: true,
    });

    const todayLater = formatDeadlineBadge(
      new Date(2026, 11, 6, 18, 30, 0).toISOString(),
      now,
    );
    expect(todayLater.overdue).toBe(false);
    expect(todayLater.text).toContain("Сегодня");
    expect(todayLater.text).toContain("18:30");

    const tomorrow = formatDeadlineBadge(
      new Date(2026, 11, 7, 11, 0, 0).toISOString(),
      now,
    );
    expect(tomorrow.overdue).toBe(false);
    expect(tomorrow.text).toContain("Завтра");
  });

  test("pluralizes remaining tasks hint in Russian", () => {
    expect(pluralTasksLater(1)).toContain("1 задача");
    expect(pluralTasksLater(2)).toContain("2 задачи");
    expect(pluralTasksLater(5)).toContain("5 задач");
    expect(pluralTasksLater(11)).toContain("11 задач");
    expect(pluralTasksLater(21)).toContain("21 задача");
  });
});
