import { useSyncExternalStore } from "react";

function empty() {
  return {
    text: null as string | null,
    files: [] as { key: number; file: File }[],
    remove: [] as string[],
    busy: false,
    error: "",
    open: false,
  };
}

// A draft belongs to the task's discussion even when React reparents its comment.
export class CommentDraft {
  private snapshot = empty();
  private listeners = new Set<() => void>();
  readonly uploaded = new Map<number, string>();
  nextFile = 0;
  read = () => this.snapshot;
  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };
  change(patch: Partial<ReturnType<typeof empty>>) {
    this.snapshot = { ...this.snapshot, ...patch };
    for (const listener of this.listeners) listener();
  }
  reset() {
    this.uploaded.clear();
    this.change(empty());
  }
}

export function useCommentDraft(
  drafts: Map<string, CommentDraft>,
  key: string,
) {
  let draft = drafts.get(key);
  if (!draft) {
    draft = new CommentDraft();
    drafts.set(key, draft);
  }
  const state = useSyncExternalStore(draft.subscribe, draft.read, draft.read);
  return [draft, state] as const;
}
