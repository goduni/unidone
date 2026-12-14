import { hasPopover, useActionPopup } from "../../shared/action-popup";
import { Disclosure } from "../../shared/controls";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { ActionForm, InlineNameForm } from "../../shared/forms";
import {
  Button,
  Dialog,
  Feedback,
  Icon,
  IconButton,
  StatusMark,
} from "../../shared/ui";
import { FormDialog } from "../../shared/form-dialog";
import { AvatarFile } from "../../shared/avatar-file";
import {
  ColumnTemplateBuilder,
  ColumnTemplateSelect,
  SaveColumnTemplateDialog,
} from "../../shared/column-template-picker";
import {
  applyBoardColumns,
  spaceIdFromPath,
  type ColumnSpec,
} from "../../shared/column-templates";
import { problem, write } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { InlineField } from "../../shared/inline-field";
import {
  createBoard,
  moveColumn,
  setColumn,
  setProjectField,
  uploadAvatar,
  type Project,
  type Board,
} from "./data";
export function EntityAvatar({
  url,
  path,
  editable,
  space = false,
  reload,
}: {
  url: string | null;
  path: string;
  editable: boolean;
  space?: boolean;
  reload: () => void;
}) {
  const { tr } = useTr();
  const icon = space ? "space" : "folder";
  if (!editable)
    return (
      <span className="project-stamp">
        {url ? (
          <img alt="" src={url} referrerPolicy="no-referrer" />
        ) : (
          <Icon name={icon} size={22} />
        )}
      </span>
    );
  return (
    <AvatarFile
      label={
        space
          ? tr("Изменить аватар пространства", "Change space avatar")
          : tr("Изменить аватар проекта", "Change project avatar")
      }
      icon={icon}
      src={url}
      save={async (photo) => {
        await uploadAvatar(path, photo);
        reload();
      }}
      remove={
        url
          ? async () => {
              if (space) await write("/api" + path + "/avatar", "DELETE");
              else await setProjectField(path, "avatar_url", "");
              reload();
            }
          : undefined
      }
    />
  );
}
export function ProjectIdentity({
  project,
  path,
  reload,
}: {
  project: Project;
  path: string;
  reload: () => void;
}) {
  const { tr } = useTr();
  const editable = !project.archived_at && project.role === "administrator";
  async function change(field: "name" | "description", value: string) {
    await setProjectField(path, field, value);
    reload();
  }
  return (
    <div className="project-identity">
      <EntityAvatar
        path={path}
        url={project.avatar_url}
        reload={reload}
        editable={editable}
      />
      <div className="project-identity-text">
        <small className="task-key">
          {project.key}
          {project.archived_at && " · " + tr("В архиве", "Archived")}
        </small>
        <h1 aria-label={project.name}>
          {editable ? (
            <InlineField
              label={tr("Название проекта", "Project name")}
              required
              value={project.name}
              save={(name) => change("name", name)}
            />
          ) : (
            project.name
          )}
        </h1>
        {editable ? (
          <InlineField
            kind="text"
            label={tr("Описание проекта", "Project description")}
            value={project.description ?? ""}
            placeholder={tr("Добавить описание…", "Add description…")}
            save={(value) => change("description", value)}
          />
        ) : (
          project.description && <p>{project.description}</p>
        )}
      </div>
    </div>
  );
}
export function ProjectSettings({
  path,
  project,
  reload,
  deleted,
}: {
  path: string;
  project: Project;
  reload: () => void;
  deleted: () => void;
}) {
  const { tr } = useTr();
  const [action, setAction] = useState<"archive" | "restore" | "delete" | null>(
    null,
  );
  if (project.role !== "administrator") return null;
  const close = () => setAction(null);
  const lifecycle = project.archived_at ? "restore" : "archive";
  const verb = project.archived_at
    ? tr("Восстановить", "Restore")
    : tr("Архивировать", "Archive");
  const lifecycleLabel = project.archived_at
    ? tr("Восстановить проект", "Restore project")
    : tr("Архивировать проект", "Archive project");
  const endpoint = "/api" + path;
  return (
    <div className="project-actions">
      <Button aria-label={lifecycleLabel} onClick={() => setAction(lifecycle)}>
        <Icon name={project.archived_at ? "refresh" : "archive"} size={15} />
        {verb}
      </Button>
      <Button
        variant="danger"
        aria-label={tr("Удалить проект", "Delete project")}
        onClick={() => setAction("delete")}
      >
        <Icon name="trash" size={15} />
        {tr("Удалить", "Delete")}
      </Button>
      {action === lifecycle && (
        <FormDialog
          title={
            project.archived_at
              ? tr(
                  "Восстановить проект «{name}»?",
                  "Restore project “{name}”?",
                  {
                    name: project.name,
                  },
                )
              : tr(
                  "Архивировать проект «{name}»?",
                  "Archive project “{name}”?",
                  {
                    name: project.name,
                  },
                )
          }
          label={lifecycleLabel}
          close={close}
          committed={reload}
          submit={() => write(endpoint + "/" + action, "POST")}
        >
          <p>
            {action === "archive"
              ? tr(
                  "Доски и задачи останутся доступны для чтения. Редактирование можно вернуть, восстановив проект.",
                  "Boards and tasks will remain read-only. You can restore the project later to resume editing.",
                )
              : tr(
                  "Участники снова смогут редактировать проект и задачи в пределах своей роли.",
                  "Members will be able to edit the project and tasks again according to their roles.",
                )}
          </p>
        </FormDialog>
      )}
      {action === "delete" && (
        <FormDialog
          title={tr("Удалить проект «{name}»?", "Delete project “{name}”?", {
            name: project.name,
          })}
          label={tr("Удалить проект", "Delete project")}
          danger
          close={close}
          committed={reload}
          done={deleted}
          submit={() => write(endpoint, "DELETE")}
          cascade={{
            code: "project_has_contents",
            acknowledgement: tr(
              "Удалить все доски, задачи, обсуждения и вложения проекта «{name}» без возможности восстановления.",
              "Permanently delete all boards, tasks, discussions, and attachments in project “{name}”.",
              { name: project.name },
            ),
            submit: () => write(endpoint + "?delete_contents=true", "DELETE"),
          }}
        >
          <p>
            {tr(
              "Проект исчезнет из пространства у всех участников. Восстановить его будет невозможно.",
              "The project will disappear from this space for all members. This cannot be undone.",
            )}
          </p>
        </FormDialog>
      )}
    </div>
  );
}
export function NewBoardDialog({
  path,
  close,
  reload,
  created,
}: {
  path: string;
  close: () => void;
  reload: () => void;
  created?: (id: string) => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [columns, setColumns] = useState<ColumnSpec[]>([]);
  const spaceId = spaceIdFromPath(path);
  return (
    <Dialog
      variant="editor"
      title={tr("Новая доска", "New board")}
      close={close}
      dismissible={!busy}
    >
      <ActionForm<string>
        className="workspace-dialog-form"
        label={tr("Создать доску", "Create board")}
        onBusy={setBusy}
        canSubmit={Boolean(name.trim())}
        committed={reload}
        submit={() => createBoard(path, name.trim(), columns)}
        done={(id) => {
          close();
          created?.(id);
        }}
      >
        <label>
          {tr("Название доски", "Board name")}
          <input
            name="name"
            required
            data-initial-focus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <ColumnTemplateSelect spaceId={spaceId} onChange={setColumns} />
        <Button variant="quiet" onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}
export function NewBoard({
  path,
  reload,
}: {
  path: string;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [open, setOpen] = useState(false);
  return (
    <>
      <IconButton
        icon="plus"
        label={tr("Новая доска", "New board")}
        onClick={() => setOpen(true)}
      />
      {open && (
        <NewBoardDialog
          path={path}
          close={() => setOpen(false)}
          reload={reload}
        />
      )}
    </>
  );
}
export function DeleteSpace({
  name,
  path,
  reload,
  deleted,
}: {
  name: string;
  path: string;
  reload: () => void;
  deleted: () => void;
}) {
  const { locale, tr } = useTr();
  const [open, setOpen] = useState(false);
  const endpoint = "/api" + path;
  return (
    <>
      <IconButton
        icon="trash"
        label={tr("Удалить пространство", "Delete space")}
        aria-haspopup="dialog"
        className="delete-space"
        onClick={() => setOpen(true)}
      />
      {open && (
        <FormDialog
          title={tr("Удалить пространство?", "Delete space?")}
          label={tr("Удалить пространство", "Delete space")}
          danger
          close={() => setOpen(false)}
          committed={reload}
          done={deleted}
          submit={() => write(endpoint, "DELETE")}
          cascade={{
            code: "space_has_projects",
            acknowledgement: tr(
              "Удалить пространство «{name}» вместе со всеми проектами, задачами и вложениями без возможности восстановления.",
              "Permanently delete space “{name}” along with all its projects, tasks, and attachments.",
              { name },
            ),
            submit: () => write(endpoint + "?delete_contents=true", "DELETE"),
          }}
        >
          <p>
            {locale === "en" ? (
              <>
                Space “<strong>{name}</strong>” will disappear for all members.
                This cannot be undone.
              </>
            ) : (
              <>
                Пространство «<strong>{name}</strong>» исчезнет у всех
                участников. Восстановить его будет невозможно.
              </>
            )}
          </p>
        </FormDialog>
      )}
    </>
  );
}
export function BoardSettings({
  board,
  path,
  reload,
  deleted,
  children,
}: {
  children?: ReactNode;
  board: Board;
  path: string;
  reload: () => void;
  deleted: () => void;
}) {
  const { tr } = useTr();
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const menu = useActionPopup(trigger, popup);
  type Action =
    "rename" | "delete" | "columns" | "applyTemplate" | "saveTemplate";
  const [action, setAction] = useState<Action | null>(null);
  const [templateBusy, setTemplateBusy] = useState(false);
  const [templateError, setTemplateError] = useState("");
  const spaceId = spaceIdFromPath(path);
  function open(next: Action) {
    menu.close();
    trigger.current?.focus();
    setTemplateError("");
    setAction(next);
  }
  function finishRename() {
    setAction(null);
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) trigger.current?.focus();
    });
  }
  if (action === "rename") {
    return (
      <InlineNameForm
        initialValue={board.name}
        label={tr("Название доски", "Board name")}
        action={tr("Сохранить название доски", "Save board name")}
        cancelLabel={tr("Отменить переименование", "Cancel rename")}
        mark={<Icon name="board" size={15} />}
        save={(name) => write("/api" + path, "PATCH", { name })}
        committed={reload}
        done={finishRename}
        cancel={finishRename}
      />
    );
  }
  return (
    <>
      {children}
      <IconButton
        ref={trigger}
        icon="more"
        label={tr("Действия с доской", "Board actions")}
        aria-expanded={menu.open}
        aria-controls={id}
        onClick={menu.toggle}
      />
      <div
        popover={hasPopover() ? "manual" : undefined}
        hidden={!menu.open}
        data-open={menu.open || undefined}
        id={id}
        ref={popup}
        className="board-settings-popover"
      >
        <Button variant="quiet" onClick={() => open("rename")}>
          <Icon name="edit" size={15} />{" "}
          {tr("Переименовать доску", "Rename board")}
        </Button>
        {board.columns.length > 0 && (
          <Button variant="quiet" onClick={() => open("columns")}>
            <Icon name="gear" size={15} />{" "}
            {tr("Колонки и статусы", "Columns & statuses")}
          </Button>
        )}
        <Button variant="quiet" onClick={() => open("applyTemplate")}>
          <Icon name="board" size={15} />{" "}
          {tr("Добавить из шаблона", "Add from template")}
        </Button>
        {board.columns.length > 0 && (
          <Button variant="quiet" onClick={() => open("saveTemplate")}>
            <Icon name="copy" size={15} />{" "}
            {tr("Сохранить как шаблон", "Save as template")}
          </Button>
        )}
        <Button variant="danger" onClick={() => open("delete")}>
          <Icon name="trash" size={15} /> {tr("Удалить доску", "Delete board")}
        </Button>
      </div>
      {action === "delete" && (
        <FormDialog
          title={tr("Удалить доску «{name}»?", "Delete board “{name}”?", {
            name: board.name,
          })}
          label={tr("Удалить доску", "Delete board")}
          danger
          close={() => setAction(null)}
          committed={reload}
          done={deleted}
          submit={() => write("/api" + path, "DELETE")}
        >
          <p>
            {tr(
              "Пустая доска будет удалена навсегда. Если на ней есть колонки, сначала удалите их.",
              "An empty board will be permanently deleted. If it still has columns, delete them first.",
            )}
          </p>
        </FormDialog>
      )}
      {action === "columns" && (
        <Dialog
          title={tr("Колонки и статусы", "Columns & statuses")}
          close={() => setAction(null)}
        >
          <ColumnSettings board={board} path={path} reload={reload} />
        </Dialog>
      )}
      {action === "applyTemplate" && (
        <Dialog
          variant="editor"
          title={tr("Добавить колонки из шаблона", "Add columns from template")}
          close={() => {
            if (!templateBusy) setAction(null);
          }}
          dismissible={!templateBusy}
        >
          <p className="column-settings-hint">
            {tr(
              "Новые колонки добавятся в конец доски. Колонки с уже существующими названиями будут пропущены.",
              "New columns will be appended to this board. Columns with names already on the board are skipped.",
            )}
          </p>
          {templateError && <Feedback kind="error">{templateError}</Feedback>}
          <ColumnTemplateBuilder
            spaceId={spaceId}
            currentBoardId={board.id}
            existingNames={board.columns.map((c) => c.name)}
            busy={templateBusy}
            onApply={async (columns) => {
              setTemplateBusy(true);
              setTemplateError("");
              try {
                await applyBoardColumns(path, columns);
                reload();
                setAction(null);
              } catch (cause) {
                setTemplateError(problem(cause));
              } finally {
                setTemplateBusy(false);
              }
            }}
            secondaryAction={
              <Button
                variant="quiet"
                disabled={templateBusy}
                onClick={() => setAction(null)}
              >
                {tr("Отмена", "Cancel")}
              </Button>
            }
          />
        </Dialog>
      )}
      {action === "saveTemplate" && (
        <SaveColumnTemplateDialog
          spaceId={spaceId}
          defaultName={board.name}
          columns={board.columns.map((c) => ({
            name: c.name,
            is_complete: c.is_complete,
          }))}
          close={() => setAction(null)}
        />
      )}
    </>
  );
}

function ColumnEditor({
  column,
  columnsCount,
  path,
  reload,
  onDelete,
  onDone,
}: {
  column: Board["columns"][number];
  columnsCount: number;
  path: string;
  reload: () => void;
  onDelete: () => void;
  onDone?: () => void;
}) {
  const { tr } = useTr();
  const switchId = useId();
  const [name, setName] = useState(column.name);
  const [prevName, setPrevName] = useState(column.name);
  const [position, setPosition] = useState(column.position);
  const [prevPosition, setPrevPosition] = useState(column.position);
  const [checked, setChecked] = useState(column.is_complete);
  const [prevComplete, setPrevComplete] = useState(column.is_complete);
  const [saving, setSaving] = useState(false);
  const [completionBusy, setCompletionBusy] = useState(false);
  const [error, setError] = useState("");
  const pending = useRef(false);

  if (prevName !== column.name) {
    setPrevName(column.name);
    if (!saving) setName(column.name);
  }
  if (prevPosition !== column.position) {
    setPrevPosition(column.position);
    if (!saving) setPosition(column.position);
  }
  if (prevComplete !== column.is_complete) {
    setPrevComplete(column.is_complete);
    if (!completionBusy) setChecked(column.is_complete);
  }

  const trimmedName = name.trim();
  const nameChanged = trimmedName !== column.name;
  const positionChanged = position !== column.position;
  const hasFieldChanges = nameChanged || positionChanged;

  async function toggleComplete(next: boolean) {
    if (pending.current) return;
    pending.current = true;
    setCompletionBusy(true);
    setError("");
    setChecked(next);
    try {
      await setColumn(path, column.id, { is_complete: next });
      reload();
    } catch (cause) {
      setChecked(column.is_complete);
      setError(problem(cause));
    } finally {
      pending.current = false;
      setCompletionBusy(false);
    }
  }

  async function saveFields() {
    if (saving || !trimmedName || !hasFieldChanges) return;
    setSaving(true);
    setError("");
    try {
      if (nameChanged) {
        await setColumn(path, column.id, { name: trimmedName });
      }
      if (positionChanged) {
        await moveColumn(path, column.id, position);
      }
      reload();
      onDone?.();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setSaving(false);
    }
  }

  return (
    <form
      className="column-editor"
      onSubmit={(e) => {
        e.preventDefault();
        void saveFields();
      }}
    >
      <div className="column-editor-row">
        <label className="column-name-field">
          {tr("Название", "Name")}
          <span className="column-name-input">
            <StatusMark done={checked} index={column.position} />
            <input
              type="text"
              required
              value={name}
              disabled={saving}
              onChange={(e) => {
                setName(e.target.value);
                setError("");
              }}
            />
          </span>
        </label>
        <label className="column-pos-field">
          {tr("Позиция", "Position")}
          <select
            value={String(position)}
            disabled={saving || columnsCount <= 1}
            onChange={(e) => {
              setPosition(Number(e.target.value));
              setError("");
            }}
          >
            {Array.from({ length: columnsCount }, (_, i) => (
              <option key={i} value={String(i)}>
                {i + 1}
              </option>
            ))}
          </select>
        </label>
      </div>

      <label
        htmlFor={switchId}
        aria-label={tr("Завершающий статус", "Completion status")}
        className="column-switch-card"
        data-checked={checked || undefined}
      >
        <span className="column-switch-copy">
          <b>{tr("Завершающий статус", "Completion status")}</b>
          <small>
            {tr(
              "Задачи в этой колонке считаются закрытыми и исчезают из «Сроков»",
              "Tasks in this column count as completed and leave Deadlines",
            )}
          </small>
        </span>
        <span className="column-switch">
          <input
            id={switchId}
            type="checkbox"
            checked={checked}
            disabled={completionBusy}
            onChange={(e) => void toggleComplete(e.target.checked)}
          />
          <span className="column-switch-track" aria-hidden="true" />
        </span>
      </label>

      {error && <Feedback kind="error">{error}</Feedback>}

      <div className="column-editor-footer">
        <Button
          variant="danger"
          disabled={saving || completionBusy}
          onClick={onDelete}
        >
          <Icon name="trash" size={14} />
          {tr("Удалить", "Delete")}
        </Button>
        {hasFieldChanges ? (
          <Button
            type="submit"
            variant="primary"
            disabled={saving || !trimmedName}
            aria-busy={saving}
          >
            {tr("Сохранить", "Save")}
          </Button>
        ) : (
          onDone && (
            <Button variant="secondary" onClick={onDone}>
              {tr("Готово", "Done")}
            </Button>
          )
        )}
      </div>
    </form>
  );
}

export function ColumnSettingsDialog({
  board,
  columnId,
  path,
  reload,
  close,
}: {
  board: Board;
  columnId: string;
  path: string;
  reload: () => void;
  close: () => void;
}) {
  const { tr } = useTr();
  const [confirmDelete, setConfirmDelete] = useState(false);
  const opener = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (document.activeElement instanceof HTMLElement) {
      opener.current = document.activeElement;
    }
  }, []);
  const column = board.columns.find((c) => c.id === columnId);
  useEffect(() => {
    if (!column) close();
  }, [column, close]);
  function finish() {
    close();
    requestAnimationFrame(() => {
      if (
        document.activeElement === document.body &&
        opener.current?.isConnected
      ) {
        opener.current.focus();
      }
    });
  }
  if (!column) return null;
  if (confirmDelete) {
    return (
      <FormDialog
        title={tr("Удалить статус «{name}»?", "Delete status “{name}”?", {
          name: column.name,
        })}
        label={tr("Удалить статус", "Delete status")}
        danger
        close={() => setConfirmDelete(false)}
        committed={reload}
        done={finish}
        submit={() => write("/api" + path + "/columns/" + column.id, "DELETE")}
      >
        <p>
          {tr(
            "Статус (колонка) будет удалён навсегда. Если в нём есть задачи, сначала перенесите их в другой статус.",
            "This status column will be permanently deleted. If it contains tasks, move them to another status first.",
          )}
        </p>
      </FormDialog>
    );
  }
  return (
    <Dialog title={tr("Настройки статуса", "Status settings")} close={finish}>
      <p className="column-settings-hint">
        {tr(
          "Колонка доски задаёт статус задач в ней.",
          "This board column defines the status of tasks inside it.",
        )}
      </p>
      <ColumnEditor
        column={column}
        columnsCount={board.columns.length}
        path={path}
        reload={reload}
        onDelete={() => setConfirmDelete(true)}
        onDone={finish}
      />
    </Dialog>
  );
}

function ColumnSettings({
  board,
  path,
  reload,
}: {
  board: Board;
  path: string;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [deleting, setDeleting] = useState<string | null>(null);
  const selected = deleting
    ? board.columns.find((c) => c.id === deleting)
    : null;
  return (
    <>
      <p className="column-settings-hint">
        {tr(
          "Каждая колонка на доске задаёт статус задачи. Перетаскивайте карточки между колонками, чтобы менять статус.",
          "Each column on the board defines a task status. Move cards between columns to change their status.",
        )}
      </p>
      {board.columns.map((c) => (
        <Disclosure
          key={c.id}
          label={tr("{name} · настройки статуса", "{name} · status settings", {
            name: c.name,
          })}
          icon="board"
        >
          <ColumnEditor
            column={c}
            columnsCount={board.columns.length}
            path={path}
            reload={reload}
            onDelete={() => setDeleting(c.id)}
          />
        </Disclosure>
      ))}
      {selected && (
        <FormDialog
          title={tr("Удалить статус «{name}»?", "Delete status “{name}”?", {
            name: selected.name,
          })}
          label={tr("Удалить статус", "Delete status")}
          danger
          close={() => setDeleting(null)}
          committed={reload}
          submit={() =>
            write("/api" + path + "/columns/" + selected.id, "DELETE")
          }
        >
          <p>
            {tr(
              "Статус (колонка) будет удалён навсегда. Если в нём есть задачи, сначала перенесите их в другой статус.",
              "This status column will be permanently deleted. If it contains tasks, move them to another status first.",
            )}
          </p>
        </FormDialog>
      )}
    </>
  );
}
