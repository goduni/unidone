import { useRef, useState } from "react";
import { problem } from "../../shared/http";
import { toggleMarkdownCheckbox } from "../../shared/markdown";

export function useCheckboxToggle(
  source: string,
  save: (next: string) => Promise<void>,
) {
  const [pending, setPending] = useState<{
    text: string;
    busy: boolean;
  } | null>(null);
  const [previousSource, setPreviousSource] = useState(source);
  const [error, setError] = useState("");
  const latestRef = useRef<string | null>(null);
  const queuedRef = useRef<string | null>(null);
  const runningRef = useRef(false);

  if (previousSource !== source) {
    setPreviousSource(source);
    if (pending && !pending.busy) {
      setPending(null);
    }
  }

  const text = pending ? pending.text : source;

  async function flush() {
    if (runningRef.current) return;
    runningRef.current = true;
    try {
      while (queuedRef.current !== null) {
        const next = queuedRef.current;
        queuedRef.current = null;
        await save(next);
      }
      const settled = latestRef.current;
      latestRef.current = null;
      setPending(settled !== null ? { text: settled, busy: false } : null);
    } catch (cause) {
      queuedRef.current = null;
      latestRef.current = null;
      setPending(null);
      setError(problem(cause));
    } finally {
      runningRef.current = false;
    }
  }

  function toggle(index: number) {
    const base = latestRef.current ?? text;
    const next = toggleMarkdownCheckbox(base, index);
    if (next === base) return;
    setError("");
    latestRef.current = next;
    queuedRef.current = next;
    setPending({ text: next, busy: true });
    void flush();
  }

  return { text, error, toggle };
}
