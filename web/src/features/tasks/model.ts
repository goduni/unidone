import { memberFields } from "../../shared/profile";
import {
  object,
  str,
  bool,
  num,
  count,
  nullable,
  timestamp,
  list,
} from "../../shared/decode";
import {
  priority,
  projectLabel,
  type ProjectLabel,
  type TaskPriority,
} from "../../shared/labels";
import { api, write } from "../../shared/http";
import { getLocale, tr, type Locale } from "../../shared/i18n";

export type { ProjectLabel, TaskPriority };

const taskFields = {
  comment_count: count,
  id: str,
  title: str,
  reference: str,
  number: num,
  board_id: str,
  column_id: str,
  position: count,
  priority,
  label_ids: list(str),
  parent_id: nullable(str),
  assignee_id: nullable(str),
  due_at: nullable(timestamp),
  is_complete: bool,
  is_blocked: bool,
};
export const taskDependency = object({
  id: str,
  reference: str,
  title: str,
  is_complete: bool,
});
export type TaskDependency = ReturnType<typeof taskDependency>;
export const taskDependencies = object({
  blocked_by: list(taskDependency),
  blocks: list(taskDependency),
});
export const task = object({ ...taskFields, description: nullable(str) });
export const taskDetail = object({
  ...taskFields,
  description: nullable(str),
  blocked_by: list(taskDependency),
  blocks: list(taskDependency),
});
export type TaskDetail = ReturnType<typeof taskDetail>;
export type TaskSummary = Omit<ReturnType<typeof task>, "description">;
export const boardTask = object({
  ...taskFields,
  child_count: count,
  cover_id: nullable(str),
  cover_name: nullable(str),
});
export type Task = ReturnType<typeof task>;

export type TaskPatch = Partial<
  Pick<
    Task,
    | "title"
    | "description"
    | "column_id"
    | "assignee_id"
    | "due_at"
    | "priority"
    | "label_ids"
  >
>;

export function patchTask(project: string, taskId: string, changes: TaskPatch) {
  return write("/api" + project + "/tasks/" + taskId, "PATCH", changes);
}

export async function addTaskDependency(
  project: string,
  blockedId: string,
  blockerId: string,
) {
  const response = await write(
    "/api" + project + "/tasks/" + blockedId + "/dependencies",
    "POST",
    { blocker_id: blockerId },
  );
  return taskDependencies(response);
}

export function removeTaskDependency(
  project: string,
  blockedId: string,
  blockerId: string,
) {
  return write(
    "/api" + project + "/tasks/" + blockedId + "/dependencies/" + blockerId,
    "DELETE",
  );
}

export function moveTask(
  project: string,
  taskId: string,
  columnId: string,
  position?: number,
) {
  return write("/api" + project + "/tasks/" + taskId, "PATCH", {
    column_id: columnId,
    ...(position !== undefined ? { position } : {}),
  });
}

export type BulkEditPayload = {
  task_ids: string[];
  column_id?: string;
  priority?: TaskPriority;
  assignee_id?: string | null;
  due_at?: string | null;
  label_ids?: string[];
  add_label_ids?: string[];
  remove_label_ids?: string[];
};

const bulkEditOutcome = object({ updated: count });

export async function bulkEditTasks(project: string, payload: BulkEditPayload) {
  const response = await write(
    "/api" + project + "/tasks/bulk",
    "POST",
    payload,
  );
  return bulkEditOutcome(response);
}

export const board = object({
  id: str,
  name: str,
  columns: list(
    object({ id: str, name: str, is_complete: bool, position: count }),
  ),
});
export type BoardInfo = ReturnType<typeof board>;
export const member = object(memberFields);

export function readTasks(path: string, signal: AbortSignal) {
  return api("/api" + path + "/tasks", { signal }).then(list(task));
}

export function readLabels(path: string, signal: AbortSignal) {
  return api("/api" + path + "/labels", { signal }).then(list(projectLabel));
}

export function matchesTask(task: Task, normalizedQuery: string) {
  return [task.reference, task.title, task.description ?? ""].some((value) =>
    value.toLocaleLowerCase().includes(normalizedQuery),
  );
}

export async function projectData(path: string, signal: AbortSignal) {
  const read = (suffix: string) => api("/api" + path + suffix, { signal });
  const [tasks, people, boards, labels] = await Promise.all([
    readTasks(path, signal),
    read("/members").then(list(member)),
    read("/boards").then(list(board)),
    readLabels(path, signal),
  ]);
  return {
    tasks: tasks.sort((a, b) => a.position - b.position || a.number - b.number),
    people,
    boards,
    labels,
  };
}
export type ProjectData = Awaited<ReturnType<typeof projectData>>;
export function assigneeLabel(
  id: string | null,
  person?: ReturnType<typeof member>,
  locale: Locale = getLocale(),
) {
  return id
    ? (person?.name ??
        tr("Бывший участник · {id}", "Former member · {id}", { id }, locale))
    : tr("Без исполнителя", "Unassigned", undefined, locale);
}
