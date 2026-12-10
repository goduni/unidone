import { getLocale, intlLocale, tr, type Locale } from "../../shared/i18n";
import type { TaskSummary } from "./model";

export type CalendarDay = {
  key: string;
  day: number;
  inMonth: boolean;
  isToday: boolean;
  isWeekend: boolean;
};

export type TimelineDay<T extends TaskSummary> = {
  key: string;
  label: string;
  isToday: boolean;
  isPast: boolean;
  isWeekend: boolean;
  tasks: T[];
};

export type HorizonDay = {
  key: string;
  weekday: string;
  day: number;
  isToday: boolean;
  isWeekend: boolean;
  count: number;
  overdueCount: number;
};

export const WEEKDAYS = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"] as const;
const EN_WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;

export function weekdays(locale: Locale = getLocale()): readonly string[] {
  return locale === "en" ? EN_WEEKDAYS : WEEKDAYS;
}

type Formatters = {
  month: Intl.DateTimeFormat;
  dayHeading: Intl.DateTimeFormat;
  fullDayHeading: Intl.DateTimeFormat;
  shortDate: Intl.DateTimeFormat;
  shortWeekday: Intl.DateTimeFormat;
  time: Intl.DateTimeFormat;
};

const formattersCache = new Map<Locale, Formatters>();

function formattersFor(locale: Locale): Formatters {
  const existing = formattersCache.get(locale);
  if (existing) return existing;
  const tag = intlLocale(locale);
  const created: Formatters = {
    month: new Intl.DateTimeFormat(tag, { month: "long", year: "numeric" }),
    dayHeading: new Intl.DateTimeFormat(tag, {
      weekday: "short",
      day: "numeric",
      month: "long",
    }),
    fullDayHeading: new Intl.DateTimeFormat(tag, {
      weekday: "short",
      day: "numeric",
      month: "long",
      year: "numeric",
    }),
    shortDate: new Intl.DateTimeFormat(tag, { day: "numeric", month: "long" }),
    shortWeekday: new Intl.DateTimeFormat(tag, { weekday: "short" }),
    time: new Intl.DateTimeFormat(tag, { hour: "2-digit", minute: "2-digit" }),
  };
  formattersCache.set(locale, created);
  return created;
}

function pad2(value: number) {
  return String(value).padStart(2, "0");
}

export function dayKey(date: Date) {
  return (
    date.getFullYear() +
    "-" +
    pad2(date.getMonth() + 1) +
    "-" +
    pad2(date.getDate())
  );
}

export function parseDayKey(key: string) {
  const [yearPart, monthPart, dayPart] = key.split("-").map(Number);
  return new Date(yearPart ?? 1970, (monthPart ?? 1) - 1, dayPart ?? 1);
}

export function addDays(date: Date, delta: number) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + delta);
}

export function monthTitle(
  year: number,
  month: number,
  locale: Locale = getLocale(),
) {
  const raw = formattersFor(locale).month.format(new Date(year, month, 1));
  return raw ? raw[0]!.toUpperCase() + raw.slice(1) : raw;
}

export function formatTimeOfDay(iso: string, locale: Locale = getLocale()) {
  return formattersFor(locale).time.format(new Date(iso));
}

export function formatDayHeading(
  key: string,
  todayDate: Date,
  locale: Locale = getLocale(),
): { label: string; isToday: boolean; isPast: boolean; isWeekend: boolean } {
  const fmt = formattersFor(locale);
  const date = parseDayKey(key);
  const todayKey = dayKey(todayDate);
  const tomorrowKey = dayKey(addDays(todayDate, 1));
  const yesterdayKey = dayKey(addDays(todayDate, -1));
  const weekdayIndex = (date.getDay() + 6) % 7;
  const isWeekend = weekdayIndex >= 5;
  const isToday = key === todayKey;
  const isPast = key < todayKey;
  let label: string;
  if (isToday)
    label = tr(
      "Сегодня · {date}",
      "Today · {date}",
      { date: fmt.shortDate.format(date) },
      locale,
    );
  else if (key === tomorrowKey)
    label = tr(
      "Завтра · {date}",
      "Tomorrow · {date}",
      { date: fmt.shortDate.format(date) },
      locale,
    );
  else if (key === yesterdayKey)
    label = tr(
      "Вчера · {date}",
      "Yesterday · {date}",
      { date: fmt.shortDate.format(date) },
      locale,
    );
  else {
    const raw =
      date.getFullYear() === todayDate.getFullYear()
        ? fmt.dayHeading.format(date)
        : fmt.fullDayHeading.format(date);
    label = raw ? raw[0]!.toUpperCase() + raw.slice(1) : raw;
  }
  return { label, isToday, isPast, isWeekend };
}

export function monthGrid(
  year: number,
  month: number,
  todayKey: string,
): CalendarDay[] {
  const firstOfMonth = new Date(year, month, 1);
  const leading = (firstOfMonth.getDay() + 6) % 7;
  const daysInMonth = new Date(year, month + 1, 0).getDate();
  const totalCells = Math.ceil((leading + daysInMonth) / 7) * 7;
  const start = addDays(firstOfMonth, -leading);
  const cells: CalendarDay[] = [];
  for (let offset = 0; offset < totalCells; offset++) {
    const current = addDays(start, offset);
    const key = dayKey(current);
    const weekdayIndex = offset % 7;
    cells.push({
      key,
      day: current.getDate(),
      inMonth: current.getMonth() === month,
      isToday: key === todayKey,
      isWeekend: weekdayIndex >= 5,
    });
  }
  return cells;
}

export function groupTasksByDay<T extends TaskSummary>(tasks: T[]) {
  const byDay = new Map<string, T[]>();
  const unscheduled: T[] = [];
  for (const task of tasks) {
    if (!task.due_at) {
      unscheduled.push(task);
      continue;
    }
    const key = dayKey(new Date(task.due_at));
    const bucket = byDay.get(key) ?? [];
    bucket.push(task);
    byDay.set(key, bucket);
  }
  for (const bucket of byDay.values()) {
    bucket.sort(
      (left, right) =>
        Date.parse(left.due_at ?? "") - Date.parse(right.due_at ?? "") ||
        left.number - right.number,
    );
  }
  unscheduled.sort((left, right) => left.number - right.number);
  return { byDay, unscheduled };
}

export function isTaskOverdue(task: TaskSummary, nowMs: number) {
  return (
    !task.is_complete && task.due_at !== null && Date.parse(task.due_at) < nowMs
  );
}

export function buildTimeline<T extends TaskSummary>(
  tasks: T[],
  nowMs: number,
  horizonDays = 14,
  locale: Locale = getLocale(),
): {
  overdue: T[];
  days: TimelineDay<T>[];
  horizon: HorizonDay[];
} {
  const fmt = formattersFor(locale);
  const todayDate = new Date(nowMs);
  const todayKey = dayKey(todayDate);
  const overdue: T[] = [];
  const scheduledByDay = new Map<string, T[]>();
  const allByDay = new Map<string, T[]>();

  for (const task of tasks) {
    if (!task.due_at) continue;
    const key = dayKey(new Date(task.due_at));
    const allBucket = allByDay.get(key) ?? [];
    allBucket.push(task);
    allByDay.set(key, allBucket);
    if (isTaskOverdue(task, nowMs)) {
      overdue.push(task);
    } else {
      const bucket = scheduledByDay.get(key) ?? [];
      bucket.push(task);
      scheduledByDay.set(key, bucket);
    }
  }

  overdue.sort(
    (left, right) =>
      Date.parse(left.due_at ?? "") - Date.parse(right.due_at ?? "") ||
      left.number - right.number,
  );

  const dayKeys = [...scheduledByDay.keys()].sort();
  const days: TimelineDay<T>[] = dayKeys.map((key) => {
    const bucket = scheduledByDay.get(key) ?? [];
    bucket.sort(
      (left, right) =>
        Date.parse(left.due_at ?? "") - Date.parse(right.due_at ?? "") ||
        left.number - right.number,
    );
    const meta = formatDayHeading(key, todayDate, locale);
    return { key, ...meta, tasks: bucket };
  });

  const horizon: HorizonDay[] = [];
  for (let offset = 0; offset < horizonDays; offset++) {
    const current = addDays(todayDate, offset);
    const key = dayKey(current);
    const weekdayIndex = (current.getDay() + 6) % 7;
    const dayTasks = allByDay.get(key) ?? [];
    const overdueCount = dayTasks.filter((item) =>
      isTaskOverdue(item, nowMs),
    ).length;
    horizon.push({
      key,
      weekday: fmt.shortWeekday.format(current),
      day: current.getDate(),
      isToday: key === todayKey,
      isWeekend: weekdayIndex >= 5,
      count: dayTasks.length,
      overdueCount,
    });
  }

  return { overdue, days, horizon };
}

export function rescheduleDueAt(
  currentDueAt: string | null,
  targetDayKey: string,
) {
  const target = parseDayKey(targetDayKey);
  let hours = 18;
  let minutes = 0;
  if (currentDueAt) {
    const existing = new Date(currentDueAt);
    hours = existing.getHours();
    minutes = existing.getMinutes();
  }
  const next = new Date(
    target.getFullYear(),
    target.getMonth(),
    target.getDate(),
    hours,
    minutes,
    0,
    0,
  );
  return next.toISOString();
}
