import { useEffect, useEffectEvent, useState, type ReactNode } from "react";
import { Button, Feedback, IconButton } from "./ui";
import { problem } from "./http";
import { useTr } from "./i18n";
type State<T> =
  | { status: "loading" }
  | { status: "error"; error: unknown }
  | { status: "ready"; value: T };
export function useRead<T>(
  key: string,
  read: (signal: AbortSignal) => Promise<T>,
  keepDuringRefresh = false,
  revision = 0,
) {
  const [retries, setRetries] = useState(0);
  const attempt = retries + revision;
  const request = useEffectEvent(read);
  const [snapshot, setSnapshot] = useState<{
    key: string;
    attempt: number;
    state: State<T>;
  } | null>(null);
  useEffect(() => {
    const controller = new AbortController();
    function settle(state: State<T>) {
      if (!controller.signal.aborted) setSnapshot({ key, attempt, state });
    }
    void request(controller.signal).then(
      (value) => settle({ status: "ready", value }),
      (error) => settle({ status: "error", error }),
    );
    return () => controller.abort();
  }, [key, attempt]);
  const state: State<T> =
    snapshot?.key === key &&
    (snapshot.attempt === attempt ||
      (keepDuringRefresh && snapshot.state.status === "ready"))
      ? snapshot.state
      : { status: "loading" };
  const refreshing = snapshot?.key === key && snapshot.attempt !== attempt;
  return { state, refreshing, reload: () => setRetries((n) => n + 1) };
}
export function Result<T>({
  data,
  compactLabel,
  children,
}: {
  data: ReturnType<typeof useRead<T>>;
  compactLabel?: string | undefined;
  children: (v: T) => ReactNode;
}) {
  const { tr } = useTr();
  if (compactLabel && data.state.status !== "ready") {
    return (
      <div className="compact-read">
        {data.state.status === "loading" ? (
          <output>
            <span className="action-progress" aria-hidden="true" />
            <span className="sr">
              {tr("Загрузка · {label}", "Loading · {label}", {
                label: compactLabel,
              })}
            </span>
          </output>
        ) : (
          <>
            <span role="alert" className="sr">
              {compactLabel}. {problem(data.state.error)}
            </span>
            <IconButton
              icon="refresh"
              label={tr(
                "Повторить загрузку · {label}",
                "Retry loading · {label}",
                { label: compactLabel },
              )}
              onClick={data.reload}
            />
          </>
        )}
      </div>
    );
  }
  if (data.state.status === "loading")
    return <Feedback kind="loading">{tr("Загрузка…", "Loading…")}</Feedback>;
  if (data.state.status === "error")
    return (
      <Feedback
        kind="error"
        action={
          <Button onClick={data.reload}>
            {tr("Повторить загрузку", "Try again")}
          </Button>
        }
      >
        {problem(data.state.error)}
      </Feedback>
    );
  return children(data.state.value);
}
