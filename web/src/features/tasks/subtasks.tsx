import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import {
  Button,
  Feedback,
  Icon,
  IconButton,
  StatusMark,
} from "../../shared/ui";
import {
  createSubtask,
  defaultSubtaskColumn,
  type BoardInfo,
  type Task,
} from "./model";

export type ColumnMeta = {
  name: string;
  index: number;
};

export function Subtasks({
  project,
  parentId,
  boardId,
  fallbackColumnId,
  boardColumns,
  columnMetaById,
  items,
  writable,
  reload,
}: {
  project: string;
  parentId: string;
  boardId: string;
  fallbackColumnId: string;
  boardColumns: readonly BoardInfo["columns"][number][];
  columnMetaById: ReadonlyMap<string, ColumnMeta>;
  items: readonly Task[];
  writable: boolean;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [adding, setAdding] = useState(false);
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const pendingRef = useRef(false);
  const mountedRef = useRef(true);
  const inputRef = useRef<HTMLInputElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const restoreFocusRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const showDraft = writable && adding;

  useLayoutEffect(() => {
    if (showDraft) {
      inputRef.current?.focus();
      return;
    }
    if (
      restoreFocusRef.current &&
      (!document.activeElement || document.activeElement === document.body)
    ) {
      triggerRef.current?.focus();
    }
    restoreFocusRef.current = false;
  }, [showDraft]);

  if (!writable && items.length === 0) return null;

  const total = items.length;
  const completed = items.filter((item) => item.is_complete).length;
  const targetColumn = defaultSubtaskColumn(boardColumns);
  const targetColumnId = targetColumn?.id ?? fallbackColumnId;
  const targetColumnIndex = columnMetaById.get(targetColumnId)?.index ?? 0;

  function cancel() {
    restoreFocusRef.current = true;
    setAdding(false);
    setTitle("");
    setError("");
  }

  function handleEscape(event: KeyboardEvent<HTMLElement>) {
    if (!busy && event.key === "Escape" && !event.nativeEvent.isComposing) {
      event.preventDefault();
      event.stopPropagation();
      cancel();
    }
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmed = title.trim();
    if (pendingRef.current || !trimmed || !writable) return;
    pendingRef.current = true;
    setBusy(true);
    setError("");
    try {
      await createSubtask(project, {
        title: trimmed,
        boardId,
        columnId: targetColumnId,
        parentId,
      });
      reload();
      if (mountedRef.current) {
        setTitle("");
        queueMicrotask(() => inputRef.current?.focus());
      }
    } catch (cause) {
      if (mountedRef.current) setError(problem(cause));
    } finally {
      pendingRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  }

  return (
    <section className="task-subtasks" aria-label={tr("Подзадачи", "Subtasks")}>
      <div className="subtasks-heading">
        <div className="subtasks-title">
          <h2>
            {tr("Подзадачи", "Subtasks")}
            {total > 0 && (
              <small
                className="subtasks-progress"
                data-complete={completed === total || undefined}
              >
                <span className="sr">{tr("Выполнено: ", "Completed: ")}</span>
                {completed} / {total}
              </small>
            )}
          </h2>
          {total > 0 && (
            <progress
              className="subtasks-bar"
              max={total}
              value={completed}
              aria-label={tr("Прогресс подзадач", "Subtask progress")}
              aria-valuetext={tr("{done} из {total}", "{done} of {total}", {
                done: completed,
                total,
              })}
            />
          )}
        </div>
        {writable && !showDraft && (
          <Button
            ref={triggerRef}
            variant="quiet"
            className="subtask-add-trigger"
            onClick={() => {
              setError("");
              setAdding(true);
            }}
          >
            <Icon name="plus" size={14} />
            {tr("Добавить подзадачу", "Add subtask")}
          </Button>
        )}
      </div>
      {total > 0 && (
        <ul className="links subtasks-list">
          {items.map((subtask) => {
            const meta = columnMetaById.get(subtask.column_id);
            const colIndex = meta?.index ?? 0;
            const statusName =
              meta?.name ??
              (subtask.is_complete
                ? tr("Завершена", "Completed")
                : tr("Открыта", "Open"));
            return (
              <li
                key={subtask.id}
                className="subtask-item"
                data-complete={subtask.is_complete || undefined}
              >
                <a
                  className="task-reference subtask-link"
                  href={project + "/tasks/" + subtask.id}
                >
                  <span className="subtask-status" title={statusName}>
                    <StatusMark done={subtask.is_complete} index={colIndex} />
                    <span className="sr">{statusName}</span>
                  </span>
                  <span className="task-key">{subtask.reference}</span>
                  <span className="subtask-name">{subtask.title}</span>
                  <span className="subtask-stage" aria-hidden="true">
                    {statusName}
                  </span>
                </a>
              </li>
            );
          })}
        </ul>
      )}
      {showDraft && (
        <form
          className="subtask-draft"
          aria-busy={busy}
          onSubmit={(event) => void submit(event)}
        >
          <div className="subtask-draft-row">
            <StatusMark
              done={Boolean(targetColumn?.is_complete)}
              index={targetColumnIndex}
            />
            <input
              ref={inputRef}
              type="text"
              name="title"
              disabled={busy}
              aria-label={tr("Название подзадачи", "Subtask title")}
              placeholder={tr(
                "Название подзадачи — Enter для создания",
                "Subtask title — press Enter to create",
              )}
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              onKeyDown={handleEscape}
            />
            <div className="subtask-draft-actions">
              <Button
                type="submit"
                variant="primary"
                className="subtask-draft-submit"
                disabled={busy || !title.trim()}
                aria-busy={busy}
                onKeyDown={handleEscape}
              >
                {busy && (
                  <span className="action-progress" aria-hidden="true" />
                )}
                {tr("Добавить", "Add")}
              </Button>
              <IconButton
                icon="close"
                disabled={busy}
                label={tr(
                  "Отменить создание подзадачи",
                  "Cancel adding subtask",
                )}
                onClick={cancel}
                onKeyDown={handleEscape}
              />
            </div>
          </div>
          {error && <Feedback kind="error">{error}</Feedback>}
        </form>
      )}
    </section>
  );
}
