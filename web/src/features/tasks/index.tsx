import { Picker } from "../../shared/picker";
import { filterPeople } from "./choices";
import { InlineField } from "../../shared/inline-field";
import { Disclosure, SearchField, ViewNav } from "../../shared/controls";
import { list } from "../../shared/decode";
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
} from "react";
import {
  hasOpenOverlay,
  isMacPlatform,
  isTypingContext,
  matchBoardShortcut,
} from "../../shared/hotkeys";
import { useCurrentMinute } from "../../shared/date";
import { useLiveEvents } from "../../shared/events";
import { useTr } from "../../shared/i18n";
import {
  PRIORITIES,
  priorityLabel,
  type TaskPriority,
} from "../../shared/labels";
import {
  Avatar,
  Button,
  Dialog,
  Feedback,
  Icon,
  IconButton,
  StatusMark,
} from "../../shared/ui";
import { TaskRow } from "./rows";
import { BulkActionBar } from "./bulk-bar";
import { TaskCalendar } from "./calendar";
import { BoardSummary } from "./summary";
import { useBoardDrag } from "./board-drag";
import { api } from "../../shared/http";
import {
  applyBoardColumns,
  spaceIdFromPath,
  type ColumnSpec,
} from "../../shared/column-templates";
import { Result, useRead } from "../../shared/read";
import type { ReactNode } from "react";
import { ColumnDraft, CreateTask, EmptyBoardSetup } from "./create";
import { QuickAddTask } from "./quick-add";
import {
  boardTask,
  member,
  board,
  assigneeLabel,
  readLabels,
  type BoardInfo,
} from "./model";
import { ListSortHeader, sortList, type ListSort } from "./list-sort";
import {
  DEFAULT_BOARD_QUERY,
  buildBoardSearch,
  getBoardLocationVersion,
  isBoardPathname,
  parseBoardSearch,
  replaceBoardSearch,
  sameBoardQuery,
  subscribePopstate,
  type BoardQueryState,
  type BoardViewMode,
} from "./board-query";
export { TaskDetails, ProjectSearch, TaskLink } from "./details";
export { ListSortHeader, sortList, type ListSort } from "./list-sort";
export {
  DEFAULT_BOARD_QUERY,
  boardReturnHref,
  buildBoardSearch,
  clearRememberedBoardSearches,
  parseBoardSearch,
  rememberBoardSearch,
  type BoardQueryState,
} from "./board-query";
export { ColumnDraft, CreateTask } from "./create";
export {
  readTasks,
  matchesTask,
  bulkEditTasks,
  type BulkEditPayload,
  type Task,
} from "./model";
export type TaskViewMode = BoardViewMode;
export async function boardTasks(
  project: string,
  id: string,
  signal: AbortSignal,
) {
  const [details, rows, people, labels] = await Promise.all([
    api("/api" + project + "/boards/" + id, { signal }).then(board),
    api("/api" + project + "/boards/" + id + "/tasks", { signal }).then(
      list(boardTask),
    ),
    api("/api" + project + "/members", { signal }).then(list(member)),
    readLabels(project, signal),
  ]);
  return {
    ...details,
    people,
    peopleById: new Map(people.map((p) => [p.user_id, p])),
    labels,
    labelsById: new Map(labels.map((label) => [label.id, label])),
    columns: [...details.columns].sort((a, b) => a.position - b.position),
    rows: rows
      .filter((t) => t.board_id === id)
      .sort((a, b) => a.position - b.position || a.number - b.number),
  };
}

type BoardProps = {
  project: string;
  projectName: string;
  projectAdmin: boolean;
  projectKey: string;
  projectAvatar: string | null;
  id: string;
  boards: BoardInfo[];
  writable: boolean;
  view: TaskViewMode;
  registerPaletteHandlers?:
    | ((handlers: {
        openCreateTask?: (() => void) | undefined;
        openShortcutsHelp?: (() => void) | undefined;
      }) => void)
    | undefined;
  columnActions?:
    | {
        create: (name: string, isComplete: boolean) => Promise<string>;
        applyBatch?: ((columns: ColumnSpec[]) => Promise<void>) | undefined;
        rename: (id: string, name: string) => Promise<void>;
        move?: ((id: string, position: number) => Promise<void>) | undefined;
      }
    | undefined;
  chooseBoard: (id: string) => void;
  createBoard?: (() => void) | undefined;
  renderColumnSettings?: (
    columnId: string,
    current: ReturnType<typeof board>,
    reload: () => void,
    close: () => void,
  ) => ReactNode;
  renderBoardSettings: (
    current: ReturnType<typeof board>,
    reload: () => void,
    selector: ReactNode,
  ) => ReactNode;
};
export function BoardTasks({
  project,
  projectName,
  projectAdmin,
  projectKey,
  projectAvatar,
  id,
  boards,
  writable,
  view,
  registerPaletteHandlers,
  chooseBoard,
  createBoard,
  renderColumnSettings,
  renderBoardSettings,
  columnActions,
}: BoardProps) {
  const { locale, tr } = useTr();
  const projectId = project.split("/projects/")[1];
  const data = useRead(
    project + "/" + id,
    (s) => boardTasks(project, id, s),
    true,
  );
  useLiveEvents(
    (event) =>
      (event.scope === "task" || event.scope === "project") &&
      (!event.project_id || event.project_id === projectId),
    data.reload,
  );
  const now = useCurrentMinute();
  const [panel, setPanel] = useState<
      "create" | "filters" | "display" | "shortcuts" | null
    >(null),
    [newColumn, setColumn] = useState<string>(),
    [newTitle, setNewTitle] = useState("");
  const [quickAdd, setQuickAdd] = useState<{
    board: string;
    column: string;
  } | null>(null);
  const [settingsColumn, setSettingsColumn] = useState<{
    board: string;
    id: string;
  } | null>(null);
  const activeSettingsColumn =
    settingsColumn?.board === id ? settingsColumn.id : null;
  const boardPath = project + "/boards/" + id;
  const onBoardPath =
    typeof location !== "undefined" &&
    isBoardPathname(location.pathname, boardPath);
  const currentLocationSearch = onBoardPath ? location.search : "";
  const locationVersion = useSyncExternalStore(
    subscribePopstate,
    getBoardLocationVersion,
    () => 0,
  );
  const [seenLocationVersion, setSeenLocationVersion] =
    useState(locationVersion);
  const [boardQuery, setBoardQuery] = useState<BoardQueryState>(() =>
    onBoardPath ? parseBoardSearch(currentLocationSearch) : DEFAULT_BOARD_QUERY,
  );
  if (locationVersion !== seenLocationVersion) {
    setSeenLocationVersion(locationVersion);
    if (onBoardPath) {
      const parsed = parseBoardSearch(currentLocationSearch);
      if (!sameBoardQuery(boardQuery, parsed)) {
        setBoardQuery(parsed);
      }
    }
  }
  const {
    assignee: who,
    priority: priorityFilter,
    label: labelFilter,
    deadline,
    hideEmpty,
    query,
    sort,
  } = boardQuery;
  const selectWho = useCallback(
    (assignee: string) =>
      setBoardQuery((prev) =>
        prev.assignee === assignee ? prev : { ...prev, assignee },
      ),
    [],
  );
  const selectPriority = useCallback(
    (priority: "" | TaskPriority) =>
      setBoardQuery((prev) =>
        prev.priority === priority ? prev : { ...prev, priority },
      ),
    [],
  );
  const selectLabel = useCallback(
    (label: string) =>
      setBoardQuery((prev) =>
        prev.label === label ? prev : { ...prev, label },
      ),
    [],
  );
  const selectDeadline = useCallback(
    (next: boolean) =>
      setBoardQuery((prev) =>
        prev.deadline === next ? prev : { ...prev, deadline: next },
      ),
    [],
  );
  const setHideEmpty = useCallback(
    (next: boolean) =>
      setBoardQuery((prev) =>
        prev.hideEmpty === next ? prev : { ...prev, hideEmpty: next },
      ),
    [],
  );
  const setQuery = useCallback(
    (next: string) =>
      setBoardQuery((prev) =>
        prev.query === next ? prev : { ...prev, query: next },
      ),
    [],
  );
  const setSort = useCallback(
    (next: ListSort) =>
      setBoardQuery((prev) =>
        prev.sort.field === next.field &&
        prev.sort.descending === next.descending
          ? prev
          : { ...prev, sort: next },
      ),
    [],
  );
  const [collapsed, collapse] = useState<string[]>([]);
  const [createdColumn, setCreatedColumn] = useState<string>();
  const focusNewColumn = useCallback((heading: HTMLHeadingElement | null) => {
    if (heading && document.activeElement === document.body) heading.focus();
  }, []);
  const [selected, setSelected] = useState<string[]>([]);
  const [anchorId, setAnchorId] = useState<string | null>(null);
  const search = query.trim();
  const filteredRows = useRead(boardPath + "?q=" + search, async (signal) => {
    if (!search) return new Set<string>();
    const matches = list(boardTask)(
      await api(
        "/api" + boardPath + "/tasks?" + new URLSearchParams({ q: search }),
        { signal },
      ),
    );
    return new Set(matches.map((item) => item.id));
  });
  const searchReady = !search || filteredRows.state.status === "ready";
  const current = data.state.status === "ready" ? data.state.value : undefined;
  const activeWho =
    !current ||
    !who ||
    who === "none" ||
    current.peopleById.has(who) ||
    current.rows.some((t) => t.assignee_id === who)
      ? who
      : "";
  const activeLabel =
    !current || !labelFilter || current.labelsById.has(labelFilter)
      ? labelFilter
      : "";
  if (current && (activeWho !== who || activeLabel !== labelFilter)) {
    setBoardQuery((prev) => ({
      ...prev,
      assignee: activeWho,
      label: activeLabel,
    }));
  }
  useEffect(() => {
    if (
      typeof window === "undefined" ||
      !isBoardPathname(location.pathname, boardPath)
    ) {
      return;
    }
    const effectiveState: BoardQueryState = {
      ...boardQuery,
      assignee: activeWho,
      label: activeLabel,
    };
    const nextSearch = buildBoardSearch(location.search, effectiveState, view);
    replaceBoardSearch(boardPath, nextSearch);
  }, [activeLabel, activeWho, boardPath, boardQuery, view]);
  const filterCount =
    Number(Boolean(activeWho)) +
    Number(Boolean(priorityFilter)) +
    Number(Boolean(activeLabel)) +
    Number(deadline) +
    Number(Boolean(search));
  const resetFilters = () => {
    setBoardQuery((prev) => ({
      ...prev,
      query: "",
      assignee: "",
      priority: "",
      label: "",
      deadline: false,
    }));
  };
  const openCreate = useCallback((column?: string, title = "") => {
    setColumn(column);
    setNewTitle(title);
    setQuickAdd(null);
    setPanel("create");
  }, []);
  const boardView = view === "board",
    calendarView = view === "calendar",
    listView = view === "list",
    selectable = listView && writable,
    activeQuickAddColumn =
      boardView && writable && quickAdd?.board === id ? quickAdd.column : null,
    projectLinkLabel = projectAdmin
      ? tr("Управление проектом", "Project settings")
      : tr("О проекте", "About project");
  const hasColumns = Boolean(current && current.columns.length > 0);
  useEffect(() => {
    if (!registerPaletteHandlers) return;
    registerPaletteHandlers({
      openCreateTask: writable && hasColumns ? () => openCreate() : undefined,
      openShortcutsHelp: () => setPanel("shortcuts"),
    });
    return () => registerPaletteHandlers({});
  }, [hasColumns, openCreate, registerPaletteHandlers, writable]);
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isTypingContext(event) || hasOpenOverlay()) return;
      const action = matchBoardShortcut(event);
      if (!action) return;
      if (action === "create") {
        if (!writable || !hasColumns) return;
        event.preventDefault();
        openCreate();
      } else if (action === "filter") {
        event.preventDefault();
        setPanel("filters");
      } else if (action === "help") {
        event.preventDefault();
        setPanel("shortcuts");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [hasColumns, openCreate, writable]);
  const canDragTasks =
    (boardView || listView) && writable && (current?.columns.length ?? 0) >= 1;
  const canDragColumns =
    (boardView || listView) &&
    Boolean(columnActions?.move) &&
    (current?.columns.length ?? 0) >= 2;
  const drag = useBoardDrag({
    project,
    boardView,
    canDragTasks,
    canDragColumns,
    tasks: current?.rows ?? [],
    columns: current?.columns ?? [],
    moveColumn: columnActions?.move,
    onColumnMoved: () => {
      if (!boardView && sort.field === "complete") {
        setSort({ field: "number", descending: false });
      }
    },
    reload: data.reload,
  });
  const sorted = useMemo(
    () =>
      current && listView
        ? sortList(current.rows, sort, current.peopleById, locale)
        : undefined,
    [current, listView, sort, locale],
  );
  return (
    <div className="board-screen screen">
      <div className="title-row">
        <div className="board-identity">
          {projectAvatar ? (
            <img src={projectAvatar} alt="" referrerPolicy="no-referrer" />
          ) : (
            <span className="board-stamp" aria-hidden="true" title={projectKey}>
              {projectKey.slice(0, 3)}
            </span>
          )}
          <div>
            <h1>{tr("Задачи", "Tasks")}</h1>
            <span className="board-project-name">{projectName}</span>
          </div>
        </div>
        <div className="board-actions">
          <a
            className="button project-settings-link"
            href={project}
            aria-label={projectLinkLabel}
            title={projectLinkLabel}
          >
            <Icon name={projectAdmin ? "gear" : "folder"} size={16} />
            <span>{projectLinkLabel}</span>
          </a>
          {writable && current && current.columns.length > 0 && (
            <Button
              variant="primary"
              className="new-task"
              onClick={() => openCreate()}
            >
              <Icon name="plus" size={14} />
              {tr("Новая задача", "New task")}
            </Button>
          )}
        </div>
      </div>
      <Result data={data}>
        {(loadedBoard) => {
          const {
            name,
            columns,
            rows,
            people,
            peopleById,
            labels,
            labelsById,
          } = loadedBoard;
          const availableBoards = boards.some((entry) => entry.id === id)
            ? boards
            : [...boards, loadedBoard];
          const filteredMember = peopleById.get(activeWho);
          const selectedPerson = assigneeLabel(
            activeWho === "none" ? null : activeWho,
            filteredMember,
            locale,
          );
          const selectedLabel = activeLabel
            ? labelsById.get(activeLabel)
            : undefined;
          const visible = (sorted ?? rows).filter(
            (t) =>
              (!activeWho || (t.assignee_id ?? "none") === activeWho) &&
              (!priorityFilter || t.priority === priorityFilter) &&
              (!activeLabel || t.label_ids.includes(activeLabel)) &&
              (!deadline || t.due_at) &&
              (!search ||
                (filteredRows.state.status === "ready" &&
                  filteredRows.state.value.has(t.id))),
          );
          const sections = columns.map((column, index) => ({ column, index }));
          if (listView && sort.field === "complete")
            sections.sort(
              (a, b) =>
                (Number(a.column.is_complete) - Number(b.column.is_complete)) *
                (sort.descending ? -1 : 1),
            );
          const groups = new Map<string, typeof rows>();
          for (const t of visible) {
            const group = groups.get(t.column_id) ?? [];
            group.push(t);
            groups.set(t.column_id, group);
          }
          const orderedVisibleIds = sections.flatMap(({ column }) =>
            (groups.get(column.id) ?? []).map((t) => t.id),
          );
          const visibleIdSet = new Set(orderedVisibleIds);
          const selectedIds = selectable
            ? selected.filter((itemId) => visibleIdSet.has(itemId))
            : [];
          const selectedSet = new Set(selectedIds);
          const clearSelection = () => {
            setSelected([]);
            setAnchorId(null);
          };
          const toggleRowSelect = (taskId: string, shiftKey: boolean) => {
            setSelected((prev) => {
              const active = prev.filter((itemId) => visibleIdSet.has(itemId));
              if (shiftKey && anchorId) {
                const start = orderedVisibleIds.indexOf(anchorId);
                const end = orderedVisibleIds.indexOf(taskId);
                if (start !== -1 && end !== -1) {
                  const [from, to] = start < end ? [start, end] : [end, start];
                  const next = new Set(active);
                  for (let idx = from; idx <= to; idx++) {
                    const idAt = orderedVisibleIds[idx];
                    if (idAt) next.add(idAt);
                  }
                  return [...next];
                }
              }
              return active.includes(taskId)
                ? active.filter((itemId) => itemId !== taskId)
                : [...active, taskId];
            });
            setAnchorId(taskId);
          };
          const toggleAllVisible = () => {
            if (
              orderedVisibleIds.length > 0 &&
              selectedIds.length === orderedVisibleIds.length
            ) {
              clearSelection();
            } else {
              setSelected(orderedVisibleIds);
              setAnchorId(orderedVisibleIds[0] ?? null);
            }
          };
          const toggleGroupSelect = (groupIds: string[]) => {
            const allInGroup =
              groupIds.length > 0 &&
              groupIds.every((itemId) => selectedSet.has(itemId));
            setSelected((prev) => {
              const next = new Set(
                prev.filter((itemId) => visibleIdSet.has(itemId)),
              );
              for (const itemId of groupIds) {
                if (allInGroup) next.delete(itemId);
                else next.add(itemId);
              }
              return [...next];
            });
          };
          return (
            <>
              <div className="board-tools">
                <div className="board-switcher">
                  {renderBoardSettings(
                    loadedBoard,
                    data.reload,
                    <Picker
                      label={tr("Доска проекта", "Project board")}
                      hideLabel
                      searchable
                      value={id}
                      options={availableBoards.map((b) => ({
                        value: b.id,
                        label: b.id === id ? name : b.name,
                        leading: <Icon name="board" size={15} />,
                      }))}
                      onChange={chooseBoard}
                      action={
                        createBoard
                          ? {
                              label: tr("Новая доска", "New board"),
                              icon: "plus",
                              onClick: createBoard,
                            }
                          : undefined
                      }
                    />,
                  )}
                </div>
                <ViewNav
                  label={tr("Вид задач", "Task view")}
                  choices={(["list", "board", "calendar"] as const).map(
                    (v) => ({
                      href:
                        boardPath +
                        buildBoardSearch(
                          currentLocationSearch,
                          {
                            ...boardQuery,
                            assignee: activeWho,
                            label: activeLabel,
                          },
                          v,
                          { forceView: true },
                        ),
                      label:
                        v === "list"
                          ? tr("Список", "List")
                          : v === "board"
                            ? tr("Доска", "Board")
                            : tr("Календарь", "Calendar"),
                      icon: v,
                      current: v === view,
                    }),
                  )}
                />
                <div className="tool-end">
                  <Button
                    variant="quiet"
                    title={tr("Фильтры", "Filters")}
                    onClick={() => setPanel("filters")}
                  >
                    <Icon name="filter" size={14} />
                    <span className="tool-caption">
                      {tr("Фильтры", "Filters")}
                    </span>
                    {filterCount > 0 && (
                      <span className="filter-count">
                        <span className="sr">
                          {tr("Активных фильтров: ", "Active filters: ")}
                        </span>
                        {filterCount}
                      </span>
                    )}
                  </Button>
                  <Button
                    variant="quiet"
                    title={tr("Отображение", "Display")}
                    onClick={() => setPanel("display")}
                  >
                    <Icon name="settings" size={14} />
                    <span className="tool-caption">
                      {tr("Отображение", "Display")}
                    </span>
                  </Button>
                </div>
              </div>
              {filterCount > 0 && (
                <div
                  className="applied-filters"
                  aria-label={tr("Активные фильтры", "Active filters")}
                >
                  {searchReady && (
                    <small>
                      {tr("Найдено задач: {count}", "Tasks found: {count}", {
                        count: visible.length,
                      })}
                    </small>
                  )}
                  {search && (
                    <Button
                      variant="quiet"
                      className="query-chip"
                      aria-label={tr(
                        "Убрать поиск: {query}",
                        "Clear search: {query}",
                        { query: search },
                      )}
                      onClick={() => setQuery("")}
                    >
                      <Icon name="search" size={13} />
                      <span>{search}</span>
                      <Icon name="close" size={12} />
                    </Button>
                  )}
                  {activeWho && (
                    <Button
                      variant="quiet"
                      aria-label={tr(
                        "Убрать фильтр исполнителя: {person}",
                        "Remove assignee filter: {person}",
                        { person: selectedPerson },
                      )}
                      onClick={() => selectWho("")}
                    >
                      {filteredMember ? (
                        <Avatar
                          name={filteredMember.name}
                          src={filteredMember.avatar_url}
                        />
                      ) : (
                        <Icon name="person" size={13} />
                      )}
                      {selectedPerson}
                      <Icon name="close" size={12} />
                    </Button>
                  )}
                  {priorityFilter && (
                    <Button
                      variant="quiet"
                      aria-label={tr(
                        "Убрать фильтр приоритета: {priority}",
                        "Remove priority filter: {priority}",
                        { priority: priorityLabel(priorityFilter) },
                      )}
                      onClick={() => selectPriority("")}
                    >
                      {priorityLabel(priorityFilter)}
                      <Icon name="close" size={12} />
                    </Button>
                  )}
                  {selectedLabel && (
                    <Button
                      variant="quiet"
                      aria-label={tr(
                        "Убрать фильтр метки: {label}",
                        "Remove label filter: {label}",
                        { label: selectedLabel.name },
                      )}
                      onClick={() => selectLabel("")}
                    >
                      {selectedLabel.name}
                      <Icon name="close" size={12} />
                    </Button>
                  )}
                  {deadline && (
                    <Button
                      variant="quiet"
                      aria-label={tr(
                        "Убрать фильтр срока: Только со сроком",
                        "Remove due date filter: With due date only",
                      )}
                      onClick={() => selectDeadline(false)}
                    >
                      <Icon name="calendar" size={13} />
                      {tr("Только со сроком", "With due date only")}
                      <Icon name="close" size={12} />
                    </Button>
                  )}
                </div>
              )}
              {panel === "create" && (
                <CreateTask
                  project={project}
                  board={id}
                  column={newColumn}
                  initialTitle={newTitle}
                  close={() => {
                    setPanel(null);
                    setNewTitle("");
                  }}
                  reload={data.reload}
                />
              )}
              {panel === "filters" && (
                <Dialog
                  title={tr("Фильтры", "Filters")}
                  close={() => setPanel(null)}
                >
                  <div className="board-filter-fields">
                    <SearchField
                      label={tr("Поиск на доске", "Search this board")}
                      placeholder={tr(
                        "Номер, название или описание",
                        "Number, title, or description",
                      )}
                      value={query}
                      data-initial-focus
                      onChange={(e) => setQuery(e.target.value)}
                    />
                    <Picker
                      label={tr("Исполнитель", "Assignee")}
                      searchable
                      value={activeWho}
                      onChange={selectWho}
                      options={filterPeople(people, rows, locale)}
                    />
                    <Picker
                      label={tr("Приоритет", "Priority")}
                      value={priorityFilter}
                      onChange={(value) =>
                        selectPriority(value as "" | TaskPriority)
                      }
                      options={[
                        {
                          value: "",
                          label: tr("Любой приоритет", "Any priority"),
                        },
                        ...PRIORITIES.map((item) => ({
                          value: item.value,
                          label: priorityLabel(item.value),
                        })),
                      ]}
                    />
                    {labels.length > 0 && (
                      <Picker
                        label={tr("Метка", "Label")}
                        searchable
                        value={activeLabel}
                        onChange={selectLabel}
                        options={[
                          { value: "", label: tr("Любая метка", "Any label") },
                          ...labels.map((item) => ({
                            value: item.id,
                            label: item.name,
                          })),
                        ]}
                      />
                    )}
                    <label className="tick">
                      <input
                        type="checkbox"
                        checked={deadline}
                        onChange={(e) => selectDeadline(e.target.checked)}
                      />
                      {tr("Только со сроком", "With due date only")}
                    </label>
                  </div>
                  <div className="board-filter-footer">
                    <a
                      href={
                        project +
                        "/search" +
                        (search ? "?" + new URLSearchParams({ q: search }) : "")
                      }
                    >
                      {tr("Поиск по всем доскам", "Search across all boards")}{" "}
                      <Icon name="arrow" size={14} />
                    </a>
                    <Button
                      variant="quiet"
                      disabled={!filterCount}
                      onClick={resetFilters}
                    >
                      {tr("Сбросить", "Reset")}
                    </Button>
                  </div>
                </Dialog>
              )}
              {panel === "shortcuts" && (
                <Dialog
                  title={tr("Горячие клавиши", "Keyboard shortcuts")}
                  close={() => setPanel(null)}
                >
                  <div className="shortcuts-dialog">
                    <section className="shortcuts-section">
                      <h3>{tr("Навигация", "Navigation")}</h3>
                      <dl className="shortcuts-list">
                        <div>
                          <dt>
                            <kbd className="shortcut-key">
                              {isMacPlatform() ? "⌘ K" : "Ctrl K"}
                            </kbd>
                          </dt>
                          <dd>
                            {tr(
                              "Командная палитра: поиск задач, проекты, переходы и действия",
                              "Command palette: search tasks, projects, navigation, and actions",
                            )}
                          </dd>
                        </div>
                      </dl>
                    </section>
                    <section className="shortcuts-section">
                      <h3>{tr("Доска и список", "Board & list")}</h3>
                      <dl className="shortcuts-list">
                        <div>
                          <dt>
                            <kbd className="shortcut-key">c</kbd>
                          </dt>
                          <dd>
                            {tr(
                              "Создать новую задачу (при наличии прав записи)",
                              "Create a new task (when write access is available)",
                            )}
                          </dd>
                        </div>
                        <div>
                          <dt>
                            <kbd className="shortcut-key">/</kbd>
                          </dt>
                          <dd>
                            {tr(
                              "Фокус на поиске и фильтрах доски",
                              "Focus board search and filters",
                            )}
                          </dd>
                        </div>
                        <div>
                          <dt>
                            <kbd className="shortcut-key">?</kbd>
                          </dt>
                          <dd>
                            {tr(
                              "Показать эту шпаргалку",
                              "Show this shortcuts guide",
                            )}
                          </dd>
                        </div>
                      </dl>
                    </section>
                    <section className="shortcuts-section">
                      <h3>{tr("В командной палитре", "In command palette")}</h3>
                      <dl className="shortcuts-list">
                        <div>
                          <dt>
                            <kbd className="shortcut-key">↑</kbd>{" "}
                            <kbd className="shortcut-key">↓</kbd>
                          </dt>
                          <dd>
                            {tr(
                              "Перемещение по секциям и результатам",
                              "Move across sections and results",
                            )}
                          </dd>
                        </div>
                        <div>
                          <dt>
                            <kbd className="shortcut-key">Enter</kbd>
                          </dt>
                          <dd>
                            {tr(
                              "Открыть выбранный пункт или выполнить действие",
                              "Open selected item or run action",
                            )}
                          </dd>
                        </div>
                        <div>
                          <dt>
                            <kbd className="shortcut-key">Esc</kbd>
                          </dt>
                          <dd>{tr("Закрыть диалог", "Close dialog")}</dd>
                        </div>
                      </dl>
                    </section>
                  </div>
                </Dialog>
              )}
              {panel === "display" && (
                <Dialog
                  title={tr("Отображение", "Display")}
                  close={() => setPanel(null)}
                >
                  <label className="tick">
                    <input
                      type="checkbox"
                      checked={hideEmpty}
                      onChange={(e) => {
                        setHideEmpty(e.target.checked);
                        setCreatedColumn(undefined);
                      }}
                    />
                    {tr("Скрыть пустые колонки", "Hide empty columns")}
                  </label>
                  <Disclosure
                    label={tr("Сводка доски", "Board summary")}
                    icon="board"
                  >
                    <small>
                      {tr(
                        "Статусов (колонок) на доске: {count}",
                        "Statuses (columns) on board: {count}",
                        { count: columns.length },
                      )}
                    </small>
                    <BoardSummary
                      project={project}
                      columns={columns}
                      rows={rows}
                    />
                  </Disclosure>
                </Dialog>
              )}
              {!calendarView && columns.length === 0 && !columnActions && (
                <div className="board-empty">
                  <Feedback kind="empty">
                    {tr(
                      "На этой доске пока нет колонок (статусов задач). Обратитесь к администратору проекта, чтобы их добавить.",
                      "This board has no columns (task statuses) yet. Ask a project administrator to add them.",
                    )}
                  </Feedback>
                </div>
              )}
              {!calendarView && columns.length === 0 && columnActions && (
                <EmptyBoardSetup
                  spaceId={spaceIdFromPath(project)}
                  boardId={id}
                  applyBatch={
                    columnActions.applyBatch ??
                    (async (specs) => {
                      await applyBoardColumns(boardPath, specs);
                    })
                  }
                  create={columnActions.create}
                  committed={data.reload}
                  saved={setCreatedColumn}
                />
              )}
              {hideEmpty &&
                columns.length > 0 &&
                !rows.length &&
                !createdColumn && (
                  <div className="board-empty">
                    <Button variant="quiet" onClick={() => setHideEmpty(false)}>
                      {tr("Показать пустые колонки", "Show empty columns")}
                    </Button>
                  </div>
                )}
              {!searchReady && (
                <Result data={filteredRows}>{() => null}</Result>
              )}
              {searchReady && rows.length > 0 && !visible.length && (
                <div className="board-empty">
                  <Feedback
                    kind="empty"
                    action={
                      <Button variant="quiet" onClick={resetFilters}>
                        {tr("Сбросить фильтры", "Reset filters")}
                      </Button>
                    }
                  >
                    {tr(
                      "По этим фильтрам нет задач.",
                      "No tasks match these filters.",
                    )}
                  </Feedback>
                </div>
              )}
              {!calendarView && drag.error && (
                <Feedback kind="error">{drag.error}</Feedback>
              )}
              {selectable && selectedIds.length > 0 && (
                <BulkActionBar
                  project={project}
                  boardId={id}
                  selectedIds={selectedIds}
                  columns={columns}
                  boards={availableBoards}
                  people={people}
                  labels={labels}
                  clear={clearSelection}
                  reload={data.reload}
                />
              )}
              {calendarView ? (
                <TaskCalendar
                  project={project}
                  now={now}
                  tasks={visible}
                  columns={columns}
                  peopleById={peopleById}
                  labelsById={labelsById}
                  writable={writable}
                  reload={data.reload}
                />
              ) : columns.length > 0 ? (
                // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Native card and column drags finish in this region; keyboard menus provide full access.
                <section
                  ref={drag.board}
                  className={boardView ? "kanban" : "task-list"}
                  data-selectable={selectable || undefined}
                  data-dragging={
                    drag.draggedId || drag.draggedColumnId ? true : undefined
                  }
                  data-column-dragging={drag.draggedColumnId ? true : undefined}
                  aria-busy={drag.pending || undefined}
                  onDragEnd={drag.end}
                  aria-label={
                    boardView
                      ? tr("Колонки доски", "Board columns")
                      : tr("Список задач", "Task list")
                  }
                  // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- The scrollable board takes keyboard focus so arrow keys can pan between columns.
                  tabIndex={boardView ? 0 : undefined}
                >
                  {listView && (
                    <ListSortHeader
                      sort={sort}
                      change={setSort}
                      selection={
                        selectable
                          ? {
                              allSelected:
                                orderedVisibleIds.length > 0 &&
                                selectedIds.length === orderedVisibleIds.length,
                              someSelected: selectedIds.length > 0,
                              toggleAll: toggleAllVisible,
                            }
                          : undefined
                      }
                    />
                  )}
                  {sections.map(({ column: c, index }) => {
                    const tasks = groups.get(c.id) ?? [],
                      folded = listView && collapsed.includes(c.id),
                      groupIds = tasks.map((t) => t.id),
                      groupSelectedCount = groupIds.filter((itemId) =>
                        selectedSet.has(itemId),
                      ).length;
                    if (
                      hideEmpty &&
                      !tasks.length &&
                      c.id !== createdColumn &&
                      c.id !== activeQuickAddColumn &&
                      !drag.draggedId
                    )
                      return null;
                    const label = (
                      <>
                        <span className="column-label">
                          <StatusMark done={c.is_complete} index={index} />
                          {columnActions && boardView ? (
                            <b>
                              <InlineField
                                required
                                label={tr(
                                  "Название колонки {name}",
                                  "Column name {name}",
                                  { name: c.name },
                                )}
                                value={c.name}
                                save={async (name) => {
                                  await columnActions.rename(c.id, name);
                                  data.reload();
                                }}
                              />
                            </b>
                          ) : (
                            <b>{c.name}</b>
                          )}
                        </span>
                        <small>{tasks.length}</small>
                      </>
                    );
                    const canEditColumn = Boolean(
                      columnActions && renderColumnSettings,
                    );
                    const actions =
                      canEditColumn || writable ? (
                        <span className="col-actions">
                          {canEditColumn && (
                            <IconButton
                              icon="gear"
                              size={14}
                              className="col-settings"
                              label={tr(
                                "Настройки статуса {name}",
                                "Status settings for {name}",
                                { name: c.name },
                              )}
                              aria-haspopup="dialog"
                              onClick={() =>
                                setSettingsColumn({ board: id, id: c.id })
                              }
                            />
                          )}
                          {writable && (
                            <IconButton
                              icon="plus"
                              size={13}
                              className="col-add"
                              label={tr(
                                "Добавить задачу в {name}",
                                "Add task to {name}",
                                { name: c.name },
                              )}
                              onClick={() => openCreate(c.id)}
                            />
                          )}
                        </span>
                      ) : null;
                    return (
                      <section
                        className="task-group"
                        data-column-id={c.id}
                        key={c.id}
                        data-drop-target={drag.over === c.id || undefined}
                        data-column-drag-source={
                          drag.draggedColumnId === c.id || undefined
                        }
                        data-column-drop={
                          drag.columnDropTarget?.column === c.id
                            ? drag.columnDropTarget.place
                            : undefined
                        }
                        onDragOver={(event) => drag.hover(event, c.id)}
                        onDragLeave={(event) => drag.leave(event, c.id)}
                        onDrop={(event) => void drag.drop(event, c.id)}
                      >
                        <div className="column-content">
                          {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Native drag handle on column header; column settings dialog provides keyboard reordering. */}
                          <h2
                            tabIndex={-1}
                            ref={
                              c.id === createdColumn
                                ? focusNewColumn
                                : undefined
                            }
                            draggable={
                              canDragColumns && !drag.pending ? true : undefined
                            }
                            onDragStart={
                              canDragColumns && !drag.pending
                                ? (event) => drag.startColumn(event, c.id)
                                : undefined
                            }
                          >
                            {boardView ? (
                              <>
                                {canDragColumns && (
                                  <span
                                    className="col-drag-handle"
                                    title={tr(
                                      "Перетащить колонку",
                                      "Drag column",
                                    )}
                                    aria-hidden="true"
                                  >
                                    <Icon name="grip" size={14} />
                                  </span>
                                )}
                                {label}
                                {actions}
                              </>
                            ) : (
                              <>
                                {canDragColumns && (
                                  <span
                                    className="col-drag-handle"
                                    title={tr(
                                      "Перетащить колонку",
                                      "Drag column",
                                    )}
                                    aria-hidden="true"
                                  >
                                    <Icon name="grip" size={14} />
                                  </span>
                                )}
                                {selectable && tasks.length > 0 && (
                                  <label
                                    className="group-select-cell"
                                    title={
                                      groupSelectedCount === tasks.length
                                        ? tr(
                                            "Снять выбор с колонки {name}",
                                            "Deselect column {name}",
                                            { name: c.name },
                                          )
                                        : tr(
                                            "Выбрать все задачи в колонке {name}",
                                            "Select all tasks in column {name}",
                                            { name: c.name },
                                          )
                                    }
                                  >
                                    <input
                                      type="checkbox"
                                      className="row-select-box"
                                      checked={
                                        groupSelectedCount === tasks.length
                                      }
                                      ref={(el) => {
                                        if (el)
                                          el.indeterminate =
                                            groupSelectedCount > 0 &&
                                            groupSelectedCount < tasks.length;
                                      }}
                                      aria-label={tr(
                                        "Выбрать все задачи в колонке {name}",
                                        "Select all tasks in column {name}",
                                        { name: c.name },
                                      )}
                                      onChange={() =>
                                        toggleGroupSelect(groupIds)
                                      }
                                    />
                                  </label>
                                )}
                                <button
                                  className="group-toggle"
                                  aria-expanded={!folded}
                                  onClick={() =>
                                    collapse((prev) =>
                                      prev.includes(c.id)
                                        ? prev.filter((k) => k !== c.id)
                                        : [...prev, c.id],
                                    )
                                  }
                                >
                                  <Icon name="down" size={13} />
                                  {label}
                                </button>
                                {actions}
                              </>
                            )}
                          </h2>
                          {!folded && (
                            <ul>
                              {tasks.map((t) => (
                                <TaskRow
                                  dragged={drag.draggedId === t.id}
                                  selected={
                                    selectable
                                      ? selectedSet.has(t.id)
                                      : undefined
                                  }
                                  onToggleSelect={
                                    selectable
                                      ? (shiftKey) =>
                                          toggleRowSelect(t.id, shiftKey)
                                      : undefined
                                  }
                                  dropIndicator={
                                    drag.dropTarget?.column === c.id &&
                                    drag.dropTarget.taskId === t.id
                                      ? drag.dropTarget.place
                                      : undefined
                                  }
                                  startDrag={
                                    canDragTasks && !drag.pending
                                      ? (event) => drag.start(event, t)
                                      : undefined
                                  }
                                  onCardDragOver={
                                    canDragTasks && !drag.pending
                                      ? (event) =>
                                          drag.hoverCard(event, c.id, t.id)
                                      : undefined
                                  }
                                  onCardDrop={
                                    canDragTasks && !drag.pending
                                      ? (event) =>
                                          drag.dropCard(event, c.id, t.id)
                                      : undefined
                                  }
                                  now={now}
                                  key={t.id}
                                  item={t}
                                  assignee={
                                    t.assignee_id
                                      ? peopleById.get(t.assignee_id)
                                      : undefined
                                  }
                                  people={people}
                                  columns={columns}
                                  labelsById={labelsById}
                                  project={project}
                                  writable={writable}
                                  reload={data.reload}
                                  boardView={boardView}
                                  childrenCount={t.child_count}
                                  cover={
                                    t.cover_id && t.cover_name
                                      ? { id: t.cover_id, name: t.cover_name }
                                      : null
                                  }
                                />
                              ))}
                            </ul>
                          )}
                          {boardView && writable && (
                            <QuickAddTask
                              project={project}
                              boardId={id}
                              columnId={c.id}
                              columnName={c.name}
                              open={activeQuickAddColumn === c.id}
                              onOpen={() =>
                                setQuickAdd({ board: id, column: c.id })
                              }
                              onClose={() =>
                                setQuickAdd((prev) =>
                                  prev?.board === id && prev.column === c.id
                                    ? null
                                    : prev,
                                )
                              }
                              onOpenFullForm={(draftTitle) =>
                                openCreate(c.id, draftTitle)
                              }
                              reload={data.reload}
                            />
                          )}
                        </div>
                      </section>
                    );
                  })}
                  {columnActions && (
                    <ColumnDraft
                      create={columnActions.create}
                      committed={data.reload}
                      saved={setCreatedColumn}
                    />
                  )}
                </section>
              ) : null}
              {activeSettingsColumn &&
                current &&
                renderColumnSettings?.(
                  activeSettingsColumn,
                  current,
                  data.reload,
                  () => setSettingsColumn(null),
                )}
            </>
          );
        }}
      </Result>
    </div>
  );
}
