import { api } from "../../shared/http";
import {
  bool,
  count,
  list,
  object,
  str,
  nullable,
  timestamp,
} from "../../shared/decode";
import { priority, type TaskPriority } from "../../shared/labels";
const optionalString = (v: unknown) =>
  v === undefined || v === null ? null : str(v);
const optionalBool = (v: unknown) => (v === undefined ? false : bool(v));
const notice = object({
  id: str,
  kind: str,
  summary: str,
  actor_is_bot: optionalBool,
  created_at: timestamp,
  read_at: nullable(timestamp),
  space_id: nullable(str),
  project_id: nullable(str),
  details: object({
    task_id: optionalString,
    title: optionalString,
    task_key: optionalString,
    comment_id: optionalString,
    previous_due_at: (v) =>
      v === undefined ? undefined : v === null ? null : timestamp(v),
    due_at: (v) => (v == null ? null : timestamp(v)),
  }),
});
export function isDeadlineNotice(kind: string) {
  return (
    kind === "deadline_changed" ||
    kind === "deadline_approaching" ||
    kind === "task_overdue"
  );
}
export type Notice = ReturnType<typeof notice>;
const page = object({
  notifications: list(notice),
  unread_count: count,
  read_through: count,
  next_before: nullable(count),
});
export function inboxPage(
  unread: boolean,
  boundary: number | null,
  before: number | null,
  limit: number,
  signal?: AbortSignal,
) {
  const query = new URLSearchParams({
    limit: String(limit),
    unread_only: String(unread),
  });
  if (boundary !== null) query.set("read_through", String(boundary));
  if (before !== null) query.set("before", String(before));
  return api("/api/notifications?" + query, signal ? { signal } : {}).then(
    page,
  );
}
export const reminder = object({
  id: str,
  space_id: nullable(str),
  task_id: nullable(str),
  task_key: nullable(str),
  title: str,
  remind_at: timestamp,
  note: nullable(str),
});
export type Reminder = ReturnType<typeof reminder>;
export const reminders = (query: string, signal: AbortSignal) =>
  api("/api/task-reminders" + query, { signal })
    .then(object({ reminders: list(reminder) }))
    .then((r) => r.reminders);

export const deadlineTask = object({
  id: str,
  space_id: str,
  project_id: str,
  project_name: str,
  reference: str,
  title: str,
  due_at: timestamp,
  priority: str,
  assignee_id: nullable(str),
  status_name: str,
});
export type DeadlineTask = ReturnType<typeof deadlineTask>;
export type DeadlineTaskList = {
  tasks: DeadlineTask[];
  truncated: boolean;
};
export type DeadlineScope = "mine" | "all";
const deadlinePage = object({
  tasks: list(deadlineTask),
  truncated: optionalBool,
});
export const deadlineTasks = (
  scope: DeadlineScope,
  signal?: AbortSignal,
): Promise<DeadlineTaskList> =>
  api(
    "/api/task-deadlines?" + new URLSearchParams({ scope }),
    signal ? { signal } : {},
  ).then(deadlinePage);

export const myTask = object({
  id: str,
  reference: str,
  title: str,
  space_id: str,
  project_id: str,
  project_name: str,
  board_id: str,
  status_name: str,
  is_complete: bool,
  priority,
  due_at: nullable(timestamp),
  assignee_id: nullable(str),
});
export type MyTask = ReturnType<typeof myTask>;
export type MyTaskSort = "priority" | "due_at" | "updated_at";
export type MyTaskList = {
  tasks: MyTask[];
  has_more: boolean;
};
export type MyTasksQuery = {
  project?: string;
  priority?: TaskPriority | "";
  sort: MyTaskSort;
  offset?: number;
  limit?: number;
};
const myTaskPage = object({
  tasks: list(myTask),
  has_more: optionalBool,
});
export const myTasks = (
  filter: MyTasksQuery,
  signal?: AbortSignal,
): Promise<MyTaskList> => {
  const query = new URLSearchParams({ sort: filter.sort });
  if (filter.project) query.set("project", filter.project);
  if (filter.priority) query.set("priority", filter.priority);
  if (filter.offset) query.set("offset", String(filter.offset));
  if (filter.limit) query.set("limit", String(filter.limit));
  return api("/api/my-tasks?" + query, signal ? { signal } : {}).then(
    myTaskPage,
  );
};
