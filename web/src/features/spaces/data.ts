import { api, write } from "../../shared/http";
import type { ColumnSpec } from "../../shared/column-templates";
import {
  list,
  nullable,
  bool,
  count,
  object,
  oneOf,
  str,
  timestamp,
} from "../../shared/decode";
export const spaceRole = oneOf("owner", "administrator", "member", "observer");
export const projectRole = oneOf("administrator", "member", "observer");
const space = object({
  id: str,
  name: str,
  role: spaceRole,
  avatar_url: nullable(str),
});
const project = object({
  id: str,
  key: str,
  name: str,
  role: projectRole,
  description: nullable(str),
  avatar_url: nullable(str),
  archived_at: nullable(timestamp),
});
const board = object({
  id: str,
  name: str,
  columns: list(
    object({ id: str, name: str, is_complete: bool, position: count }),
  ),
});
export type Board = ReturnType<typeof board>;
export type Space = ReturnType<typeof space>;
export const managesSpace = (space: Space) =>
  space.role === "owner" || space.role === "administrator";
export type Project = ReturnType<typeof project>;
export const spaces = async (signal: AbortSignal) =>
  list(space)(await api("/api/spaces", { signal }));
export const projectEntryPath = (spacePath: string, projectId: string) =>
  spacePath + "/projects/" + projectId + "?open=first";
export const projects = async (path: string, signal: AbortSignal) =>
  list(project)(await api("/api" + path + "/projects", { signal }));
export const projectContext = async (path: string, signal?: AbortSignal) =>
  project(await api("/api" + path, signal ? { signal } : {}));
export const boards = async (path: string, signal: AbortSignal) =>
  list(board)(await api("/api" + path + "/boards", { signal }));

export const getSpace = async (path: string, signal: AbortSignal) =>
  space(await api("/api" + path, { signal }));

// Preserve edit order for changes made to the same resource in this tab.
const settingsWrites = new Map<string, Promise<void>>();
function updateInOrder(path: string, update: () => Promise<void>) {
  const previous = settingsWrites.get(path) ?? Promise.resolve();
  const next = previous.catch(() => {}).then(update);
  settingsWrites.set(path, next);
  return next.finally(() => {
    if (settingsWrites.get(path) === next) settingsWrites.delete(path);
  });
}
export function setProjectField(
  path: string,
  field: "name" | "description" | "avatar_url",
  value: string,
) {
  return updateInOrder(path, async () => {
    await write("/api" + path, "PATCH", {
      [field]: value || null,
    });
  });
}
export function uploadAvatar(path: string, body: Blob) {
  return updateInOrder(path, async () => {
    await api("/api" + path + "/avatar", {
      method: "PUT",
      headers: { "Content-Type": "image/png" },
      body,
    });
  });
}
export async function createBoard(
  projectPath: string,
  name: string,
  columns: readonly ColumnSpec[] = [],
) {
  const body = columns.length > 0 ? { name, columns } : { name };
  const response = await write("/api" + projectPath + "/boards", "POST", body);
  return object({ id: str })(response).id;
}
export async function addColumn(
  boardPath: string,
  name: string,
  isComplete = false,
) {
  const body = isComplete ? { name, is_complete: true } : { name };
  const response = await write("/api" + boardPath + "/columns", "POST", body);
  return object({ id: str })(response).id;
}
export function setColumn(
  boardPath: string,
  id: string,
  change: { name: string } | { is_complete: boolean },
) {
  const path = boardPath + "/columns/" + id;
  return updateInOrder(path, async () => {
    await write("/api" + path, "PATCH", change);
  });
}
export function moveColumn(boardPath: string, id: string, position: number) {
  const path = boardPath + "/columns/" + id;
  return updateInOrder(path, async () => {
    await write("/api" + path + "/position", "PUT", { position });
  });
}
