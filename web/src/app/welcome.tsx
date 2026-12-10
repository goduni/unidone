import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import {
  projects,
  managesSpace,
  CreateProjectDialog,
  CreateSpaceDialog,
  type Space,
} from "../features/spaces";
import { Choose, FirstTask } from "./welcome-setup";
import { useTr, type Locale } from "../shared/i18n";
import { Avatar, Feedback, Icon, type IconName } from "../shared/ui";
import { Picker } from "../shared/picker";
import { useRead, Result } from "../shared/read";
import { navigate } from "./navigation";
import { ConnectAssistantButton } from "../shared/controls";
import { RestGuide } from "./welcome-integrations";
import {
  clearWelcomeResume,
  readWelcomeResume,
  saveWelcomeResume,
} from "./welcome-resume";
import "./welcome.css";

type Step = "space" | "project" | "task" | "mcp" | "api";
type Chapter = { id: Step; label: string; title: string; intro: string };

const chaptersByLocale: Record<Locale, readonly Chapter[]> = {
  ru: [
    {
      id: "space",
      label: "Пространство",
      title: "Где вы будете работать?",
      intro:
        "Пространство объединяет команду и её проекты. Создайте своё или выберите то, куда вас пригласили.",
    },
    {
      id: "project",
      label: "Проект",
      title: "Над чем вы работаете?",
      intro:
        "У проекта есть своя доска и участники. Для начала подойдёт ближайший выпуск, заказ или личный план.",
    },
    {
      id: "task",
      label: "Первая задача",
      title: "Что нужно сделать первым?",
      intro:
        "Начните с одного конкретного действия. В карточке можно будет назначить исполнителя, приложить файл и обсудить результат.",
    },
    {
      id: "mcp",
      label: "MCP",
      title: "Подключить ИИ-ассистента",
      intro: "Ищите и обновляйте задачи Unidone прямо в чате через MCP.",
    },
    {
      id: "api",
      label: "REST API",
      title: "Сделайте первый запрос",
      intro:
        "Через REST API скрипт может получить список проектов, создать задачу или забрать входящие. Попробуйте прочитать свои пространства прямо здесь.",
    },
  ],
  en: [
    {
      id: "space",
      label: "Space",
      title: "Where will you work?",
      intro:
        "A space brings your team and its projects together. Create your own or pick one you were invited to.",
    },
    {
      id: "project",
      label: "Project",
      title: "What are you working on?",
      intro:
        "Each project has its own board and members. An upcoming release, client engagement, or personal plan is a great place to start.",
    },
    {
      id: "task",
      label: "First task",
      title: "What needs to happen first?",
      intro:
        "Start with one concrete action. Inside the task you can assign an owner, attach files, and discuss the outcome.",
    },
    {
      id: "mcp",
      label: "MCP",
      title: "Connect an AI assistant",
      intro: "Search and update Unidone tasks directly from chat via MCP.",
    },
    {
      id: "api",
      label: "REST API",
      title: "Make your first request",
      intro:
        "With the REST API, your scripts can list projects, create tasks, or read inbox items. Try listing your spaces right here.",
    },
  ],
};

type Selection = { space: string; project: string; task: string };
function href(step: Step, selection: Selection) {
  const params = new URLSearchParams({ step });
  for (const [key, value] of Object.entries(selection))
    if (value) params.set(key, value);
  return "/welcome?" + params;
}

function Example({ active }: { active: Step }) {
  const { tr } = useTr();
  const items: { id: Step; label: string; name: string; icon: IconName }[] = [
    {
      id: "space",
      label: tr("Пространство", "Space"),
      name: tr("Студия", "Studio"),
      icon: "space",
    },
    {
      id: "project",
      label: tr("Проект", "Project"),
      name: tr("Запуск сайта", "Website launch"),
      icon: "folder",
    },
    {
      id: "task",
      label: tr("Задача", "Task"),
      name: tr("Согласовать макет", "Approve mockup"),
      icon: "check",
    },
  ];
  return (
    <figure className="welcome-example">
      <figcaption>
        {tr("Как устроена работа", "How work is organized")}
      </figcaption>
      <ol>
        {items.map((row) => (
          <li key={row.id} data-current={active === row.id || undefined}>
            <span className="welcome-node">
              <Icon name={row.icon} size={18} />
            </span>
            <span>
              <small>{row.label}</small>
              <b>{row.name}</b>
            </span>
          </li>
        ))}
      </ol>
      <span className="welcome-example-note">
        {tr("Пример проекта", "Sample project")}
      </span>
    </figure>
  );
}

export default function Welcome({
  accountId,
  url,
  spaces,
  refreshProjects,
  openAssistant,
}: {
  accountId: string;
  url: URL;
  openAssistant: () => void;
  spaces: ReturnType<typeof useRead<Space[]>>;
  refreshProjects: (space: string) => void;
}) {
  const { pick, tr } = useTr();
  const chapters = pick(chaptersByLocale);
  const chapter =
    chapters.find((c) => c.id === url.searchParams.get("step")) ?? chapters[0]!;
  const selection = {
    space: url.searchParams.get("space") ?? "",
    project: url.searchParams.get("project") ?? "",
    task: url.searchParams.get("task") ?? "",
  };
  const { id: step } = chapter;
  const hasTask = step === "task" && Boolean(selection.task);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    heading.current?.focus({ preventScroll: true });
  }, [step, hasTask]);
  const [dialog, setDialog] = useState<"space" | "project" | null>(null);
  const close = () => setDialog(null);
  useEffect(() => {
    window.addEventListener("popstate", close);
    return () => window.removeEventListener("popstate", close);
  }, []);
  const space =
    spaces.state.status === "ready"
      ? spaces.state.value.find((s) => s.id === selection.space)
      : undefined;
  const listingSpace =
    step === "project" || step === "task" ? space : undefined;
  const listing = useRead(listingSpace?.id ?? "", (signal) =>
    listingSpace
      ? projects("/spaces/" + listingSpace.id, signal)
      : Promise.resolve([]),
  );
  const chooseSpace = (id: string) =>
    navigate(
      href("project", {
        space: id,
        project: id === selection.space ? selection.project : "",
        task: id === selection.space ? selection.task : "",
      }),
    );
  const chooseProject = (id: string) =>
    navigate(
      href("task", {
        ...selection,
        project: id,
        task: id === selection.project ? selection.task : "",
      }),
    );
  const link = (s: Step) => href(s, selection);
  const resumeHref = hasTask
    ? href("mcp", {
        space: selection.space,
        project: selection.project,
        task: selection.task,
      })
    : step === "mcp" || step === "api"
      ? href(step, {
          space: selection.space,
          project: selection.project,
          task: selection.task,
        })
      : null;
  useEffect(() => {
    if (!resumeHref) return;
    if (hasTask || readWelcomeResume(accountId)) {
      saveWelcomeResume(accountId, resumeHref);
    }
  }, [accountId, hasTask, resumeHref]);
  const setup = (available: Space[]): ReactNode => {
    if (step === "space")
      return (
        <Choose
          label={tr("Ваши пространства", "Your spaces")}
          options={available.map((s) => ({
            value: s.id,
            label: s.name,
            leading: <Avatar name={s.name} src={s.avatar_url} />,
          }))}
          selected={selection.space}
          next={chooseSpace}
          create={() => setDialog("space")}
          createLabel={tr("Создать пространство", "Create space")}
        />
      );
    if (!space)
      return (
        <a className="button" href={link("space")}>
          {tr("Выбрать пространство", "Choose a space")}
          <Icon name="arrow" />
        </a>
      );
    return (
      <Result data={listing}>
        {(items) => {
          if (step === "project")
            return (
              <>
                <a className="guide-parent" href={link("space")}>
                  <Icon name="space" />
                  {space.name}
                </a>
                <Choose
                  label={tr("Проекты пространства", "Space projects")}
                  options={items.map((p) => ({
                    value: p.id,
                    label: p.name,
                    detail: p.key,
                    leading: <Avatar name={p.name} src={p.avatar_url} />,
                  }))}
                  selected={selection.project}
                  next={chooseProject}
                  create={
                    managesSpace(space) ? () => setDialog("project") : undefined
                  }
                  createLabel={tr("Создать проект", "Create project")}
                />
                {!items.length && !managesSpace(space) && (
                  <Feedback kind="empty">
                    {tr(
                      "Попросите администратора добавить вас в проект.",
                      "Ask an administrator to add you to a project.",
                    )}
                  </Feedback>
                )}
              </>
            );
          const project = items.find((p) => p.id === selection.project);
          return project ? (
            <>
              <a className="guide-parent" href={link("project")}>
                <Icon name="folder" />
                {project.name}
              </a>
              <FirstTask
                key={project.id}
                space={space}
                project={project}
                taskId={selection.task}
                created={(id) =>
                  navigate(href("task", { ...selection, task: id }))
                }
              />
            </>
          ) : (
            <a className="button" href={link("project")}>
              {tr("Выбрать проект", "Choose a project")}
              <Icon name="arrow" />
            </a>
          );
        }}
      </Result>
    );
  };
  return (
    <article className="welcome">
      <div className="guide-bar">
        <nav aria-label={tr("Шаги знакомства", "Onboarding steps")}>
          {chapters.map((c, i) => (
            <a
              key={c.id}
              href={link(c.id)}
              aria-current={c.id === step ? "step" : undefined}
            >
              <span>
                {(c.id === "space" || c.id === "project" || c.id === "task") &&
                selection[c.id] &&
                c.id !== step ? (
                  <Icon name="check" size={13} />
                ) : (
                  i + 1
                )}
              </span>
              {c.label}
            </a>
          ))}
        </nav>
        <a
          href="/home"
          className="guide-exit"
          title={tr("К обзору", "To overview")}
          aria-label={tr("К обзору", "To overview")}
          onClick={clearWelcomeResume}
        >
          {tr("К обзору", "To overview")} <Icon name="arrow" />
        </a>
      </div>
      <div className="guide-mobile-nav">
        <Picker
          label={tr("Шаг знакомства", "Onboarding step")}
          hideLabel
          options={chapters.map((c, i) => ({
            value: c.id,
            label: i + 1 + ". " + c.label,
          }))}
          value={step}
          onChange={(id) => {
            const c = chapters.find((item) => item.id === id);
            if (c) navigate(link(c.id));
          }}
        />
        <a href="/home" onClick={clearWelcomeResume}>
          {tr("К обзору", "To overview")} <Icon name="arrow" />
        </a>
      </div>
      <div className="guide-layout" key={step}>
        <div className="guide-main">
          <h1 tabIndex={-1} ref={heading}>
            {hasTask
              ? tr("Ваша первая задача", "Your first task")
              : chapter.title}
          </h1>
          <p className="guide-intro">
            {hasTask
              ? tr(
                  "Откройте карточку, чтобы добавить детали или начать обсуждение. К подключению инструментов можно вернуться позже.",
                  "Open the task to add details or start a discussion. You can always come back to connect tools later.",
                )
              : chapter.intro}
          </p>
          {step === "mcp" ? (
            <ConnectAssistantButton open={openAssistant} />
          ) : step === "api" ? (
            <div className="guide-instructions">
              <p>
                {tr(
                  "Для внешнего скрипта начните с ",
                  "For an external script, start with ",
                )}
                <code>POST /api/auth/login</code>
                {tr(
                  " и сохраните cookie сессии. Здесь запрос выполнится от вашего аккаунта в браузере.",
                  " and keep the session cookie. Here, the request runs under your signed-in browser account.",
                )}
              </p>
            </div>
          ) : (
            <Result data={spaces}>{setup}</Result>
          )}
        </div>
        {step === "mcp" ? null : step === "api" ? (
          <RestGuide />
        ) : hasTask ? (
          <section
            className="guide-console"
            aria-label={tr("Следующие шаги", "Next steps")}
          >
            <header>
              <Icon name="branch" />
              <h2>{tr("Подключить инструменты", "Connect tools")}</h2>
            </header>
            <a className="guide-option" href={link("mcp")}>
              <span>
                <b>{tr("Перейти к MCP", "Go to MCP")}</b>
                <small>
                  {tr(
                    "Работать с задачами из ассистента",
                    "Manage tasks from your assistant",
                  )}
                </small>
              </span>
              <Icon name="arrow" />
            </a>
            <a className="guide-option" href={link("api")}>
              <span>
                <b>{tr("Попробовать REST API", "Try REST API")}</b>
                <small>
                  {tr(
                    "Получить данные для своего скрипта",
                    "Fetch data for your own script",
                  )}
                </small>
              </span>
              <Icon name="arrow" />
            </a>
          </section>
        ) : (
          <Example active={step} />
        )}
        {(hasTask || step === "mcp" || step === "api") && (
          <a
            className="button guide-follow"
            href={
              hasTask ? link("mcp") : step === "mcp" ? link("api") : "/home"
            }
            onClick={step === "api" ? clearWelcomeResume : undefined}
          >
            {hasTask
              ? tr("Дальше к MCP", "Next: MCP")
              : step === "mcp"
                ? tr("Дальше к REST API", "Next: REST API")
                : tr("Завершить знакомство", "Finish onboarding")}
            <Icon name={step === "api" ? "check" : "arrow"} />
          </a>
        )}
      </div>
      {step === "space" && dialog === "space" && (
        <CreateSpaceDialog
          close={close}
          reload={spaces.reload}
          open={chooseSpace}
        />
      )}
      {step === "project" &&
        dialog === "project" &&
        space &&
        managesSpace(space) && (
          <CreateProjectDialog
            space={space}
            close={close}
            reload={() => {
              listing.reload();
              refreshProjects(space.id);
            }}
            open={chooseProject}
          />
        )}
    </article>
  );
}
