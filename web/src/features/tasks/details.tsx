import { Picker } from "../../shared/picker";
import {
  assigneeChoices,
  boardColumnChoices,
  columnChoices,
  filterPeople,
  priorityChoices,
  taskChoice,
} from "./choices";
import { SearchField } from "../../shared/controls";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { InlineField } from "../../shared/inline-field";
import { api, problem, write } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { useRead, Result } from "../../shared/read";
import { useLiveEvents } from "../../shared/events";
import {
  PRIORITIES,
  priorityLabel,
  type TaskPriority,
} from "../../shared/labels";
import {
  Avatar,
  Feedback,
  Icon,
  IconButton,
  StatusMark,
} from "../../shared/ui";
import { FormDialog } from "../../shared/form-dialog";
import {
  assigneeLabel,
  createTask,
  matchesTask,
  patchTask,
  projectData,
  task,
} from "./model";
import type { ProjectData, Task, TaskPatch } from "./model";
import { LabelChips, PriorityBadge } from "./badges";
import { Discussion } from "./discussion";
import { TaskDescription } from "./description";
import { instant, localInput, useCurrentMinute } from "../../shared/date";
import { TaskDeadline } from "./deadline";
import { Files } from "./files";

export function TaskLink({
  project,
  item,
}: {
  project: string;
  item: Pick<Task, "id" | "title" | "reference">;
}) {
  return (
    <a className="task-reference" href={project + "/tasks/" + item.id}>
      <span className="task-key">{item.reference}</span>
      {" · "}
      <span>{item.title}</span>
    </a>
  );
}
async function writeClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to selection-based fallback when Clipboard API is unavailable.
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  area.style.pointerEvents = "none";
  document.body.appendChild(area);
  area.select();
  try {
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
  }
}

export function TaskDetails({
  project,
  id,
  writable,
  removed,
  duplicated,
  extras,
}: {
  project: string;
  id: string;
  writable: boolean;
  removed: (board: string) => void;
  duplicated?: (taskId: string) => void;
  extras?: (item: Task) => ReactNode;
}) {
  const { locale, tr } = useTr();
  const now = useCurrentMinute();
  const [deleting, setDeleting] = useState(false);
  const [labelBusy, setLabelBusy] = useState(false);
  const [copied, setCopied] = useState<"key" | "link" | null>(null);
  const [copyError, setCopyError] = useState("");
  const [duplicating, setDuplicating] = useState(false);
  const [duplicateError, setDuplicateError] = useState("");
  const copyTimer = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  const duplicatePending = useRef(false);
  useEffect(() => () => clearTimeout(copyTimer.current), []);
  const path = project + "/tasks/" + id;
  const projectId = project.split("/projects/")[1];
  const data = useRead(
    path,
    async (signal) => {
      const [item, context] = await Promise.all([
        api("/api" + path, { signal }).then(task),
        projectData(project, signal),
      ]);
      return { item, context };
    },
    true,
  );
  useLiveEvents(
    (event) =>
      (event.scope === "task" && (!event.task_id || event.task_id === id)) ||
      (event.scope === "project" &&
        (!event.project_id || event.project_id === projectId)),
    data.reload,
  );
  return (
    <Result data={data}>
      {({ item, context }) => {
        const parent = context.tasks.find((t) => t.id === item.parent_id),
          b = context.boards.find((b) => b.id === item.board_id),
          children = context.tasks.filter((t) => t.parent_id === id);
        const labelsById = new Map(
            context.labels.map((label) => [label.id, label]),
          ),
          columnsById = new Map(
            context.boards.flatMap((board) =>
              board.columns.map((column) => [column.id, column.name] as const),
            ),
          ),
          richText = {
            project,
            people: context.people,
            tasks: context.tasks,
            columnsById,
          };

        const columns =
          b?.columns.toSorted((a, z) => a.position - z.position) ?? [];
        const multiBoard =
          context.boards.filter((board) => board.columns.length > 0).length > 1;
        const statusOptions = multiBoard
          ? boardColumnChoices(context.boards, item.board_id, locale)
          : columnChoices(columns);
        const index = columns.findIndex((c) => c.id === item.column_id),
          person = context.people.find((p) => p.user_id === item.assignee_id),
          who = assigneeLabel(item.assignee_id, person, locale);
        async function patch(changes: TaskPatch) {
          await patchTask(project, id, changes);
          data.reload();
        }
        async function copyValue(kind: "key" | "link", text: string) {
          clearTimeout(copyTimer.current);
          setCopyError("");
          const ok = await writeClipboard(text);
          if (ok) {
            setCopied(kind);
            copyTimer.current = setTimeout(() => setCopied(null), 2000);
          } else {
            setCopied(null);
            setCopyError(
              tr(
                "Не удалось скопировать в буфер обмена.",
                "Could not copy to clipboard.",
              ),
            );
            copyTimer.current = setTimeout(() => setCopyError(""), 3000);
          }
        }
        async function duplicateTask(
          current: Task,
          projectContext: ProjectData,
        ) {
          if (duplicatePending.current) return;
          duplicatePending.current = true;
          setDuplicating(true);
          setDuplicateError("");
          try {
            const activeAssignee =
              current.assignee_id &&
              projectContext.people.some(
                (member) =>
                  member.user_id === current.assignee_id && member.is_active,
              )
                ? current.assignee_id
                : null;
            const created = await createTask(project, {
              title: tr("Копия: {title}", "Copy of {title}", {
                title: current.title,
              }),
              description: current.description,
              board_id: current.board_id,
              column_id: current.column_id,
              priority: current.priority,
              label_ids: [...current.label_ids],
              assignee_id: activeAssignee,
              due_at: null,
              parent_id: current.parent_id,
            });
            if (duplicated) duplicated(created.id);
            else data.reload();
          } catch (cause) {
            setDuplicateError(problem(cause));
          } finally {
            duplicatePending.current = false;
            setDuplicating(false);
          }
        }
        async function toggleLabel(labelId: string) {
          if (labelBusy) return;
          const next = item.label_ids.includes(labelId)
            ? item.label_ids.filter((current) => current !== labelId)
            : [...item.label_ids, labelId];
          setLabelBusy(true);
          try {
            await patch({ label_ids: next });
          } finally {
            setLabelBusy(false);
          }
        }
        return (
          <article className="issue">
            <div className="issue-heading">
              <div className="issue-context">
                <a href={project + "/boards/" + item.board_id + "?view=list"}>
                  <Icon name="back" size={14} />
                  {b?.name ?? tr("К доске", "Back to board")}
                </a>
                <span aria-hidden="true">/</span>
                <button
                  type="button"
                  className="task-key-copy"
                  data-copied={copied === "key" || undefined}
                  aria-label={tr("Скопировать ключ {ref}", "Copy key {ref}", {
                    ref: item.reference,
                  })}
                  title={tr("Скопировать ключ {ref}", "Copy key {ref}", {
                    ref: item.reference,
                  })}
                  onClick={() => void copyValue("key", item.reference)}
                >
                  <span className="task-key">{item.reference}</span>
                  <Icon name={copied === "key" ? "check" : "copy"} size={12} />
                </button>
                <output
                  className="issue-copy-status"
                  data-error={copyError ? "true" : undefined}
                  aria-live="polite"
                >
                  {copied === "key"
                    ? tr("Скопировано", "Copied")
                    : copied === "link"
                      ? tr("Ссылка скопирована", "Link copied")
                      : copyError}
                </output>
                <div className="issue-context-actions">
                  <IconButton
                    icon={copied === "link" ? "check" : "link"}
                    className="issue-action"
                    data-copied={copied === "link" || undefined}
                    label={tr("Копировать ссылку", "Copy link")}
                    onClick={() =>
                      void copyValue(
                        "link",
                        new URL(path, location.origin).href,
                      )
                    }
                  />
                  {writable && (
                    <>
                      <IconButton
                        icon="duplicate"
                        className="issue-action"
                        label={tr("Дублировать задачу", "Duplicate task")}
                        disabled={duplicating}
                        aria-busy={duplicating || undefined}
                        onClick={() => void duplicateTask(item, context)}
                      />
                      <IconButton
                        icon="trash"
                        className="delete-task"
                        label={tr("Удалить задачу", "Delete task")}
                        aria-haspopup="dialog"
                        onClick={() => setDeleting(true)}
                      />
                    </>
                  )}
                </div>
              </div>
              {duplicateError && (
                <Feedback kind="error">{duplicateError}</Feedback>
              )}
              <h1 aria-label={item.title}>
                {writable ? (
                  <InlineField
                    label={tr("Название задачи", "Task title")}
                    value={item.title}
                    required
                    save={(title) => patch({ title })}
                  />
                ) : (
                  item.title
                )}
              </h1>
            </div>
            <section
              className="issue-properties"
              aria-label={tr("Свойства задачи", "Task properties")}
            >
              <div className="property-heading">
                <h2>{tr("Свойства", "Properties")}</h2>
              </div>
              <dl className="properties">
                <dt>{tr("Статус", "Status")}</dt>
                <dd>
                  {writable ? (
                    <InlineField
                      label={tr("Статус", "Status")}
                      value={item.column_id}
                      searchable={multiBoard || undefined}
                      showGroupInValue={!multiBoard}
                      options={statusOptions}
                      save={(column_id) => patch({ column_id })}
                    />
                  ) : (
                    <>
                      <StatusMark
                        done={item.is_complete}
                        index={Math.max(index, 0)}
                      />{" "}
                      <span>
                        {columns[index]?.name ??
                          (item.is_complete
                            ? tr("Завершена", "Completed")
                            : tr("Открыта", "Open"))}
                      </span>
                    </>
                  )}
                  {columns[index] && (
                    <span className="sr">
                      {item.is_complete
                        ? tr("Завершена", "Completed")
                        : tr("Открыта", "Open")}
                    </span>
                  )}
                </dd>
                <dt>{tr("Приоритет", "Priority")}</dt>
                <dd>
                  {writable ? (
                    <InlineField
                      label={tr("Приоритет", "Priority")}
                      value={item.priority}
                      options={priorityChoices()}
                      save={(value) =>
                        patch({ priority: value as TaskPriority })
                      }
                    />
                  ) : item.priority !== "none" ? (
                    <PriorityBadge priority={item.priority} />
                  ) : (
                    <span>{priorityLabel(item.priority)}</span>
                  )}
                </dd>
                <dt>{tr("Исполнитель", "Assignee")}</dt>
                <dd>
                  {!writable && item.assignee_id && (
                    <Avatar name={who} src={person?.avatar_url} />
                  )}
                  {writable ? (
                    <InlineField
                      label={tr("Исполнитель", "Assignee")}
                      searchable
                      value={item.assignee_id ?? ""}
                      options={assigneeChoices(
                        context.people,
                        item.assignee_id,
                        locale,
                      )}
                      save={(value) => patch({ assignee_id: value || null })}
                    />
                  ) : (
                    <span>
                      {who}
                      {person?.is_bot && <span className="bot-badge">AI</span>}
                    </span>
                  )}
                </dd>
                <dt>{tr("Срок", "Due date")}</dt>
                <dd>
                  {writable ? (
                    <>
                      <InlineField
                        label={tr("Срок", "Due date")}
                        kind="datetime-local"
                        value={localInput(item.due_at)}
                        save={(value) => patch({ due_at: instant(value) })}
                      />
                      {item.due_at &&
                        !item.is_complete &&
                        Date.parse(item.due_at) < now && (
                          <small className="overdue-note">
                            {tr("Срок прошёл", "Overdue")}
                          </small>
                        )}
                    </>
                  ) : (
                    <TaskDeadline item={item} now={now} view="detail" />
                  )}
                </dd>
                {(context.labels.length > 0 || item.label_ids.length > 0) && (
                  <>
                    <dt>{tr("Метки", "Labels")}</dt>
                    <dd>
                      {writable && context.labels.length > 0 ? (
                        <div className="label-picker-list">
                          {context.labels.map((label) => {
                            const active = item.label_ids.includes(label.id);
                            return (
                              <label
                                key={label.id}
                                className="label-chip"
                                data-color={label.color}
                                data-selected={active || undefined}
                              >
                                <input
                                  type="checkbox"
                                  disabled={labelBusy}
                                  checked={active}
                                  onChange={() => void toggleLabel(label.id)}
                                />
                                <span>{label.name}</span>
                              </label>
                            );
                          })}
                        </div>
                      ) : item.label_ids.length > 0 ? (
                        <div className="label-picker-list">
                          <LabelChips
                            labelIds={item.label_ids}
                            labelsById={labelsById}
                          />
                        </div>
                      ) : (
                        <span>{tr("Без меток", "No labels")}</span>
                      )}
                    </dd>
                  </>
                )}
              </dl>
            </section>
            <section
              className="issue-copy"
              aria-label={tr("Содержание задачи", "Task content")}
            >
              <TaskDescription
                value={item.description}
                writable={writable}
                context={richText}
                save={(description) => patch({ description })}
              />
              {parent && (
                <p>
                  {tr("Родительская задача", "Parent task")} ·{" "}
                  <TaskLink project={project} item={parent} />
                </p>
              )}
              {children.length > 0 && (
                <section>
                  <h2>
                    {tr("Подзадачи", "Subtasks")}{" "}
                    <small>{children.length}</small>
                  </h2>
                  <ul className="links">
                    {children.map((t) => (
                      <li key={t.id}>
                        <TaskLink project={project} item={t} />
                      </li>
                    ))}
                  </ul>
                </section>
              )}
              <Files path={path} writable={writable} />
              <Discussion
                taskId={id}
                project={project}
                path={path}
                people={context.people}
                tasks={context.tasks}
                columnsById={columnsById}
                count={item.comment_count}
              />
            </section>
            <div className="issue-settings">{extras?.(item)}</div>
            {writable && deleting && (
              <FormDialog
                title={tr("Удалить задачу {ref}?", "Delete task {ref}?", {
                  ref: item.reference,
                })}
                label={tr("Удалить задачу", "Delete task")}
                danger
                close={() => setDeleting(false)}
                done={() => removed(item.board_id)}
                submit={() => write("/api" + path, "DELETE")}
                cascade={{
                  code: "task_has_contents",
                  acknowledgement: tr(
                    "Удалить {ref} со всеми подзадачами, комментариями и вложениями без возможности восстановления.",
                    "Permanently delete {ref} along with all its subtasks, comments, and attachments.",
                    { ref: item.reference },
                  ),
                  submit: () =>
                    write("/api" + path + "?delete_contents=true", "DELETE"),
                }}
              >
                <p>
                  {tr(
                    "Задача «{title}» исчезнет у всех участников. Восстановить её будет невозможно.",
                    "Task “{title}” will disappear for all members. This cannot be undone.",
                    { title: item.title },
                  )}
                </p>
              </FormDialog>
            )}
          </article>
        );
      }}
    </Result>
  );
}
export function ProjectSearch({
  project,
  initialQuery = "",
}: {
  project: string;
  initialQuery?: string;
}) {
  const { locale, tr } = useTr();
  const data = useRead(project, (s) => projectData(project, s));
  const [text, setText] = useState(initialQuery),
    [who, setWho] = useState(""),
    [priorityFilter, setPriorityFilter] = useState<"" | TaskPriority>(""),
    [labelFilter, setLabelFilter] = useState(""),
    [status, setStatus] = useState(""),
    [col, setCol] = useState(""),
    [parent, setParent] = useState("");
  return (
    <>
      <h1>{tr("Поиск задач", "Search tasks")}</h1>
      <Result data={data}>
        {({ tasks, people, boards, labels }) => {
          const q = text.trim().toLocaleLowerCase();
          const found = tasks.filter(
            (t) =>
              matchesTask(t, q) &&
              (!who || (t.assignee_id ?? "none") === who) &&
              (!priorityFilter || t.priority === priorityFilter) &&
              (!labelFilter || t.label_ids.includes(labelFilter)) &&
              (!status || String(t.is_complete) === status) &&
              (!col || t.column_id === col) &&
              (!parent || (t.parent_id ?? "none") === parent),
          );
          return (
            <>
              <div className="filters">
                <SearchField
                  label={tr("Название или описание", "Title or description")}
                  placeholder={tr(
                    "Название, ключ или описание",
                    "Title, key, or description",
                  )}
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                />
                <Picker
                  label={tr("Исполнитель", "Assignee")}
                  searchable
                  value={who}
                  onChange={setWho}
                  options={filterPeople(people, tasks, locale)}
                />
                <Picker
                  label={tr("Приоритет", "Priority")}
                  value={priorityFilter}
                  onChange={(value) =>
                    setPriorityFilter(value as "" | TaskPriority)
                  }
                  options={[
                    { value: "", label: tr("Любой", "Any") },
                    ...PRIORITIES.map((option) => ({
                      value: option.value,
                      label: priorityLabel(option.value),
                    })),
                  ]}
                />
                {labels.length > 0 && (
                  <Picker
                    label={tr("Метка", "Label")}
                    searchable
                    value={labelFilter}
                    onChange={setLabelFilter}
                    options={[
                      { value: "", label: tr("Любая", "Any") },
                      ...labels.map((label) => ({
                        value: label.id,
                        label: label.name,
                      })),
                    ]}
                  />
                )}
                <Picker
                  label={tr("Завершённость", "Completion")}
                  value={status}
                  onChange={setStatus}
                  options={[
                    { value: "", label: tr("Все", "All") },
                    { value: "true", label: tr("Завершены", "Completed") },
                    { value: "false", label: tr("Открыты", "Open") },
                  ]}
                />
                <Picker
                  label={tr("Статус", "Status")}
                  value={col}
                  onChange={setCol}
                  options={[
                    { value: "", label: tr("Все", "All") },
                    ...boards.flatMap((b) =>
                      columnChoices(b.columns).map((o) => ({
                        ...o,
                        group: b.name,
                      })),
                    ),
                  ]}
                />
                <Picker
                  label={tr("Родитель", "Parent")}
                  searchable
                  value={parent}
                  onChange={setParent}
                  options={[
                    { value: "", label: tr("Все", "All") },
                    { value: "none", label: tr("Без родителя", "No parent") },
                    ...tasks.map(taskChoice),
                  ]}
                />
              </div>
              {found.length ? (
                <ul className="links">
                  {found.map((t) => (
                    <li key={t.id}>
                      <TaskLink project={project} item={t} />
                    </li>
                  ))}
                </ul>
              ) : (
                <Feedback kind="empty">
                  {tr(
                    "Задач по этим условиям нет.",
                    "No tasks match these filters.",
                  )}
                </Feedback>
              )}
            </>
          );
        }}
      </Result>
    </>
  );
}
