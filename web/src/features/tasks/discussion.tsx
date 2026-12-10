import { CommentDraft, useCommentDraft } from "./comment-draft";
import { Button, Feedback, Icon, IconButton } from "../../shared/ui";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { api, problem, write } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { ActionForm } from "../../shared/forms";
import { Result, useRead } from "../../shared/read";
import { useLiveEvents } from "../../shared/events";
import { object, count as decodeCount } from "../../shared/decode";
import {
  comment,
  type Comment,
  type CommentReaction,
  type Branch,
  compareTimestamps,
  parentComment,
  buildThreads,
  threadPage,
} from "./comment-threads";
import { AttachmentItem, upload } from "./files";
import { DraftAttachment } from "../../shared/draft-attachment";
import { MentionInput } from "./mention-input";
import { CommentReactions } from "./reactions";
import {
  ActorByline,
  ActivityRow,
  useTaskActivity,
  type TaskActivity,
} from "./activity";
import {
  TaskRichText,
  type RichTextContext,
  type TaskRefTarget,
} from "./rich-text";
import { useCheckboxToggle } from "./use-checkbox-toggle";
import type { ProjectData } from "./model";
type Change =
  | { type: "create" | "edit"; item: Comment }
  | { type: "react"; id: string; reactions: CommentReaction[] }
  | { type: "delete"; id: string };
type Context = {
  drafts: Map<string, CommentDraft>;
  path: string;
  project: string;
  people: ProjectData["people"];
  richText: RichTextContext;
  changed: (event: Change) => void;
};

function Composer({
  path,
  people,
  richText,
  changed,
  drafts,
  reply,
  edit,
  preview,
  close,
}: Context & {
  reply?: Comment;
  edit?: Comment;
  preview?: ReactNode;
  close?: () => void;
}) {
  const { tr } = useTr();
  const [draft, { text: draftText, files, remove, busy, error }] =
    useCommentDraft(
      drafts,
      edit ? "edit:" + edit.id : reply ? "reply:" + reply.id : "new",
    );
  const body = draftText ?? edit?.body ?? "";
  const dragDepth = useRef(0);
  const [draggingFiles, setDraggingFiles] = useState(false);
  const dirty =
    body !== (edit?.body ?? "") || files.length > 0 || remove.length > 0;
  const canSubmit =
    dirty &&
    (Boolean(body.trim()) ||
      files.length > 0 ||
      Boolean(edit?.attachments.some((f) => !remove.includes(f.id))));
  function addFiles(incoming: File[]) {
    if (draft.read().busy) return;
    draft.change({
      files: [
        ...draft.read().files,
        ...incoming.map((file) => ({ key: draft.nextFile++, file })),
      ],
    });
  }
  return (
    <div
      className={"comment-composer" + (edit ? " own-comment" : "")}
      inert={busy}
      data-dirty={dirty || undefined}
      data-drop-target={draggingFiles || undefined}
      onDragEnter={(e) => {
        if (!e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        dragDepth.current++;
        setDraggingFiles(true);
      }}
      onDragLeave={() => {
        dragDepth.current = Math.max(0, dragDepth.current - 1);
        if (!dragDepth.current) setDraggingFiles(false);
      }}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes("Files")) {
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
        }
      }}
      onDrop={(e) => {
        dragDepth.current = 0;
        setDraggingFiles(false);
        if (e.dataTransfer.files.length) {
          e.preventDefault();
          addFiles(Array.from(e.dataTransfer.files));
        }
      }}
    >
      {reply && (
        <div className="reply-target">
          {tr("Ответ для @{login}", "Replying to @{login}", {
            login: reply.author.login,
          })}
          <IconButton
            label={tr("Отменить ответ", "Cancel reply")}
            icon="close"
            disabled={busy}
            onClick={close}
          />
        </div>
      )}
      <ActionForm
        className="composer-form"
        label={
          edit
            ? tr("Сохранить комментарий", "Save comment")
            : tr("Опубликовать", "Post")
        }
        icon="send"
        canSubmit={canSubmit && !busy}
        submit={async () => {
          if (draft.read().busy) return;
          draft.change({ busy: true, error: "" });
          try {
            const ids: string[] = [];
            for (const { key, file } of files) {
              let id = draft.uploaded.get(key);
              if (!id) {
                id = await upload(path, file, "comment");
                draft.uploaded.set(key, id);
              }
              ids.push(id);
            }
            const url = "/api" + path + "/comments";
            const text = body.trim() ? body : null;
            const item = comment(
              edit
                ? await write(url + "/" + edit.id, "PATCH", {
                    ...(edit.body !== text ? { body: text } : {}),
                    add_upload_ids: ids,
                    remove_attachment_ids: remove,
                  })
                : await write(url, "POST", {
                    body: text,
                    reply_to_id: reply?.id ?? null,
                    upload_ids: ids,
                  }),
            );
            changed({ type: edit ? "edit" : "create", item });
            draft.reset();
          } catch (cause) {
            draft.change({ busy: false, error: problem(cause) });
          }
        }}
      >
        <MentionInput
          savedPreview={!dirty && preview}
          renderDraftPreview={(text) => (
            <TaskRichText text={text} context={richText} />
          )}
          label={
            edit
              ? tr("Текст своего комментария", "Your comment text")
              : reply
                ? tr("Текст ответа", "Reply text")
                : tr("Текст комментария", "Comment text")
          }
          placeholder={
            edit
              ? tr("Добавить текст…", "Add text…")
              : tr("Комментарий…   @ для упоминания", "Comment…   @ to mention")
          }
          value={body}
          change={(text) => draft.change({ text })}
          people={people}
          addFiles={addFiles}
          focusOnMount={Boolean(reply)}
        />
        {edit?.attachments
          .filter((f) => !remove.includes(f.id))
          .map((f) => (
            <AttachmentItem key={f.id} path={path} file={f}>
              <IconButton
                icon="close"
                label={tr("Убрать файл {name}", "Remove file {name}", {
                  name: f.file_name,
                })}
                onClick={() => draft.change({ remove: [...remove, f.id] })}
              />
            </AttachmentItem>
          ))}
        {files.length > 0 && (
          <ul
            className="queued-files"
            aria-label={tr("Прикреплённые файлы", "Attached files")}
          >
            {files.map(({ key, file }) => (
              <li key={key}>
                <DraftAttachment
                  file={file}
                  remove={() => {
                    draft.uploaded.delete(key);
                    draft.change({
                      files: files.filter((item) => item.key !== key),
                    });
                  }}
                />
              </li>
            ))}
          </ul>
        )}
        <div className="composer-tools">
          <label
            className="file-picker"
            title={tr("Прикрепить фото или файл", "Attach photo or file")}
          >
            <Icon name="clip" size={16} />
            <span>
              {draggingFiles
                ? tr("Отпустите файл", "Drop file")
                : tr("Прикрепить", "Attach")}
            </span>
            <input
              aria-label={tr("Файлы комментария", "Comment files")}
              type="file"
              multiple
              onChange={(e) => {
                addFiles(Array.from(e.currentTarget.files ?? []));
                e.currentTarget.value = "";
              }}
            />
          </label>
          {edit && dirty && (
            <Button variant="quiet" onClick={() => draft.reset()}>
              {tr("Отменить", "Cancel")}
            </Button>
          )}
        </div>
      </ActionForm>
      {error && <Feedback kind="error">{error}</Feedback>}
    </div>
  );
}

function CommentRow({
  item,
  canReply,
  ...context
}: Context & {
  item: Comment;
  canReply: boolean;
}) {
  const { tr, intl } = useTr();
  const [replyDraft, { open: reply }] = useCommentDraft(
    context.drafts,
    "reply:" + item.id,
  );
  const c = item;
  const createdAtText = new Date(c.created_at).toLocaleString(intl);
  const checkbox = useCheckboxToggle(c.body ?? "", async (next) => {
    const updated = comment(
      await write("/api" + context.path + "/comments/" + c.id, "PATCH", {
        body: next,
        add_upload_ids: [],
        remove_attachment_ids: [],
      }),
    );
    context.changed({ type: "edit", item: updated });
  });
  const body = c.body ? (
    <TaskRichText
      text={checkbox.text}
      context={context.richText}
      mentionIds={c.mention_ids}
      onToggleCheckbox={
        c.permissions.update.allowed ? checkbox.toggle : undefined
      }
    />
  ) : null;
  return (
    <article className="comment" tabIndex={-1} id={"comment-" + c.id}>
      <div className="byline">
        <ActorByline
          actor={c.author}
          project={context.project}
          people={context.people}
        />
        <span>@{c.author.login}</span>
        <time dateTime={c.created_at}>{createdAtText}</time>
        {c.edited_at && <small>{tr("изменён", "edited")}</small>}
      </div>
      {c.permissions.update.allowed ? (
        <Composer {...context} edit={c} preview={body} />
      ) : (
        <>
          {c.body && <div className="prose">{body}</div>}
          {c.attachments.map((f) => (
            <AttachmentItem key={f.id} path={context.path} file={f} />
          ))}
        </>
      )}
      {checkbox.error && <Feedback kind="error">{checkbox.error}</Feedback>}
      <CommentReactions
        path={context.path}
        commentId={c.id}
        reactions={c.reactions}
        people={context.people}
        canReact={canReply}
        onUpdated={(reactions) =>
          context.changed({ type: "react", id: c.id, reactions })
        }
      />
      <div className="actions">
        {canReply && !reply && (
          <Button
            variant="quiet"
            onClick={() => replyDraft.change({ open: true })}
          >
            {tr("Ответить", "Reply")}
          </Button>
        )}
        {c.permissions.delete.allowed && (
          <ActionForm
            variant="danger"
            icon="trash"
            label={tr(
              "Удалить комментарий @{login} от {date}",
              "Delete comment by @{login} from {date}",
              { login: c.author.login, date: createdAtText },
            )}
            submit={() =>
              write("/api" + context.path + "/comments/" + c.id, "DELETE")
            }
            committed={() => context.changed({ type: "delete", id: c.id })}
          />
        )}
      </div>
      {reply && canReply && (
        <Composer {...context} reply={c} close={() => replyDraft.reset()} />
      )}
    </article>
  );
}
type DiscussionProps = {
  path: string;
  project: string;
  people: ProjectData["people"];
  count: number;
  taskId?: string | undefined;
  tasks?: TaskRefTarget[] | undefined;
  columnsById?: ReadonlyMap<string, string> | undefined;
};
type FoundParent = (id: string, item: Comment | null) => void;
function MissingParent({
  id,
  path,
  found,
}: {
  id: string;
  path: string;
  found: FoundParent;
}) {
  const { tr } = useTr();
  const data = useRead(path + id, (signal) => parentComment(path, id, signal));
  const state = data.state;
  useEffect(() => {
    if (state.status === "ready") found(id, state.value);
  }, [id, found, state]);
  if (state.status === "error")
    return (
      <Feedback
        kind="error"
        action={
          <Button onClick={data.reload}>
            {tr("Повторить загрузку", "Retry")}
          </Button>
        }
      >
        {tr(
          "Исходный комментарий не загрузился.",
          "Could not load the parent comment.",
        )}{" "}
        {problem(state.error)}
      </Feedback>
    );
  return (
    <output className="pending-parent">
      {tr("Загружаем исходный комментарий…", "Loading parent comment…")}
    </output>
  );
}
function ThreadBranch({
  branch,
  parent,
  found,
  canReply,
  ...context
}: Context & {
  branch: Branch;
  parent?: Comment | null | undefined;
  canReply: boolean;
  found: FoundParent;
}) {
  const { tr } = useTr();
  const { id, item, replies } = branch;
  return (
    <li>
      {parent && (
        <a className="reply-ancestor" href={"#comment-" + parent.id}>
          <Icon name="branch" size={13} />
          {tr("Ответ для @{login}", "Reply to @{login}", {
            login: parent.author.login,
          })}
        </a>
      )}
      {item ? (
        <CommentRow {...context} item={item} canReply={canReply} />
      ) : (
        <MissingParent path={context.path} id={id} found={found} />
      )}
      {replies.length > 0 && (
        <ThreadList
          {...context}
          parent={item}
          canReply={canReply}
          found={found}
          threads={replies}
        />
      )}
    </li>
  );
}

function ThreadList({
  threads,
  parent,
  found,
  canReply,
  ...context
}: Context & {
  threads: Branch[];
  parent?: Comment | null | undefined;
  canReply: boolean;
  found: FoundParent;
}) {
  return (
    <ol className="comment-threads">
      {threads.map((branch) => (
        <ThreadBranch
          key={branch.id}
          {...context}
          branch={branch}
          parent={parent}
          canReply={canReply}
          found={found}
        />
      ))}
    </ol>
  );
}
function branchTimestamp(branch: Branch): string {
  if (branch.item) return branch.item.created_at;
  for (const child of branch.replies) {
    const stamp = branchTimestamp(child);
    if (stamp) return stamp;
  }
  return "";
}

type MixedItem =
  | { kind: "thread"; key: string; id: string; at: string; branch: Branch }
  | {
      kind: "activity";
      key: string;
      id: string;
      at: string;
      entry: TaskActivity;
    };

function mergeTimeline(
  threads: Branch[],
  activities: TaskActivity[],
): MixedItem[] {
  const mixed: MixedItem[] = [
    ...threads.map((branch) => ({
      kind: "thread" as const,
      key: "c:" + branch.id,
      id: branch.id,
      at: branchTimestamp(branch),
      branch,
    })),
    ...activities.map((entry) => ({
      kind: "activity" as const,
      key: "a:" + entry.id,
      id: entry.id,
      at: entry.created_at,
      entry,
    })),
  ];
  return mixed.toSorted((a, b) => compareTimestamps(a.at, a.id, b.at, b.id));
}

function Timeline({
  path,
  project,
  people,
  taskId,
  tasks = [],
  columnsById,
  count,
  first,
  target,
}: DiscussionProps & {
  target: string | null;
  first: Awaited<ReturnType<typeof threadPage>>;
}) {
  const { tr } = useTr();
  const [timeline, setTimeline] = useState(first);
  const [mode, setMode] = useState<"comments" | "all">("comments");
  const [drafts] = useState(() => new Map<string, CommentDraft>());
  const [total, setTotal] = useState(count);
  const activity = useTaskActivity(path);
  const [refreshError, setRefreshError] = useState<{
    message: string;
    older: boolean;
  } | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const request = useRef<AbortController | null>(null);
  const visibleOldest = useRef(timeline.boundary);
  useLayoutEffect(() => {
    visibleOldest.current = timeline.boundary;
  }, [timeline.boundary]);
  const active = useRef(true);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
      request.current?.abort();
    };
  }, []);
  async function load(older = false) {
    request.current?.abort();
    const controller = new AbortController();
    request.current = controller;
    const { signal } = controller;
    setRefreshError(null);
    setRefreshing(true);
    try {
      const [head, task] = await Promise.all([
        threadPage(
          path,
          older ? timeline.next_cursor : null,
          signal,
          older ? undefined : visibleOldest.current,
        ).then((page) =>
          older ? page : includeTarget(page, path, target, signal),
        ),
        api("/api" + path, { signal }).then(
          object({ comment_count: decodeCount }),
        ),
      ]);
      if (!signal.aborted) {
        setTimeline((current) => {
          if (!older) return head;
          const items = new Map(
            current.comments.map((item) => [item.id, item]),
          );
          for (const item of head.comments) items.set(item.id, item);
          return { ...head, comments: [...items.values()] };
        });
        setTotal(task.comment_count);
      }
    } catch (error) {
      if (!signal.aborted) setRefreshError({ message: problem(error), older });
    } finally {
      if (!signal.aborted) {
        request.current = null;
        setRefreshing(false);
      }
    }
  }
  const resolvedTaskId = taskId ?? path.split("/tasks/")[1];
  useLiveEvents(
    (event) =>
      event.scope === "task" &&
      (!event.task_id || event.task_id === resolvedTaskId),
    () => {
      void load();
      if (mode === "all") void activity.load(false);
    },
  );
  const [previousCount, setPreviousCount] = useState(count);
  if (previousCount !== count) {
    setPreviousCount(count);
    setTotal(count);
  }
  function changed(event: Change) {
    if (!active.current) return;
    if (event.type === "delete") {
      drafts.delete("reply:" + event.id);
      drafts.delete("edit:" + event.id);
    }
    setTimeline((current) => {
      const comments =
        event.type === "delete"
          ? current.comments
              .filter((c) => c.id !== event.id)
              .map((c) =>
                c.reply_to_id === event.id ? { ...c, reply_to_id: null } : c,
              )
          : event.type === "react"
            ? current.comments.map((c) =>
                c.id === event.id ? { ...c, reactions: event.reactions } : c,
              )
            : event.type === "edit"
              ? current.comments.map((c) =>
                  c.id === event.item.id ? event.item : c,
                )
              : [event.item, ...current.comments];
      return { ...current, comments };
    });
    if (event.type === "create" || event.type === "delete")
      setTotal((n) => n + (event.type === "create" ? 1 : -1));
    if (event.type !== "react") void load();
  }
  const found = useCallback<FoundParent>((id, item) => {
    setTimeline((current) => {
      if (
        current.comments.some((c) => c.id === id) ||
        !current.comments.some((c) => c.reply_to_id === id)
      )
        return current;
      const comments = item
        ? [...current.comments, item]
        : current.comments.map((c) =>
            c.reply_to_id === id ? { ...c, reply_to_id: null } : c,
          );
      return { ...current, comments };
    });
  }, []);
  const context: Context = {
    path,
    project,
    people,
    richText: { project, people, tasks, columnsById },
    changed,
    drafts,
  };
  const threads = buildThreads(timeline.comments);
  const mixed = mode === "all" ? mergeTimeline(threads, activity.items) : null;
  return (
    <>
      <div className="discussion-header">
        <h2>
          {tr("Обсуждение", "Discussion")} <small>{total}</small>
        </h2>
        <fieldset
          className="discussion-mode"
          aria-label={tr("Режим ленты", "Feed view")}
        >
          <button
            type="button"
            aria-pressed={mode === "comments"}
            onClick={() => setMode("comments")}
          >
            {tr("Комментарии", "Comments")}
          </button>
          <button
            type="button"
            aria-pressed={mode === "all"}
            onClick={() => {
              setMode("all");
              void activity.load(false);
            }}
          >
            {tr("Вся активность", "All activity")}
          </button>
        </fieldset>
      </div>
      {timeline.next_cursor && (
        <Button
          disabled={refreshing}
          variant="quiet"
          onClick={() => void load(true)}
        >
          {tr("Показать более ранние комментарии", "Show earlier comments")}
        </Button>
      )}
      {mode === "all" && activity.nextCursor && (
        <Button
          disabled={activity.loading}
          variant="quiet"
          onClick={() => void activity.load(true)}
        >
          {tr("Показать более раннюю историю", "Show earlier activity")}
        </Button>
      )}
      {refreshError && (
        <div role="alert">
          {refreshError.message}{" "}
          <Button onClick={() => void load(refreshError.older)}>
            {tr("Повторить загрузку", "Retry")}
          </Button>
        </div>
      )}
      {mode === "all" && activity.error && (
        <Feedback
          kind="error"
          action={
            <Button onClick={() => void activity.load(activity.error!.older)}>
              {tr("Повторить загрузку", "Retry")}
            </Button>
          }
        >
          {tr(
            "История изменений не загрузилась.",
            "Could not load activity history.",
          )}{" "}
          {activity.error.message}
        </Feedback>
      )}
      {mode === "comments" ? (
        <>
          {!threads.length && !timeline.permissions.create.allowed && (
            <p>{tr("Комментариев пока нет.", "No comments yet.")}</p>
          )}
          {threads.length > 0 && (
            <ThreadList
              {...context}
              threads={threads}
              found={found}
              canReply={timeline.permissions.create.allowed}
            />
          )}
        </>
      ) : activity.loading && !activity.loaded ? (
        <output className="pending-parent">
          {tr("Загружаем историю изменений…", "Loading activity history…")}
        </output>
      ) : mixed && mixed.length > 0 ? (
        <ol className="comment-threads">
          {mixed.map((entry) =>
            entry.kind === "activity" ? (
              <li key={entry.key} className="activity-item">
                <ActivityRow
                  entry={entry.entry}
                  project={project}
                  people={people}
                />
              </li>
            ) : (
              <ThreadBranch
                key={entry.key}
                {...context}
                branch={entry.branch}
                canReply={timeline.permissions.create.allowed}
                found={found}
              />
            ),
          )}
        </ol>
      ) : (
        activity.loaded && (
          <p>
            {tr(
              "Событий и комментариев пока нет.",
              "No activity or comments yet.",
            )}
          </p>
        )
      )}
      {timeline.permissions.create.allowed && <Composer {...context} />}
    </>
  );
}
export function Discussion(props: DiscussionProps) {
  const { tr } = useTr();
  const target = new URLSearchParams(location.search).get("comment");
  const data = useRead(props.path + "?" + (target ?? ""), async (signal) => {
    const page = await threadPage(props.path, null, signal);
    return includeTarget(page, props.path, target, signal);
  });
  useEffect(() => {
    if (!target || data.state.status !== "ready") return;
    const node = document.getElementById("comment-" + target);
    node?.focus({ preventScroll: true });
    node?.scrollIntoView({ block: "center" });
  }, [target, data.state]);
  return (
    <section className="discussion">
      <Result data={data}>
        {(first) => (
          <>
            {target && !first.comments.some((item) => item.id === target) && (
              <Feedback kind="empty">
                {tr(
                  "Комментарий больше недоступен.",
                  "This comment is no longer available.",
                )}
              </Feedback>
            )}
            <Timeline {...props} first={first} target={target} />
          </>
        )}
      </Result>
    </section>
  );
}

async function includeTarget(
  page: Awaited<ReturnType<typeof threadPage>>,
  path: string,
  target: string | null,
  signal: AbortSignal,
) {
  if (target) {
    const known = new Map(page.comments.map((item) => [item.id, item]));
    let id: string | null = target;
    const visited = new Set<string>();
    while (id && !visited.has(id)) {
      visited.add(id);
      const item: Comment | null =
        known.get(id) ?? (await parentComment(path, id, signal));
      if (!item) break;
      known.set(item.id, item);
      id = item.reply_to_id;
    }
    page.comments = [...known.values()];
  }
  return page;
}
