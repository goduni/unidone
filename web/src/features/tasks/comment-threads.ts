import { api, ApiError } from "../../shared/http";
import { tr } from "../../shared/i18n";
import {
  list,
  str,
  object,
  nullable,
  timestamp,
  bool,
  count,
} from "../../shared/decode";
import { attachment } from "./files";
const permission = object({ allowed: bool });
const optionalBool = (v: unknown) => (v === undefined ? false : bool(v));
export const reaction = object({
  emoji: str,
  count,
  reacted: bool,
  user_ids: list(str),
});
export type CommentReaction = ReturnType<typeof reaction>;
export const comment = object({
  id: str,
  body: nullable(str),
  mention_ids: list(str),
  author: object({ user_id: str, name: str, login: str, is_bot: optionalBool }),
  created_at: timestamp,
  edited_at: nullable(timestamp),
  reply_to_id: nullable(str),
  attachments: list(attachment),
  reactions: list(reaction),
  permissions: object({ update: permission, delete: permission }),
});
export type Comment = ReturnType<typeof comment>;
const page = object({
  comments: list(comment),
  next_cursor: nullable(str),
  permissions: object({ create: permission }),
});
function commentPage(path: string, cursor: string | null, signal: AbortSignal) {
  const query = new URLSearchParams({ limit: "20" });
  if (cursor) query.set("cursor", cursor);
  return api("/api" + path + "/comments?" + query, { signal }).then(page);
}

export async function parentComment(
  path: string,
  id: string,
  signal: AbortSignal,
) {
  try {
    const item = comment(
      await api("/api" + path + "/comments/" + encodeURIComponent(id), {
        signal,
      }),
    );
    if (item.id !== id)
      throw Error(
        tr(
          "Не удалось прочитать исходный комментарий.",
          "Could not read the parent comment.",
        ),
      );
    return item;
  } catch (error) {
    if (
      error instanceof ApiError &&
      error.status === 404 &&
      error.code === "comment_unavailable"
    )
      return null;
    throw error;
  }
}
// Cursor and boundary refer only to timeline rows. Ancestors can sit far outside that window.
export async function threadPage(
  path: string,
  cursor: string | null,
  signal: AbortSignal,
  through?: Comment,
) {
  const items = new Map<string, Comment>();
  let batch = await commentPage(path, cursor, signal);
  for (;;) {
    for (const item of batch.comments) items.set(item.id, item);
    const last = batch.comments.at(-1);
    if (
      !through ||
      !last ||
      !batch.next_cursor ||
      items.has(through.id) ||
      Date.parse(last.created_at) < Date.parse(through.created_at)
    )
      break;
    batch = await commentPage(path, batch.next_cursor, signal);
  }
  return {
    ...batch,
    comments: [...items.values()],
    boundary: batch.comments.at(-1),
  };
}

export function compareTimestamps(
  aTime: string,
  aId: string,
  bTime: string,
  bId: string,
) {
  const millis = (Date.parse(aTime) || 0) - (Date.parse(bTime) || 0);
  if (millis) return millis;
  // PostgreSQL timestamps retain fractional seconds beyond JavaScript's milliseconds.
  const fraction = (value: string) =>
    (value.match(/\.(\d+)/)?.[1] ?? "").padEnd(9, "0");
  return (
    fraction(aTime).localeCompare(fraction(bTime)) || aId.localeCompare(bId)
  );
}

function compareComments(a: Comment, b: Comment) {
  return compareTimestamps(a.created_at, a.id, b.created_at, b.id);
}
// A missing parent has its own list entry while that specific comment loads.
export type Branch = { id: string; item: Comment | null; replies: Branch[] };
export function buildThreads(comments: Comment[]) {
  const nodes = new Map<string, Branch>();
  for (const item of comments)
    nodes.set(item.id, { id: item.id, item, replies: [] });
  const roots: Branch[] = [];
  for (const item of comments.toSorted(compareComments)) {
    const child = nodes.get(item.id)!;
    if (!item.reply_to_id) {
      roots.push(child);
      continue;
    }
    let parent = nodes.get(item.reply_to_id);
    if (!parent) {
      parent = { id: item.reply_to_id, item: null, replies: [] };
      nodes.set(parent.id, parent);
      roots.push(parent);
    }
    parent.replies.push(child);
  }
  return roots;
}
