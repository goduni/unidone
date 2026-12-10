import { useEffect, useRef, useState } from "react";
import { list } from "../../shared/decode";
import { problem, write } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Feedback } from "../../shared/ui";
import { reaction, type CommentReaction } from "./comment-threads";
import type { ProjectData } from "./model";

export const QUICK_REACTIONS = [
  "👍",
  "👀",
  "✅",
  "🔥",
  "🎉",
  "❤️",
  "🤔",
  "👎",
] as const;

export function CommentReactions({
  path,
  commentId,
  reactions,
  people,
  canReact,
  onUpdated,
}: {
  path: string;
  commentId: string;
  reactions: CommentReaction[];
  people: ProjectData["people"];
  canReact: boolean;
  onUpdated: (next: CommentReaction[]) => void;
}) {
  const { tr } = useTr();
  const [open, setOpen] = useState(false);
  const [busyEmoji, setBusyEmoji] = useState<string | null>(null);
  const [error, setError] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointer = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const peopleById = new Map(people.map((person) => [person.user_id, person]));

  function describeReactors(userIds: string[]) {
    const names = userIds.map(
      (id) => peopleById.get(id)?.name ?? tr("Участник", "Member"),
    );
    return names.join(", ");
  }

  async function toggle(emoji: string) {
    if (!canReact || busyEmoji) return;
    setBusyEmoji(emoji);
    setError("");
    setOpen(false);
    try {
      const updated = list(reaction)(
        await write(
          "/api" + path + "/comments/" + commentId + "/reactions",
          "POST",
          { emoji },
        ),
      );
      onUpdated(updated);
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusyEmoji(null);
    }
  }

  if (!reactions.length && !canReact) return null;

  return (
    <div className="comment-reactions" ref={containerRef}>
      {reactions.map((item) => (
        <button
          key={item.emoji}
          type="button"
          className="reaction-pill"
          data-active={item.reacted || undefined}
          disabled={!canReact || busyEmoji !== null}
          aria-pressed={canReact ? item.reacted : undefined}
          title={describeReactors(item.user_ids)}
          onClick={() => void toggle(item.emoji)}
        >
          <span className="reaction-emoji" aria-hidden="true">
            {item.emoji}
          </span>
          <span className="reaction-count">{item.count}</span>
        </button>
      ))}
      {canReact && (
        <div className="reaction-picker-wrap">
          <button
            type="button"
            className="reaction-add"
            aria-label={tr("Добавить реакцию", "Add reaction")}
            aria-expanded={open}
            disabled={busyEmoji !== null}
            onClick={() => setOpen((current) => !current)}
          >
            +
          </button>
          {open && (
            <fieldset
              className="reaction-popover"
              aria-label={tr("Быстрые реакции", "Quick reactions")}
            >
              {QUICK_REACTIONS.map((emoji) => (
                <button
                  key={emoji}
                  type="button"
                  className="reaction-choice"
                  onClick={() => void toggle(emoji)}
                >
                  {emoji}
                </button>
              ))}
            </fieldset>
          )}
        </div>
      )}
      {error && <Feedback kind="error">{error}</Feedback>}
    </div>
  );
}
