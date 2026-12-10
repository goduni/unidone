import { useEffect, useEffectEvent } from "react";

export type LiveEvent = {
  scope: "inbox" | "space" | "project" | "task" | "resync";
  space_id?: string | null;
  project_id?: string | null;
  board_id?: string | null;
  task_id?: string | null;
};

type Listener = (event: LiveEvent) => void;

const listeners = new Set<Listener>();
let source: EventSource | null = null;

function parseEvent(raw: string): LiveEvent | null {
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || !("scope" in parsed))
      return null;
    const scope = (parsed as { scope: unknown }).scope;
    if (
      scope !== "inbox" &&
      scope !== "space" &&
      scope !== "project" &&
      scope !== "task" &&
      scope !== "resync"
    )
      return null;
    return parsed as LiveEvent;
  } catch {
    return null;
  }
}

function attach() {
  if (source || typeof EventSource === "undefined") return;
  const next = new EventSource("/api/events");
  next.addEventListener("change", (message) => {
    if (!(message instanceof MessageEvent) || typeof message.data !== "string")
      return;
    const parsed = parseEvent(message.data);
    if (!parsed) return;
    for (const listener of listeners) listener(parsed);
  });
  source = next;
}

function detachIfUnused() {
  if (listeners.size === 0 && source) {
    source.close();
    source = null;
  }
}

export function useLiveEvents(
  matches: (event: LiveEvent) => boolean,
  onMatch: () => void,
) {
  const check = useEffectEvent(matches);
  const handle = useEffectEvent(onMatch);
  useEffect(() => {
    let timer: number | undefined;
    const listener: Listener = (event) => {
      if (event.scope !== "resync" && !check(event)) return;
      if (timer !== undefined) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = undefined;
        handle();
      }, 150);
    };
    listeners.add(listener);
    attach();
    return () => {
      if (timer !== undefined) window.clearTimeout(timer);
      listeners.delete(listener);
      detachIfUnused();
    };
  }, []);
}
