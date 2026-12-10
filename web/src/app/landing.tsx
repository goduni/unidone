import { useEffect, useState } from "react";
import { bool, object, oneOf } from "../shared/decode";
import { api, ApiError } from "../shared/http";
import { LocaleSwitch, useTr, type Locale } from "../shared/i18n";
import { Theme } from "../shared/theme";
import { Brand, Icon } from "../shared/ui";
import { LandingFeatures } from "./landing-features";
import { LandingMcp } from "./landing-mcp";
import { LandingStage } from "./landing-stage";
import "./style.css";
import "./landing.css";

interface RegistrationPolicy {
  mode: "open" | "invite" | "closed";
  bootstrap: boolean;
}

const decodePolicy = object({
  mode: oneOf("open", "invite", "closed"),
  bootstrap: bool,
});

const dailyMomentsByLocale: Record<
  Locale,
  { index: string; moment: string; title: string; body: string }[]
> = {
  ru: [
    {
      index: "01",
      moment: "Утром",
      title: "Сразу видно, что горит сегодня",
      body: "Откройте «Обзор»: здесь собраны сроки, календарь напоминаний и свежие упоминания от коллег.",
    },
    {
      index: "02",
      moment: "Днём",
      title: "Файлы и решения лежат в задаче",
      body: "Переписка и документы прикреплены к карточке. Подвинули задачу, и коллеги сразу видят это на доске.",
    },
    {
      index: "03",
      moment: "С вашим ИИ",
      title: "Ассистент работает прямо с доской",
      body: "Подключите свой Claude, ChatGPT или Cursor по MCP, чтобы ставить задачи и обновлять статусы из чата.",
    },
  ],
  en: [
    {
      index: "01",
      moment: "Morning",
      title: "See what matters today right away",
      body: "Open Overview for upcoming due dates, your reminder calendar, and fresh mentions from teammates.",
    },
    {
      index: "02",
      moment: "During the day",
      title: "Files and decisions stay inside the task",
      body: "Discussions and attachments live on the card. Move a task, and everyone sees it on the board immediately.",
    },
    {
      index: "03",
      moment: "With your AI",
      title: "Your assistant works directly with the board",
      body: "Connect your own Claude, ChatGPT, or Cursor via MCP to create tasks and update statuses right from chat.",
    },
  ],
};

const pillarsByLocale: Record<
  Locale,
  { index: string; title: string; tag: string; body: string }[]
> = {
  ru: [
    {
      index: "01",
      title: "Откликается сразу",
      tag: "Скорость",
      body: "Записать задачу можно за пару секунд. Изменения коллег прилетают на экран сами, страницу обновлять не нужно.",
    },
    {
      index: "02",
      title: "Открытый код и контроль",
      tag: "MIT",
      body: "Без рекламы и трекеров. Можно пользоваться открытой бетой или в любой момент поднять Unidone на своём сервере.",
    },
    {
      index: "03",
      title: "Компьютер и телефон",
      tag: "Любой экран",
      body: "Светлая и тёмная темы, быстрая работа с клавиатуры и установка на телефон как обычного приложения.",
    },
    {
      index: "04",
      title: "Понятно с первой минуты",
      tag: "Без обучения",
      body: "Доска, список, метки и четыре роли: владелец, админ, участник и наблюдатель. Коллеги и клиенты разберутся сразу.",
    },
  ],
  en: [
    {
      index: "01",
      title: "Responds instantly",
      tag: "Speed",
      body: "Capture a task in seconds. Updates from teammates arrive live on your screen with no page refresh needed.",
    },
    {
      index: "02",
      title: "Open source and full control",
      tag: "MIT",
      body: "No ads or trackers. Use the open beta or deploy Unidone on your own server whenever you like.",
    },
    {
      index: "03",
      title: "Desktop and mobile",
      tag: "Any screen",
      body: "Light and dark themes, fast keyboard navigation, and installable on your phone like a native app.",
    },
    {
      index: "04",
      title: "Clear from minute one",
      tag: "Zero ramp-up",
      body: "Board, list, labels, and four roles: owner, administrator, member, and observer. Teammates and clients get it right away.",
    },
  ],
};

const deploySnippet = `cp -n .env.compose.example .env
docker compose pull && docker compose up -d --wait`;

export function Landing({
  onAuth,
  signedIn: initialSignedIn,
}: {
  onAuth?: (mode: "login" | "register") => void;
  signedIn?: boolean;
}) {
  const { locale, pick, tr } = useTr();
  const [policy, setPolicy] = useState<RegistrationPolicy>({
    mode: "open",
    bootstrap: false,
  });
  const [signedIn, setSignedIn] = useState(Boolean(initialSignedIn));
  const [showDeploy, setShowDeploy] = useState(false);
  const [copiedDeploy, setCopiedDeploy] = useState(false);

  useEffect(() => {
    document.title =
      locale === "en"
        ? "Unidone · Tasks without chat chaos"
        : "Unidone · Задачи без хаоса в чатах";
  }, [locale]);

  useEffect(() => {
    const controller = new AbortController();
    api("/api/auth/registration", { signal: controller.signal })
      .then(decodePolicy)
      .then(setPolicy)
      .catch(() => {});

    if (initialSignedIn === undefined) {
      api("/api/auth/session", { signal: controller.signal })
        .then(() => setSignedIn(true))
        .catch((err: unknown) => {
          if (err instanceof ApiError && err.status === 401) setSignedIn(false);
        });
    }
    return () => controller.abort();
  }, [initialSignedIn]);

  const canRegister = policy.mode !== "closed" || policy.bootstrap;
  const dailyMoments = pick(dailyMomentsByLocale);
  const pillars = pick(pillarsByLocale);

  const openAuth = (
    e: React.MouseEvent<HTMLAnchorElement>,
    mode: "login" | "register",
  ) => {
    if (!onAuth || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    onAuth(mode);
  };

  const copyDeploy = () => {
    void navigator.clipboard?.writeText(deploySnippet).then(() => {
      setCopiedDeploy(true);
      setTimeout(() => setCopiedDeploy(false), 1800);
    });
  };

  return (
    <div className="lp-root">
      <header className="lp-nav">
        <div className="lp-nav-inner">
          <a
            href="/"
            className="lp-brand-link"
            aria-label={tr("Unidone, главная", "Unidone, home")}
          >
            <Brand />
          </a>

          <nav className="lp-nav-links" aria-label={tr("Разделы", "Sections")}>
            <a href="#workflow">{tr("Зачем", "Workflow")}</a>
            <a href="#features">{tr("Возможности", "Features")}</a>
            <a href="#assistants">{tr("Внешние ИИ", "AI & MCP")}</a>
            <a href="#why">{tr("Принципы", "Principles")}</a>
          </nav>

          <div className="lp-nav-actions">
            <LocaleSwitch />
            <Theme />
            {signedIn ? (
              <a href="/home" className="lp-btn lp-btn-primary">
                <span>{tr("Открыть трекер", "Open tracker")}</span>
                <Icon name="arrow" size={14} />
              </a>
            ) : (
              <>
                <a
                  href="/login"
                  className="lp-btn lp-btn-quiet"
                  onClick={(e) => openAuth(e, "login")}
                >
                  {tr("Войти", "Sign in")}
                </a>
                {canRegister && (
                  <a
                    href="/register"
                    className="lp-btn lp-btn-primary"
                    onClick={(e) => openAuth(e, "register")}
                  >
                    {tr("Начать работу", "Get started")}
                  </a>
                )}
              </>
            )}
          </div>
        </div>
      </header>

      <main className="lp-rails">
        <section className="lp-hero">
          <div className="lp-container">
            <div className="lp-hero-copy">
              <div className="lp-eyebrow lp-reveal">
                <span className="lp-eyebrow-dot" aria-hidden="true" />
                <span>
                  {tr(
                    "Открытая бета · Команды · Внешние ИИ по MCP",
                    "Open beta · Teams · External AI via MCP",
                  )}
                </span>
              </div>

              <h1 className="lp-h1 lp-reveal lp-reveal-1">
                <span>
                  {tr("Задачи без хаоса в чатах.", "Tasks without chat chaos.")}
                </span>
                <span className="lp-h1-soft">
                  {tr(
                    "Один экран для команды и личных дел.",
                    "One workspace for your team and personal work.",
                  )}
                </span>
              </h1>

              <p className="lp-lead lp-reveal lp-reveal-2">
                {tr(
                  "Доска, список, файлы и переписка живут в карточках и обновляются у всех сразу. При желании подключайте свой Claude, ChatGPT или Cursor.",
                  "Boards, lists, files, and discussions live inside task cards and update for everyone in real time. Connect your own Claude, ChatGPT, or Cursor whenever you want.",
                )}
              </p>

              <div className="lp-hero-cta lp-reveal lp-reveal-3">
                {signedIn ? (
                  <a href="/home" className="lp-btn lp-btn-primary lp-btn-lg">
                    <span>{tr("Открыть трекер", "Open tracker")}</span>
                    <Icon name="arrow" size={15} />
                  </a>
                ) : canRegister ? (
                  <a
                    href="/register"
                    className="lp-btn lp-btn-primary lp-btn-lg"
                    onClick={(e) => openAuth(e, "register")}
                  >
                    <span>
                      {policy.mode === "invite" && !policy.bootstrap
                        ? tr("Войти по приглашению", "Join with an invite")
                        : tr("Создать аккаунт", "Create account")}
                    </span>
                    <Icon name="arrow" size={15} />
                  </a>
                ) : (
                  <a
                    href="/login"
                    className="lp-btn lp-btn-primary lp-btn-lg"
                    onClick={(e) => openAuth(e, "login")}
                  >
                    <span>{tr("Войти", "Sign in")}</span>
                    <Icon name="arrow" size={15} />
                  </a>
                )}

                <a
                  href="#preview"
                  className="lp-btn lp-btn-secondary lp-btn-lg"
                >
                  {tr("Попробовать ниже", "Try it below")}
                </a>

                {!signedIn && canRegister && (
                  <a
                    href="/login"
                    className="lp-inline-link"
                    onClick={(e) => openAuth(e, "login")}
                  >
                    {tr("Уже есть аккаунт →", "Already have an account →")}
                  </a>
                )}
              </div>

              <div className="lp-hero-hints lp-reveal lp-reveal-3">
                <span>
                  <Icon name="check" size={13} />
                  {tr("Без подписок и рекламы", "No subscriptions or ads")}
                </span>
                <span>
                  <Icon name="check" size={13} />
                  {tr("Светлая и тёмная темы", "Light and dark themes")}
                </span>
                <span>
                  <Icon name="check" size={13} />
                  {tr("Браузер и телефон", "Desktop and mobile")}
                </span>
              </div>
            </div>

            <div id="preview" className="lp-stage-wrap lp-reveal lp-reveal-4">
              <div className="lp-stage-caption">
                <span>{tr("Интерактивный пример", "Interactive preview")}</span>
                <p>
                  {tr(
                    "Попробуйте поиск, добавьте задачу или откройте карточку кликом.",
                    "Try searching, add a task, or click any card to inspect it.",
                  )}
                </p>
              </div>
              <LandingStage />
            </div>
          </div>
        </section>

        <section id="workflow" className="lp-strip-section">
          <div className="lp-container">
            <div className="lp-open-cases">
              {dailyMoments.map((item) => (
                <article key={item.index} className="lp-open-case">
                  <div className="lp-case-top">
                    <span className="lp-spec-num">{item.index}</span>
                    <span className="lp-case-moment">{item.moment}</span>
                  </div>
                  <h3>{item.title}</h3>
                  <p>{item.body}</p>
                </article>
              ))}
            </div>
          </div>
        </section>

        <LandingFeatures />

        <LandingMcp />

        <section id="why" className="lp-section">
          <div className="lp-container">
            <div className="lp-principles-layout">
              <div className="lp-principles-sticky">
                <span className="lp-kicker">
                  {tr("Почему Unidone", "Why Unidone")}
                </span>
                <h2>{tr("Не мешает работать", "Stays out of your way")}</h2>
                <p>
                  {tr(
                    "Открыли, записали, двинули дальше. Код открыт под лицензией MIT: можно работать здесь в открытой бете или развернуть на своём сервере.",
                    "Open it, capture a task, move on. MIT-licensed open source: use the open beta here or deploy on your own server.",
                  )}
                </p>

                <div className="lp-selfhost-inline">
                  <button
                    type="button"
                    className="lp-copy-btn"
                    onClick={() => setShowDeploy((v) => !v)}
                  >
                    <Icon name="code" size={14} />
                    <span>
                      {showDeploy
                        ? tr("Скрыть команды запуска", "Hide deploy commands")
                        : tr(
                            "Развернуть на своём сервере",
                            "Self-host on your server",
                          )}
                    </span>
                  </button>
                  {showDeploy && (
                    <div className="lp-connect-bar">
                      <code>{deploySnippet}</code>
                      <button
                        type="button"
                        className="lp-copy-btn"
                        onClick={copyDeploy}
                      >
                        <Icon
                          name={copiedDeploy ? "check" : "copy"}
                          size={14}
                        />
                        <span>
                          {copiedDeploy
                            ? tr("Скопировано", "Copied")
                            : tr("Копировать", "Copy")}
                        </span>
                      </button>
                    </div>
                  )}
                </div>
              </div>

              <div className="lp-principles-list">
                {pillars.map((item) => (
                  <article key={item.index} className="lp-principle-row">
                    <div className="lp-principle-meta">
                      <span className="lp-spec-num">{item.index}</span>
                      <span className="lp-spec-tag">{item.tag}</span>
                    </div>
                    <div className="lp-principle-body">
                      <h3>{item.title}</h3>
                      <p>{item.body}</p>
                    </div>
                  </article>
                ))}
              </div>
            </div>
          </div>
        </section>

        <section className="lp-closing">
          <div className="lp-container">
            <div className="lp-closing-box">
              <div className="lp-closing-copy">
                <span className="lp-kicker">
                  {tr("За минуту", "In a minute")}
                </span>
                <h2>
                  {tr(
                    "Заберите задачи из чатов в порядок",
                    "Bring tasks out of chat chaos",
                  )}
                </h2>
                <p>
                  {tr(
                    "Создайте пространство для команды, клиентских проектов или своих планов.",
                    "Create a space for your team, client projects, or personal plans.",
                  )}
                </p>
              </div>
              <div className="lp-closing-actions">
                {signedIn ? (
                  <a href="/home" className="lp-btn lp-btn-primary lp-btn-lg">
                    <span>{tr("Открыть трекер", "Open tracker")}</span>
                    <Icon name="arrow" size={15} />
                  </a>
                ) : (
                  <>
                    {canRegister && (
                      <a
                        href="/register"
                        className="lp-btn lp-btn-primary lp-btn-lg"
                        onClick={(e) => openAuth(e, "register")}
                      >
                        <span>{tr("Создать аккаунт", "Create account")}</span>
                        <Icon name="arrow" size={15} />
                      </a>
                    )}
                    <a
                      href="/login"
                      className="lp-btn lp-btn-secondary lp-btn-lg"
                      onClick={(e) => openAuth(e, "login")}
                    >
                      {tr("Войти", "Sign in")}
                    </a>
                  </>
                )}
              </div>
            </div>
          </div>
        </section>
      </main>

      <footer className="lp-footer">
        <div className="lp-container lp-footer-inner">
          <div className="lp-footer-brand">
            <Brand />
            <span>
              {tr(
                "Таск-трекер для личных дел и команд",
                "Task tracker for personal work and teams",
              )}
            </span>
          </div>
          <div className="lp-footer-links">
            <a href="#preview">{tr("Превью", "Preview")}</a>
            <a
              href="https://github.com/goduni/unidone"
              target="_blank"
              rel="noreferrer"
            >
              GitHub
            </a>
            <a
              href="https://github.com/goduni/unidone/issues"
              target="_blank"
              rel="noreferrer"
            >
              {tr("Сообщить об ошибке", "Report an issue")}
            </a>
            <a href="/login" onClick={(e) => openAuth(e, "login")}>
              {tr("Войти", "Sign in")}
            </a>
            {canRegister && (
              <a href="/register" onClick={(e) => openAuth(e, "register")}>
                {tr("Регистрация", "Sign up")}
              </a>
            )}
          </div>
        </div>
      </footer>
    </div>
  );
}

export default Landing;
