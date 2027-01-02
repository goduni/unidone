import { useEffect, useRef, useState } from "react";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import {
  PRIORITIES,
  priorityLabel,
  type TaskPriority,
} from "../../shared/labels";
import { Picker } from "../../shared/picker";
import { useRead } from "../../shared/read";
import { Button, Feedback, Icon } from "../../shared/ui";
import { useLiveEvents } from "../../shared/events";
import { myTasks, type MyTask, type MyTaskList, type MyTaskSort } from "./data";
import { deadlineTaskHref, formatDeadlineBadge } from "./deadlines";

export const MY_TASKS_PAGE_SIZE = 50;

export type ProjectOption = {
  id: string;
  name: string;
};

export function mergeProjectOptions(
  existing: readonly ProjectOption[],
  tasks: readonly Pick<MyTask, "project_id" | "project_name">[],
  intl: string,
): ProjectOption[] {
  const map = new Map(existing.map((project) => [project.id, project.name]));
  for (const task of tasks) {
    map.set(task.project_id, task.project_name);
  }
  return Array.from(map, ([id, name]) => ({ id, name })).toSorted((a, b) =>
    a.name.localeCompare(b.name, intl),
  );
}

export function mergeUniqueTasks(
  pages: readonly (readonly MyTask[])[],
): MyTask[] {
  const seen = new Set<string>();
  const combined: MyTask[] = [];
  for (const page of pages) {
    for (const task of page) {
      if (seen.has(task.id)) continue;
      seen.add(task.id);
      combined.push(task);
    }
  }
  return combined;
}

export function MyTasksSection({ now }: { now: number }) {
  const { locale, intl, tr: t } = useTr();
  const [project, setProject] = useState("");
  const [priorityFilter, setPriorityFilter] = useState<TaskPriority | "">("");
  const [sort, setSort] = useState<MyTaskSort>("priority");
  const [reloadNonce, setReloadNonce] = useState(0);
  const [knownProjects, setKnownProjects] = useState<ProjectOption[]>([]);
  const [extraState, setExtraState] = useState<{
    key: string;
    pages: MyTaskList[];
  }>({ key: "", pages: [] });
  const [loadMoreState, setLoadMoreState] = useState<{
    key: string;
    loading: boolean;
    error: string;
  }>({ key: "", loading: false, error: "" });
  const loadMoreController = useRef<AbortController | null>(null);

  const requestKey = `${project}:${priorityFilter}:${sort}:${reloadNonce}`;
  const data = useRead(
    `overview-my-tasks:${requestKey}`,
    async (signal) => {
      const page = await myTasks(
        {
          project,
          priority: priorityFilter,
          sort,
          offset: 0,
          limit: MY_TASKS_PAGE_SIZE,
        },
        signal,
      );
      if (!signal.aborted) {
        setKnownProjects((prev) =>
          mergeProjectOptions(
            project || priorityFilter ? prev : [],
            page.tasks,
            intl,
          ),
        );
      }
      return page;
    },
    true,
  );

  useLiveEvents(
    (event) =>
      event.scope === "task" ||
      event.scope === "project" ||
      event.scope === "space",
    () => {
      loadMoreController.current?.abort();
      setReloadNonce((n) => n + 1);
    },
  );

  useEffect(() => () => loadMoreController.current?.abort(), []);

  const extraPages = extraState.key === requestKey ? extraState.pages : [];
  const loadingMore = loadMoreState.key === requestKey && loadMoreState.loading;
  const loadMoreError =
    loadMoreState.key === requestKey ? loadMoreState.error : "";
  const firstPage = data.state.status === "ready" ? data.state.value : null;
  const rows = firstPage
    ? mergeUniqueTasks([firstPage.tasks, ...extraPages.map((p) => p.tasks)])
    : [];
  const hasMore =
    extraPages.length > 0
      ? Boolean(extraPages.at(-1)?.has_more)
      : Boolean(firstPage?.has_more);
  const hasActiveFilter = Boolean(project || priorityFilter);

  const priorityOptions = [
    { value: "", label: t("Все приоритеты", "All priorities") },
    ...PRIORITIES.toReversed().map((item) => ({
      value: item.value,
      label: item.label,
    })),
  ];
  const projectOptions = [
    { value: "", label: t("Все проекты", "All projects") },
    ...knownProjects.map((item) => ({ value: item.id, label: item.name })),
  ];
  const sortOptions = [
    { value: "priority", label: t("По приоритету", "By priority") },
    { value: "due_at", label: t("По сроку", "By deadline") },
    { value: "updated_at", label: t("По обновлению", "By updated") },
  ];

  function changeProject(next: string) {
    loadMoreController.current?.abort();
    setProject(next);
  }

  function changePriority(next: string) {
    loadMoreController.current?.abort();
    setPriorityFilter(next as TaskPriority | "");
  }

  function changeSort(next: string) {
    loadMoreController.current?.abort();
    setSort(next as MyTaskSort);
  }

  function resetFilters() {
    loadMoreController.current?.abort();
    setProject("");
    setPriorityFilter("");
  }

  async function loadMore() {
    if (loadingMore || !hasMore) return;
    loadMoreController.current?.abort();
    const controller = new AbortController();
    loadMoreController.current = controller;
    const activeKey = requestKey;
    setLoadMoreState({ key: activeKey, loading: true, error: "" });
    const nextOffset =
      (firstPage?.tasks.length ?? 0) +
      extraPages.reduce((sum, page) => sum + page.tasks.length, 0);
    try {
      const nextPage = await myTasks(
        {
          project,
          priority: priorityFilter,
          sort,
          offset: nextOffset,
          limit: MY_TASKS_PAGE_SIZE,
        },
        controller.signal,
      );
      if (controller.signal.aborted) return;
      setKnownProjects((prev) =>
        mergeProjectOptions(prev, nextPage.tasks, intl),
      );
      setExtraState((prev) => ({
        key: activeKey,
        pages: prev.key === activeKey ? [...prev.pages, nextPage] : [nextPage],
      }));
      setLoadMoreState({ key: activeKey, loading: false, error: "" });
    } catch (cause) {
      if (controller.signal.aborted) return;
      setLoadMoreState({
        key: activeKey,
        loading: false,
        error: problem(cause),
      });
    }
  }

  return (
    <section className="my-tasks-section" aria-labelledby="my-tasks-heading">
      <div className="section-title">
        <h2 id="my-tasks-heading">{t("Мои задачи", "My tasks")}</h2>
        <small>{hasMore ? `${rows.length}+` : rows.length}</small>
      </div>
      <div className="my-tasks-filters">
        {knownProjects.length > 0 && (
          <Picker
            label={t("Проект", "Project")}
            hideLabel
            value={project}
            options={projectOptions}
            onChange={changeProject}
          />
        )}
        <Picker
          label={t("Приоритет", "Priority")}
          hideLabel
          value={priorityFilter}
          options={priorityOptions}
          onChange={changePriority}
        />
        <Picker
          label={t("Сортировка", "Sort")}
          hideLabel
          value={sort}
          options={sortOptions}
          onChange={changeSort}
        />
        {hasActiveFilter && (
          <Button
            variant="quiet"
            className="my-tasks-reset"
            onClick={resetFilters}
          >
            {t("Сбросить", "Reset")}
          </Button>
        )}
      </div>
      {data.state.status === "loading" ? (
        <div className="loading-feed" aria-busy="true">
          <output className="sr">
            {t("Загрузка моих задач", "Loading my tasks")}
          </output>
          <i aria-hidden="true" />
        </div>
      ) : data.state.status === "error" ? (
        <Feedback
          kind="error"
          action={
            <Button onClick={data.reload}>{t("Повторить", "Retry")}</Button>
          }
        >
          {problem(data.state.error)}
        </Feedback>
      ) : rows.length > 0 ? (
        <>
          <ul className="home-feed my-tasks-list">
            {rows.map((task) => {
              const badge = task.due_at
                ? formatDeadlineBadge(task.due_at, now, locale)
                : null;
              return (
                <li key={task.id}>
                  <Icon name="checklist" size={15} />
                  <div>
                    <span className="event-title">
                      <a href={deadlineTaskHref(task)}>{task.title}</a>
                    </span>
                    <small>
                      <span className="task-key">{task.reference}</span>
                      {" · " + task.project_name + " · " + task.status_name}
                    </small>
                  </div>
                  {(task.priority !== "none" || badge) && (
                    <span className="my-task-meta">
                      {task.priority !== "none" && (
                        <span
                          className="priority-badge"
                          data-priority={task.priority}
                        >
                          {priorityLabel(task.priority, locale)}
                        </span>
                      )}
                      {badge && (
                        <small
                          className={badge.overdue ? "attention" : undefined}
                        >
                          {badge.text}
                        </small>
                      )}
                    </span>
                  )}
                </li>
              );
            })}
          </ul>
          {loadMoreError && <Feedback kind="error">{loadMoreError}</Feedback>}
          {hasMore && (
            <div className="my-tasks-more">
              <Button
                variant="secondary"
                disabled={loadingMore}
                onClick={() => void loadMore()}
              >
                {loadingMore
                  ? t("Загрузка…", "Loading…")
                  : t("Показать ещё", "Load more")}
              </Button>
            </div>
          )}
        </>
      ) : (
        <Feedback
          kind="empty"
          action={
            hasActiveFilter ? (
              <Button variant="quiet" onClick={resetFilters}>
                {t("Сбросить фильтры", "Reset filters")}
              </Button>
            ) : undefined
          }
        >
          {hasActiveFilter
            ? t(
                "По выбранным фильтрам задач нет.",
                "No tasks match the selected filters.",
              )
            : t(
                "Назначенных открытых задач пока нет.",
                "No open tasks assigned to you yet.",
              )}
        </Feedback>
      )}
    </section>
  );
}
