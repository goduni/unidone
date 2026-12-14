import { useState, type FormEvent, type ReactNode } from "react";
import {
  EMPTY_SPACE_TEMPLATES,
  MAX_TEMPLATE_COLUMNS,
  builtinColumnTemplates,
  createSpaceColumnTemplate,
  deleteSpaceColumnTemplate,
  fetchSpaceColumnTemplates,
  planColumnAdditions,
  type ColumnSpec,
  type PlannedColumn,
  type SpaceColumnTemplates,
} from "./column-templates";
import { problem } from "./http";
import { useTr } from "./i18n";
import { useRead } from "./read";
import { Button, Dialog, Feedback, Icon, StatusMark } from "./ui";

type DraftRow = { key: number; name: string; is_complete: boolean };
type SourceTab = "builtin" | "space" | "board";
type TemplateSource =
  { kind: "none" } | { kind: "builtin" | "space" | "board"; id: string };

let draftKeySeq = 1;

function nextDraftKey(): number {
  return draftKeySeq++;
}

function toDrafts(columns: readonly ColumnSpec[]): DraftRow[] {
  return columns.map((col) => ({
    key: nextDraftKey(),
    name: col.name,
    is_complete: col.is_complete,
  }));
}

function toCleanSpecs(rows: readonly DraftRow[]): ColumnSpec[] {
  return planColumnAdditions(rows, []).addable;
}

function useSpaceColumnTemplates(spaceId: string): {
  data: SpaceColumnTemplates;
  reload: () => void;
} {
  const read = useRead(
    "space:column-templates:" + spaceId,
    (signal) => fetchSpaceColumnTemplates(spaceId, signal),
    true,
  );
  return {
    data:
      read.state.status === "ready" ? read.state.value : EMPTY_SPACE_TEMPLATES,
    reload: read.reload,
  };
}

function ColumnPreviewPills({
  items,
}: {
  items: readonly (PlannedColumn & { key?: number })[];
}) {
  const { tr } = useTr();
  const visible = items.filter((item) => item.spec.name.trim().length > 0);
  if (visible.length === 0) return null;
  return (
    <ul
      className="board-setup-preview"
      aria-label={tr("Состав колонок шаблона", "Template columns")}
    >
      {visible.map((item, index) => (
        <li
          key={item.key ?? `${item.spec.name}-${index}`}
          data-duplicate={item.duplicate || undefined}
        >
          <StatusMark done={item.spec.is_complete} index={index} />
          <span>{item.spec.name.trim()}</span>
          {item.duplicate && (
            <small className="template-dup-tag">
              {tr("уже есть", "exists")}
            </small>
          )}
        </li>
      ))}
    </ul>
  );
}

function CardColumnsStrip({ columns }: { columns: readonly ColumnSpec[] }) {
  return (
    <span className="template-card-flow" aria-hidden="true">
      {columns.map((col, index) => (
        <span key={`${col.name}-${index}`} className="template-card-stage">
          <StatusMark done={col.is_complete} index={index} />
          <span>{col.name}</span>
        </span>
      ))}
    </span>
  );
}

function TemplateCard({
  title,
  subtitle,
  columns,
  active,
  disabled,
  onSelect,
  onDelete,
  deleteLabel,
}: {
  title: string;
  subtitle?: string;
  columns: readonly ColumnSpec[];
  active: boolean;
  disabled: boolean;
  onSelect: () => void;
  onDelete?: (() => void) | undefined;
  deleteLabel?: string | undefined;
}) {
  return (
    <div className="template-card-slot" data-active={active || undefined}>
      <button
        type="button"
        aria-pressed={active}
        className="template-card"
        data-active={active || undefined}
        disabled={disabled}
        onClick={onSelect}
      >
        <span className="template-card-head">
          <strong>{title}</strong>
          <span className="template-card-meta">
            <span className="template-card-count">{columns.length}</span>
            {active && (
              <span className="template-card-check" aria-hidden="true">
                <Icon name="check" size={11} />
              </span>
            )}
          </span>
        </span>
        {subtitle && <span className="template-card-desc">{subtitle}</span>}
        <CardColumnsStrip columns={columns} />
      </button>
      {onDelete && (
        <button
          type="button"
          className="template-card-del"
          disabled={disabled}
          aria-label={deleteLabel}
          onClick={onDelete}
        >
          <Icon name="trash" size={12} />
        </button>
      )}
    </div>
  );
}

function InlineColumnList({
  drafts,
  planned,
  busy,
  onUpdate,
  onMove,
  onRemove,
  onAdd,
  onCollapse,
}: {
  drafts: readonly DraftRow[];
  planned: readonly PlannedColumn[];
  busy: boolean;
  onUpdate: (rowKey: number, patch: Partial<ColumnSpec>) => void;
  onMove: (index: number, delta: -1 | 1) => void;
  onRemove: (rowKey: number) => void;
  onAdd: () => void;
  onCollapse: () => void;
}) {
  const { tr } = useTr();
  return (
    <div className="template-editor">
      <ul className="template-editor-list">
        {drafts.map((row, index) => {
          const duplicate = planned[index]?.duplicate ?? false;
          return (
            <li
              key={row.key}
              className="template-editor-row"
              data-duplicate={duplicate || undefined}
            >
              <button
                type="button"
                className="col-complete-toggle"
                aria-pressed={row.is_complete}
                disabled={busy}
                aria-label={tr("Завершающий статус", "Completion status")}
                title={
                  row.is_complete
                    ? tr(
                        "Завершающий статус (задачи считаются закрытыми)",
                        "Completion status (tasks count as done)",
                      )
                    : tr(
                        "Сделать завершающим статусом",
                        "Mark as completion status",
                      )
                }
                onClick={() =>
                  onUpdate(row.key, { is_complete: !row.is_complete })
                }
              >
                <StatusMark done={row.is_complete} index={index} />
              </button>
              <input
                type="text"
                value={row.name}
                maxLength={80}
                disabled={busy}
                placeholder={tr("Название колонки", "Column name")}
                aria-label={tr("Название колонки", "Column name")}
                onChange={(e) => onUpdate(row.key, { name: e.target.value })}
              />
              {duplicate && (
                <span className="template-dup-tag">
                  {tr("уже есть", "exists")}
                </span>
              )}
              <div className="template-row-controls">
                <button
                  type="button"
                  className="template-step-btn"
                  disabled={busy || index === 0}
                  aria-label={tr("Выше", "Move up")}
                  onClick={() => onMove(index, -1)}
                >
                  ↑
                </button>
                <button
                  type="button"
                  className="template-step-btn"
                  disabled={busy || index === drafts.length - 1}
                  aria-label={tr("Ниже", "Move down")}
                  onClick={() => onMove(index, 1)}
                >
                  ↓
                </button>
                <button
                  type="button"
                  className="template-step-btn"
                  disabled={busy || drafts.length <= 1}
                  aria-label={tr("Убрать колонку", "Remove column")}
                  onClick={() => onRemove(row.key)}
                >
                  <Icon name="close" size={12} />
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      <div className="template-editor-bar">
        {drafts.length < MAX_TEMPLATE_COLUMNS && (
          <Button variant="quiet" disabled={busy} onClick={onAdd}>
            <Icon name="plus" size={13} />
            {tr("Добавить колонку", "Add column")}
          </Button>
        )}
        <Button variant="quiet" disabled={busy} onClick={onCollapse}>
          {tr("Готово", "Done")}
        </Button>
      </div>
    </div>
  );
}

function TemplatePickerCore({
  spaceId,
  currentBoardId,
  existingNames = [],
  allowEmpty = false,
  busy = false,
  onChange,
  footer,
}: {
  spaceId: string;
  currentBoardId?: string | undefined;
  existingNames?: readonly string[] | undefined;
  allowEmpty?: boolean | undefined;
  busy?: boolean | undefined;
  onChange?: ((columns: ColumnSpec[]) => void) | undefined;
  footer?: ((addable: ColumnSpec[]) => ReactNode) | undefined;
}) {
  const { locale, tr } = useTr();
  const builtins = builtinColumnTemplates(locale);

  const [prevLocale, setPrevLocale] = useState(locale);
  const [tab, setTab] = useState<SourceTab>("builtin");
  const [source, setSource] = useState<TemplateSource>(() =>
    allowEmpty ? { kind: "none" } : { kind: "builtin", id: "basic" },
  );
  const [drafts, setDrafts] = useState<DraftRow[]>(() =>
    allowEmpty ? [] : toDrafts(builtins[0]!.columns),
  );
  const [editingList, setEditingList] = useState(false);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [localError, setLocalError] = useState("");

  if (prevLocale !== locale) {
    setPrevLocale(locale);
    if (source.kind === "builtin" && !editingList) {
      const next = builtins.find((t) => t.id === source.id) ?? builtins[0]!;
      const nextDrafts = toDrafts(next.columns);
      setDrafts(nextDrafts);
      onChange?.(toCleanSpecs(nextDrafts));
    }
  }

  const { data: spaceData, reload: reloadTemplates } =
    useSpaceColumnTemplates(spaceId);
  const copyableBoards = spaceData.boards.filter(
    (b) => b.board_id !== currentBoardId,
  );
  const hasSpaceTemplates = spaceData.templates.length > 0;
  const hasCopyableBoards = copyableBoards.length > 0;
  const activeTab: SourceTab =
    tab === "space" && !hasSpaceTemplates
      ? "builtin"
      : tab === "board" && !hasCopyableBoards
        ? "builtin"
        : tab;

  function applyDrafts(next: DraftRow[]) {
    setDrafts(next);
    onChange?.(toCleanSpecs(next));
  }

  function pickSource(next: TemplateSource, columns: readonly ColumnSpec[]) {
    setSource(next);
    setLocalError("");
    if (next.kind === "none") {
      setEditingList(false);
      applyDrafts([]);
      return;
    }
    applyDrafts(toDrafts(columns));
  }

  function toggleCard(next: TemplateSource, columns: readonly ColumnSpec[]) {
    if (
      allowEmpty &&
      source.kind === next.kind &&
      source.kind !== "none" &&
      next.kind !== "none" &&
      source.id === next.id
    ) {
      pickSource({ kind: "none" }, []);
      return;
    }
    pickSource(next, columns);
  }

  const { rows: planned, addable } = planColumnAdditions(drafts, existingNames);

  async function removeSpaceTemplate(templateId: string) {
    if (deletingId) return;
    setDeletingId(templateId);
    setLocalError("");
    try {
      await deleteSpaceColumnTemplate(spaceId, templateId);
      if (source.kind === "space" && source.id === templateId) {
        if (allowEmpty) {
          pickSource({ kind: "none" }, []);
        } else {
          pickSource({ kind: "builtin", id: "basic" }, builtins[0]!.columns);
        }
      }
      reloadTemplates();
    } catch (cause) {
      setLocalError(problem(cause));
    } finally {
      setDeletingId(null);
    }
  }

  function updateRow(rowKey: number, patch: Partial<ColumnSpec>) {
    applyDrafts(
      drafts.map((row) => (row.key === rowKey ? { ...row, ...patch } : row)),
    );
  }

  function moveRow(index: number, delta: -1 | 1) {
    const target = index + delta;
    if (target < 0 || target >= drafts.length) return;
    const copy = [...drafts];
    const [moved] = copy.splice(index, 1);
    if (moved) copy.splice(target, 0, moved);
    applyDrafts(copy);
  }

  function removeRow(rowKey: number) {
    applyDrafts(drafts.filter((row) => row.key !== rowKey));
  }

  function addRow() {
    if (drafts.length >= MAX_TEMPLATE_COLUMNS) return;
    applyDrafts([
      ...drafts,
      { key: nextDraftKey(), name: "", is_complete: false },
    ]);
  }

  return (
    <div className="template-picker">
      {(allowEmpty || hasSpaceTemplates || hasCopyableBoards) && (
        <div className="template-picker-bar">
          {hasSpaceTemplates || hasCopyableBoards ? (
            <div
              className="template-source-tabs"
              role="tablist"
              aria-label={tr("Источник шаблонов", "Template source")}
            >
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "builtin"}
                className="template-source-tab"
                data-active={activeTab === "builtin" || undefined}
                disabled={busy}
                onClick={() => setTab("builtin")}
              >
                {tr("Шаблоны", "Templates")}
              </button>
              {hasSpaceTemplates && (
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === "space"}
                  className="template-source-tab"
                  data-active={activeTab === "space" || undefined}
                  disabled={busy}
                  onClick={() => setTab("space")}
                >
                  {tr("Свои", "Saved")}
                  <span className="template-tab-count">
                    {spaceData.templates.length}
                  </span>
                </button>
              )}
              {hasCopyableBoards && (
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === "board"}
                  className="template-source-tab"
                  data-active={activeTab === "board" || undefined}
                  disabled={busy}
                  onClick={() => setTab("board")}
                >
                  {tr("С другой доски", "From board")}
                  <span className="template-tab-count">
                    {copyableBoards.length}
                  </span>
                </button>
              )}
            </div>
          ) : (
            <span className="template-picker-heading">
              {tr("Стартовые колонки", "Starter columns")}
            </span>
          )}

          {allowEmpty && (
            <button
              type="button"
              className="template-empty-toggle"
              aria-pressed={source.kind === "none"}
              data-active={source.kind === "none" || undefined}
              disabled={busy}
              onClick={() => pickSource({ kind: "none" }, [])}
            >
              {source.kind === "none" && <Icon name="check" size={12} />}
              {tr("Пустая доска", "Empty board")}
            </button>
          )}
        </div>
      )}

      <div className="template-card-grid">
        {activeTab === "builtin" &&
          builtins.map((preset) => (
            <TemplateCard
              key={`builtin:${preset.id}`}
              title={preset.name}
              subtitle={preset.summary}
              columns={preset.columns}
              active={source.kind === "builtin" && source.id === preset.id}
              disabled={busy}
              onSelect={() =>
                toggleCard({ kind: "builtin", id: preset.id }, preset.columns)
              }
            />
          ))}
        {activeTab === "space" &&
          spaceData.templates.map((tpl) => (
            <TemplateCard
              key={`space:${tpl.id}`}
              title={tpl.name}
              columns={tpl.columns}
              active={source.kind === "space" && source.id === tpl.id}
              disabled={busy || deletingId === tpl.id}
              onSelect={() =>
                toggleCard({ kind: "space", id: tpl.id }, tpl.columns)
              }
              onDelete={
                tpl.can_delete
                  ? () => void removeSpaceTemplate(tpl.id)
                  : undefined
              }
              deleteLabel={tr(
                "Удалить шаблон «{name}»",
                "Delete template “{name}”",
                { name: tpl.name },
              )}
            />
          ))}
        {activeTab === "board" &&
          copyableBoards.map((b) => (
            <TemplateCard
              key={`board:${b.board_id}`}
              title={b.board_name}
              subtitle={b.project_name}
              columns={b.columns}
              active={source.kind === "board" && source.id === b.board_id}
              disabled={busy}
              onSelect={() =>
                toggleCard({ kind: "board", id: b.board_id }, b.columns)
              }
            />
          ))}
      </div>

      {source.kind !== "none" && (
        <div className="template-selection-box">
          <div className="template-selection-head">
            <span>
              {existingNames.length > 0
                ? tr("К добавлению: {count}", "Will add: {count}", {
                    count: addable.length,
                  })
                : tr("Колонки доски ({count})", "Board columns ({count})", {
                    count: addable.length,
                  })}
            </span>
            {!editingList && (
              <button
                type="button"
                className="template-edit-toggle"
                disabled={busy}
                onClick={() => setEditingList(true)}
              >
                <Icon name="edit" size={12} />
                {tr("Подправить", "Customize")}
              </button>
            )}
          </div>
          {!editingList ? (
            <ColumnPreviewPills
              items={planned.map((item, index) => ({
                ...item,
                key: drafts[index]?.key ?? index,
              }))}
            />
          ) : (
            <InlineColumnList
              drafts={drafts}
              planned={planned}
              busy={busy}
              onUpdate={updateRow}
              onMove={moveRow}
              onRemove={removeRow}
              onAdd={addRow}
              onCollapse={() => setEditingList(false)}
            />
          )}
        </div>
      )}

      {localError && <Feedback kind="error">{localError}</Feedback>}
      {footer?.(addable)}
    </div>
  );
}

export function ColumnTemplateSelect({
  spaceId,
  onChange,
}: {
  spaceId: string;
  onChange: (columns: ColumnSpec[]) => void;
}) {
  return (
    <TemplatePickerCore spaceId={spaceId} allowEmpty onChange={onChange} />
  );
}

export function ColumnTemplateBuilder({
  spaceId,
  currentBoardId,
  existingNames = [],
  busy = false,
  onApply,
  secondaryAction,
}: {
  spaceId: string;
  currentBoardId?: string;
  existingNames?: readonly string[];
  busy?: boolean;
  onApply: (columns: ColumnSpec[]) => Promise<void> | void;
  secondaryAction?: ReactNode;
}) {
  const { tr } = useTr();
  return (
    <TemplatePickerCore
      spaceId={spaceId}
      currentBoardId={currentBoardId}
      existingNames={existingNames}
      busy={busy}
      footer={(addable) => {
        const buttonText =
          existingNames.length > 0
            ? addable.length > 0
              ? tr("Добавить колонки ({count})", "Add columns ({count})", {
                  count: addable.length,
                })
              : tr("Все колонки уже есть", "All columns already exist")
            : tr("Создать колонки ({count})", "Create columns ({count})", {
                count: addable.length,
              });
        return (
          <div className="board-setup-actions">
            <Button
              variant="primary"
              disabled={busy || addable.length === 0}
              aria-busy={busy || undefined}
              onClick={() => void onApply(addable)}
            >
              <Icon name="plus" size={14} />
              {buttonText}
            </Button>
            {secondaryAction}
          </div>
        );
      }}
    />
  );
}

export function SaveColumnTemplateDialog({
  spaceId,
  defaultName,
  columns,
  close,
}: {
  spaceId: string;
  defaultName: string;
  columns: readonly ColumnSpec[];
  close: () => void;
}) {
  const { tr } = useTr();
  const [name, setName] = useState(defaultName);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || busy || columns.length === 0) return;
    setBusy(true);
    setError("");
    try {
      await createSpaceColumnTemplate(spaceId, trimmed, columns);
      close();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog
      title={tr("Сохранить колонки как шаблон", "Save columns as template")}
      close={close}
      dismissible={!busy}
    >
      <form className="workspace-dialog-form" onSubmit={(e) => void submit(e)}>
        <p className="column-settings-hint">
          {tr(
            "Шаблон появится у всех участников этого пространства при создании новых досок.",
            "This template will be available across this space when setting up new boards.",
          )}
        </p>
        <label>
          {tr("Название шаблона", "Template name")}
          <input
            name="name"
            required
            maxLength={80}
            data-initial-focus
            value={name}
            disabled={busy}
            onChange={(e) => {
              setName(e.target.value);
              setError("");
            }}
            placeholder={tr("Например: Контент-план", "e.g. Release pipeline")}
          />
        </label>
        <ColumnPreviewPills
          items={columns.map((spec) => ({ spec, duplicate: false }))}
        />
        {error && <Feedback kind="error">{error}</Feedback>}
        <div className="template-dialog-actions">
          <Button variant="quiet" disabled={busy} onClick={close}>
            {tr("Отмена", "Cancel")}
          </Button>
          <Button
            type="submit"
            variant="primary"
            disabled={busy || !name.trim()}
            aria-busy={busy || undefined}
          >
            {tr("Сохранить шаблон", "Save template")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
