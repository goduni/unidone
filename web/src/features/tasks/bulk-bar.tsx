import { useState } from "react";
import { Picker } from "../../shared/picker";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import type { TaskPriority } from "../../shared/labels";
import { Button, Dialog, Feedback, Icon } from "../../shared/ui";
import { assigneeChoices, columnChoices, priorityChoices } from "./choices";
import {
  bulkEditTasks,
  type BoardInfo,
  type BulkEditPayload,
  type ProjectData,
  type ProjectLabel,
} from "./model";

const PROMPT = "__prompt__";
const UNASSIGNED = "__unassigned__";

type Props = {
  project: string;
  boardId: string;
  selectedIds: string[];
  columns: BoardInfo["columns"];
  boards: BoardInfo[];
  people: ProjectData["people"];
  labels: ProjectLabel[];
  clear: () => void;
  reload: () => void;
};

type LabelMode = "add" | "remove" | "replace";

export function BulkActionBar({
  project,
  boardId,
  selectedIds,
  columns,
  boards,
  people,
  labels,
  clear,
  reload,
}: Props) {
  const { locale, tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"labels" | "board" | null>(null);
  const otherBoards = boards.filter(
    (entry) => entry.id !== boardId && entry.columns.length > 0,
  );

  async function apply(changes: Omit<BulkEditPayload, "task_ids">) {
    setBusy(true);
    setError(null);
    try {
      await bulkEditTasks(project, { task_ids: selectedIds, ...changes });
      setDialog(null);
      clear();
      reload();
    } catch (caught) {
      setError(problem(caught));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      className="bulk-bar"
      aria-label={tr("Массовые действия над задачами", "Bulk task actions")}
    >
      <div className="bulk-bar-row">
        <span className="bulk-count">
          {tr("Выбрано:", "Selected:")} <b>{selectedIds.length}</b>
        </span>
        <div className="bulk-controls">
          {columns.length > 0 && (
            <Picker
              label={tr(
                "Сменить статус выбранных задач",
                "Change status of selected tasks",
              )}
              hideLabel
              disabled={busy}
              value={PROMPT}
              options={[
                { value: PROMPT, label: tr("Статус…", "Status…") },
                ...columnChoices(columns),
              ]}
              onChange={(value) => {
                if (value !== PROMPT) void apply({ column_id: value });
              }}
            />
          )}
          <Picker
            label={tr(
              "Сменить приоритет выбранных задач",
              "Change priority of selected tasks",
            )}
            hideLabel
            disabled={busy}
            value={PROMPT}
            options={[
              { value: PROMPT, label: tr("Приоритет…", "Priority…") },
              ...priorityChoices(),
            ]}
            onChange={(value) => {
              if (value !== PROMPT)
                void apply({ priority: value as TaskPriority });
            }}
          />
          <Picker
            label={tr(
              "Назначить исполнителя выбранным задачам",
              "Assign selected tasks",
            )}
            hideLabel
            searchable
            disabled={busy}
            value={PROMPT}
            options={[
              { value: PROMPT, label: tr("Исполнитель…", "Assignee…") },
              ...assigneeChoices(people, null, locale).map((choice) =>
                choice.value === "" ? { ...choice, value: UNASSIGNED } : choice,
              ),
            ]}
            onChange={(value) => {
              if (value === PROMPT) return;
              void apply({
                assignee_id: value === UNASSIGNED ? null : value,
              });
            }}
          />
          {labels.length > 0 && (
            <Button
              variant="secondary"
              disabled={busy}
              onClick={() => {
                setError(null);
                setDialog("labels");
              }}
            >
              {tr("Метки…", "Labels…")}
            </Button>
          )}
          {otherBoards.length > 0 && (
            <Button
              variant="secondary"
              disabled={busy}
              onClick={() => {
                setError(null);
                setDialog("board");
              }}
            >
              <Icon name="board" size={14} />
              {tr("На доску…", "Move to board…")}
            </Button>
          )}
        </div>
        <Button
          variant="quiet"
          className="bulk-clear"
          disabled={busy}
          onClick={clear}
        >
          <Icon name="close" size={13} />
          {tr("Снять выбор", "Clear selection")}
        </Button>
      </div>
      {error && <Feedback kind="error">{error}</Feedback>}
      {dialog === "labels" && (
        <BulkLabelsDialog
          count={selectedIds.length}
          labels={labels}
          busy={busy}
          error={error}
          close={() => setDialog(null)}
          apply={(mode, picked) => {
            if (mode === "replace") return apply({ label_ids: picked });
            if (mode === "add") return apply({ add_label_ids: picked });
            return apply({ remove_label_ids: picked });
          }}
        />
      )}
      {dialog === "board" && (
        <BulkMoveBoardDialog
          count={selectedIds.length}
          boards={otherBoards}
          busy={busy}
          error={error}
          close={() => setDialog(null)}
          apply={(columnId) => apply({ column_id: columnId })}
        />
      )}
    </section>
  );
}

function BulkLabelsDialog({
  count,
  labels,
  busy,
  error,
  close,
  apply,
}: {
  count: number;
  labels: ProjectLabel[];
  busy: boolean;
  error: string | null;
  close: () => void;
  apply: (mode: LabelMode, picked: string[]) => Promise<void>;
}) {
  const { tr, plural } = useTr();
  const [mode, setMode] = useState<LabelMode>("add");
  const [picked, setPicked] = useState<string[]>([]);
  const canSubmit = mode === "replace" || picked.length > 0;

  function toggle(id: string) {
    setPicked((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  }

  return (
    <Dialog
      title={tr("Метки для {count} {tasks}", "Labels for {count} {tasks}", {
        count,
        tasks: plural(count, ["задачи", "задач", "задач"], ["task", "tasks"]),
      })}
      close={close}
    >
      <div className="bulk-dialog-body">
        <Picker
          label={tr("Действие с метками", "Label action")}
          value={mode}
          onChange={(next) => setMode(next as LabelMode)}
          options={[
            {
              value: "add",
              label: tr("Добавить к существующим", "Add to existing"),
            },
            {
              value: "remove",
              label: tr("Снять выбранные метки", "Remove selected labels"),
            },
            {
              value: "replace",
              label: tr("Заменить все метки", "Replace all labels"),
            },
          ]}
        />
        <fieldset
          className="bulk-label-list"
          aria-label={tr("Выберите метки", "Select labels")}
        >
          {labels.map((label) => (
            <label key={label.id} className="tick bulk-label-option">
              <input
                type="checkbox"
                checked={picked.includes(label.id)}
                onChange={() => toggle(label.id)}
              />
              <span className="label-chip" data-color={label.color}>
                {label.name}
              </span>
            </label>
          ))}
        </fieldset>
        {error && <Feedback kind="error">{error}</Feedback>}
        <div className="bulk-dialog-actions">
          <Button variant="quiet" disabled={busy} onClick={close}>
            {tr("Отмена", "Cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={busy || !canSubmit}
            onClick={() => void apply(mode, picked)}
          >
            {busy ? tr("Сохраняем…", "Saving…") : tr("Применить", "Apply")}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}

function BulkMoveBoardDialog({
  count,
  boards,
  busy,
  error,
  close,
  apply,
}: {
  count: number;
  boards: BoardInfo[];
  busy: boolean;
  error: string | null;
  close: () => void;
  apply: (columnId: string) => Promise<void>;
}) {
  const { tr, plural } = useTr();
  const [targetBoardId, setTargetBoardId] = useState(boards[0]?.id ?? "");
  const selectedBoard =
    boards.find((entry) => entry.id === targetBoardId) ?? boards[0];
  const sortedColumns = selectedBoard
    ? [...selectedBoard.columns].sort((a, b) => a.position - b.position)
    : [];
  const [targetColumnId, setTargetColumnId] = useState(
    sortedColumns[0]?.id ?? "",
  );
  const activeColumnId = sortedColumns.some((col) => col.id === targetColumnId)
    ? targetColumnId
    : (sortedColumns[0]?.id ?? "");

  return (
    <Dialog
      title={tr(
        "Перенести {count} {tasks} на доску",
        "Move {count} {tasks} to a board",
        {
          count,
          tasks: plural(
            count,
            ["задачу", "задачи", "задач"],
            ["task", "tasks"],
          ),
        },
      )}
      close={close}
    >
      <div className="bulk-dialog-body">
        <Picker
          label={tr("Целевая доска", "Target board")}
          searchable
          value={selectedBoard?.id ?? ""}
          options={boards.map((entry) => ({
            value: entry.id,
            label: entry.name,
            leading: <Icon name="board" size={15} />,
          }))}
          onChange={(nextBoardId) => {
            setTargetBoardId(nextBoardId);
            const nextBoard = boards.find((entry) => entry.id === nextBoardId);
            const firstColumn = nextBoard
              ? [...nextBoard.columns].sort(
                  (a, b) => a.position - b.position,
                )[0]
              : undefined;
            setTargetColumnId(firstColumn?.id ?? "");
          }}
        />
        <Picker
          label={tr("Колонка", "Column")}
          value={activeColumnId}
          options={columnChoices(sortedColumns)}
          onChange={setTargetColumnId}
        />
        {error && <Feedback kind="error">{error}</Feedback>}
        <div className="bulk-dialog-actions">
          <Button variant="quiet" disabled={busy} onClick={close}>
            {tr("Отмена", "Cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={busy || !activeColumnId}
            onClick={() => void apply(activeColumnId)}
          >
            {busy ? tr("Переносим…", "Moving…") : tr("Перенести", "Move")}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
