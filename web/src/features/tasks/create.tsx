import { useRead, Result } from "../../shared/read";
import { InlineNameForm } from "../../shared/forms";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Button, Dialog, Feedback, Icon, StatusMark } from "../../shared/ui";
import { useLayoutEffect, useRef, useState } from "react";
import { projectData } from "./model";
import { TaskEditor } from "./editor";
export function CreateTask({
  project,
  board,
  column,
  close,
  reload,
  created,
}: {
  project: string;
  board: string;
  column: string | undefined;
  close: () => void;
  reload: () => void;
  created?: (id: string) => void;
}) {
  const { tr } = useTr();
  const data = useRead(project, (s) => projectData(project, s));
  return (
    <Dialog
      variant="editor"
      title={tr("Новая задача", "New task")}
      close={close}
    >
      <Result data={data}>
        {(context) => (
          <TaskEditor
            projectPath={project}
            boardId={board}
            columnId={column}
            created={created}
            context={context}
            done={() => {
              reload();
              close();
            }}
          />
        )}
      </Result>
    </Dialog>
  );
}

export function ColumnDraft({
  create,
  saved,
  ...events
}: {
  create: (name: string, isComplete: boolean) => Promise<string>;
  saved: (id: string) => void;
  committed?: () => void;
}) {
  const { tr } = useTr();
  const [editing, setEditing] = useState(false);
  const [complete, setComplete] = useState(false);
  const completeRef = useRef(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);
  function updateComplete(next: boolean) {
    completeRef.current = next;
    setComplete(next);
  }
  useLayoutEffect(() => {
    if (
      !editing &&
      restoreFocus.current &&
      document.activeElement === document.body
    )
      trigger.current?.focus();
    restoreFocus.current = false;
  }, [editing]);
  const close = () => {
    restoreFocus.current = true;
    setEditing(false);
    updateComplete(false);
  };
  const mark = (
    <span className="column-draft-mark">
      <Icon name="plus" size={12} />
    </span>
  );
  return (
    <div className="column-draft">
      {!editing ? (
        <button
          type="button"
          className="column-draft-trigger"
          ref={trigger}
          aria-label={tr("Добавить статус", "Add status")}
          onClick={() => {
            updateComplete(false);
            setEditing(true);
          }}
        >
          <span className="column-draft-header">
            {mark}
            {tr("Добавить статус", "Add status")}
          </span>
        </button>
      ) : (
        <InlineNameForm
          label={tr(
            "Название статуса (напр. В работе)",
            "Status name (e.g. In progress)",
          )}
          action={tr("Добавить", "Add")}
          cancelLabel={tr("Отменить создание статуса", "Cancel adding status")}
          leadingControl={
            <button
              type="button"
              className="col-complete-toggle"
              aria-pressed={complete}
              aria-label={tr("Завершающий статус", "Completion status")}
              title={
                complete
                  ? tr(
                      "Завершающий статус (задачи в этой колонке считаются закрытыми)",
                      "Completion status (tasks in this column count as completed)",
                    )
                  : tr(
                      "Сделать завершающим статусом",
                      "Mark as completion status",
                    )
              }
              onClick={() => updateComplete(!completeRef.current)}
            >
              <StatusMark done={complete} index={0} />
            </button>
          }
          save={(name) => create(name, completeRef.current)}
          cancel={close}
          done={(id) => {
            setEditing(false);
            updateComplete(false);
            saved(id);
          }}
          {...events}
        />
      )}
    </div>
  );
}

export function EmptyBoardSetup({
  create,
  committed,
  saved,
}: {
  create: (name: string, isComplete: boolean) => Promise<string>;
  committed: () => void;
  saved: (id: string) => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [custom, setCustom] = useState(false);
  const [complete, setComplete] = useState(false);
  const completeRef = useRef(false);
  const pending = useRef(false);

  const preset: readonly (readonly [string, boolean])[] = [
    [tr("К выполнению", "To do"), false],
    [tr("В работе", "In progress"), false],
    [tr("Готово", "Done"), true],
  ];

  function updateComplete(next: boolean) {
    completeRef.current = next;
    setComplete(next);
  }

  async function createDefaults() {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError("");
    let created = 0;
    try {
      for (const [name, isComplete] of preset) {
        await create(name, isComplete);
        created++;
      }
      committed();
    } catch (cause) {
      if (created > 0) committed();
      setError(problem(cause));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  return (
    <div className="board-empty">
      <div className="board-setup-card">
        <h2>
          {tr(
            "Колонки доски задают статусы задач",
            "Board columns define task statuses",
          )}
        </h2>
        <p>
          {tr(
            "Добавьте этапы работы, чтобы создавать задачи. Перетаскивание карточки в другую колонку меняет её статус, а задачи в завершающем статусе считаются закрытыми.",
            "Add workflow stages to start creating tasks. Moving a card to another column updates its status, and tasks in a completion status count as done.",
          )}
        </p>
        <ul className="board-setup-preview" aria-hidden="true">
          {preset.map(([name, isComplete], index) => (
            <li key={name}>
              <StatusMark done={isComplete} index={index} />
              <span>{name}</span>
            </li>
          ))}
        </ul>
        {error && <Feedback kind="error">{error}</Feedback>}
        {custom ? (
          <div className="board-setup-custom">
            <InlineNameForm
              label={tr(
                "Название статуса (напр. В работе)",
                "Status name (e.g. In progress)",
              )}
              action={tr("Добавить", "Add")}
              cancelLabel={tr(
                "Отменить создание статуса",
                "Cancel adding status",
              )}
              leadingControl={
                <button
                  type="button"
                  className="col-complete-toggle"
                  aria-pressed={complete}
                  aria-label={tr("Завершающий статус", "Completion status")}
                  title={
                    complete
                      ? tr(
                          "Завершающий статус (задачи в этой колонке считаются закрытыми)",
                          "Completion status (tasks in this column count as completed)",
                        )
                      : tr(
                          "Сделать завершающим статусом",
                          "Mark as completion status",
                        )
                  }
                  onClick={() => updateComplete(!completeRef.current)}
                >
                  <StatusMark done={complete} index={0} />
                </button>
              }
              save={(name) => create(name, completeRef.current)}
              cancel={() => {
                setCustom(false);
                updateComplete(false);
              }}
              committed={committed}
              done={(id) => {
                setCustom(false);
                updateComplete(false);
                saved(id);
              }}
            />
          </div>
        ) : (
          <div className="board-setup-actions">
            <Button
              variant="primary"
              disabled={busy}
              aria-busy={busy || undefined}
              onClick={() => void createDefaults()}
            >
              <Icon name="plus" size={14} />
              {tr("Создать базовые статусы", "Create default statuses")}
            </Button>
            <Button
              variant="quiet"
              disabled={busy}
              onClick={() => {
                setError("");
                updateComplete(false);
                setCustom(true);
              }}
            >
              {tr("Добавить свой статус", "Add custom status")}
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
