import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { SearchField } from "../shared/controls";
import { useTr } from "../shared/i18n";
import { Dialog, Icon } from "../shared/ui";
import { filterPaletteCommands, type PaletteCommand } from "./command-palette";

const previewLimit = 50;
type SearchOption = {
  href: string;
  task: { reference: string; title: string };
  projectName: string;
};

type FlatOption =
  | { id: string; kind: "command"; command: PaletteCommand }
  | { id: string; kind: "task"; option: SearchOption };

function PaletteSection({
  headingId,
  label,
  children,
}: {
  headingId: string;
  label: string;
  children: ReactNode;
}) {
  return (
    <div
      className="palette-group"
      // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- WAI-ARIA listbox sections use role="group" because <optgroup> is only valid inside <select>.
      role="group"
      aria-labelledby={headingId}
    >
      <div id={headingId} className="palette-group-label" role="presentation">
        {label}
      </div>
      {children}
    </div>
  );
}

export function TaskSearchDialog({
  query,
  onQuery,
  matches,
  commands = [],
  allHref,
  scopePicker,
  status,
  close,
}: {
  query: string;
  onQuery: (value: string) => void;
  matches: SearchOption[];
  commands?: readonly PaletteCommand[];
  allHref?: string;
  scopePicker?: ReactNode;
  status?: ReactNode;
  close: () => void;
}) {
  const { tr } = useTr();
  const [selected, setSelected] = useState("");
  const listId = useId(),
    list = useRef<HTMLDivElement>(null);
  const filteredCommands = filterPaletteCommands(commands, query);
  const actionCommands = filteredCommands.filter(
    (item) => item.group === "actions",
  );
  const navCommands = filteredCommands.filter(
    (item) => item.group === "navigation",
  );
  const visibleTasks = status ? [] : matches.slice(0, previewLimit);

  const flatOptions: FlatOption[] = [
    ...actionCommands.map((command): FlatOption => ({
      id: command.id,
      kind: "command",
      command,
    })),
    ...navCommands.map((command): FlatOption => ({
      id: command.id,
      kind: "command",
      command,
    })),
    ...visibleTasks.map((option): FlatOption => ({
      id: "task:" + option.href,
      kind: "task",
      option,
    })),
  ];
  const indexById = new Map(flatOptions.map((item, i) => [item.id, i]));
  const active = Math.max(
    0,
    flatOptions.findIndex((item) => item.id === selected),
  );
  const keyboardMoved = useRef(false);
  useEffect(() => {
    if (!keyboardMoved.current) return;
    keyboardMoved.current = false;
    document
      .getElementById(listId + "-" + active)
      ?.scrollIntoView({ block: "nearest" });
  }, [active, listId]);
  const hasGroups = commands.length > 0;
  const actionsHeadingId = listId + "-actions";
  const navHeadingId = listId + "-navigation";
  const tasksHeadingId = listId + "-tasks";

  function keyboard(e: KeyboardEvent<HTMLInputElement>) {
    if (
      e.nativeEvent.isComposing ||
      e.ctrlKey ||
      e.metaKey ||
      e.shiftKey ||
      e.altKey
    )
      return;
    if (e.key === "Escape") {
      e.preventDefault();
      close();
      return;
    }
    if (!flatOptions.length) return;
    if (e.key === "Enter") {
      e.preventDefault();
      list.current
        ?.querySelector<HTMLElement>('[role="option"][aria-selected="true"]')
        ?.click();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const delta = e.key === "ArrowDown" ? 1 : -1;
      keyboardMoved.current = true;
      setSelected((current) => {
        const currentIndex = Math.max(
          0,
          flatOptions.findIndex((item) => item.id === current),
        );
        const next = Math.min(
          flatOptions.length - 1,
          Math.max(0, currentIndex + delta),
        );
        return flatOptions[next]!.id;
      });
    }
  }

  function renderCommand(command: PaletteCommand) {
    const index = indexById.get(command.id) ?? 0;
    const isSelected = index === active;
    const optionId = listId + "-" + index;
    const leading = command.image ? (
      <img
        className="palette-option-avatar"
        src={command.image}
        alt=""
        referrerPolicy="no-referrer"
      />
    ) : (
      <span className="palette-option-icon" aria-hidden="true">
        <Icon name={command.icon} size={15} />
      </span>
    );
    const trailing = (
      <span className="palette-option-end">
        {command.current && (
          <span className="palette-current-tag">
            {tr("Текущий", "Current")}
          </span>
        )}
        {command.shortcut && <kbd>{command.shortcut}</kbd>}
        <Icon name="arrow" size={14} />
      </span>
    );
    const body = (
      <>
        {leading}
        <span className="search-match-title">
          {command.label}
          {command.detail && <small>{command.detail}</small>}
        </span>
        {trailing}
      </>
    );

    if (command.href) {
      return (
        <a
          key={command.id}
          href={command.href}
          className="palette-option"
          data-kind={command.group}
          // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- A result also supports the browser's native link actions.
          role="option"
          aria-selected={isSelected}
          id={optionId}
          tabIndex={-1}
          onMouseMove={() => setSelected(command.id)}
          onClick={(event) => {
            if (
              !event.ctrlKey &&
              !event.metaKey &&
              !event.shiftKey &&
              !event.altKey
            ) {
              close();
            }
          }}
        >
          {body}
        </a>
      );
    }

    return (
      <button
        key={command.id}
        type="button"
        className="palette-option"
        data-kind={command.group}
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- Combobox action option keeps input focus while navigating with arrows.
        role="option"
        aria-selected={isSelected}
        id={optionId}
        tabIndex={-1}
        onMouseMove={() => setSelected(command.id)}
        onClick={() => {
          close();
          command.onSelect?.();
        }}
      >
        {body}
      </button>
    );
  }

  function renderTask({ task, href, projectName }: SearchOption) {
    const id = "task:" + href;
    const index = indexById.get(id) ?? 0;
    return (
      <a
        key={href}
        href={href}
        className="palette-option palette-task"
        data-kind="task"
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- A result also supports the browser's native link actions.
        role="option"
        aria-selected={index === active}
        id={listId + "-" + index}
        tabIndex={-1}
        onMouseMove={() => setSelected(id)}
        onClick={(event) => {
          if (
            !event.ctrlKey &&
            !event.metaKey &&
            !event.shiftKey &&
            !event.altKey
          )
            close();
        }}
      >
        <span className="task-key">{task.reference}</span>
        <span className="search-match-title">
          {task.title}
          {projectName && <small>{projectName}</small>}
        </span>
        <span className="palette-option-end">
          <Icon name="arrow" size={14} />
        </span>
      </a>
    );
  }

  return (
    <Dialog
      variant="search"
      title={
        hasGroups
          ? tr("Команды и поиск", "Commands & search")
          : tr("Поиск задач", "Search tasks")
      }
      close={close}
    >
      <SearchField
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- SearchField forwards this role to its native input.
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={flatOptions.length > 0}
        aria-controls={flatOptions.length ? listId : undefined}
        aria-activedescendant={
          flatOptions.length ? listId + "-" + active : undefined
        }
        label={
          hasGroups
            ? tr(
                "Поиск задач, проектов и действий",
                "Search tasks, projects, and actions",
              )
            : tr("Название, ключ или описание", "Title, key, or description")
        }
        placeholder={
          hasGroups
            ? tr(
                "Найти задачу, проект или действие…",
                "Find a task, project, or action…",
              )
            : tr("Найти задачу…", "Find a task…")
        }
        data-initial-focus
        value={query}
        onChange={(e) => {
          setSelected("");
          if (list.current) list.current.scrollTop = 0;
          onQuery(e.target.value);
        }}
        onKeyDown={keyboard}
      />
      {scopePicker}
      {!status && (
        <output className="search-count">
          {matches.length > previewLimit
            ? tr(
                "Показаны первые {limit} задач",
                "Showing first {limit} tasks",
                {
                  limit: previewLimit,
                },
              )
            : matches.length
              ? tr("Найдено задач: {count}", "Tasks found: {count}", {
                  count: matches.length,
                })
              : flatOptions.length > 0
                ? tr("Найдено команд: {count}", "Commands found: {count}", {
                    count: flatOptions.length,
                  })
                : query.trim()
                  ? hasGroups
                    ? tr("Ничего не найдено.", "Nothing matches your query.")
                    : tr("По запросу нет задач.", "No tasks match your query.")
                  : tr("Пока нет задач.", "No tasks yet.")}
        </output>
      )}
      {flatOptions.length > 0 && (
        <div
          ref={list}
          className="quick-results"
          // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- The search field keeps focus while navigating result options.
          role="listbox"
          id={listId}
          aria-label={
            hasGroups
              ? tr("Команды и задачи", "Commands and tasks")
              : tr("Найденные задачи", "Matching tasks")
          }
        >
          {actionCommands.length > 0 && (
            <PaletteSection
              headingId={actionsHeadingId}
              label={tr("Быстрые действия", "Quick actions")}
            >
              {actionCommands.map(renderCommand)}
            </PaletteSection>
          )}
          {navCommands.length > 0 && (
            <PaletteSection
              headingId={navHeadingId}
              label={tr("Переходы и проекты", "Navigation & projects")}
            >
              {navCommands.map(renderCommand)}
            </PaletteSection>
          )}
          {visibleTasks.length > 0 &&
            (hasGroups ? (
              <PaletteSection
                headingId={tasksHeadingId}
                label={tr("Задачи", "Tasks")}
              >
                {visibleTasks.map(renderTask)}
              </PaletteSection>
            ) : (
              visibleTasks.map(renderTask)
            ))}
        </div>
      )}
      {status}
      {!status && matches.length > previewLimit && allHref && (
        <a className="all-search-results" href={allHref}>
          {tr("Открыть все результаты", "Open all results")}{" "}
          <Icon name="arrow" size={14} />
        </a>
      )}
      {hasGroups && (
        <div className="palette-footer" aria-hidden="true">
          <span>
            <kbd>↑</kbd> <kbd>↓</kbd> {tr("навигация", "navigate")}
          </span>
          <span>
            <kbd>Enter</kbd> {tr("открыть", "select")}
          </span>
          <span>
            <kbd>Esc</kbd> {tr("закрыть", "close")}
          </span>
        </div>
      )}
    </Dialog>
  );
}
