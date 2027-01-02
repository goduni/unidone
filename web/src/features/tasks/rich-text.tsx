import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api } from "../../shared/http";
import { tr as translate, useTr } from "../../shared/i18n";
import { bool, list, object, str } from "../../shared/decode";
import { Markdown } from "../../shared/markdown";
import { projectMemberPath } from "../../shared/profile";
import { PersonMention, StatusMark } from "../../shared/ui";
import type { ProjectMeta, Task } from "./model";

export type TaskRefTarget = Pick<
  Task,
  "id" | "reference" | "title" | "column_id" | "is_complete"
>;

export type RichTextContext = {
  project: string;
  people: ProjectMeta["people"];
  tasks: TaskRefTarget[];
  columnsById?: ReadonlyMap<string, string> | undefined;
};

type ResolvedSpaceTask = {
  id: string;
  project_id: string;
  reference: string;
  title: string;
  status_name: string;
  is_complete: boolean;
};

type LookupResult =
  | { status: "found"; task: ResolvedSpaceTask }
  | { status: "missing" }
  | { status: "error"; message: string };

const referenceHit = object({
  id: str,
  project_id: str,
  reference: str,
  title: str,
  status_name: str,
  is_complete: bool,
});

const CACHE_TTL_MS = 30_000;
const CACHE_MAX_SIZE = 200;
const BATCH_SIZE = 50;
const MAX_TASK_NUMBER = 18446744073709551615n;
const resolvedCache = new Map<
  string,
  { value: ResolvedSpaceTask | null; expiresAt: number }
>();
const inFlight = new Map<string, Promise<LookupResult>>();
const pendingBatches = new Map<
  string,
  Map<string, (result: LookupResult) => void>
>();

function spacePathFromProject(project: string) {
  const index = project.indexOf("/projects/");
  return index > 0 ? project.slice(0, index) : null;
}

function isValidTaskReference(reference: string) {
  const dash = reference.lastIndexOf("-");
  if (dash <= 0) return false;
  const digits = reference.slice(dash + 1);
  if (digits.length > 20) return false;
  try {
    const num = BigInt(digits);
    return num > 0n && num <= MAX_TASK_NUMBER;
  } catch {
    return false;
  }
}

function storeCached(key: string, value: ResolvedSpaceTask | null) {
  if (resolvedCache.size >= CACHE_MAX_SIZE) {
    const oldest = resolvedCache.keys().next().value;
    if (oldest !== undefined) resolvedCache.delete(oldest);
  }
  resolvedCache.set(key, { value, expiresAt: Date.now() + CACHE_TTL_MS });
}

async function flushSpaceBatch(spacePath: string) {
  const batch = pendingBatches.get(spacePath);
  if (!batch) return;
  pendingBatches.delete(spacePath);
  const queued = [...batch.entries()];
  for (let start = 0; start < queued.length; start += BATCH_SIZE) {
    const chunk = queued.slice(start, start + BATCH_SIZE);
    const keys = chunk.map(([ref]) => ref).join(",");
    const query = new URLSearchParams({ keys });
    try {
      const raw = await api("/api" + spacePath + "/task-references?" + query);
      const hits = list(referenceHit)(raw);
      const foundByRef = new Map(
        hits.map((hit) => [hit.reference.toUpperCase(), hit]),
      );
      for (const [ref, resolve] of chunk) {
        const cacheKey = spacePath + "::" + ref;
        inFlight.delete(cacheKey);
        const found = foundByRef.get(ref.toUpperCase()) ?? null;
        storeCached(cacheKey, found);
        resolve(
          found ? { status: "found", task: found } : { status: "missing" },
        );
      }
    } catch (cause) {
      const message =
        cause instanceof Error
          ? cause.message
          : translate("Не удалось загрузить задачу.", "Could not load task.");
      for (const [ref, resolve] of chunk) {
        inFlight.delete(spacePath + "::" + ref);
        resolve({ status: "error", message });
      }
    }
  }
}

function lookupSpaceTask(
  spacePath: string,
  reference: string,
): Promise<LookupResult> {
  const cacheKey = spacePath + "::" + reference;
  const cached = resolvedCache.get(cacheKey);
  if (cached && cached.expiresAt > Date.now()) {
    return Promise.resolve(
      cached.value
        ? { status: "found", task: cached.value }
        : { status: "missing" },
    );
  }
  if (cached) resolvedCache.delete(cacheKey);

  let pending = inFlight.get(cacheKey);
  if (!pending) {
    pending = new Promise<LookupResult>((resolve) => {
      let batch = pendingBatches.get(spacePath);
      if (!batch) {
        batch = new Map();
        pendingBatches.set(spacePath, batch);
        queueMicrotask(() => {
          void flushSpaceBatch(spacePath);
        });
      }
      batch.set(reference, resolve);
    });
    inFlight.set(cacheKey, pending);
  }
  return pending;
}

function TaskKeyChip({
  href,
  reference,
  title,
  statusName,
  isComplete,
}: {
  href: string;
  reference: string;
  title: string;
  statusName?: string | undefined;
  isComplete: boolean;
}) {
  const tooltip = statusName
    ? `${reference} · ${title} (${statusName})`
    : `${reference} · ${title}`;
  return (
    <a
      className="task-key-chip"
      data-complete={isComplete || undefined}
      href={href}
      title={tooltip}
      onClick={(e) => e.stopPropagation()}
    >
      <StatusMark done={isComplete} index={isComplete ? 1 : 0} />
      <span className="task-key">{reference}</span>
      <span className="task-key-title">{title}</span>
      {statusName && <span className="task-key-status">{statusName}</span>}
    </a>
  );
}

function CrossProjectTaskChip({
  spacePath,
  reference,
}: {
  spacePath: string;
  reference: string;
}) {
  const { tr } = useTr();
  const [state, setState] = useState<LookupResult | null>(null);
  useEffect(() => {
    let active = true;
    void lookupSpaceTask(spacePath, reference).then((found) => {
      if (active) setState(found);
    });
    return () => {
      active = false;
    };
  }, [spacePath, reference]);

  if (state?.status === "found") {
    const resolved = state.task;
    return (
      <TaskKeyChip
        href={
          spacePath +
          "/projects/" +
          resolved.project_id +
          "/tasks/" +
          resolved.id
        }
        reference={resolved.reference}
        title={resolved.title}
        statusName={resolved.status_name}
        isComplete={resolved.is_complete}
      />
    );
  }
  if (state?.status === "error") {
    return (
      <span
        className="task-key-unresolved"
        title={tr(
          "Не удалось загрузить {ref}: {message}",
          "Could not load {ref}: {message}",
          { ref: reference, message: state.message },
        )}
      >
        {reference}
      </span>
    );
  }
  return <>{reference}</>;
}

const TOKEN_RE =
  /(?<![a-zA-Z0-9_.@-])@([a-zA-Z0-9_.-]+)|(?<![a-zA-Z0-9_.@-])([A-Z][A-Z0-9]{0,31}-[1-9]\d*)(?![a-zA-Z0-9_-])/g;

export function TaskRichText({
  text,
  context,
  mentionIds,
  onToggleCheckbox,
  className,
}: {
  text: string;
  context: RichTextContext;
  mentionIds?: string[] | undefined;
  onToggleCheckbox?: ((index: number) => void) | undefined;
  className?: string | undefined;
}) {
  const { project, people, tasks, columnsById } = context;
  const { byLogin, allRecipientsKnown, tasksByRef, spacePath } = useMemo(() => {
    const mentioned = mentionIds ? new Set(mentionIds) : null;
    const loginMap = new Map(
      people
        .filter((person) =>
          mentioned ? mentioned.has(person.user_id) : person.is_active,
        )
        .map((person) => [person.login.toLowerCase(), person]),
    );
    const refMap = new Map(tasks.map((entry) => [entry.reference, entry]));
    return {
      byLogin: loginMap,
      allRecipientsKnown: mentioned ? mentioned.size === loginMap.size : true,
      tasksByRef: refMap,
      spacePath: spacePathFromProject(project),
    };
  }, [people, mentionIds, tasks, project]);

  function renderText(segment: string, keyPrefix: string): ReactNode {
    const parts: ReactNode[] = [];
    let end = 0;
    let index = 0;

    for (const match of segment.matchAll(TOKEN_RE)) {
      const start = match.index;
      const loginToken = match[1];
      const taskKeyToken = match[2];

      if (loginToken !== undefined) {
        if (mentionIds && !mentionIds.length) continue;
        const login = loginToken.toLowerCase();
        const person =
          byLogin.get(login) ??
          (allRecipientsKnown
            ? byLogin.get(login.replace(/\.+$/, ""))
            : undefined);
        if (!person) continue;
        if (start > end) parts.push(segment.slice(end, start));
        end = start + 1 + person.login.length;
        parts.push(
          <PersonMention
            key={keyPrefix + "m" + index++}
            href={projectMemberPath(project, person.user_id)}
            name={person.name}
            avatar={person.avatar_url}
          >
            {segment.slice(start, end)}
          </PersonMention>,
        );
      } else if (taskKeyToken !== undefined) {
        const local = tasksByRef.get(taskKeyToken);
        if (local) {
          if (start > end) parts.push(segment.slice(end, start));
          end = start + taskKeyToken.length;
          parts.push(
            <TaskKeyChip
              key={keyPrefix + "k" + index++}
              href={project + "/tasks/" + local.id}
              reference={local.reference}
              title={local.title}
              statusName={columnsById?.get(local.column_id)}
              isComplete={local.is_complete}
            />,
          );
        } else if (spacePath && isValidTaskReference(taskKeyToken)) {
          if (start > end) parts.push(segment.slice(end, start));
          end = start + taskKeyToken.length;
          parts.push(
            <CrossProjectTaskChip
              key={keyPrefix + "x" + index++}
              spacePath={spacePath}
              reference={taskKeyToken}
            />,
          );
        }
      }
    }

    if (!parts.length) return segment;
    if (end < segment.length) parts.push(segment.slice(end));
    return parts;
  }

  return (
    <Markdown
      text={text}
      renderText={renderText}
      onToggleCheckbox={onToggleCheckbox}
      className={className}
    />
  );
}
