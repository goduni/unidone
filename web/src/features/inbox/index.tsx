export { ReminderActions } from "./reminder-actions";
import {
  ConnectAssistantButton,
  ResourceLink,
  ViewNav,
} from "../../shared/controls";
import { useState } from "react";
import { Result, useRead } from "../../shared/read";
import { ActionForm } from "../../shared/forms";
import { problem, write } from "../../shared/http";
import {
  intlLocale,
  tr,
  useSyncedLocaleVersion,
  useTr,
  type Locale,
} from "../../shared/i18n";
import { count, object } from "../../shared/decode";
import { Button, Feedback, Icon, IconButton, shortDate } from "../../shared/ui";
import { useCurrentMinute } from "../../shared/date";
import { useLiveEvents } from "../../shared/events";
import { ReminderPanel } from "./reminders";
export { ReminderPanel, TaskNotifications } from "./reminders";
export { TeamPreferences, SubscriptionControls } from "./preferences";
import { MyTasksSection } from "./my-tasks";
import {
  deadlineTasks,
  inboxPage,
  isDeadlineNotice,
  type DeadlineScope,
  type DeadlineTask,
  type Notice,
} from "./data";
import {
  bucketDeadlines,
  deadlineTaskHref,
  formatDeadlineBadge,
  pluralTasksLater,
} from "./deadlines";
function deletedIds(items: Notice[]) {
  return new Set(
    items
      .filter((n) => n.kind === "task_deleted")
      .map((n) => n.details.task_id),
  );
}
function taskUrl(item: Notice, deleted: Set<string | null>) {
  const task = item.details.task_id;
  return task && item.space_id && item.project_id && !deleted.has(task)
    ? "/spaces/" +
        item.space_id +
        "/projects/" +
        item.project_id +
        "/tasks/" +
        task +
        (item.details.comment_id
          ? "?comment=" + encodeURIComponent(item.details.comment_id)
          : "")
    : null;
}
const deadlineFormats: Record<Locale, Intl.DateTimeFormat> = {
  ru: new Intl.DateTimeFormat(intlLocale("ru"), {
    dateStyle: "medium",
    timeStyle: "short",
  }),
  en: new Intl.DateTimeFormat(intlLocale("en"), {
    dateStyle: "medium",
    timeStyle: "short",
  }),
};
function deadlineChange(n: Notice, locale: Locale) {
  const before = n.details.previous_due_at;
  if (before === undefined) return null;
  const format = (value: string | null) =>
    value
      ? deadlineFormats[locale].format(new Date(value))
      : tr("Без срока", "No deadline", undefined, locale);
  return format(before) + " → " + format(n.details.due_at);
}
function NoticeText({
  item,
  deleted,
}: {
  item: Notice;
  deleted: Set<string | null>;
}) {
  const { locale, intl, tr: t } = useTr();
  const url = taskUrl(item, deleted);
  const change = deadlineChange(item, locale);
  const summary =
    item.kind === "deadline_changed" && change
      ? [t("Изменили срок задачи", "Task deadline changed"), item.details.title]
          .filter(Boolean)
          .join(" · ")
      : item.summary;
  return (
    <>
      <span className="notice-summary">
        {url ? <a href={url}>{summary}</a> : summary}
        {item.actor_is_bot && <span className="bot-badge">AI</span>}
        {change && <small>{change}</small>}
        {item.details.task_key && (
          <small className="task-key">{item.details.task_key}</small>
        )}
      </span>
      <time dateTime={item.created_at}>
        {new Date(item.created_at).toLocaleString(intl, {
          day: "numeric",
          month: "short",
          year: "numeric",
          hour: "2-digit",
          minute: "2-digit",
        })}
      </time>
    </>
  );
}
function DeadlineGroup({
  title,
  items,
  now,
  overdue,
}: {
  title: string;
  items: readonly DeadlineTask[];
  now: number;
  overdue?: boolean;
}) {
  const { locale } = useTr();
  if (!items.length) return null;
  return (
    <div className="deadline-group">
      <h3
        className={
          overdue ? "deadline-group-label attention" : "deadline-group-label"
        }
      >
        {title}
      </h3>
      <ul className="home-feed">
        {items.map((t) => {
          const badge = formatDeadlineBadge(t.due_at, now, locale);
          return (
            <li key={t.id}>
              <Icon name="clock" size={15} />
              <div>
                <span className="event-title">
                  <a href={deadlineTaskHref(t)}>{t.title}</a>
                </span>
                <small>
                  <span className="task-key">{t.reference}</span>
                  {" · " + t.project_name + " · " + t.status_name}
                </small>
              </div>
              <small className={badge.overdue ? "attention" : undefined}>
                {badge.text}
              </small>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function DeadlinesSection({
  data,
  tasks,
  truncated,
  now,
  scope,
  onScopeChange,
}: {
  data: ReturnType<
    typeof useRead<{ tasks: DeadlineTask[]; truncated: boolean }>
  >;
  tasks: readonly DeadlineTask[];
  truncated: boolean;
  now: number;
  scope: DeadlineScope;
  onScopeChange: (next: DeadlineScope) => void;
}) {
  const { locale, tr: t } = useTr();
  const buckets = bucketDeadlines(tasks, now);
  return (
    <section>
      <div className="section-title">
        <h2>{t("Сроки", "Deadlines")}</h2>
        <small>{buckets.visibleCount}</small>
        <fieldset
          className="scope-toggle"
          aria-label={t("Чьи сроки показывать", "Whose deadlines to show")}
        >
          <button
            type="button"
            aria-pressed={scope === "mine"}
            onClick={() => onScopeChange("mine")}
          >
            {t("Мои", "Mine")}
          </button>
          <button
            type="button"
            aria-pressed={scope === "all"}
            onClick={() => onScopeChange("all")}
          >
            {t("Все", "All")}
          </button>
        </fieldset>
        <a
          className="button calendar-feed-link"
          data-variant="quiet"
          href="/account/connections?section=calendar"
        >
          <Icon name="calendar" size={14} />
          {t("Календарь (.ics)", "Calendar (.ics)")}
        </a>
      </div>
      {data.state.status === "error" ? (
        <Feedback
          kind="error"
          action={
            <Button onClick={data.reload}>{t("Повторить", "Retry")}</Button>
          }
        >
          {problem(data.state.error)}
        </Feedback>
      ) : buckets.visibleCount > 0 ? (
        <>
          <DeadlineGroup
            title={t("Просрочено", "Overdue")}
            items={buckets.overdue}
            now={now}
            overdue
          />
          <DeadlineGroup
            title={t("Сегодня", "Today")}
            items={buckets.today}
            now={now}
          />
          <DeadlineGroup
            title={t("Ближайшие 7 дней", "Next 7 days")}
            items={buckets.upcoming}
            now={now}
          />
          {(buckets.laterCount > 0 || truncated) && (
            <p className="deadlines-later">
              {buckets.laterCount > 0
                ? pluralTasksLater(buckets.laterCount, locale)
                : ""}
              {truncated
                ? (buckets.laterCount > 0 ? " " : "") +
                  t(
                    "Показаны первые 500 открытых задач со сроком.",
                    "Showing the first 500 open tasks with deadlines.",
                  )
                : ""}
            </p>
          )}
        </>
      ) : (
        <Feedback kind="empty">
          {buckets.laterCount > 0
            ? t(
                "На ближайшие 7 дней сроков нет. ",
                "No deadlines in the next 7 days. ",
              ) + pluralTasksLater(buckets.laterCount, locale)
            : t("Задач со сроками пока нет.", "No tasks with deadlines yet.")}
        </Feedback>
      )}
    </section>
  );
}

function HomeEvents({
  title,
  items,
  deleted,
  empty,
  markRead,
  markingIds,
  error,
}: {
  title: string;
  items: Notice[];
  deleted: Set<string | null>;
  empty: string;
  markRead?: (id: string) => void;
  markingIds?: ReadonlySet<string>;
  error?: string;
}) {
  const { locale, tr: t } = useTr();
  const labels: Record<string, string> = {
    deadline_approaching: t("Приближается срок", "Deadline approaching"),
    task_overdue: t("Срок прошёл", "Overdue"),
    deadline_changed: t("Изменили срок", "Deadline changed"),
    comment_mentioned: t("Упоминание", "Mention"),
  };
  return (
    <section>
      <div className="section-title">
        <h2>{title}</h2>
        <small>{items.length}</small>
      </div>
      {error && <Feedback kind="error">{error}</Feedback>}
      {items.length ? (
        <ul className="home-feed">
          {items.map((n) => {
            const url = taskUrl(n, deleted),
              label = labels[n.kind],
              change = deadlineChange(n, locale),
              name = label && n.details.title ? n.details.title : n.summary;
            return (
              <li key={n.id}>
                {isDeadlineNotice(n.kind) ? (
                  <Icon name="clock" size={15} />
                ) : (
                  <i className="notice-dot" />
                )}
                <div>
                  <span className="event-title">
                    {url ? <a href={url}>{name}</a> : name}
                  </span>
                  <small>
                    {[
                      n.details.task_key,
                      change,
                      shortDate(n.created_at, locale),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </small>
                </div>
                {label && (
                  <small
                    className={
                      n.kind === "task_overdue" ? "attention" : undefined
                    }
                  >
                    {label}
                    {!change &&
                      n.details.due_at &&
                      " · " + shortDate(n.details.due_at, locale)}
                  </small>
                )}
                {markRead && (
                  <IconButton
                    icon="check"
                    size={14}
                    className="notice-read"
                    label={t("Отметить прочитанным", "Mark as read")}
                    disabled={markingIds?.has(n.id)}
                    onClick={() => markRead(n.id)}
                  />
                )}
              </li>
            );
          })}
        </ul>
      ) : (
        <Feedback kind="empty">{empty}</Feedback>
      )}
    </section>
  );
}
export function Home({
  spaces,
  openSearch,
  openAssistant,
  createSpace,
  refreshed,
}: {
  spaces: ReturnType<
    typeof useRead<{ id: string; name: string; avatar_url: string | null }[]>
  >;
  openSearch: () => void;
  openAssistant: () => void;
  createSpace: () => void;
  refreshed?: () => void;
}) {
  const { intl, tr: t } = useTr();
  const [scope, setScope] = useState<DeadlineScope>("mine");
  const [scopeRev, setScopeRev] = useState(0);
  const deadlinesData = useRead(
    "overview-deadlines",
    (s) => deadlineTasks(scope, s),
    true,
    scopeRev,
  );
  function changeScope(next: DeadlineScope) {
    if (next === scope) return;
    setScope(next);
    setScopeRev((v) => v + 1);
  }
  const localeVersion = useSyncedLocaleVersion();
  const data = useRead(
    "overview-inbox",
    (s) => inboxPage(true, null, null, 10, s),
    true,
    localeVersion,
  );
  useLiveEvents(
    (event) =>
      event.scope === "task" ||
      event.scope === "project" ||
      event.scope === "space",
    deadlinesData.reload,
  );
  useLiveEvents((event) => event.scope === "inbox", data.reload);
  const [markingIds, setMarkingIds] = useState<ReadonlySet<string>>(
    () => new Set(),
  );
  const [readError, setReadError] = useState("");
  const now = useCurrentMinute();
  const today = new Date(now);
  const deadlines =
    deadlinesData.state.status === "ready"
      ? deadlinesData.state.value.tasks
      : [];
  const truncated =
    deadlinesData.state.status === "ready"
      ? deadlinesData.state.value.truncated
      : false;
  const loadingInitial =
    deadlinesData.state.status === "loading" && data.state.status === "loading";
  async function markNoticeRead(id: string) {
    setReadError("");
    setMarkingIds((prev) => new Set(prev).add(id));
    try {
      await write("/api/notifications/read", "POST", { ids: [id] });
      data.reload();
      refreshed?.();
    } catch (cause) {
      setReadError(problem(cause));
    } finally {
      setMarkingIds((prev) => {
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
    }
  }
  return (
    <div className="screen overview-screen personal-home">
      <div className="overview-heading">
        <div>
          <h1>{t("Обзор", "Overview")}</h1>
          <p className="capitalize">
            {today.toLocaleDateString(intl, {
              weekday: "long",
              day: "numeric",
              month: "long",
              year: "numeric",
            })}
          </p>
        </div>
        <div className="overview-actions">
          <ConnectAssistantButton open={openAssistant} />
          <a className="button inbox-link" href="/inbox">
            <Icon name="inbox" size={15} /> {t("Все входящие", "All inbox")}
            {data.state.status === "ready" && (
              <span>
                <span className="sr">{t("Непрочитано: ", "Unread: ")}</span>
                {data.state.value.unread_count}
              </span>
            )}
          </a>
        </div>
      </div>
      {spaces.state.status === "ready" && !spaces.state.value.length && (
        <a href="/welcome" className="welcome-invitation">
          <Icon name="guide" />
          <span>
            <b>{t("Настроить первый проект", "Set up your first project")}</b>
            <small>
              {t(
                "Создайте пространство и добавьте первую задачу на доску.",
                "Create a space and add your first task to a board.",
              )}
            </small>
          </span>
          <Icon name="arrow" />
        </a>
      )}
      <button type="button" className="home-search" onClick={openSearch}>
        <Icon name="search" size={19} />
        <span>{t("Найти задачу в проекте…", "Find a task in a project…")}</span>
        <kbd>
          {/Mac|iPhone|iPad/.test(navigator.platform) ? "⌘ K" : "Ctrl K"}
        </kbd>
      </button>
      <div className="home-grid">
        <div className="home-events">
          {loadingInitial ? (
            <div aria-busy="true">
              <output className="sr">
                {t("Загрузка событий", "Loading events")}
              </output>
              {[
                t("Сроки", "Deadlines"),
                t("Мои задачи", "My tasks"),
                t("Требуют внимания", "Needs attention"),
              ].map((label) => (
                <section key={label} className="loading-feed">
                  <h2>{label}</h2>
                  <i aria-hidden="true" />
                </section>
              ))}
            </div>
          ) : (
            <>
              <DeadlinesSection
                data={deadlinesData}
                tasks={deadlines}
                truncated={truncated}
                now={now}
                scope={scope}
                onScopeChange={changeScope}
              />
              <MyTasksSection now={now} />
              <Result data={data}>
                {(p) => {
                  const deleted = deletedIds(p.notifications);
                  return (
                    <HomeEvents
                      title={t("Требуют внимания", "Needs attention")}
                      items={p.notifications}
                      deleted={deleted}
                      empty={t("Новых событий пока нет.", "No new events yet.")}
                      markRead={(id) => void markNoticeRead(id)}
                      markingIds={markingIds}
                      error={readError}
                    />
                  );
                }}
              </Result>
            </>
          )}
        </div>
        <div
          className="home-side"
          style={loadingInitial ? { visibility: "hidden" } : undefined}
        >
          <ReminderPanel deadlines={deadlines} />
          <section>
            <h2>{t("Мои пространства", "My spaces")}</h2>
            <Result data={spaces}>
              {(items) =>
                items.length ? (
                  <ul className="resource-list">
                    {items.map((s) => (
                      <li key={s.id}>
                        <ResourceLink
                          icon="space"
                          image={s.avatar_url}
                          href={"/spaces/" + s.id}
                        >
                          {s.name}
                        </ResourceLink>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <>
                    <p>
                      {t(
                        "Доступных пространств пока нет.",
                        "No spaces available yet.",
                      )}
                    </p>
                    <Button onClick={createSpace} aria-haspopup="dialog">
                      <Icon name="plus" size={14} />
                      {t("Создать пространство", "Create space")}
                    </Button>
                  </>
                )
              }
            </Result>
          </section>
        </div>
      </div>
    </div>
  );
}
export function UnreadBadge({ version }: { version: string }) {
  const { tr: t } = useTr();
  const data = useRead(
    version,
    async (s) => (await inboxPage(true, null, null, 1, s)).unread_count,
  );
  useLiveEvents((event) => event.scope === "inbox", data.reload);
  return data.state.status === "ready" && data.state.value > 0 ? (
    <small
      className="unread-count"
      aria-label={t("Непрочитано {count}", "{count} unread", {
        count: data.state.value,
      })}
    >
      {data.state.value}
    </small>
  ) : null;
}
export function Inbox({
  unread,
  refreshed,
}: {
  unread: boolean;
  refreshed: () => void;
}) {
  const { tr: t } = useTr();
  const localeVersion = useSyncedLocaleVersion();
  const [boundary, setBoundary] = useState<number | null>(null),
    [extraState, setExtraState] = useState<{
      localeVersion: number;
      pages: Awaited<ReturnType<typeof inboxPage>>[];
    }>({ localeVersion, pages: [] }),
    [ids, select] = useState<string[]>([]),
    [version, refresh] = useState(0);
  const extra =
    extraState.localeVersion === localeVersion ? extraState.pages : [];
  const data = useRead(
    unread + ":" + boundary + ":" + version + ":" + localeVersion,
    (s) => inboxPage(unread, boundary, null, 20, s),
    true,
  );
  useLiveEvents(
    (event) => event.scope === "inbox",
    () => {
      if (boundary === null && extra.length === 0) data.reload();
    },
  );
  function reread(through: number | null) {
    refreshed();
    setBoundary(through);
    setExtraState({ localeVersion, pages: [] });
    select([]);
    refresh((v) => v + 1);
  }
  const mark = (body: object) =>
    write("/api/notifications/read", "POST", body).then(
      object({ marked: count }),
    );
  return (
    <div className="inbox-screen">
      <div className="inbox-heading">
        <h1>{t("Входящие", "Inbox")}</h1>
        <Button variant="quiet" onClick={() => reread(null)}>
          <Icon name="refresh" size={15} />{" "}
          {t("Обновить входящие", "Refresh inbox")}
        </Button>
      </div>
      <ViewNav
        label={t("Фильтр входящих", "Inbox filter")}
        choices={[
          {
            href: "/inbox",
            label: t("Все", "All"),
            current: !unread,
            icon: "inbox",
          },
          {
            href: "/inbox?unread=1",
            label: t("Непрочитанные", "Unread"),
            current: unread,
            icon: "bell",
          },
        ]}
      />
      <Result data={data}>
        {(first) => {
          const pages = [first, ...extra],
            next = pages.at(-1)?.next_before,
            rows = pages.flatMap((p) => p.notifications),
            deleted = deletedIds(rows);
          return (
            <>
              <div className="inbox-actions">
                <p>
                  {t("Непрочитано", "Unread")} · {pages.at(-1)?.unread_count}
                </p>
                <div className="actions">
                  {ids.length > 0 && (
                    <ActionForm
                      label={t(
                        "Отметить выбранные ({count})",
                        "Mark selected ({count})",
                        { count: ids.length },
                      )}
                      submit={() => mark({ ids })}
                      committed={() => reread(first.read_through)}
                    />
                  )}
                  {rows.some((n) => !n.read_at) && (
                    <ActionForm
                      variant="secondary"
                      label={t("Отметить просмотренные", "Mark viewed as read")}
                      submit={() => mark({ through: first.read_through })}
                      committed={() => reread(first.read_through)}
                    />
                  )}
                </div>
              </div>
              {rows.length ? (
                <ul className="notices">
                  {rows.map((n) => (
                    <li key={n.id} data-unread={!n.read_at || undefined}>
                      {!n.read_at && (
                        <input
                          type="checkbox"
                          aria-label={t(
                            "Выбрать {summary}",
                            "Select {summary}",
                            { summary: n.summary },
                          )}
                          checked={ids.includes(n.id)}
                          onChange={(e) =>
                            select((v) =>
                              e.target.checked
                                ? [...v, n.id]
                                : v.filter((id) => id !== n.id),
                            )
                          }
                        />
                      )}
                      <NoticeText item={n} deleted={deleted} />
                    </li>
                  ))}
                </ul>
              ) : (
                <Feedback kind="empty">
                  {t("Уведомлений пока нет.", "No notifications yet.")}
                </Feedback>
              )}
              {next != null && (
                <ActionForm
                  label={t("Ещё уведомления", "Load more notifications")}
                  submit={() => inboxPage(unread, first.read_through, next, 20)}
                  done={(p) =>
                    setExtraState((prev) => ({
                      localeVersion,
                      pages:
                        prev.localeVersion === localeVersion
                          ? [...prev.pages, p]
                          : [p],
                    }))
                  }
                />
              )}
            </>
          );
        }}
      </Result>
    </div>
  );
}
