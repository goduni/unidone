import { useCallback, useEffect, useRef, useState } from "react";
import { api, problem } from "../../shared/http";
import {
  getLocale,
  intlLocale,
  tr,
  useTr,
  type Locale,
} from "../../shared/i18n";
import {
  bool,
  list,
  nullable,
  object,
  str,
  timestamp,
} from "../../shared/decode";
import { priority, priorityLabel } from "../../shared/labels";
import { projectMemberPath } from "../../shared/profile";
import { Avatar } from "../../shared/ui";
import type { ProjectData } from "./model";

const detailsObj = (v: unknown): Record<string, unknown> => {
  if (!v || typeof v !== "object" || Array.isArray(v))
    throw Error(
      tr(
        "Не удалось прочитать подробности события.",
        "Could not read activity details.",
      ),
    );
  return v as Record<string, unknown>;
};

export const taskActivity = object({
  id: str,
  kind: str,
  actor: object({
    user_id: str,
    login: str,
    name: str,
    is_bot: bool,
  }),
  details: detailsObj,
  created_at: timestamp,
});

export type TaskActivity = ReturnType<typeof taskActivity>;

export const activityPage = object({
  activities: list(taskActivity),
  next_cursor: nullable(str),
});

export type ActivityPage = ReturnType<typeof activityPage>;

export function readTaskActivity(
  path: string,
  cursor: string | null,
  signal: AbortSignal,
) {
  const params = new URLSearchParams({ limit: "50" });
  if (cursor) params.set("cursor", cursor);
  return api("/api" + path + "/activity?" + params, { signal }).then(
    activityPage,
  );
}

export function useTaskActivity(path: string) {
  const [items, setItems] = useState<TaskActivity[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<{
    message: string;
    older: boolean;
  } | null>(null);
  const requestRef = useRef<AbortController | null>(null);
  const cursorRef = useRef<string | null>(null);
  const loadedOlderRef = useRef(false);

  useEffect(() => {
    return () => {
      requestRef.current?.abort();
    };
  }, []);

  const load = useCallback(
    async (older = false) => {
      requestRef.current?.abort();
      const controller = new AbortController();
      requestRef.current = controller;
      setError(null);
      setLoading(true);
      try {
        const page = await readTaskActivity(
          path,
          older ? cursorRef.current : null,
          controller.signal,
        );
        if (controller.signal.aborted) return;
        setItems((current) => {
          if (!older && !loadedOlderRef.current) return page.activities;
          const byId = new Map(current.map((entry) => [entry.id, entry]));
          for (const entry of page.activities) byId.set(entry.id, entry);
          return [...byId.values()];
        });
        if (older) {
          loadedOlderRef.current = true;
          cursorRef.current = page.next_cursor;
          setNextCursor(page.next_cursor);
        } else if (!loadedOlderRef.current) {
          cursorRef.current = page.next_cursor;
          setNextCursor(page.next_cursor);
        }
        setLoaded(true);
      } catch (cause) {
        if (!controller.signal.aborted) {
          setError({ message: problem(cause), older });
        }
      } finally {
        if (!controller.signal.aborted) {
          requestRef.current = null;
          setLoading(false);
        }
      }
    },
    [path],
  );

  return { items, nextCursor, loaded, loading, error, load };
}

export function ActorByline({
  actor,
  project,
  people,
}: {
  actor: { user_id: string; name: string; is_bot: boolean };
  project: string;
  people: ProjectData["people"];
}) {
  const member = people.find((p) => p.user_id === actor.user_id);
  return (
    <>
      <Avatar name={actor.name} src={member?.avatar_url} />
      <b>
        {member ? (
          <a href={projectMemberPath(project, member.user_id)}>{actor.name}</a>
        ) : (
          actor.name
        )}
        {(actor.is_bot || member?.is_bot) && (
          <span className="bot-badge">AI</span>
        )}
      </b>
    </>
  );
}

function asText(value: unknown) {
  return typeof value === "string" && value.trim() ? value : null;
}

function asStringList(value: unknown) {
  return Array.isArray(value)
    ? value.filter((entry): entry is string => typeof entry === "string")
    : [];
}

function formatDue(value: unknown, locale: Locale = getLocale()) {
  const raw = asText(value);
  if (!raw) return null;
  const parsed = Date.parse(raw);
  if (Number.isNaN(parsed)) return raw;
  return new Date(parsed).toLocaleString(intlLocale(locale), {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function formatPriority(value: unknown) {
  try {
    return priorityLabel(priority(value));
  } catch {
    return asText(value) ?? "—";
  }
}

export function describeActivity(
  entry: TaskActivity,
  locale: Locale = getLocale(),
) {
  const d = entry.details;
  switch (entry.kind) {
    case "created": {
      const column = asText(d.column);
      return column
        ? tr(
            "создал(а) задачу в колонке «{column}»",
            "created the task in “{column}”",
            { column },
            locale,
          )
        : tr("создал(а) задачу", "created the task", undefined, locale);
    }
    case "title_changed": {
      const to = asText(d.to);
      return to
        ? tr(
            "изменил(а) название на «{to}»",
            "changed the title to “{to}”",
            { to },
            locale,
          )
        : tr("изменил(а) название", "changed the title", undefined, locale);
    }
    case "description_changed":
      return d.cleared === true
        ? tr(
            "очистил(а) описание",
            "cleared the description",
            undefined,
            locale,
          )
        : tr(
            "обновил(а) описание",
            "updated the description",
            undefined,
            locale,
          );
    case "status_changed": {
      const from = asText(d.from);
      const to = asText(d.to);
      if (from && to)
        return tr(
          "перенёс(ла) задачу из «{from}» в «{to}»",
          "moved the task from “{from}” to “{to}”",
          { from, to },
          locale,
        );
      if (to)
        return tr(
          "перенёс(ла) задачу в «{to}»",
          "moved the task to “{to}”",
          { to },
          locale,
        );
      return tr(
        "изменил(а) статус задачи",
        "changed the task status",
        undefined,
        locale,
      );
    }
    case "assignee_changed": {
      const from = asText(d.from_name);
      const to = asText(d.to_name);
      if (!from && to)
        return tr(
          "назначил(а) исполнителем {to}",
          "assigned to {to}",
          { to },
          locale,
        );
      if (from && !to)
        return tr(
          "снял(а) исполнителя {from}",
          "unassigned {from}",
          { from },
          locale,
        );
      if (from && to)
        return tr(
          "передал(а) задачу от {from} к {to}",
          "reassigned from {from} to {to}",
          { from, to },
          locale,
        );
      return tr(
        "изменил(а) исполнителя",
        "changed the assignee",
        undefined,
        locale,
      );
    }
    case "priority_changed":
      return tr(
        "изменил(а) приоритет: {from} → {to}",
        "changed priority: {from} → {to}",
        { from: formatPriority(d.from), to: formatPriority(d.to) },
        locale,
      );
    case "due_changed": {
      const from = formatDue(d.from, locale);
      const to = formatDue(d.to, locale);
      if (!from && to)
        return tr(
          "установил(а) срок на {to}",
          "set due date to {to}",
          { to },
          locale,
        );
      if (from && !to)
        return tr("убрал(а) срок", "removed the due date", undefined, locale);
      if (to)
        return tr(
          "перенёс(ла) срок на {to}",
          "changed due date to {to}",
          { to },
          locale,
        );
      return tr("изменил(а) срок", "changed the due date", undefined, locale);
    }
    case "labels_changed": {
      const added = asStringList(d.added);
      const removed = asStringList(d.removed);
      const chunks: string[] = [];
      if (added.length)
        chunks.push(
          tr(
            "добавил(а) метки: {labels}",
            "added labels: {labels}",
            { labels: added.join(", ") },
            locale,
          ),
        );
      if (removed.length)
        chunks.push(
          tr(
            "убрал(а) метки: {labels}",
            "removed labels: {labels}",
            { labels: removed.join(", ") },
            locale,
          ),
        );
      return (
        chunks.join("; ") ||
        tr("изменил(а) метки", "updated labels", undefined, locale)
      );
    }
    case "attachment_added": {
      const file = asText(d.file_name);
      return file
        ? tr(
            "прикрепил(а) файл «{file}»",
            "attached file “{file}”",
            { file },
            locale,
          )
        : tr("прикрепил(а) файл", "attached a file", undefined, locale);
    }
    case "attachment_removed": {
      const file = asText(d.file_name);
      return file
        ? tr(
            "удалил(а) файл «{file}»",
            "removed file “{file}”",
            { file },
            locale,
          )
        : tr("удалил(а) файл", "removed a file", undefined, locale);
    }
    case "dependency_added": {
      const reference = asText(d.reference);
      const title = asText(d.title);
      const target =
        reference && title ? `${reference} «${title}»` : (reference ?? title);
      if (d.direction === "blocks") {
        return target
          ? tr(
              "добавил(а) блокируемую задачу {target}",
              "added blocked task {target}",
              { target },
              locale,
            )
          : tr(
              "добавил(а) блокируемую задачу",
              "added a blocked task",
              undefined,
              locale,
            );
      }
      return target
        ? tr(
            "добавил(а) блокер {target}",
            "added blocker {target}",
            { target },
            locale,
          )
        : tr("добавил(а) блокер", "added a blocker", undefined, locale);
    }
    case "dependency_removed": {
      const reference = asText(d.reference);
      const title = asText(d.title);
      const target =
        reference && title ? `${reference} «${title}»` : (reference ?? title);
      if (d.direction === "blocks") {
        return target
          ? tr(
              "убрал(а) блокируемую задачу {target}",
              "removed blocked task {target}",
              { target },
              locale,
            )
          : tr(
              "убрал(а) блокируемую задачу",
              "removed a blocked task",
              undefined,
              locale,
            );
      }
      return target
        ? tr(
            "убрал(а) блокер {target}",
            "removed blocker {target}",
            { target },
            locale,
          )
        : tr("убрал(а) блокер", "removed a blocker", undefined, locale);
    }
    default:
      return tr("обновил(а) задачу", "updated the task", undefined, locale);
  }
}

export function ActivityRow({
  entry,
  project,
  people,
}: {
  entry: TaskActivity;
  project: string;
  people: ProjectData["people"];
}) {
  const { locale, intl } = useTr();
  return (
    <div className="activity-row">
      <ActorByline actor={entry.actor} project={project} people={people} />
      <p className="activity-copy">
        <span>{describeActivity(entry, locale)}</span>
      </p>
      <time dateTime={entry.created_at}>
        {new Date(entry.created_at).toLocaleString(intl)}
      </time>
    </div>
  );
}
