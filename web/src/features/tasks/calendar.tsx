import { useMemo, useState, type DragEvent } from "react";
import { Disclosure } from "../../shared/controls";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import {
  Avatar,
  Button,
  Dialog,
  Feedback,
  Icon,
  IconButton,
  StatusMark,
  shortDate,
} from "../../shared/ui";
import { LabelChips, PriorityBadge } from "./badges";
import { RowDeadlineEditor } from "./row-editors";
import {
  buildTimeline,
  dayKey,
  formatDayHeading,
  formatTimeOfDay,
  groupTasksByDay,
  isTaskOverdue,
  monthGrid,
  monthTitle,
  rescheduleDueAt,
  weekdays,
  type CalendarDay,
} from "./calendar-model";
import {
  assigneeLabel,
  patchTask,
  type BoardInfo,
  type ProjectData,
  type ProjectLabel,
  type TaskSummary,
} from "./model";

const MAX_CELL_TASKS = 4;

type Props = {
  project: string;
  now: number;
  tasks: TaskSummary[];
  columns: BoardInfo["columns"];
  peopleById: ReadonlyMap<string, ProjectData["people"][number]>;
  labelsById: ReadonlyMap<string, ProjectLabel>;
  writable: boolean;
  reload: () => void;
};

type CalendarMode = "month" | "timeline";

export function TaskCalendar({
  project,
  now,
  tasks,
  columns,
  peopleById,
  labelsById,
  writable,
  reload,
}: Props) {
  const { locale, tr } = useTr();
  const todayDate = useMemo(() => new Date(now), [now]);
  const todayKey = dayKey(todayDate);
  const [mode, setMode] = useState<CalendarMode>("month");
  const [cursor, setCursor] = useState(() => ({
    year: todayDate.getFullYear(),
    month: todayDate.getMonth(),
  }));
  const [expandedDay, setExpandedDay] = useState<string | null>(null);
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [dropDay, setDropDay] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const columnIndexById = useMemo(
    () => new Map(columns.map((column, index) => [column.id, index])),
    [columns],
  );
  const columnNameById = useMemo(
    () => new Map(columns.map((column) => [column.id, column.name])),
    [columns],
  );
  const { byDay, unscheduled } = useMemo(() => groupTasksByDay(tasks), [tasks]);
  const scheduledCount = tasks.length - unscheduled.length;
  const cells = useMemo(
    () => monthGrid(cursor.year, cursor.month, todayKey),
    [cursor.year, cursor.month, todayKey],
  );
  const timeline = useMemo(
    () => buildTimeline(tasks, now, 14, locale),
    [tasks, now, locale],
  );
  const taskById = useMemo(
    () => new Map(tasks.map((task) => [task.id, task])),
    [tasks],
  );

  function stepMonth(delta: number) {
    setCursor((prev) => {
      const next = new Date(prev.year, prev.month + delta, 1);
      return { year: next.getFullYear(), month: next.getMonth() };
    });
  }

  function jumpToday() {
    setCursor({ year: todayDate.getFullYear(), month: todayDate.getMonth() });
  }

  async function saveDueAt(taskId: string, dueAt: string | null) {
    setBusyId(taskId);
    setError(null);
    try {
      await patchTask(project, taskId, { due_at: dueAt });
      reload();
    } catch (caught) {
      setError(problem(caught));
    } finally {
      setBusyId(null);
    }
  }

  function startDrag(event: DragEvent<HTMLElement>, task: TaskSummary) {
    if (!writable || busyId) return;
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", task.id);
    setDraggedId(task.id);
  }

  function hoverDay(event: DragEvent<HTMLElement>, key: string) {
    if (!writable || !draggedId) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    if (dropDay !== key) setDropDay(key);
  }

  function dropOnDay(event: DragEvent<HTMLElement>, key: string) {
    event.preventDefault();
    const id = draggedId || event.dataTransfer.getData("text/plain");
    setDraggedId(null);
    setDropDay(null);
    if (!writable || !id) return;
    const task = taskById.get(id);
    if (!task) return;
    if (task.due_at && dayKey(new Date(task.due_at)) === key) return;
    void saveDueAt(task.id, rescheduleDueAt(task.due_at, key));
  }

  const expandedTasks = expandedDay ? (byDay.get(expandedDay) ?? []) : [];

  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Clears native drag state when a task drag ends; keyboard users reschedule via the deadline editor.
    <section
      className="calendar-screen"
      aria-label={
        mode === "month"
          ? tr("Календарь задач", "Task calendar")
          : tr("Таймлайн задач", "Task timeline")
      }
      onDragEnd={() => {
        setDraggedId(null);
        setDropDay(null);
      }}
    >
      <div className="calendar-toolbar">
        <fieldset
          className="cal-modes"
          aria-label={tr("Режим календаря", "Calendar view")}
        >
          <button
            type="button"
            className="cal-mode-btn"
            aria-pressed={mode === "month"}
            onClick={() => setMode("month")}
          >
            <Icon name="calendar" size={14} />
            {tr("Месяц", "Month")}
          </button>
          <button
            type="button"
            className="cal-mode-btn"
            aria-pressed={mode === "timeline"}
            onClick={() => setMode("timeline")}
          >
            <Icon name="clock" size={14} />
            {tr("Таймлайн", "Timeline")}
          </button>
        </fieldset>
        {mode === "month" && (
          <div className="cal-nav">
            <IconButton
              icon="back"
              size={14}
              label={tr("Предыдущий месяц", "Previous month")}
              onClick={() => stepMonth(-1)}
            />
            <h2 className="cal-month-title">
              {monthTitle(cursor.year, cursor.month, locale)}
            </h2>
            <IconButton
              icon="arrow"
              size={14}
              label={tr("Следующий месяц", "Next month")}
              onClick={() => stepMonth(1)}
            />
            <Button variant="quiet" onClick={jumpToday}>
              {tr("Сегодня", "Today")}
            </Button>
          </div>
        )}
        <div className="cal-summary">
          <span>
            {tr("Со сроком:", "Scheduled:")} <b>{scheduledCount}</b>
          </span>
          {unscheduled.length > 0 && (
            <span>
              {tr("Без срока:", "Unscheduled:")} <b>{unscheduled.length}</b>
            </span>
          )}
        </div>
      </div>

      {error && <Feedback kind="error">{error}</Feedback>}

      {mode === "month" ? (
        <MonthGrid
          project={project}
          now={now}
          cells={cells}
          byDay={byDay}
          columnIndexById={columnIndexById}
          writable={writable}
          draggedId={draggedId}
          dropDay={dropDay}
          onDragStart={startDrag}
          onDragOver={hoverDay}
          onDrop={dropOnDay}
          onExpandDay={setExpandedDay}
        />
      ) : (
        <TimelineView
          project={project}
          now={now}
          timeline={timeline}
          columnIndexById={columnIndexById}
          columnNameById={columnNameById}
          peopleById={peopleById}
          labelsById={labelsById}
          writable={writable}
          saveDueAt={saveDueAt}
        />
      )}

      {unscheduled.length > 0 && (
        <Disclosure
          className="cal-unscheduled"
          icon="clock"
          label={tr(
            "Задачи без срока ({count})",
            "Unscheduled tasks ({count})",
            { count: unscheduled.length },
          )}
        >
          {writable && mode === "month" && (
            <p className="cal-hint">
              {tr(
                "Перетащите задачу на день в календаре или выберите дату справа.",
                "Drag a task onto a day in the calendar or pick a date on the right.",
              )}
            </p>
          )}
          <ul className="cal-unscheduled-list">
            {unscheduled.map((task) => {
              const person = task.assignee_id
                ? peopleById.get(task.assignee_id)
                : undefined;
              const colIndex = columnIndexById.get(task.column_id) ?? 0;
              return (
                <li key={task.id} className="cal-unscheduled-row">
                  <StatusMark done={task.is_complete} index={colIndex} />
                  <span className="task-key">{task.reference}</span>
                  <a
                    className="cal-task-link"
                    href={project + "/tasks/" + task.id}
                    draggable={writable}
                    onDragStart={(event) => startDrag(event, task)}
                  >
                    {task.title}
                  </a>
                  <PriorityBadge priority={task.priority} />
                  {task.assignee_id && (
                    <span className="cal-person">
                      <Avatar
                        name={assigneeLabel(task.assignee_id, person, locale)}
                        src={person?.avatar_url}
                      />
                    </span>
                  )}
                  {writable && (
                    <RowDeadlineEditor
                      label={tr(
                        "Назначить срок задаче {ref}",
                        "Set due date for {ref}",
                        { ref: task.reference },
                      )}
                      title={tr("Назначить срок", "Set due date")}
                      value={task.due_at}
                      now={now}
                      save={(dueAt) => saveDueAt(task.id, dueAt)}
                    >
                      <span className="cal-assign-due">
                        <Icon name="calendar" size={12} />
                        {tr("Срок", "Due date")}
                      </span>
                    </RowDeadlineEditor>
                  )}
                </li>
              );
            })}
          </ul>
        </Disclosure>
      )}

      {expandedDay && (
        <Dialog
          title={formatDayHeading(expandedDay, todayDate, locale).label}
          close={() => setExpandedDay(null)}
        >
          <ul className="cal-day-dialog-list">
            {expandedTasks.map((task) => {
              const person = task.assignee_id
                ? peopleById.get(task.assignee_id)
                : undefined;
              const colIndex = columnIndexById.get(task.column_id) ?? 0;
              const overdue = isTaskOverdue(task, now);
              return (
                <li key={task.id} className="cal-timeline-row">
                  <StatusMark done={task.is_complete} index={colIndex} />
                  <span className="task-key">{task.reference}</span>
                  <a
                    className="cal-task-link"
                    href={project + "/tasks/" + task.id}
                  >
                    {task.title}
                  </a>
                  <PriorityBadge priority={task.priority} />
                  {task.due_at && (
                    <span
                      className={"cal-time" + (overdue ? " overdue" : "")}
                      title={shortDate(task.due_at)}
                    >
                      {formatTimeOfDay(task.due_at, locale)}
                    </span>
                  )}
                  {task.assignee_id && (
                    <Avatar
                      name={assigneeLabel(task.assignee_id, person, locale)}
                      src={person?.avatar_url}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        </Dialog>
      )}
    </section>
  );
}

function MonthGrid({
  project,
  now,
  cells,
  byDay,
  columnIndexById,
  writable,
  draggedId,
  dropDay,
  onDragStart,
  onDragOver,
  onDrop,
  onExpandDay,
}: {
  project: string;
  now: number;
  cells: CalendarDay[];
  byDay: Map<string, TaskSummary[]>;
  columnIndexById: ReadonlyMap<string, number>;
  writable: boolean;
  draggedId: string | null;
  dropDay: string | null;
  onDragStart: (event: DragEvent<HTMLElement>, task: TaskSummary) => void;
  onDragOver: (event: DragEvent<HTMLElement>, key: string) => void;
  onDrop: (event: DragEvent<HTMLElement>, key: string) => void;
  onExpandDay: (key: string) => void;
}) {
  const { locale, tr } = useTr();
  return (
    <div className="cal-grid-wrap">
      <div className="cal-weekdays" aria-hidden="true">
        {weekdays(locale).map((day, index) => (
          <span key={day} data-weekend={index >= 5 || undefined}>
            {day}
          </span>
        ))}
      </div>
      <div className="cal-grid">
        {cells.map((cell) => {
          const dayTasks = byDay.get(cell.key) ?? [];
          const shown = dayTasks.slice(0, MAX_CELL_TASKS);
          const hidden = dayTasks.length - shown.length;
          return (
            <div
              key={cell.key}
              className="cal-cell"
              data-outside={!cell.inMonth || undefined}
              data-today={cell.isToday || undefined}
              data-weekend={cell.isWeekend || undefined}
              data-drop-target={dropDay === cell.key || undefined}
              onDragOver={(event) => onDragOver(event, cell.key)}
              onDrop={(event) => onDrop(event, cell.key)}
            >
              <div className="cal-cell-head">
                <span className="cal-day-num">{cell.day}</span>
                {dayTasks.length > 0 && (
                  <small className="cal-day-count">{dayTasks.length}</small>
                )}
              </div>
              <ul className="cal-cell-tasks">
                {shown.map((task) => {
                  const overdue = isTaskOverdue(task, now);
                  const colIndex = columnIndexById.get(task.column_id) ?? 0;
                  return (
                    <li key={task.id}>
                      <a
                        className="cal-pill"
                        href={project + "/tasks/" + task.id}
                        draggable={writable}
                        data-overdue={overdue || undefined}
                        data-done={task.is_complete || undefined}
                        data-priority={
                          task.priority !== "none" ? task.priority : undefined
                        }
                        data-dragging={draggedId === task.id || undefined}
                        title={`${task.reference}: ${task.title}${task.due_at ? " · " + formatTimeOfDay(task.due_at, locale) : ""}`}
                        onDragStart={(event) => onDragStart(event, task)}
                      >
                        <StatusMark done={task.is_complete} index={colIndex} />
                        <span className="cal-pill-title">{task.title}</span>
                      </a>
                    </li>
                  );
                })}
              </ul>
              {hidden > 0 && (
                <button
                  type="button"
                  className="cal-more"
                  onClick={() => onExpandDay(cell.key)}
                >
                  {tr("+{count} ещё", "+{count} more", { count: hidden })}
                </button>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function TimelineView({
  project,
  now,
  timeline,
  columnIndexById,
  columnNameById,
  peopleById,
  labelsById,
  writable,
  saveDueAt,
}: {
  project: string;
  now: number;
  timeline: ReturnType<typeof buildTimeline<TaskSummary>>;
  columnIndexById: ReadonlyMap<string, number>;
  columnNameById: ReadonlyMap<string, string>;
  peopleById: ReadonlyMap<string, ProjectData["people"][number]>;
  labelsById: ReadonlyMap<string, ProjectLabel>;
  writable: boolean;
  saveDueAt: (taskId: string, dueAt: string | null) => Promise<void>;
}) {
  const { tr, plural } = useTr();
  const hasAny = timeline.overdue.length > 0 || timeline.days.length > 0;
  const maxDayCount = Math.max(1, ...timeline.horizon.map((day) => day.count));

  return (
    <div className="cal-timeline">
      <div
        className="cal-horizon"
        aria-label={tr(
          "Нагрузка на ближайшие 14 дней",
          "Workload for the next 14 days",
        )}
      >
        {timeline.horizon.map((day) => {
          const pct =
            day.count > 0 ? Math.round((day.count / maxDayCount) * 100) : 0;
          return (
            <a
              key={day.key}
              className="cal-horizon-day"
              href={day.count > 0 ? "#timeline-" + day.key : undefined}
              data-today={day.isToday || undefined}
              data-weekend={day.isWeekend || undefined}
              data-busy={day.count > 0 || undefined}
              data-overdue={day.overdueCount > 0 || undefined}
              title={
                day.count > 0
                  ? tr("{day}: {count} {tasks}", "{day}: {count} {tasks}", {
                      day: day.day,
                      count: day.count,
                      tasks: plural(
                        day.count,
                        ["задача", "задачи", "задач"],
                        ["task", "tasks"],
                      ),
                    })
                  : tr("{day}: нет задач", "{day}: no tasks", { day: day.day })
              }
            >
              <span className="cal-horizon-wd">{day.weekday}</span>
              <strong className="cal-horizon-num">{day.day}</strong>
              <span className="cal-horizon-bar-track" aria-hidden="true">
                <span
                  className="cal-horizon-bar"
                  style={{ height: pct + "%" }}
                />
              </span>
              <small>{day.count || "·"}</small>
            </a>
          );
        })}
      </div>

      {!hasAny ? (
        <Feedback kind="empty">
          {tr(
            "На этой доске нет задач со сроками. Назначьте срок задаче ниже, чтобы увидеть её на таймлайне.",
            "No tasks on this board have due dates yet. Set a due date on a task below to see it on the timeline.",
          )}
        </Feedback>
      ) : (
        <div className="cal-timeline-groups">
          {timeline.overdue.length > 0 && (
            <section className="cal-timeline-group" data-overdue>
              <h3 className="cal-timeline-heading">
                <Icon name="alert" size={14} />
                <span>{tr("Просрочено", "Overdue")}</span>
                <small>{timeline.overdue.length}</small>
              </h3>
              <ul className="cal-timeline-list">
                {timeline.overdue.map((task) => (
                  <TimelineRow
                    key={task.id}
                    project={project}
                    now={now}
                    task={task}
                    colIndex={columnIndexById.get(task.column_id) ?? 0}
                    colName={columnNameById.get(task.column_id) ?? ""}
                    person={
                      task.assignee_id
                        ? peopleById.get(task.assignee_id)
                        : undefined
                    }
                    labelsById={labelsById}
                    writable={writable}
                    overdue
                    showFullDate
                    saveDueAt={saveDueAt}
                  />
                ))}
              </ul>
            </section>
          )}
          {timeline.days.map((group) => (
            <section
              key={group.key}
              id={"timeline-" + group.key}
              className="cal-timeline-group"
              data-today={group.isToday || undefined}
              data-past={group.isPast || undefined}
            >
              <h3 className="cal-timeline-heading">
                <Icon name="calendar" size={14} />
                <span>{group.label}</span>
                <small>{group.tasks.length}</small>
              </h3>
              <ul className="cal-timeline-list">
                {group.tasks.map((task) => (
                  <TimelineRow
                    key={task.id}
                    project={project}
                    now={now}
                    task={task}
                    colIndex={columnIndexById.get(task.column_id) ?? 0}
                    colName={columnNameById.get(task.column_id) ?? ""}
                    person={
                      task.assignee_id
                        ? peopleById.get(task.assignee_id)
                        : undefined
                    }
                    labelsById={labelsById}
                    writable={writable}
                    overdue={false}
                    showFullDate={false}
                    saveDueAt={saveDueAt}
                  />
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
    </div>
  );
}

function TimelineRow({
  project,
  now,
  task,
  colIndex,
  colName,
  person,
  labelsById,
  writable,
  overdue,
  showFullDate,
  saveDueAt,
}: {
  project: string;
  now: number;
  task: TaskSummary;
  colIndex: number;
  colName: string;
  person: ProjectData["people"][number] | undefined;
  labelsById: ReadonlyMap<string, ProjectLabel>;
  writable: boolean;
  overdue: boolean;
  showFullDate: boolean;
  saveDueAt: (taskId: string, dueAt: string | null) => Promise<void>;
}) {
  const { locale, tr } = useTr();
  const dueText = task.due_at
    ? showFullDate
      ? shortDate(task.due_at)
      : formatTimeOfDay(task.due_at, locale)
    : "—";
  const who = assigneeLabel(task.assignee_id, person, locale);
  const dueBadge = (
    <span className={"cal-time" + (overdue ? " overdue" : "")}>
      <Icon name="clock" size={12} />
      {dueText}
    </span>
  );

  return (
    <li className="cal-timeline-row" data-done={task.is_complete || undefined}>
      <StatusMark done={task.is_complete} index={colIndex} />
      <span className="task-key">{task.reference}</span>
      <a className="cal-task-link" href={project + "/tasks/" + task.id}>
        <span>{task.title}</span>
        {task.label_ids.length > 0 && (
          <span className="list-badges">
            <LabelChips labelIds={task.label_ids} labelsById={labelsById} />
          </span>
        )}
      </a>
      {colName && <span className="cal-col-badge">{colName}</span>}
      <PriorityBadge priority={task.priority} />
      <span className="cal-person" title={who}>
        {task.assignee_id ? (
          <Avatar name={who} src={person?.avatar_url} />
        ) : (
          <Icon name="person" size={14} />
        )}
      </span>
      <span className="cal-due-cell">
        {writable ? (
          <RowDeadlineEditor
            label={tr(
              "Изменить срок задачи {ref}",
              "Change due date for {ref}",
              { ref: task.reference },
            )}
            title={tr("Перенести срок", "Reschedule due date")}
            value={task.due_at}
            now={now}
            save={(dueAt) => saveDueAt(task.id, dueAt)}
          >
            {dueBadge}
          </RowDeadlineEditor>
        ) : (
          dueBadge
        )}
      </span>
    </li>
  );
}
