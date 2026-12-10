import { useRead, Result } from "../../shared/read";
import { InlineNameForm } from "../../shared/forms";
import { useTr } from "../../shared/i18n";
import { Dialog, Icon, StatusMark } from "../../shared/ui";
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
          aria-label={tr("Добавить колонку", "Add column")}
          onClick={() => {
            updateComplete(false);
            setEditing(true);
          }}
        >
          <span className="column-draft-header">
            {mark}
            {tr("Добавить колонку", "Add column")}
          </span>
        </button>
      ) : (
        <InlineNameForm
          label={tr("Название колонки", "Column name")}
          action={tr("Добавить", "Add")}
          cancelLabel={tr("Отменить создание колонки", "Cancel adding column")}
          leadingControl={
            <button
              type="button"
              className="col-complete-toggle"
              aria-pressed={complete}
              aria-label={tr("Завершающая колонка", "Completion column")}
              title={
                complete
                  ? tr(
                      "Завершающая колонка (задачи считаются завершёнными)",
                      "Completion column (tasks here count as completed)",
                    )
                  : tr(
                      "Сделать колонку завершающей",
                      "Mark as completion column",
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
