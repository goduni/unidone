import {
  getLocale,
  intlLocale,
  plural,
  tr,
  type Locale,
} from "../../shared/i18n";
import { shortDate } from "../../shared/ui";
import type { DeadlineTask, Reminder } from "./data";

export type DayMark = {
  hasTask: boolean;
  hasOverdue: boolean;
  hasReminder: boolean;
};

export type DeadlineBuckets = {
  overdue: DeadlineTask[];
  today: DeadlineTask[];
  upcoming: DeadlineTask[];
  laterCount: number;
  visibleCount: number;
};

const timeFormats: Record<Locale, Intl.DateTimeFormat> = {
  ru: new Intl.DateTimeFormat(intlLocale("ru"), {
    hour: "2-digit",
    minute: "2-digit",
  }),
  en: new Intl.DateTimeFormat(intlLocale("en"), {
    hour: "2-digit",
    minute: "2-digit",
  }),
};

const weekdayFormats: Record<Locale, Intl.DateTimeFormat> = {
  ru: new Intl.DateTimeFormat(intlLocale("ru"), {
    weekday: "short",
  }),
  en: new Intl.DateTimeFormat(intlLocale("en"), {
    weekday: "short",
  }),
};

const dayHeadingFormats: Record<Locale, Intl.DateTimeFormat> = {
  ru: new Intl.DateTimeFormat(intlLocale("ru"), {
    day: "numeric",
    month: "long",
  }),
  en: new Intl.DateTimeFormat(intlLocale("en"), {
    day: "numeric",
    month: "long",
  }),
};

function pad2(value: number) {
  return String(value).padStart(2, "0");
}

export function localDayKey(date: Date) {
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

export function parseDayKey(key: string) {
  const [year, month, day] = key.split("-").map(Number);
  return new Date(
    year !== undefined && Number.isFinite(year) ? year : 1970,
    (month !== undefined && Number.isFinite(month) ? month : 1) - 1,
    day !== undefined && Number.isFinite(day) ? day : 1,
  );
}

export function deadlineTaskHref(
  task: Pick<DeadlineTask, "space_id" | "project_id" | "id">,
) {
  return `/spaces/${task.space_id}/projects/${task.project_id}/tasks/${task.id}`;
}

export function bucketDeadlines(
  tasks: readonly DeadlineTask[],
  now: number,
): DeadlineBuckets {
  const current = new Date(now);
  const tomorrowStart = new Date(
    current.getFullYear(),
    current.getMonth(),
    current.getDate() + 1,
  ).getTime();
  const windowEnd = new Date(
    current.getFullYear(),
    current.getMonth(),
    current.getDate() + 8,
  ).getTime();

  const overdue: DeadlineTask[] = [];
  const today: DeadlineTask[] = [];
  const upcoming: DeadlineTask[] = [];
  let laterCount = 0;

  for (const task of tasks) {
    const dueMs = Date.parse(task.due_at);
    if (!Number.isFinite(dueMs)) continue;
    if (dueMs < now) {
      overdue.push(task);
    } else if (dueMs < tomorrowStart) {
      today.push(task);
    } else if (dueMs < windowEnd) {
      upcoming.push(task);
    } else {
      laterCount += 1;
    }
  }

  return {
    overdue,
    today,
    upcoming,
    laterCount,
    visibleCount: overdue.length + today.length + upcoming.length,
  };
}

export function calendarDayMarks(
  tasks: readonly DeadlineTask[],
  reminders: readonly Reminder[],
  now: number,
) {
  const marks = new Map<string, DayMark>();
  const ensure = (key: string) => {
    let entry = marks.get(key);
    if (!entry) {
      entry = { hasTask: false, hasOverdue: false, hasReminder: false };
      marks.set(key, entry);
    }
    return entry;
  };

  for (const task of tasks) {
    const due = new Date(task.due_at);
    const entry = ensure(localDayKey(due));
    entry.hasTask = true;
    if (due.getTime() < now) entry.hasOverdue = true;
  }

  for (const item of reminders) {
    const entry = ensure(localDayKey(new Date(item.remind_at)));
    entry.hasReminder = true;
  }

  return marks;
}

export function agendaForDay(
  dayKey: string,
  tasks: readonly DeadlineTask[],
  reminders: readonly Reminder[],
) {
  return {
    tasks: tasks
      .filter((t) => localDayKey(new Date(t.due_at)) === dayKey)
      .toSorted((a, b) => Date.parse(a.due_at) - Date.parse(b.due_at)),
    reminders: reminders
      .filter((r) => localDayKey(new Date(r.remind_at)) === dayKey)
      .toSorted((a, b) => Date.parse(a.remind_at) - Date.parse(b.remind_at)),
  };
}

export function formatTime(iso: string, locale: Locale = getLocale()) {
  return timeFormats[locale].format(new Date(iso));
}

export function formatDeadlineBadge(
  iso: string,
  now: number,
  locale: Locale = getLocale(),
) {
  const due = new Date(iso);
  const current = new Date(now);
  const dueKey = localDayKey(due);
  const todayKey = localDayKey(current);
  const tomorrowKey = localDayKey(
    new Date(current.getFullYear(), current.getMonth(), current.getDate() + 1),
  );
  const yesterdayKey = localDayKey(
    new Date(current.getFullYear(), current.getMonth(), current.getDate() - 1),
  );
  const overdue = due.getTime() < now;
  const clock = timeFormats[locale].format(due);

  if (dueKey === todayKey) {
    return {
      text:
        (overdue
          ? tr("Просрочено", "Overdue", undefined, locale)
          : tr("Сегодня", "Today", undefined, locale)) +
        " · " +
        clock,
      overdue,
    };
  }
  if (overdue) {
    return {
      text:
        tr("Просрочено", "Overdue", undefined, locale) +
        " · " +
        (dueKey === yesterdayKey
          ? tr("вчера", "yesterday", undefined, locale)
          : shortDate(iso, locale)),
      overdue: true,
    };
  }
  if (dueKey === tomorrowKey) {
    return {
      text: tr("Завтра", "Tomorrow", undefined, locale) + " · " + clock,
      overdue: false,
    };
  }
  return {
    text: `${weekdayFormats[locale].format(due)}, ${shortDate(iso, locale)} · ${clock}`,
    overdue: false,
  };
}

export function formatDayHeading(dayKey: string, locale: Locale = getLocale()) {
  const date = parseDayKey(dayKey);
  return `${dayHeadingFormats[locale].format(date)} · ${weekdayFormats[locale].format(date)}`;
}

export function pluralTasksLater(count: number, locale: Locale = getLocale()) {
  const word = plural(
    count,
    ["задача", "задачи", "задач"],
    ["task", "tasks"],
    locale,
  );
  return tr(
    "Ещё {count} {word} позже — выберите день в календаре.",
    "{count} more {word} later — pick a day on the calendar.",
    { count, word },
    locale,
  );
}
