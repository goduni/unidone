import { useEffect, useRef, useState, type FormEvent } from "react";
import { useTr, type Locale } from "../shared/i18n";
import { Icon } from "../shared/ui";

type ColumnId = "ideas" | "progress" | "done";
type Priority = "urgent" | "high" | "medium" | "low";
type StageTab = "board" | "list";

interface DemoLabel {
  name: string;
  tone: "red" | "purple" | "blue" | "green" | "orange";
}

interface DemoComment {
  author: string;
  initials: string;
  tone: 0 | 1 | 2 | 3;
  text: string;
  time: string;
  custom?: boolean;
}

interface DemoTask {
  key: string;
  title: string;
  description: string;
  column: ColumnId;
  priority: Priority;
  labels: DemoLabel[];
  assignee: { initials: string; name: string; tone: 0 | 1 | 2 | 3 };
  due: string;
  overdue?: boolean;
  files?: number;
  comments: DemoComment[];
}

const columnsByLocale: Record<
  Locale,
  { id: ColumnId; name: string; done?: boolean }[]
> = {
  ru: [
    { id: "ideas", name: "В планах" },
    { id: "progress", name: "В работе" },
    { id: "done", name: "Готово", done: true },
  ],
  en: [
    { id: "ideas", name: "Planned" },
    { id: "progress", name: "In progress" },
    { id: "done", name: "Done", done: true },
  ],
};

const priorityMetaByLocale: Record<
  Locale,
  Record<Priority, { label: string; rank: number }>
> = {
  ru: {
    urgent: { label: "Срочный", rank: 4 },
    high: { label: "Высокий", rank: 3 },
    medium: { label: "Средний", rank: 2 },
    low: { label: "Низкий", rank: 1 },
  },
  en: {
    urgent: { label: "Urgent", rank: 4 },
    high: { label: "High", rank: 3 },
    medium: { label: "Medium", rank: 2 },
    low: { label: "Low", rank: 1 },
  },
};

const initialTasksByLocale: Record<Locale, DemoTask[]> = {
  ru: [
    {
      key: "WEB-41",
      title: "Утвердить главную страницу и тексты",
      description:
        "Вычитать первый экран, проверить кнопки на телефоне и утвердить версию для рассылки.",
      column: "progress",
      priority: "urgent",
      labels: [
        { name: "Дизайн", tone: "purple" },
        { name: "Запуск", tone: "red" },
      ],
      assignee: { initials: "АК", name: "Анна Ковалёва", tone: 1 },
      due: "Сегодня",
      overdue: true,
      files: 2,
      comments: [
        {
          author: "Анна Ковалёва",
          initials: "АК",
          tone: 1,
          text: "Загрузила обновлённый макет, тексты стали короче.",
          time: "14 мин назад",
        },
        {
          author: "Дмитрий Морозов",
          initials: "ДМ",
          tone: 3,
          text: "В тёмной теме всё читается хорошо, можно выпускать.",
          time: "5 мин назад",
        },
      ],
    },
    {
      key: "WEB-42",
      title: "Собрать фото команды и три кейса",
      description:
        "Отобрать живые портреты и короткие цитаты по трём студийным проектам.",
      column: "progress",
      priority: "high",
      labels: [{ name: "Контент", tone: "blue" }],
      assignee: { initials: "ДМ", name: "Дмитрий Морозов", tone: 3 },
      due: "Завтра",
      comments: [
        {
          author: "Елена Соколова",
          initials: "ЕС",
          tone: 0,
          text: "Два клиента уже подтвердили публикацию, ждём третьего.",
          time: "1 час назад",
        },
      ],
    },
    {
      key: "WEB-43",
      title: "Написать письмо для первых клиентов",
      description: "Короткое письмо: что нового, ссылка на вход и контакты.",
      column: "ideas",
      priority: "high",
      labels: [{ name: "Маркетинг", tone: "orange" }],
      assignee: { initials: "ЕС", name: "Елена Соколова", tone: 0 },
      due: "3 дек",
      comments: [],
    },
    {
      key: "WEB-44",
      title: "Проверить мобильную версию и форму заявки",
      description:
        "Пройти регистрацию, создание проекта и проверку карточки с телефона.",
      column: "ideas",
      priority: "medium",
      labels: [{ name: "Проверка", tone: "purple" }],
      assignee: { initials: "АК", name: "Анна Ковалёва", tone: 1 },
      due: "5 дек",
      comments: [],
    },
    {
      key: "WEB-45",
      title: "Согласовать план публикаций на декабрь",
      description: "Утвердить даты анонсов, обложки и короткие превью.",
      column: "done",
      priority: "medium",
      labels: [{ name: "Маркетинг", tone: "green" }],
      assignee: { initials: "ЕС", name: "Елена Соколова", tone: 0 },
      due: "29 ноя",
      files: 1,
      comments: [
        {
          author: "Елена Соколова",
          initials: "ЕС",
          tone: 0,
          text: "План утвердили, материалы лежат во вложениях.",
          time: "вчера",
        },
      ],
    },
    {
      key: "WEB-46",
      title: "Обновить презентацию студии",
      description: "Добавить свежие экраны и блок с отзывами клиентов.",
      column: "done",
      priority: "low",
      labels: [{ name: "Дизайн", tone: "blue" }],
      assignee: { initials: "ДМ", name: "Дмитрий Морозов", tone: 3 },
      due: "28 ноя",
      comments: [],
    },
  ],
  en: [
    {
      key: "WEB-41",
      title: "Approve homepage layout and copy",
      description:
        "Proofread the hero section, check buttons on mobile, and approve the launch newsletter version.",
      column: "progress",
      priority: "urgent",
      labels: [
        { name: "Design", tone: "purple" },
        { name: "Launch", tone: "red" },
      ],
      assignee: { initials: "AK", name: "Anna Kovaleva", tone: 1 },
      due: "Today",
      overdue: true,
      files: 2,
      comments: [
        {
          author: "Anna Kovaleva",
          initials: "AK",
          tone: 1,
          text: "Uploaded the updated mockup—the copy is tighter now.",
          time: "14 min ago",
        },
        {
          author: "Dmitry Morozov",
          initials: "DM",
          tone: 3,
          text: "Dark mode contrast looks great, ready to ship.",
          time: "5 min ago",
        },
      ],
    },
    {
      key: "WEB-42",
      title: "Collect team photos and three case studies",
      description:
        "Pick candid portraits and short quotes from three studio client projects.",
      column: "progress",
      priority: "high",
      labels: [{ name: "Content", tone: "blue" }],
      assignee: { initials: "DM", name: "Dmitry Morozov", tone: 3 },
      due: "Tomorrow",
      comments: [
        {
          author: "Elena Sokolova",
          initials: "ES",
          tone: 0,
          text: "Two clients already approved publishing; waiting on the third.",
          time: "1 hr ago",
        },
      ],
    },
    {
      key: "WEB-43",
      title: "Write launch email for early customers",
      description:
        "Short email covering what is new, sign-in link, and contact details.",
      column: "ideas",
      priority: "high",
      labels: [{ name: "Marketing", tone: "orange" }],
      assignee: { initials: "ES", name: "Elena Sokolova", tone: 0 },
      due: "Dec 3",
      comments: [],
    },
    {
      key: "WEB-44",
      title: "Verify mobile layout and sign-up form",
      description:
        "Walk through sign-up, creating a project, and editing a task card on a phone.",
      column: "ideas",
      priority: "medium",
      labels: [{ name: "QA", tone: "purple" }],
      assignee: { initials: "AK", name: "Anna Kovaleva", tone: 1 },
      due: "Dec 5",
      comments: [],
    },
    {
      key: "WEB-45",
      title: "Approve December publishing plan",
      description:
        "Lock announcement dates, cover graphics, and short teasers.",
      column: "done",
      priority: "medium",
      labels: [{ name: "Marketing", tone: "green" }],
      assignee: { initials: "ES", name: "Elena Sokolova", tone: 0 },
      due: "Nov 29",
      files: 1,
      comments: [
        {
          author: "Elena Sokolova",
          initials: "ES",
          tone: 0,
          text: "Plan approved; all assets are attached to the task.",
          time: "yesterday",
        },
      ],
    },
    {
      key: "WEB-46",
      title: "Update studio presentation",
      description: "Add fresh product screens and a client testimonials slide.",
      column: "done",
      priority: "low",
      labels: [{ name: "Design", tone: "blue" }],
      assignee: { initials: "DM", name: "Dmitry Morozov", tone: 3 },
      due: "Nov 28",
      comments: [],
    },
  ],
};

function nextColumn(current: ColumnId): ColumnId {
  if (current === "ideas") return "progress";
  if (current === "progress") return "done";
  return "ideas";
}

function PriorityBars({ priority }: { priority: Priority }) {
  const { pick, tr } = useTr();
  const priorityMeta = pick(priorityMetaByLocale);
  const active = priorityMeta[priority].rank;
  return (
    <span
      className="lp-prio"
      data-priority={priority}
      title={tr("Приоритет: {label}", "Priority: {label}", {
        label: priorityMeta[priority].label,
      })}
    >
      <span className="lp-prio-bars" aria-hidden="true">
        {[1, 2, 3, 4].map((level) => (
          <i key={level} data-on={level <= active || undefined} />
        ))}
      </span>
      <span className="lp-prio-text">{priorityMeta[priority].label}</span>
    </span>
  );
}

export function LandingStage() {
  const { locale, pick, tr } = useTr();
  const columns = pick(columnsByLocale);
  const priorityMeta = pick(priorityMetaByLocale);

  const [tab, setTab] = useState<StageTab>("board");
  const [tasksLocale, setTasksLocale] = useState<Locale>(locale);
  const [tasks, setTasks] = useState<DemoTask[]>(
    () => initialTasksByLocale[locale],
  );
  const [priorityFilter, setPriorityFilter] = useState<Priority | "all">("all");
  const [search, setSearch] = useState("");
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [newTitle, setNewTitle] = useState("");
  const [adding, setAdding] = useState(false);
  const newInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (adding) newInputRef.current?.focus();
  }, [adding]);
  const [replyText, setReplyText] = useState("");
  const [nextNum, setNextNum] = useState(47);
  const [liveStatus, setLiveStatus] = useState<string | null>(null);

  if (tasksLocale !== locale) {
    setTasksLocale(locale);
    const localizedSeeds = new Map(
      initialTasksByLocale[locale].map((seed) => [seed.key, seed]),
    );
    setTasks((prev) =>
      prev.map((item) => {
        const seed = localizedSeeds.get(item.key);
        const customComments = item.comments
          .filter((comment) => comment.custom)
          .map((comment) => ({
            ...comment,
            author: locale === "en" ? "You" : "Вы",
            initials: locale === "en" ? "YOU" : "ВЫ",
            time: locale === "en" ? "just now" : "только что",
          }));
        if (seed) {
          return {
            ...seed,
            column: item.column,
            priority: item.priority,
            comments: [...seed.comments, ...customComments],
          };
        }
        return {
          ...item,
          description:
            locale === "en"
              ? "Added directly in the interactive preview."
              : "Добавлена прямо в интерактивном превью.",
          labels: [{ name: locale === "en" ? "New" : "Новое", tone: "purple" }],
          assignee: {
            initials: locale === "en" ? "YOU" : "ВЫ",
            name: locale === "en" ? "You" : "Вы",
            tone: 2,
          },
          due: locale === "en" ? "This week" : "На неделе",
          comments: customComments,
        };
      }),
    );
    setLiveStatus(null);
  }

  const doneCount = tasks.filter((t) => t.column === "done").length;
  const query = search.trim().toLowerCase();

  const visibleTasks = tasks.filter((t) => {
    if (
      priorityFilter !== "all" &&
      tab === "list" &&
      t.priority !== priorityFilter
    )
      return false;
    if (!query) return true;
    return (
      t.key.toLowerCase().includes(query) ||
      t.title.toLowerCase().includes(query) ||
      t.labels.some((l) => l.name.toLowerCase().includes(query))
    );
  });

  const selectedTask = selectedKey
    ? (tasks.find((t) => t.key === selectedKey) ?? null)
    : null;

  const moveTask = (key: string, explicitColumn?: ColumnId) => {
    setTasks((prev) =>
      prev.map((item) => {
        if (item.key !== key) return item;
        const target = explicitColumn ?? nextColumn(item.column);
        const targetName = columns.find((c) => c.id === target)?.name ?? target;
        setLiveStatus(
          tr("{key} → «{target}»", '{key} → "{target}"', {
            key,
            target: targetName,
          }),
        );
        return { ...item, column: target };
      }),
    );
  };

  const setTaskPriority = (key: string, priority: Priority) => {
    setTasks((prev) =>
      prev.map((item) => (item.key === key ? { ...item, priority } : item)),
    );
    setLiveStatus(
      tr("{key} · приоритет «{label}»", '{key} · priority "{label}"', {
        key,
        label: priorityMeta[priority].label,
      }),
    );
  };

  const addQuickTask = (e: FormEvent) => {
    e.preventDefault();
    const title = newTitle.trim();
    if (!title) return;
    const key = `WEB-${nextNum}`;
    const created: DemoTask = {
      key,
      title,
      description: tr(
        "Добавлена прямо в интерактивном превью.",
        "Added directly in the interactive preview.",
      ),
      column: "ideas",
      priority: "medium",
      labels: [{ name: tr("Новое", "New"), tone: "purple" }],
      assignee: {
        initials: tr("ВЫ", "YOU"),
        name: tr("Вы", "You"),
        tone: 2,
      },
      due: tr("На неделе", "This week"),
      comments: [],
    };
    setTasks((prev) => [created, ...prev]);
    setNextNum((n) => n + 1);
    setNewTitle("");
    setAdding(false);
    setTab("board");
    setSelectedKey(key);
    setLiveStatus(tr("Создана задача {key}", "Created task {key}", { key }));
  };

  const addComment = (key: string, text: string) => {
    const body = text.trim();
    if (!body) return;
    setTasks((prev) =>
      prev.map((item) =>
        item.key === key
          ? {
              ...item,
              comments: [
                ...item.comments,
                {
                  author: tr("Вы", "You"),
                  initials: tr("ВЫ", "YOU"),
                  tone: 2,
                  text: body,
                  time: tr("только что", "just now"),
                  custom: true,
                },
              ],
            }
          : item,
      ),
    );
    setReplyText("");
    setLiveStatus(
      tr("Новый комментарий в {key}", "New comment on {key}", { key }),
    );
  };

  return (
    <div
      className="lp-stage"
      aria-label={tr(
        "Интерактивный предпросмотр Unidone",
        "Interactive Unidone preview",
      )}
    >
      <div className="lp-stage-chrome">
        <div className="lp-stage-dots" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
        <div className="lp-stage-crumb">
          <span>{tr("Студия", "Studio")}</span>
          <span className="lp-sep">/</span>
          <strong>{tr("Запуск нового сайта", "Website launch")}</strong>
        </div>
        <output className="lp-stage-live" aria-live="polite">
          <span className="lp-live-dot" aria-hidden="true" />
          <span>
            {liveStatus ??
              tr(
                "Синхронизировано · нажмите на любую задачу",
                "Synced · click any task",
              )}
          </span>
        </output>
      </div>

      <div className="lp-stage-body">
        <aside className="lp-stage-nav">
          <label className="lp-stage-search">
            <Icon name="search" size={14} />
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={tr("Найти задачу…", "Find a task…")}
              aria-label={tr(
                "Поиск по задачам в превью",
                "Search preview tasks",
              )}
            />
            {search ? (
              <button
                type="button"
                className="lp-search-clear"
                aria-label={tr("Очистить поиск", "Clear search")}
                onClick={() => setSearch("")}
              >
                <Icon name="close" size={12} />
              </button>
            ) : (
              <kbd>⌘K</kbd>
            )}
          </label>
          <div className="lp-stage-links" aria-hidden="true">
            <span className="lp-stage-link">
              <Icon name="home" size={14} />
              <span>{tr("Обзор", "Overview")}</span>
            </span>
            <span className="lp-stage-link">
              <Icon name="inbox" size={14} />
              <span>{tr("Входящие", "Inbox")}</span>
              <em>3</em>
            </span>
            <span className="lp-stage-link">
              <Icon name="clock" size={14} />
              <span>{tr("Напоминания", "Reminders")}</span>
            </span>
          </div>
          <div className="lp-stage-group" aria-hidden="true">
            <span className="lp-stage-heading">
              {tr("Пространства", "Spaces")}
            </span>
            <span className="lp-stage-space">
              <i />
              <span>{tr("Студия", "Studio")}</span>
            </span>
            <span className="lp-stage-project is-current">
              <span>WEB</span>
              <b>{tr("Запуск сайта", "Website launch")}</b>
            </span>
            <span className="lp-stage-project">
              <span>MKT</span>
              <b>{tr("Маркетинг", "Marketing")}</b>
            </span>
            <span className="lp-stage-project">
              <span>ME</span>
              <b>{tr("Личные дела", "Personal")}</b>
            </span>
          </div>
        </aside>

        <div className="lp-stage-main">
          <div className="lp-stage-toolbar">
            <div
              className="lp-stage-tabs"
              role="tablist"
              aria-label={tr("Режим предпросмотра", "Preview mode")}
            >
              <button
                type="button"
                role="tab"
                aria-selected={tab === "board"}
                className="lp-stage-tab"
                onClick={() => setTab("board")}
              >
                <Icon name="board" size={14} />
                <span>{tr("Доска", "Board")}</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={tab === "list"}
                className="lp-stage-tab"
                onClick={() => setTab("list")}
              >
                <Icon name="list" size={14} />
                <span>{tr("Список", "List")}</span>
              </button>
            </div>

            <div className="lp-stage-tools-right">
              <button
                type="button"
                className="lp-quick-add-trigger"
                onClick={() => setAdding((v) => !v)}
              >
                <Icon name="plus" size={13} />
                <span>{tr("Новая задача", "New task")}</span>
              </button>
              <div className="lp-stage-progress">
                <span>
                  {tr("Готово", "Done")}{" "}
                  <strong>
                    {doneCount}/{tasks.length}
                  </strong>
                </span>
                <span className="lp-progress-track" aria-hidden="true">
                  <i
                    style={{
                      width: `${Math.round((doneCount / tasks.length) * 100)}%`,
                    }}
                  />
                </span>
              </div>
            </div>
          </div>

          {adding && (
            <form className="lp-quick-form" onSubmit={addQuickTask}>
              <input
                ref={newInputRef}
                type="text"
                value={newTitle}
                onChange={(e) => setNewTitle(e.target.value)}
                placeholder={tr(
                  "Например: согласовать обложку для презентации…",
                  "e.g. Approve cover slide for presentation…",
                )}
                aria-label={tr("Название новой задачи", "New task title")}
              />
              <button type="submit" data-variant="primary">
                {tr("Добавить", "Add")}
              </button>
              <button
                type="button"
                data-variant="quiet"
                onClick={() => setAdding(false)}
              >
                {tr("Отмена", "Cancel")}
              </button>
            </form>
          )}

          <div
            className="lp-stage-workspace"
            data-drawer={Boolean(selectedTask) || undefined}
          >
            {tab === "board" && (
              <div className="lp-kanban" role="tabpanel">
                {columns.map((col) => {
                  const colTasks = visibleTasks.filter(
                    (t) => t.column === col.id,
                  );
                  return (
                    <div className="lp-col" key={col.id}>
                      <div className="lp-col-head">
                        <span
                          className="lp-col-dot"
                          data-done={col.done || undefined}
                          data-col={col.id}
                          aria-hidden="true"
                        />
                        <h3>{col.name}</h3>
                        <span className="lp-col-count">{colTasks.length}</span>
                      </div>
                      <div className="lp-col-cards">
                        {colTasks.length === 0 ? (
                          <div className="lp-col-empty">
                            {query
                              ? tr("Ничего не найдено", "Nothing found")
                              : tr("Пока пусто", "Empty for now")}
                          </div>
                        ) : (
                          colTasks.map((task) => (
                            <article
                              key={task.key}
                              className="lp-card"
                              data-selected={
                                selectedKey === task.key || undefined
                              }
                              data-fresh={
                                Number(task.key.slice(4)) >= 47 || undefined
                              }
                            >
                              <div className="lp-card-top">
                                <span className="lp-key">{task.key}</span>
                                <button
                                  type="button"
                                  className="lp-move-btn"
                                  onClick={() => moveTask(task.key)}
                                  title={tr(
                                    "Перенести на следующий этап",
                                    "Move to next column",
                                  )}
                                >
                                  <span>
                                    {col.done
                                      ? tr("Вернуть", "Reopen")
                                      : tr("Дальше", "Advance")}
                                  </span>
                                  <Icon name="arrow" size={12} />
                                </button>
                              </div>
                              <button
                                type="button"
                                className="lp-card-open"
                                onClick={() =>
                                  setSelectedKey(
                                    selectedKey === task.key ? null : task.key,
                                  )
                                }
                              >
                                <span className="lp-card-title">
                                  {task.title}
                                </span>
                              </button>
                              <div className="lp-card-tags">
                                <PriorityBars priority={task.priority} />
                                {task.labels.map((label) => (
                                  <span
                                    key={label.name}
                                    className="lp-label"
                                    data-tone={label.tone}
                                  >
                                    <i aria-hidden="true" />
                                    {label.name}
                                  </span>
                                ))}
                              </div>
                              <div className="lp-card-foot">
                                <span
                                  className="lp-due"
                                  data-overdue={
                                    (task.overdue && !col.done) || undefined
                                  }
                                >
                                  {task.due}
                                </span>
                                <div className="lp-card-meta">
                                  {task.files ? (
                                    <span className="lp-stat">
                                      <Icon name="clip" size={12} />
                                      {task.files}
                                    </span>
                                  ) : null}
                                  {task.comments.length > 0 ? (
                                    <span className="lp-stat">
                                      <Icon name="message" size={12} />
                                      {task.comments.length}
                                    </span>
                                  ) : null}
                                  <span
                                    className="lp-avatar"
                                    data-tone={task.assignee.tone}
                                    title={task.assignee.name}
                                  >
                                    {task.assignee.initials}
                                  </span>
                                </div>
                              </div>
                            </article>
                          ))
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}

            {tab === "list" && (
              <div className="lp-list-view" role="tabpanel">
                <div className="lp-list-filters">
                  {(["all", "urgent", "high", "medium", "low"] as const).map(
                    (level) => (
                      <button
                        key={level}
                        type="button"
                        className="lp-filter-chip"
                        aria-pressed={priorityFilter === level}
                        onClick={() => setPriorityFilter(level)}
                      >
                        {level === "all"
                          ? tr("Все задачи", "All tasks")
                          : priorityMeta[level].label}
                      </button>
                    ),
                  )}
                </div>
                <div className="lp-list-table">
                  {visibleTasks.length === 0 ? (
                    <div className="lp-col-empty">
                      {tr(
                        "По этому фильтру задач нет",
                        "No tasks match this filter",
                      )}
                    </div>
                  ) : (
                    visibleTasks.map((task) => {
                      const col = columns.find((c) => c.id === task.column);
                      return (
                        <div
                          className="lp-list-row"
                          key={task.key}
                          data-selected={selectedKey === task.key || undefined}
                        >
                          <button
                            type="button"
                            className="lp-status-toggle"
                            data-done={col?.done || undefined}
                            aria-label={tr(
                              "Сменить статус задачи {key}",
                              "Change status of task {key}",
                              { key: task.key },
                            )}
                            onClick={() => moveTask(task.key)}
                          >
                            {col?.done ? <Icon name="check" size={11} /> : null}
                          </button>
                          <span className="lp-key">{task.key}</span>
                          <button
                            type="button"
                            className="lp-list-title-btn"
                            onClick={() =>
                              setSelectedKey(
                                selectedKey === task.key ? null : task.key,
                              )
                            }
                          >
                            {task.title}
                          </button>
                          <span className="lp-list-labels">
                            {task.labels.map((label) => (
                              <span
                                key={label.name}
                                className="lp-label"
                                data-tone={label.tone}
                              >
                                <i aria-hidden="true" />
                                {label.name}
                              </span>
                            ))}
                          </span>
                          <PriorityBars priority={task.priority} />
                          <span
                            className="lp-due"
                            data-overdue={
                              (task.overdue && !col?.done) || undefined
                            }
                          >
                            {task.due}
                          </span>
                          <span
                            className="lp-avatar"
                            data-tone={task.assignee.tone}
                            title={task.assignee.name}
                          >
                            {task.assignee.initials}
                          </span>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>
            )}

            {selectedTask && (
              <aside
                className="lp-drawer"
                aria-label={tr("Карточка задачи", "Task details")}
              >
                <div className="lp-drawer-head">
                  <span className="lp-key">{selectedTask.key}</span>
                  <button
                    type="button"
                    className="lp-search-clear"
                    aria-label={tr("Закрыть карточку", "Close task")}
                    onClick={() => setSelectedKey(null)}
                  >
                    <Icon name="close" size={14} />
                  </button>
                </div>
                <h4 className="lp-drawer-title">{selectedTask.title}</h4>
                <p className="lp-drawer-desc">{selectedTask.description}</p>

                <div className="lp-drawer-field">
                  <span>{tr("Этап", "Column")}</span>
                  <div className="lp-drawer-pills">
                    {columns.map((col) => (
                      <button
                        key={col.id}
                        type="button"
                        className="lp-mini-pill"
                        aria-pressed={selectedTask.column === col.id}
                        onClick={() => moveTask(selectedTask.key, col.id)}
                      >
                        {col.name}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="lp-drawer-field">
                  <span>{tr("Приоритет", "Priority")}</span>
                  <div className="lp-drawer-pills">
                    {(["urgent", "high", "medium", "low"] as const).map(
                      (level) => (
                        <button
                          key={level}
                          type="button"
                          className="lp-mini-pill"
                          aria-pressed={selectedTask.priority === level}
                          onClick={() =>
                            setTaskPriority(selectedTask.key, level)
                          }
                        >
                          {priorityMeta[level].label}
                        </button>
                      ),
                    )}
                  </div>
                </div>

                <div className="lp-drawer-comments">
                  <span className="lp-drawer-label">
                    {tr("Обсуждение ({count})", "Discussion ({count})", {
                      count: selectedTask.comments.length,
                    })}
                  </span>
                  {selectedTask.comments.length === 0 ? (
                    <p className="lp-drawer-empty">
                      {tr(
                        "Комментариев пока нет. Напишите первый ниже.",
                        "No comments yet. Write the first one below.",
                      )}
                    </p>
                  ) : (
                    <ul className="lp-drawer-feed">
                      {selectedTask.comments.map((comment, idx) => (
                        <li key={`${comment.author}-${idx}`}>
                          <span className="lp-avatar" data-tone={comment.tone}>
                            {comment.initials}
                          </span>
                          <div>
                            <strong>
                              {comment.author} <small>{comment.time}</small>
                            </strong>
                            <p>{comment.text}</p>
                          </div>
                        </li>
                      ))}
                    </ul>
                  )}
                  <form
                    className="lp-drawer-reply"
                    onSubmit={(e) => {
                      e.preventDefault();
                      addComment(selectedTask.key, replyText);
                    }}
                  >
                    <input
                      type="text"
                      value={replyText}
                      onChange={(e) => setReplyText(e.target.value)}
                      placeholder={tr(
                        "Написать комментарий…",
                        "Write a comment…",
                      )}
                      aria-label={tr(
                        "Написать комментарий в задаче",
                        "Write a comment on the task",
                      )}
                    />
                    <button type="submit" aria-label={tr("Отправить", "Send")}>
                      <Icon name="send" size={13} />
                    </button>
                  </form>
                </div>
              </aside>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
