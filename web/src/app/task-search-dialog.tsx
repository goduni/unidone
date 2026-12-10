import {
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { SearchField } from "../shared/controls";
import { useTr } from "../shared/i18n";
import { Dialog, Icon } from "../shared/ui";

const previewLimit = 50;
type SearchOption = {
  href: string;
  task: { reference: string; title: string };
  projectName: string;
};

export function TaskSearchDialog({
  query,
  onQuery,
  matches,
  allHref,
  scopePicker,
  status,
  close,
}: {
  query: string;
  onQuery: (value: string) => void;
  matches: SearchOption[];
  allHref?: string;
  scopePicker?: ReactNode;
  status?: ReactNode;
  close: () => void;
}) {
  const { tr } = useTr();
  const [selected, setSelected] = useState("");
  const listId = useId(),
    list = useRef<HTMLDivElement>(null);
  const visible = matches.slice(0, previewLimit);
  const active = Math.max(
    0,
    visible.findIndex((m) => m.href === selected),
  );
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
    if (!visible.length) return;
    if (e.key === "Enter") {
      e.preventDefault();
      list.current
        ?.querySelector<HTMLAnchorElement>('[aria-selected="true"]')
        ?.click();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = Math.min(
        visible.length - 1,
        Math.max(0, active + (e.key === "ArrowDown" ? 1 : -1)),
      );
      setSelected(visible[next]!.href);
      list.current?.children[next]?.scrollIntoView({ block: "nearest" });
    }
  }
  return (
    <Dialog
      variant="search"
      title={tr("Поиск задач", "Search tasks")}
      close={close}
    >
      <SearchField
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- SearchField forwards this role to its native input.
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={visible.length > 0}
        aria-controls={visible.length ? listId : undefined}
        aria-activedescendant={
          visible.length ? listId + "-" + active : undefined
        }
        label={tr("Название, ключ или описание", "Title, key, or description")}
        placeholder={tr("Найти задачу…", "Find a task…")}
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
      {status ?? (
        <>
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
                : query.trim()
                  ? tr("По запросу нет задач.", "No tasks match your query.")
                  : tr("Пока нет задач.", "No tasks yet.")}
          </output>
          {visible.length > 0 && (
            <div
              ref={list}
              className="quick-results"
              // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- The search field keeps focus while navigating result links.
              role="listbox"
              id={listId}
              aria-label={tr("Найденные задачи", "Matching tasks")}
            >
              {visible.map(({ task, href, projectName }, i) => (
                <a
                  key={href}
                  href={href}
                  // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- A result also supports the browser's native link actions.
                  role="option"
                  aria-selected={i === active}
                  id={listId + "-" + i}
                  tabIndex={-1}
                  onMouseMove={() => setSelected(href)}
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
                  <Icon name="arrow" size={14} />
                </a>
              ))}
            </div>
          )}
          {matches.length > previewLimit && allHref && (
            <a className="all-search-results" href={allHref}>
              {tr("Открыть все результаты", "Open all results")}{" "}
              <Icon name="arrow" size={14} />
            </a>
          )}
        </>
      )}
    </Dialog>
  );
}
