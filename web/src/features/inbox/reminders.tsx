import { FormDialog } from "../../shared/form-dialog";
import { useCurrentMinute } from "../../shared/date";
import { useLiveEvents } from "../../shared/events";
import { ReminderActions } from "./reminder-actions";
import { InlineField } from "../../shared/inline-field";
import {
  useState,
  useEffect,
  useEffectEvent,
  useRef,
  useId,
  type ReactNode,
} from "react";
import { Icon, IconButton, Button } from "../../shared/ui";
import { Result, useRead } from "../../shared/read";
import { optional } from "../../shared/forms";
import { write } from "../../shared/http";
import { intlLocale, tr, useTr, type Locale } from "../../shared/i18n";
import { object, str } from "../../shared/decode";
import { reminders, type DeadlineTask } from "./data";
import {
  agendaForDay,
  calendarDayMarks,
  deadlineTaskHref,
  formatDayHeading,
  formatTime,
  localDayKey,
} from "./deadlines";
import { TaskPreferences } from "./preferences";

export function changeReminder(body: object) {
  return write("/api/task-reminders", "POST", body).then(
    object({ reminder_id: str }),
  );
}
function dateValue(utc: string) {
  const date = new Date(utc);
  return new Date(date.getTime() - 60000 * date.getTimezoneOffset())
    .toISOString()
    .slice(0, 19);
}
export function reminderInstant(value: string, previous?: string) {
  const local = value.length === 16 ? value + ":00" : value;
  const date = new Date(
    previous && dateValue(previous) === local ? previous : local,
  );
  if (!Number.isFinite(date.getTime()) || date.getTime() <= Date.now())
    throw new Error(
      tr("Выберите время в будущем.", "Choose a time in the future."),
    );
  if (dateValue(date.toISOString()) !== local)
    throw new Error(
      tr(
        "Такого местного времени нет. Выберите другое время.",
        "That local time does not exist. Choose another time.",
      ),
    );
  return date.toISOString();
}
function dayLabel(
  stamp: Date,
  mark:
    { hasTask: boolean; hasOverdue: boolean; hasReminder: boolean } | undefined,
  locale: Locale,
) {
  const dateText = stamp.toLocaleDateString(intlLocale(locale));
  if (mark?.hasReminder && mark.hasTask) {
    return mark.hasOverdue
      ? tr(
          "Просроченные задачи и напоминания на {date}",
          "Overdue tasks and reminders on {date}",
          { date: dateText },
          locale,
        )
      : tr(
          "Задачи и напоминания на {date}",
          "Tasks and reminders on {date}",
          { date: dateText },
          locale,
        );
  }
  if (mark?.hasReminder)
    return tr(
      "Напоминания на {date}",
      "Reminders on {date}",
      { date: dateText },
      locale,
    );
  if (mark?.hasTask) {
    return mark.hasOverdue
      ? tr(
          "Просроченные задачи на {date}",
          "Overdue tasks on {date}",
          { date: dateText },
          locale,
        )
      : tr("Задачи на {date}", "Tasks on {date}", { date: dateText }, locale);
  }
  return dateText;
}

function Month({
  items,
  deadlines = [],
}: {
  items: Awaited<ReturnType<typeof reminders>>;
  deadlines?: readonly DeadlineTask[];
}) {
  const { locale, intl, pick, tr: t } = useTr();
  const now = useCurrentMinute();
  const today = new Date(now);
  const todayKey = localDayKey(today);
  const [shift, setShift] = useState(0);
  const date = new Date(today.getFullYear(), today.getMonth() + shift, 1);
  const year = date.getFullYear(),
    month = date.getMonth(),
    offset = (new Date(year, month, 1).getDay() + 6) % 7;
  const days = new Date(year, month + 1, 0).getDate();
  const marks = calendarDayMarks(deadlines, items, now);
  const [selected, select] = useState("");
  const todayBtnRef = useRef<HTMLButtonElement>(null);
  const focusTodayRef = useRef(false);
  useEffect(() => {
    if (!focusTodayRef.current || shift !== 0) return;
    focusTodayRef.current = false;
    todayBtnRef.current?.focus();
  }, [shift]);
  function move(delta: number) {
    select("");
    setShift((current) => current + delta);
  }
  const agenda = selected
    ? agendaForDay(selected, deadlines, items)
    : { tasks: [], reminders: [] };
  const hasAgendaItems = agenda.tasks.length > 0 || agenda.reminders.length > 0;
  return (
    <div className="month">
      <div className="section-title">
        <h2 className="capitalize">
          {date.toLocaleDateString(intl, { month: "long" })}
        </h2>
        <small>{year}</small>
        <div className="month-controls">
          {shift !== 0 && (
            <Button
              variant="quiet"
              className="month-today"
              onClick={() => {
                focusTodayRef.current = true;
                setShift(0);
                select(todayKey);
              }}
            >
              {t("Сегодня", "Today")}
            </Button>
          )}
          <IconButton
            label={t("Предыдущий месяц", "Previous month")}
            icon="back"
            onClick={() => move(-1)}
          />
          <IconButton
            label={t("Следующий месяц", "Next month")}
            icon="arrow"
            onClick={() => move(1)}
          />
        </div>
      </div>
      <div className="days">
        {pick({
          ru: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
          en: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
        }).map((d) => (
          <small key={d}>{d}</small>
        ))}
        {Array.from({ length: offset }, (_, i) => (
          <span key={"blank" + i} />
        ))}
        {Array.from({ length: days }, (_, i) => {
          const day = i + 1,
            stamp = new Date(year, month, day);
          const key = localDayKey(stamp);
          const mark = marks.get(key);
          const marked = Boolean(mark?.hasTask || mark?.hasReminder);
          return (
            <button
              ref={key === todayKey ? todayBtnRef : undefined}
              type="button"
              key={day}
              className={marked ? "marked" : undefined}
              data-overdue={mark?.hasOverdue || undefined}
              data-has-task={mark?.hasTask || undefined}
              data-has-reminder={mark?.hasReminder || undefined}
              aria-label={dayLabel(stamp, mark, locale)}
              aria-pressed={selected === key}
              aria-current={key === todayKey ? "date" : undefined}
              onClick={() => select(selected === key ? "" : key)}
            >
              {day}
            </button>
          );
        })}
      </div>
      {selected && (
        <div className="day-agenda">
          <div className="day-agenda-head">
            <span>{formatDayHeading(selected, locale)}</span>
            <IconButton
              icon="close"
              size={14}
              label={t("Скрыть день", "Hide day")}
              onClick={() => select("")}
            />
          </div>
          {hasAgendaItems ? (
            <ul
              className="day-reminders"
              aria-label={t("События выбранного дня", "Selected day events")}
            >
              {agenda.tasks.map((tItem) => {
                const overdue = Date.parse(tItem.due_at) < now;
                return (
                  <li
                    key={"task:" + tItem.id}
                    data-kind="task"
                    data-overdue={overdue || undefined}
                  >
                    <small>
                      {formatTime(tItem.due_at, locale)} ·{" "}
                      <span className="task-key">{tItem.reference}</span> ·{" "}
                      {tItem.project_name}
                    </small>
                    <a href={deadlineTaskHref(tItem)}>{tItem.title}</a>
                  </li>
                );
              })}
              {agenda.reminders.map((r) => (
                <li key={"reminder:" + r.id} data-kind="reminder">
                  <small>
                    {formatTime(r.remind_at, locale)}
                    {r.task_key && " · " + r.task_key}
                    {" · " + t("Напоминание", "Reminder")}
                  </small>
                  <span>{r.title}</span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="day-agenda-empty">
              {t(
                "На этот день ничего не запланировано.",
                "Nothing scheduled for this day.",
              )}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
type Target = { space_id: string; task_key: string };
type TaskPicker = (select: (target: Target | null) => void) => ReactNode;

function NewReminder({
  target,
  chooseTask,
  reload,
  close,
}: {
  target?: Target | undefined;
  chooseTask?: TaskPicker | undefined;
  reload: () => void;
  close: () => void;
}) {
  const { tr: t } = useTr();
  const [selection, select] = useState<Target | null>(null);
  const [linking, setLinking] = useState(false);
  const [title, setTitle] = useState("");
  const pickerId = useId();
  const chosen = target ?? selection;
  return (
    <FormDialog
      title={t("Добавить напоминание", "Add reminder")}
      label={t("Запланировать", "Schedule")}
      close={close}
      canSubmit={Boolean(chosen || (!linking && title.trim()))}
      committed={reload}
      submit={async (form) => {
        await changeReminder({
          operation: "create",
          ...chosen,
          ...(title.trim() ? { title: title.trim() } : {}),
          remind_at: reminderInstant(String(form.get("when"))),
          note: optional(form, "note"),
        });
      }}
    >
      {target ? (
        <p className="task-key">{target.task_key}</p>
      ) : (
        <label>
          {t("О чём напомнить?", "What to remind about?")}
          <input
            data-initial-focus
            name="title"
            value={title}
            required={!chosen}
            placeholder={
              chosen
                ? t("Использовать название задачи", "Use task title")
                : t("Например, позвонить подрядчику", "e.g., Call contractor")
            }
            onChange={(e) => setTitle(e.target.value)}
          />
        </label>
      )}
      <label>
        {t("Когда напомнить", "When to remind")}
        <input
          name="when"
          type="datetime-local"
          step="1"
          data-initial-focus={target ? true : undefined}
          required
        />
      </label>
      <label>
        {t("Описание", "Description")}{" "}
        <textarea
          name="note"
          rows={3}
          maxLength={4000}
          placeholder={t(
            "Что важно вспомнить?",
            "What is important to remember?",
          )}
        />
      </label>
      {!target && chooseTask && (
        <div className="reminder-task-choice">
          <Button
            variant="quiet"
            aria-expanded={linking}
            aria-controls={linking ? pickerId : undefined}
            onClick={() => {
              select(null);
              setLinking(!linking);
            }}
          >
            <Icon name={linking ? "close" : "plus"} size={14} />
            {linking
              ? selection
                ? t("Отвязать задачу", "Unlink task")
                : t("Отменить привязку", "Cancel linking")
              : t("Привязать задачу", "Link task")}
          </Button>
          {linking && <div id={pickerId}>{chooseTask(select)}</div>}
        </div>
      )}
    </FormDialog>
  );
}

function ReminderList({
  items,
  view,
  now,
  reload,
  removed,
}: {
  items: Awaited<ReturnType<typeof reminders>>;
  view: "task" | "overview" | "page";
  now: number;
  reload: () => void;
  removed: () => void;
}) {
  const { tr: t } = useTr();
  if (!items.length)
    return (
      <p className="reminder-empty">
        {t("Нет запланированных напоминаний.", "No scheduled reminders.")}
      </p>
    );
  return (
    <ul className="reminder-list" data-view={view}>
      {items.map((r, index) => (
        <li key={r.id}>
          <div className="reminder-title">
            {view !== "task" && r.task_key && (
              <small className="task-key">{r.task_key}</small>
            )}
            {r.title}
          </div>
          <InlineField
            label={t(
              "Когда напомнить {subject}",
              "When to remind for {subject}",
              {
                subject: [r.task_key, r.title].filter(Boolean).join(" · "),
              },
            )}
            kind="datetime-local"
            required
            step={1}
            value={dateValue(r.remind_at)}
            save={async (value) => {
              await changeReminder({
                operation: "reschedule",
                reminder_id: r.id,
                remind_at: reminderInstant(value, r.remind_at),
              });
              reload();
            }}
          />
          <ReminderActions
            subject={[r.task_key, r.title].filter(Boolean).join(" · ")}
            when={r.remind_at}
            position={index + 1}
            cancel={() =>
              changeReminder({ operation: "cancel", reminder_id: r.id })
            }
            removed={removed}
          />
          {Date.parse(r.remind_at) <= now && (
            <small className="delivery-status">
              {t("Ожидает доставки", "Pending delivery")}
            </small>
          )}
          {r.note &&
            (view === "page" ? (
              <label className="reminder-note-field">
                {t("Описание", "Description")}
                <textarea
                  readOnly
                  value={r.note}
                  rows={Math.min(8, Math.max(2, r.note.split("\n").length))}
                />
              </label>
            ) : (
              <p className="reminder-excerpt">{r.note}</p>
            ))}
        </li>
      ))}
    </ul>
  );
}

export function ReminderPanel({
  target,
  chooseTask,
  deadlines,
}: {
  target?: Target;
  chooseTask?: TaskPicker;
  deadlines?: readonly DeadlineTask[];
}) {
  const { tr: t } = useTr();
  const view = chooseTask ? "page" : target ? "task" : "overview";
  const page = view === "page";
  const heading = useRef<HTMLHeadingElement>(null);
  const [creating, create] = useState(false);
  const query = target ? "?" + new URLSearchParams(target) : "";
  const data = useRead(query, (s) => reminders(query, s), true);
  useLiveEvents((event) => event.scope === "inbox", data.reload);
  const [now, setNow] = useState(Date.now);
  const items = data.state.status === "ready" ? data.state.value : undefined;
  const refresh = useEffectEvent(data.reload);
  useEffect(() => {
    const next = items?.[0]?.remind_at;
    if (!next) return;
    const diff = Date.parse(next) - Date.now();
    const timer = setTimeout(
      () => {
        setNow(Date.now());
        refresh();
      },
      Math.min(2147483647, diff > 0 ? diff : 3000),
    );
    return () => clearTimeout(timer);
  }, [items]);
  const content = (
    <Result data={data}>
      {(rows) => (
        <ReminderList
          items={rows}
          now={now}
          view={view}
          reload={data.reload}
          removed={() => {
            heading.current?.focus({ preventScroll: true });
            data.reload();
          }}
        />
      )}
    </Result>
  );
  const calendar = view !== "task" && (
    <Month items={items ?? []} deadlines={deadlines ?? []} />
  );
  const title = page
    ? t("Напоминания", "Reminders")
    : target
      ? t("Мои напоминания", "My reminders")
      : t("Предстоящие напоминания", "Upcoming reminders");
  const Heading = page ? "h1" : "h2";
  return (
    <section
      id={view === "overview" ? "reminders" : undefined}
      className={page ? "reminders-page" : "reminders-panel"}
    >
      {!page && calendar}
      <div className="notification-heading">
        <Heading tabIndex={-1} ref={heading}>
          {target && <Icon name="clock" />}
          {title}
        </Heading>
        {page ? (
          <Button aria-haspopup="dialog" onClick={() => create(true)}>
            <Icon name="plus" size={15} />
            {t("Добавить напоминание", "Add reminder")}
          </Button>
        ) : (
          target && (
            <IconButton
              icon="plus"
              label={t("Добавить напоминание", "Add reminder")}
              aria-haspopup="dialog"
              onClick={() => create(true)}
            />
          )
        )}
      </div>
      {page ? (
        <div className="reminders-layout">
          <div>{content}</div>
          {calendar}
        </div>
      ) : (
        content
      )}
      {!page && Boolean(items?.length) && (
        <a className="reminders-link" href="/home?section=reminders">
          {t("Все напоминания", "All reminders")}{" "}
          <Icon name="arrow" size={13} />
        </a>
      )}
      {creating && (
        <NewReminder
          target={target}
          chooseTask={chooseTask}
          reload={data.reload}
          close={() => create(false)}
        />
      )}
    </section>
  );
}
export function TaskNotifications({
  spaceId,
  taskKey,
}: {
  spaceId: string;
  taskKey: string;
}) {
  return (
    <>
      <ReminderPanel target={{ space_id: spaceId, task_key: taskKey }} />
      <TaskPreferences spaceId={spaceId} taskKey={taskKey} />
    </>
  );
}
