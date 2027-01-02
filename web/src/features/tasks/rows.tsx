import { Picker } from "../../shared/picker";
import { assigneeChoices, columnChoices, priorityChoices } from "./choices";
import { TaskCard } from "../../shared/controls";
import { useState, type DragEventHandler } from "react";
import { ActionForm } from "../../shared/forms";
import { useTr } from "../../shared/i18n";
import { priorityLabel, type TaskPriority } from "../../shared/labels";
import {
  Avatar,
  Dialog,
  Icon,
  IconButton,
  StatusMark,
  shortDate,
} from "../../shared/ui";
import { TaskDeadline } from "./deadline";
import { LabelChips, PriorityBadge } from "./badges";
import { RowChoiceEditor, RowDeadlineEditor } from "./row-editors";
import {
  assigneeLabel,
  moveTask,
  patchTask,
  type TaskPatch,
  type TaskSummary,
  type ProjectData,
  type ProjectLabel,
} from "./model";

type Props = {
  now: number;
  item: TaskSummary;
  project: string;
  assignee: ProjectData["people"][number] | undefined;
  people: ProjectData["people"];
  columns: ProjectData["boards"][number]["columns"];
  labelsById: ReadonlyMap<string, ProjectLabel>;
  writable: boolean;
  reload: () => void;
  boardView: boolean;
  childrenCount: number;
  completedChildrenCount: number;
  cover: { id: string; name: string } | null;
  dragged: boolean;
  selected?: boolean | undefined;
  onToggleSelect?: ((shiftKey: boolean) => void) | undefined;
  dropIndicator?: "before" | "after" | undefined;
  startDrag?: DragEventHandler<HTMLElement> | undefined;
  onCardDragOver?: DragEventHandler<HTMLLIElement> | undefined;
  onCardDrop?: DragEventHandler<HTMLLIElement> | undefined;
};
export function TaskRow({
  now,
  item,
  project,
  assignee,
  people,
  columns,
  labelsById,
  writable,
  reload,
  boardView,
  childrenCount,
  completedChildrenCount,
  cover,
  dragged,
  selected,
  onToggleSelect,
  dropIndicator,
  startDrag,
  onCardDragOver,
  onCardDrop,
}: Props) {
  const { locale, tr } = useTr();
  const [moving, move] = useState(false);
  const [confirmed, setConfirmed] = useState({
    priority: item.priority,
    assignee_id: item.assignee_id,
    due_at: item.due_at,
  });
  const [previous, setPrevious] = useState({
    priority: item.priority,
    assignee_id: item.assignee_id,
    due_at: item.due_at,
  });
  if (
    previous.priority !== item.priority ||
    previous.assignee_id !== item.assignee_id ||
    previous.due_at !== item.due_at
  ) {
    const synced = {
      priority: item.priority,
      assignee_id: item.assignee_id,
      due_at: item.due_at,
    };
    setPrevious(synced);
    setConfirmed(synced);
  }
  const currentItem = { ...item, ...confirmed };
  const currentAssignee = currentItem.assignee_id
    ? (people.find((p) => p.user_id === currentItem.assignee_id) ??
      (currentItem.assignee_id === item.assignee_id ? assignee : undefined))
    : undefined;
  const taskPath = project + "/tasks/" + item.id;
  const who = assigneeLabel(currentItem.assignee_id, currentAssignee, locale);
  const personName = currentAssignee?.is_bot ? `${who} · AI` : who;
  const person = currentItem.assignee_id ? (
    <Avatar name={who} src={currentAssignee?.avatar_url} />
  ) : (
    <Icon name="person" size={15} />
  );
  const cardPerson =
    currentItem.assignee_id && currentAssignee?.is_bot ? (
      <>
        {person}
        <span className="bot-badge">AI</span>
      </>
    ) : (
      person
    );
  const hasBadges =
    currentItem.priority !== "none" || item.label_ids.length > 0;
  const badges = hasBadges ? (
    <>
      <PriorityBadge priority={currentItem.priority} />
      <LabelChips labelIds={item.label_ids} labelsById={labelsById} />
    </>
  ) : null;
  async function saveField(changes: TaskPatch) {
    await patchTask(project, item.id, changes);
    setConfirmed((current) => ({ ...current, ...changes }));
    reload();
  }
  const priorityContent =
    currentItem.priority !== "none" ? (
      <PriorityBadge priority={currentItem.priority} />
    ) : (
      "—"
    );
  const personContent = (
    <>
      {person}
      <span className="row-person-name">
        {who}
        {currentAssignee?.is_bot && <span className="bot-badge">AI</span>}
      </span>
    </>
  );
  const deadlineContent = (
    <TaskDeadline item={currentItem} now={now} view="list" />
  );
  const sortedColumns = columns.toSorted((a, b) => a.position - b.position);
  const colIndex = Math.max(
    0,
    sortedColumns.findIndex((c) => c.id === item.column_id),
  );
  const statusName =
    sortedColumns[colIndex]?.name ??
    (item.is_complete ? tr("Завершена", "Completed") : tr("Открыта", "Open"));
  const statusMark = <StatusMark index={colIndex} done={item.is_complete} />;
  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Native drag and drop for reordering; keyboard move menu provides full access.
    <li
      className="task-row"
      data-task-id={item.id}
      data-selected={selected || undefined}
      data-drag-source={dragged || undefined}
      data-drop-position={dropIndicator}
      draggable={!boardView && Boolean(startDrag) ? true : undefined}
      onDragStart={!boardView ? startDrag : undefined}
      onDragOver={onCardDragOver}
      onDrop={onCardDrop}
    >
      {boardView ? (
        <TaskCard
          href={taskPath}
          onDragStart={startDrag}
          reference={item.reference}
          title={item.title}
          badges={badges}
          cover={
            cover && (
              <img
                className="task-cover"
                loading="lazy"
                src={"/api" + taskPath + "/attachments/" + cover.id}
                alt={cover.name}
              />
            )
          }
          personName={personName}
          person={cardPerson}
          date={<TaskDeadline item={currentItem} now={now} view="board" />}
          counts={
            <>
              {childrenCount > 0 && (
                <span
                  className="subtask-count"
                  data-complete={
                    completedChildrenCount === childrenCount || undefined
                  }
                  title={tr(
                    "Подзадачи: {done} из {total}",
                    "Subtasks: {done} of {total}",
                    { done: completedChildrenCount, total: childrenCount },
                  )}
                >
                  <span className="sr">{tr("Подзадачи: ", "Subtasks: ")}</span>
                  <Icon name="branch" size={12} />
                  {completedChildrenCount}/{childrenCount}
                </span>
              )}
              {item.comment_count > 0 && (
                <span>
                  <span className="sr">
                    {tr("Комментарии: ", "Comments: ")}
                  </span>
                  <Icon name="message" size={12} />
                  {item.comment_count}
                </span>
              )}
            </>
          }
        />
      ) : (
        <>
          {startDrag && (
            <span
              className="row-drag-handle"
              title={tr("Перетащить задачу", "Drag task")}
              aria-hidden="true"
            >
              <Icon name="grip" size={12} />
            </span>
          )}
          {onToggleSelect && (
            <label className="row-select-cell">
              <input
                type="checkbox"
                className="row-select-box"
                checked={Boolean(selected)}
                aria-label={tr("Выбрать задачу {ref}", "Select task {ref}", {
                  ref: item.reference,
                })}
                onChange={() => {}}
                onClick={(event) => onToggleSelect(event.shiftKey)}
              />
            </label>
          )}
          <span className="task-status-cell">
            {writable && sortedColumns.length >= 1 ? (
              <RowChoiceEditor
                label={tr(
                  "Статус задачи {ref}: {status}",
                  "Status of {ref}: {status}",
                  { ref: item.reference, status: statusName },
                )}
                title={tr(
                  "{status} · изменить статус",
                  "{status} · change status",
                  { status: statusName },
                )}
                value={item.column_id}
                options={columnChoices(sortedColumns)}
                minWidth={210}
                save={async (columnId) => {
                  await moveTask(project, item.id, columnId);
                  reload();
                }}
              >
                {statusMark}
              </RowChoiceEditor>
            ) : (
              <span className="task-status-static" title={statusName}>
                {statusMark}
                <span className="sr">{statusName}</span>
              </span>
            )}
          </span>
          <span className="task-key" title={item.reference}>
            {item.reference}
          </span>
          <a className="task-title" href={taskPath}>
            <span>{item.title}</span>
            {childrenCount > 0 && (
              <span
                className="list-subtasks subtask-count"
                data-complete={
                  completedChildrenCount === childrenCount || undefined
                }
                title={tr(
                  "Подзадачи: {done} из {total}",
                  "Subtasks: {done} of {total}",
                  { done: completedChildrenCount, total: childrenCount },
                )}
              >
                <span className="sr">{tr("Подзадачи: ", "Subtasks: ")}</span>
                <Icon name="branch" size={12} />
                {completedChildrenCount}/{childrenCount}
              </span>
            )}
            {item.label_ids.length > 0 && (
              <span className="list-badges">
                <LabelChips labelIds={item.label_ids} labelsById={labelsById} />
              </span>
            )}
          </a>
          <span className="task-priority">
            {writable ? (
              <RowChoiceEditor
                label={tr(
                  "Приоритет задачи {ref}: {priority}",
                  "Priority of {ref}: {priority}",
                  {
                    ref: item.reference,
                    priority: priorityLabel(currentItem.priority),
                  },
                )}
                title={tr("Изменить приоритет", "Change priority")}
                value={currentItem.priority}
                options={priorityChoices()}
                minWidth={196}
                save={(priority) =>
                  saveField({ priority: priority as TaskPriority })
                }
              >
                {priorityContent}
              </RowChoiceEditor>
            ) : (
              priorityContent
            )}
          </span>
          <span className="task-discussion">
            {item.comment_count > 0 ? (
              <>
                <Icon name="message" size={13} />
                {item.comment_count}
              </>
            ) : (
              "—"
            )}
          </span>
          <span
            className="row-person"
            title={writable ? undefined : personName}
          >
            {writable ? (
              <RowChoiceEditor
                label={tr(
                  "Исполнитель задачи {ref}: {person}",
                  "Assignee of {ref}: {person}",
                  { ref: item.reference, person: personName },
                )}
                title={tr(
                  "{person} · изменить исполнителя",
                  "{person} · change assignee",
                  { person: personName },
                )}
                value={currentItem.assignee_id ?? ""}
                options={assigneeChoices(
                  people,
                  currentItem.assignee_id,
                  locale,
                )}
                searchable
                minWidth={240}
                save={(next) => saveField({ assignee_id: next || null })}
              >
                {personContent}
              </RowChoiceEditor>
            ) : (
              personContent
            )}
          </span>
          <span className="row-date">
            {writable ? (
              <RowDeadlineEditor
                label={tr(
                  "Дедлайн задачи {ref}: {due}",
                  "Due date of {ref}: {due}",
                  {
                    ref: item.reference,
                    due: currentItem.due_at
                      ? shortDate(currentItem.due_at)
                      : tr("без срока", "no due date"),
                  },
                )}
                title={tr("Изменить дедлайн", "Change due date")}
                value={currentItem.due_at}
                now={now}
                save={(due_at) => saveField({ due_at })}
              >
                {deadlineContent}
              </RowDeadlineEditor>
            ) : (
              deadlineContent
            )}
          </span>
        </>
      )}
      {writable && columns.length >= 1 && (
        <IconButton
          className="row-menu"
          icon="more"
          label={tr("Переместить {ref}", "Move {ref}", { ref: item.reference })}
          title={tr("Переместить задачу", "Move task")}
          onClick={() => move(true)}
        />
      )}
      {moving && (
        <Dialog
          title={tr("Переместить {ref}", "Move {ref}", { ref: item.reference })}
          close={() => move(false)}
        >
          <ActionForm
            label={tr("Перенести", "Move")}
            submit={(f) => {
              const rawPos = String(f.get("position") ?? "").trim();
              const parsed = rawPos ? Number(rawPos) : NaN;
              const position =
                Number.isSafeInteger(parsed) && parsed >= 1
                  ? parsed - 1
                  : undefined;
              return moveTask(
                project,
                item.id,
                String(f.get("column")),
                position,
              );
            }}
            committed={() => {
              move(false);
              reload();
            }}
          >
            <Picker
              label={tr("Статус (колонка)", "Status (column)")}
              name="column"
              defaultValue={item.column_id}
              options={columnChoices(columns)}
            />
            <label>
              {tr(
                "Позиция в колонке (с 1, пусто — в конец)",
                "Position in column (from 1, blank = end)",
              )}
              <input
                name="position"
                type="number"
                min={1}
                defaultValue={item.position + 1}
              />
            </label>
          </ActionForm>
        </Dialog>
      )}
    </li>
  );
}
