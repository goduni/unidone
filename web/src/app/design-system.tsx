import { PushToggle } from "../features/connections";
import { AvatarFile } from "../shared/avatar-file";
import { ReminderActions, SubscriptionControls } from "../features/inbox";
import { FormDialog } from "../shared/form-dialog";
import { ActionForm } from "../shared/forms";
import { DraftAttachment } from "../shared/draft-attachment";
import { LocaleSwitch, useTr, type Locale } from "../shared/i18n";
import { Picker, personChoice } from "../shared/picker";
import projectCover from "../shared/assets/project-cover.jpg";
import {
  AttachmentPreview,
  Disclosure,
  ResourceLink,
  SearchField,
  TaskCard,
  ViewNav,
} from "../shared/controls";
import { useEffect, useState, type CSSProperties } from "react";
import {
  Avatar,
  Brand,
  Completion,
  Button,
  Feedback,
  Icon,
  IconButton,
  PersonMention,
  StatusMark,
  shortDate,
} from "../shared/ui";
import { InlineField } from "../shared/inline-field";
import { Theme } from "../shared/theme";
import { TaskSearchDialog } from "./task-search-dialog";
import {
  ColumnDraft,
  ListSortHeader,
  sortList,
  type ListSort,
  type Task,
} from "../features/tasks";
import "./design-system.css";

const sectionsByLocale: Record<Locale, readonly (readonly [string, string])[]> =
  {
    ru: [
      ["task", "Задача и действия"],
      ["states", "Состояния и эффекты"],
      ["controls", "Навигация и формы"],
      ["attachments", "Вложения"],
      ["color", "Цвет"],
      ["type", "Типографика"],
      ["feedback", "Обратная связь"],
    ],
    en: [
      ["task", "Task and actions"],
      ["states", "States and effects"],
      ["controls", "Navigation and forms"],
      ["attachments", "Attachments"],
      ["color", "Color"],
      ["type", "Typography"],
      ["feedback", "Feedback"],
    ],
  };

const paletteByLocale: Record<Locale, readonly (readonly [string, string])[]> =
  {
    ru: [
      ["Рабочая поверхность", "--canvas"],
      ["Поиск на обзоре", "--search-fill"],
      ["Разделитель", "--line"],
      ["Основной текст", "--text"],
      ["Метаданные", "--text-muted"],
      ["Основное действие", "--primary"],
      ["Текущий раздел", "--accent"],
      ["Фон выбора", "--selected"],
      ["Фокус", "--focus"],
      ["Завершено", "--good"],
      ["Срок прошёл", "--overdue"],
      ["Ошибка", "--danger"],
    ],
    en: [
      ["Canvas surface", "--canvas"],
      ["Overview search", "--search-fill"],
      ["Divider", "--line"],
      ["Primary text", "--text"],
      ["Metadata", "--text-muted"],
      ["Primary action", "--primary"],
      ["Active section", "--accent"],
      ["Selection fill", "--selected"],
      ["Focus", "--focus"],
      ["Completed", "--good"],
      ["Overdue", "--overdue"],
      ["Error", "--danger"],
    ],
  };

const stagesByLocale: Record<Locale, readonly string[]> = {
  ru: ["В очереди", "В работе", "На проверке", "Готово"],
  en: ["Queued", "In progress", "In review", "Done"],
};

const exampleTitleByLocale: Record<Locale, string> = {
  ru: "Согласовать макет выпуска",
  en: "Approve release mockup",
};

const sampleMembersByLocale: Record<
  Locale,
  readonly { name: string; login: string; avatar_url: string | null }[]
> = {
  ru: [
    { name: "Анна Левина", login: "anna", avatar_url: projectCover },
    { name: "Михаил Орлов", login: "mikhail", avatar_url: null },
  ],
  en: [
    { name: "Anna Levina", login: "anna", avatar_url: projectCover },
    { name: "Mikhail Orlov", login: "mikhail", avatar_url: null },
  ],
};

function makeInitialTask(locale: Locale) {
  return {
    title: exampleTitleByLocale[locale],
    description: "",
    stage: 1,
    person: String(sampleMembersByLocale[locale][0]!.login),
  };
}

function TaskExample() {
  const { locale, pick, tr } = useTr();
  const stages = pick(stagesByLocale);
  const sampleMembers = pick(sampleMembersByLocale);
  const initialTask = makeInitialTask(locale);
  const [deleting, setDeleting] = useState(false);
  const [taskLocale, setTaskLocale] = useState<Locale>(locale);
  const [task, setTask] = useState<typeof initialTask | null>(
    () => initialTask,
  );
  if (taskLocale !== locale) {
    const prevDefaultTitle = exampleTitleByLocale[taskLocale];
    setTaskLocale(locale);
    setTask((prev) =>
      prev && prev.title === prevDefaultTitle
        ? { ...prev, title: exampleTitleByLocale[locale] }
        : prev,
    );
  }
  const assignee =
    sampleMembers.find((p) => p.login === task?.person) ?? sampleMembers[0]!;
  return (
    <>
      {task && deleting && (
        <FormDialog
          title={tr("Удалить задачу DS-12?", "Delete task DS-12?")}
          label={tr("Удалить задачу", "Delete task")}
          danger
          close={() => setDeleting(false)}
          submit={() => Promise.resolve()}
          done={() => setTask(null)}
        >
          <p>
            {tr(
              "Задача «{title}» будет удалена из примера.",
              'Task "{title}" will be removed from the sample.',
              { title: task.title },
            )}
          </p>
        </FormDialog>
      )}
      <div className="sample-task">
        {task ? (
          <TaskCard
            reference="DS-12"
            title={task.title}
            person={<Avatar name={assignee.name} src={assignee.avatar_url} />}
            personName={assignee.name}
            date={
              <>
                <StatusMark done={task.stage === 3} index={task.stage} />
                {stages[task.stage]}
              </>
            }
          />
        ) : (
          <Feedback kind="empty">
            {tr("Пример задачи удалён.", "Sample task deleted.")}
          </Feedback>
        )}
      </div>
      <Completion done={task?.stage === 3 ? 1 : 0} total={task ? 1 : 0} />
      <div className="example-actions">
        {!task && (
          <Button variant="primary" onClick={() => setTask(initialTask)}>
            {tr("Создать задачу", "Create task")}
          </Button>
        )}
        <Button
          disabled={
            task?.title === initialTask.title &&
            task.stage === initialTask.stage &&
            task.person === initialTask.person &&
            task.description === initialTask.description
          }
          onClick={() => setTask(initialTask)}
        >
          {tr("Сбросить", "Reset")}
        </Button>
        {task && (
          <IconButton
            icon="trash"
            label={tr("Удалить задачу", "Delete task")}
            aria-haspopup="dialog"
            onClick={() => setDeleting(true)}
          />
        )}
      </div>
      {task && (
        <div className="sample-inline-fields">
          <InlineField
            showLabel
            required
            label={tr("Название задачи", "Task title")}
            value={task.title}
            save={async (title) => setTask((t) => t && { ...t, title })}
          />
          <InlineField
            showLabel
            label={tr("Описание", "Description")}
            kind="text"
            placeholder={tr("Добавить описание…", "Add description…")}
            value={task.description}
            save={async (description) =>
              setTask((t) => t && { ...t, description })
            }
          />
          <InlineField
            showLabel
            label={tr("Статус", "Status")}
            value={String(task.stage)}
            options={stages.map((s, i) => ({
              value: String(i),
              label: s,
              leading: <StatusMark done={i === 3} index={i} />,
            }))}
            save={async (next) =>
              setTask((t) => t && { ...t, stage: Number(next) })
            }
          />
          <InlineField
            showLabel
            label={tr("Исполнитель", "Assignee")}
            value={task.person}
            searchable
            options={sampleMembers.map((p) => personChoice(p, p.login))}
            save={async (person) => setTask((t) => t && { ...t, person })}
          />
        </div>
      )}
    </>
  );
}

function buildSortSamples(locale: Locale): Task[] {
  return [
    {
      number: 2,
      title: exampleTitleByLocale[locale],
      comment_count: 4,
      assignee_id: "anna",
      due_at: "2026-11-19T12:00:00Z",
      is_complete: true,
    },
    {
      number: 10,
      title: locale === "en" ? "Prepare cover image" : "Подготовить обложку",
      comment_count: 1,
      assignee_id: "mikhail",
      due_at: "2026-11-18T12:00:00Z",
      is_complete: false,
    },
  ].map((item): Task => ({
    ...item,
    id: String(item.number),
    reference: "DS-" + item.number,
    board_id: "demo",
    column_id: item.is_complete ? "done" : "open",
    position: item.number,
    priority: "none",
    label_ids: [],
    is_blocked: false,
    description: null,
    parent_id: null,
  }));
}

function ColumnExample() {
  const { tr } = useTr();
  const [lastColumn, setLastColumn] = useState("");
  return (
    <div>
      <h3>{tr("Колонки доски", "Board columns")}</h3>
      <div className="kanban">
        <ColumnDraft
          create={(name) => Promise.resolve(name)}
          saved={setLastColumn}
        />
      </div>
      <output>
        {lastColumn &&
          tr("Добавлена колонка «{name}».", 'Column "{name}" added.', {
            name: lastColumn,
          })}
      </output>
    </div>
  );
}

function SortExample() {
  const { locale, pick, tr } = useTr();
  const [sort, setSort] = useState<ListSort>({
    field: "number",
    descending: false,
  });
  const sortSamples = buildSortSamples(locale);
  const sortPeople = new Map(
    pick(sampleMembersByLocale).map((person) => [
      String(person.login),
      { ...person, user_id: person.login, is_active: true, is_bot: false },
    ]),
  );
  return (
    <div className="board-screen">
      <h3>{tr("Сортировка задач", "Task sorting")}</h3>
      <div className="task-list">
        <ListSortHeader sort={sort} change={setSort} />
        <ul>
          {sortList(sortSamples, sort, sortPeople).map((item) => {
            const assignee = sortPeople.get(item.assignee_id ?? "");
            return (
              <li className="task-row" key={item.id}>
                <span
                  className={
                    item.is_complete ? "task-check checked" : "task-check"
                  }
                >
                  <span className="sr">
                    {item.is_complete
                      ? tr("Завершена", "Completed")
                      : tr("Открыта", "Open")}
                  </span>
                  {item.is_complete && <Icon name="check" size={10} />}
                </span>
                <span className="task-key">{item.reference}</span>
                <span className="task-title">{item.title}</span>
                <span className="task-discussion">{item.comment_count}</span>
                <span className="row-person">
                  {assignee && (
                    <>
                      <Avatar name={assignee.name} src={assignee.avatar_url} />
                      <span>{assignee.name}</span>
                    </>
                  )}
                </span>
                <span className="row-date">
                  {item.due_at && (
                    <time dateTime={item.due_at}>{shortDate(item.due_at)}</time>
                  )}
                </span>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}

function ReminderExample() {
  const { tr } = useTr();
  const [present, setPresent] = useState(true);
  return present ? (
    <div className="notification-heading">
      <span>{tr("DS-12 · Проверить макет", "DS-12 · Review mockup")}</span>
      <ReminderActions
        subject="DS-12"
        when="2026-12-01T12:00:00Z"
        cancel={() => Promise.resolve()}
        removed={() => setPresent(false)}
      />
    </div>
  ) : (
    <Button onClick={() => setPresent(true)}>
      {tr("Вернуть напоминание", "Restore reminder")}
    </Button>
  );
}

function ControlsExample() {
  const { pick, tr } = useTr();
  const sampleMembers = pick(sampleMembersByLocale);
  const [query, setQuery] = useState("");
  const [section, setSection] = useState(location.hash);
  useEffect(() => {
    const change = () => setSection(location.hash);
    window.addEventListener("hashchange", change);
    return () => window.removeEventListener("hashchange", change);
  }, []);
  const people = section === "#sample-members";
  const matches = sampleMembers.filter((p) =>
    (p.name + " @" + p.login)
      .toLocaleLowerCase()
      .includes(query.trim().toLocaleLowerCase()),
  );
  return (
    <div className="controls-example">
      <span id="sample-members" />
      <span id="sample-folders" />
      <ViewNav
        label={tr("Содержимое примера", "Sample contents")}
        choices={[
          {
            href: "#sample-folders",
            label: tr("Пространства", "Spaces"),
            icon: "space",
            current: !people,
          },
          {
            href: "#sample-members",
            label: tr("Участники", "Members"),
            icon: "people",
            current: people,
          },
        ]}
      />
      {people ? (
        <>
          <SearchField
            label={tr("Поиск участника", "Find member")}
            placeholder={tr("Введите имя", "Enter name")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          {matches.length ? (
            <ul className="sample-members">
              {matches.map((p) => (
                <li key={p.login}>
                  <Avatar name={p.name} src={p.avatar_url} />
                  {p.name} <small>@{p.login}</small>
                </li>
              ))}
            </ul>
          ) : (
            <Feedback kind="empty">
              {tr("Участники не найдены.", "No members found.")}
            </Feedback>
          )}
        </>
      ) : (
        <ResourceLink
          href="/home"
          icon="home"
          meta={tr("Открыть в трекере", "Open in tracker")}
        >
          {tr("Личный обзор", "Personal overview")}
        </ResourceLink>
      )}
      <Disclosure
        label={tr("Настройки примера", "Sample settings")}
        icon="settings"
      >
        <label className="tick">
          <input
            type="checkbox"
            checked={people}
            onChange={(e) => {
              location.hash = e.target.checked
                ? "sample-members"
                : "sample-folders";
            }}
          />
          {tr("Показать участников", "Show members")}
        </label>
      </Disclosure>
    </div>
  );
}

function FeedbackExample() {
  const { tr } = useTr();
  const [state, select] = useState<"loading" | "empty" | "error">("empty");
  return (
    <>
      <Picker
        label={tr("Состояние", "State")}
        value={state}
        onChange={(v) => {
          if (v === "loading" || v === "empty" || v === "error") select(v);
        }}
        options={[
          { value: "empty", label: tr("Пустая выборка", "Empty state") },
          { value: "loading", label: tr("Загрузка", "Loading") },
          { value: "error", label: tr("Ошибка чтения", "Read error") },
        ]}
      />
      <Feedback
        kind={state}
        action={
          state === "error" ? (
            <Button onClick={() => select("empty")}>
              {tr("Повторить загрузку", "Retry loading")}
            </Button>
          ) : undefined
        }
      >
        {state === "loading"
          ? tr("Загрузка…", "Loading…")
          : state === "empty"
            ? tr("По этим фильтрам нет задач.", "No tasks match these filters.")
            : tr("Не удалось загрузить задачи.", "Could not load tasks.")}
      </Feedback>
    </>
  );
}

function TaskSearchExample() {
  const { pick, tr } = useTr();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const task = { reference: "DS-12", title: pick(exampleTitleByLocale) };
  const matches = [task.reference, task.title].some((text) =>
    text.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()),
  );
  return (
    <>
      <Button
        onClick={() => {
          setQuery("");
          setOpen(true);
        }}
      >
        <Icon name="search" size={16} /> {tr("Поиск задач", "Search tasks")}
      </Button>
      {open && (
        <TaskSearchDialog
          query={query}
          onQuery={setQuery}
          matches={matches ? [{ href: "#task", task, projectName: "" }] : []}
          close={() => setOpen(false)}
        />
      )}
    </>
  );
}

const defaultViewNameByLocale: Record<Locale, string> = {
  ru: "Мои задачи",
  en: "My tasks",
};

function StatesExample() {
  const { locale, tr } = useTr();
  const [viewLocale, setViewLocale] = useState<Locale>(locale);
  const [name, setName] = useState(() => defaultViewNameByLocale[locale]);
  const [completed, setCompleted] = useState(false);
  const [saved, setSaved] = useState({ name, completed });
  const [savedNoticeName, setSavedNoticeName] = useState<string | null>(null);
  if (viewLocale !== locale) {
    const prevDefault = defaultViewNameByLocale[viewLocale];
    const nextDefault = defaultViewNameByLocale[locale];
    setViewLocale(locale);
    if (name === prevDefault) setName(nextDefault);
    if (saved.name === prevDefault)
      setSaved((prev) => ({ ...prev, name: nextDefault }));
    if (savedNoticeName === prevDefault) setSavedNoticeName(nextDefault);
  }
  const dirty = name !== saved.name || completed !== saved.completed;
  return (
    <div className="states-example">
      <div>
        <h3>{tr("Сохранение представления", "Saving a view")}</h3>
        <ActionForm
          label={tr("Сохранить", "Save")}
          leadingIcon="check"
          canSubmit={dirty}
          submit={async () => {
            // Keep the pending state observable in the local catalogue.
            await new Promise<void>((resolve) =>
              window.setTimeout(resolve, 650),
            );
            return { name: name.trim(), completed };
          }}
          done={(next) => {
            setSaved(next);
            setName(next.name);
            setSavedNoticeName(next.name);
          }}
        >
          <label>
            {tr("Название представления", "View name")}
            <input
              required
              pattern={".*\\S.*"}
              value={name}
              onChange={(event) => {
                setName(event.target.value);
                setSavedNoticeName(null);
              }}
            />
          </label>
          <label>
            <input
              type="checkbox"
              checked={completed}
              onChange={(event) => {
                setCompleted(event.target.checked);
                setSavedNoticeName(null);
              }}
            />
            {tr("Включать завершённые задачи", "Include completed tasks")}
          </label>
        </ActionForm>
        <output>
          {savedNoticeName !== null &&
            tr("Представление «{name}» сохранено.", 'View "{name}" saved.', {
              name: savedNoticeName,
            })}
        </output>
      </div>
      <div>
        <h3>{tr("Переходы", "Transitions")}</h3>
        <TaskSearchExample />
        <Disclosure label={tr("Открыть раздел", "Open section")} icon="space">
          <ResourceLink
            href="#task"
            icon="board"
            meta={tr("Карточка и поля задачи", "Task card and fields")}
          >
            {tr("Задача и действия", "Task and actions")}
          </ResourceLink>
        </Disclosure>
      </div>
    </div>
  );
}

function DraftAttachmentExample() {
  const { tr } = useTr();
  const [file, setFile] = useState<File | null>(null);
  return (
    <div className="sample-draft">
      <label>
        {tr("Посмотреть файл перед отправкой", "Preview a file before upload")}
        <input
          type="file"
          onChange={(event) => {
            setFile(event.currentTarget.files?.[0] ?? null);
            event.currentTarget.value = "";
          }}
        />
      </label>
      {file && <DraftAttachment file={file} remove={() => setFile(null)} />}
    </div>
  );
}

export function DesignSystem() {
  const { locale, pick, tr } = useTr();
  const [samplePush, setSamplePush] = useState(false);
  useEffect(() => {
    document.title =
      locale === "en" ? "Design System · Unidone" : "Дизайн-система · Unidone";
  }, [locale]);
  const sections = pick(sectionsByLocale);
  const palette = pick(paletteByLocale);
  const stages = pick(stagesByLocale);
  const sampleMembers = pick(sampleMembersByLocale);
  const sampleAttachmentName = tr("Обложка.jpg", "Cover.jpg");
  return (
    <div className="system-page">
      <header className="system-bar">
        <a href="/" aria-label="Unidone">
          <Brand />
        </a>
        <div>
          <LocaleSwitch />
          <Theme />
          <a href="/home">
            {tr("Открыть трекер", "Open tracker")}{" "}
            <Icon name="arrow" size={14} />
          </a>
        </div>
      </header>
      <div className="system-layout">
        <nav
          aria-label={tr("Разделы дизайн-системы", "Design system sections")}
        >
          {sections.map(([id, name]) => (
            <a key={id} href={"#" + id}>
              {name}
            </a>
          ))}
        </nav>
        <main className="system-content">
          <h1>{tr("Дизайн-система", "Design System")}</h1>
          <p className="system-intro">
            {tr(
              "Компоненты рабочего пространства Unidone в светлой и тёмной темах.",
              "Unidone workspace components in light and dark themes.",
            )}
          </p>
          <section id="task">
            <h2>{tr("Задача и действия", "Task and actions")}</h2>
            <p>
              {tr(
                "Попробуйте изменить статус или название. Пример работает локально.",
                "Try changing the status or title. This sample runs locally.",
              )}
            </p>
            <TaskExample />
            <h3>{tr("Упоминание в комментарии", "Mention in a comment")}</h3>
            <p>
              <PersonMention
                name={sampleMembers[0]!.name}
                avatar={sampleMembers[0]!.avatar_url}
                href="#sample-profile-anna"
              >
                @anna
              </PersonMention>
              {tr(
                ", посмотри макет перед выпуском.",
                ", please review the mockup before release.",
              )}
            </p>
            <div
              id="sample-profile-anna"
              className="sample-profile"
              tabIndex={-1}
            >
              <Avatar
                name={sampleMembers[0]!.name}
                src={sampleMembers[0]!.avatar_url}
              />
              <strong>{sampleMembers[0]!.name}</strong>
              <span>
                {tr("@anna · Участник проекта", "@anna · Project member")}
              </span>
            </div>
            <div className="task-subscription">
              <SubscriptionControls
                initial={{ categories: [], warning_minutes: null }}
                save={async (next) => next}
              />
            </div>
            <ReminderExample />
            <SortExample />
            <ColumnExample />
          </section>
          <section id="states">
            <h2>{tr("Состояния и эффекты", "States and effects")}</h2>
            <p>
              {tr(
                "Измените название и сохраните его. Перейдите к поиску клавишей Tab, откройте его клавишей Enter и закройте по Escape. Примеры работают локально.",
                "Edit the title and save it. Tab to search, open it with Enter, and close it with Escape. Samples run locally.",
              )}
            </p>
            <StatesExample />
          </section>
          <section id="controls">
            <h2>{tr("Навигация и формы", "Navigation and forms")}</h2>
            <ControlsExample />
            <AvatarFile label={tr("Фото профиля", "Profile photo")} />
          </section>
          <section id="attachments">
            <h2>{tr("Вложения", "Attachments")}</h2>
            <DraftAttachmentExample />
            <figure className="sample-attachment">
              <AttachmentPreview
                src={projectCover}
                name={sampleAttachmentName}
              />
              <figcaption>
                <Icon name="file" size={15} />
                {sampleAttachmentName}
              </figcaption>
            </figure>
          </section>
          <section id="color">
            <h2>{tr("Цвет", "Color")}</h2>
            <p>
              {tr(
                "Холодный фиолетовый выделяет основное действие, выбор и фокус. У маркеров статуса разная форма, рядом стоит название колонки.",
                "Cool violet highlights primary actions, selections, and focus. Status marks vary by shape alongside the column name.",
              )}
            </p>
            <dl className="swatches">
              {palette.map(([name, token]) => (
                <div key={token}>
                  <dt>
                    <i
                      aria-hidden="true"
                      style={
                        {
                          backgroundColor: "var(" + token + ")",
                        } satisfies CSSProperties
                      }
                    />
                    {name}
                  </dt>
                  <dd>
                    <code>{token}</code>
                  </dd>
                </div>
              ))}
            </dl>
            <div className="stage-samples">
              {stages.map((s, i) => (
                <span key={s}>
                  <StatusMark index={i} done={i === 3} />
                  {s}
                </span>
              ))}
            </div>
          </section>
          <section id="type">
            <h2>{tr("Типографика", "Typography")}</h2>
            <dl className="type-samples">
              <div>
                <dt>{tr("Заголовок экрана", "Screen heading")}</dt>
                <dd className="type-title">{tr("Задачи", "Tasks")}</dd>
              </div>
              <div>
                <dt>{tr("Название задачи", "Task title")}</dt>
                <dd className="task-title">{pick(exampleTitleByLocale)}</dd>
              </div>
              <div>
                <dt>{tr("Ключ и дата", "Key and date")}</dt>
                <dd>
                  <span className="task-key">DS-12</span>
                  <span className="sample-date">
                    {tr("18 нояб.", "Nov 18")}
                  </span>
                </dd>
              </div>
            </dl>
          </section>
          <section id="feedback">
            <h2>{tr("Обратная связь", "Feedback")}</h2>
            <p>
              {tr(
                "При ошибке чтения пользователь может повторить запрос. Пустая выборка объясняет результат фильтрации.",
                "On read errors, users can retry the request. Empty states explain why a filter returned nothing.",
              )}
            </p>
            <FeedbackExample />
            <h3>{tr("Уведомления на устройстве", "Device notifications")}</h3>
            <PushToggle
              enabled={samplePush}
              change={async () => {}}
              done={() => setSamplePush(!samplePush)}
            />
          </section>
        </main>
      </div>
    </div>
  );
}
