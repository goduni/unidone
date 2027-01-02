import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from "react";
import { object, str } from "../../shared/decode";
import { problem, write } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Button, Feedback, Icon } from "../../shared/ui";

type QuickAddTaskProps = {
  project: string;
  boardId: string;
  columnId: string;
  columnName: string;
  open: boolean;
  onOpen: () => void;
  onClose: () => void;
  onOpenFullForm: (draftTitle: string) => void;
  reload: () => void;
};

export function QuickAddTask({
  project,
  boardId,
  columnId,
  columnName,
  open,
  onOpen,
  onClose,
  onOpenFullForm,
  reload,
}: QuickAddTaskProps) {
  const { tr } = useTr();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const restoreFocusRef = useRef(false);
  const [announcement, setAnnouncement] = useState("");

  useLayoutEffect(() => {
    if (!open && restoreFocusRef.current) {
      triggerRef.current?.focus();
    }
    restoreFocusRef.current = false;
  }, [open]);

  const cancel = () => {
    restoreFocusRef.current = true;
    onClose();
  };

  const openFullForm = (draftTitle: string) => {
    restoreFocusRef.current = false;
    onOpenFullForm(draftTitle);
  };

  return (
    <div className="quick-add">
      <output className="sr" aria-live="polite">
        {announcement}
      </output>
      {open ? (
        <QuickAddForm
          project={project}
          boardId={boardId}
          columnId={columnId}
          columnName={columnName}
          onCancel={cancel}
          onOpenFullForm={openFullForm}
          onCreated={(createdTitle) => {
            setAnnouncement(
              tr("Задача «{title}» создана", 'Task "{title}" created', {
                title: createdTitle,
              }),
            );
          }}
          reload={reload}
        />
      ) : (
        <button
          ref={triggerRef}
          type="button"
          className="add-row"
          aria-expanded={false}
          onClick={onOpen}
        >
          <Icon name="plus" size={13} />
          {tr("Добавить задачу", "Add task")}
        </button>
      )}
    </div>
  );
}

function QuickAddForm({
  project,
  boardId,
  columnId,
  columnName,
  onCancel,
  onOpenFullForm,
  onCreated,
  reload,
}: {
  project: string;
  boardId: string;
  columnId: string;
  columnName: string;
  onCancel: () => void;
  onOpenFullForm: (draftTitle: string) => void;
  onCreated: (title: string) => void;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const mountedRef = useRef(true);
  const pendingRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  useLayoutEffect(() => {
    const input = inputRef.current;
    if (!input) return;
    input.focus();
    input.scrollIntoView?.({ block: "nearest" });
  }, []);

  const trimmed = title.trim();

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pendingRef.current || !trimmed) {
      inputRef.current?.focus();
      return;
    }
    pendingRef.current = true;
    setBusy(true);
    setError("");
    try {
      object({ id: str })(
        await write("/api" + project + "/tasks", "POST", {
          title: trimmed,
          board_id: boardId,
          column_id: columnId,
          priority: "none",
        }),
      );
      reload();
      if (mountedRef.current) {
        setTitle("");
        onCreated(trimmed);
      }
    } catch (cause) {
      if (mountedRef.current) setError(problem(cause));
    } finally {
      pendingRef.current = false;
      if (mountedRef.current) {
        setBusy(false);
        inputRef.current?.focus();
      }
    }
  }

  function handleKeyDown(event: KeyboardEvent<HTMLElement>) {
    if (
      !pendingRef.current &&
      event.key === "Escape" &&
      !event.nativeEvent.isComposing
    ) {
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    }
  }

  function handleInputKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter" && event.nativeEvent.isComposing) {
      event.preventDefault();
      return;
    }
    handleKeyDown(event);
  }

  return (
    <form
      className="quick-add-form"
      aria-label={tr(
        "Быстрое добавление задачи в «{name}»",
        'Quick-add task to "{name}"',
        { name: columnName },
      )}
      aria-busy={busy}
      onSubmit={handleSubmit}
    >
      <input
        ref={inputRef}
        type="text"
        name="title"
        className="quick-add-input"
        aria-label={tr(
          "Название задачи для «{name}»",
          'Task title for "{name}"',
          { name: columnName },
        )}
        placeholder={tr("Название задачи…", "Task title…")}
        autoComplete="off"
        readOnly={busy}
        value={title}
        onChange={(event) => {
          setTitle(event.target.value);
          if (error) setError("");
        }}
        onKeyDown={handleInputKeyDown}
      />
      {error && <Feedback kind="error">{error}</Feedback>}
      <div className="quick-add-actions">
        <Button
          type="submit"
          variant="primary"
          className="quick-add-submit"
          disabled={busy || !trimmed}
          aria-busy={busy}
          onKeyDown={handleKeyDown}
        >
          {busy && <span className="action-progress" aria-hidden="true" />}
          {tr("Добавить", "Add")}
        </Button>
        <Button
          type="button"
          variant="quiet"
          className="quick-add-cancel"
          disabled={busy}
          onClick={onCancel}
          onKeyDown={handleKeyDown}
        >
          {tr("Отмена", "Cancel")}
        </Button>
      </div>
      <div className="quick-add-footer">
        <Button
          type="button"
          variant="quiet"
          className="quick-add-expand"
          disabled={busy}
          onClick={() => onOpenFullForm(trimmed)}
          onKeyDown={handleKeyDown}
        >
          <Icon name="edit" size={13} />
          <span>{tr("Расширенная форма…", "Full form…")}</span>
        </Button>
      </div>
    </form>
  );
}
