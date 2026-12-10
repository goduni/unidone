import { useState } from "react";
import { useTr, type Locale } from "../shared/i18n";
import { Icon } from "../shared/ui";

interface AssistantScenario {
  id: string;
  name: string;
  logo: string;
  monochrome?: boolean;
  subtitle: string;
  prompt: string;
  resultTitle: string;
  resultBadge: string;
  resultLines: string[];
  outcome: string;
  connectHint: string;
}

function buildScenarios(origin: string, locale: Locale): AssistantScenario[] {
  const endpoint = `${origin}/mcp`;
  if (locale === "en") {
    return [
      {
        id: "claude",
        name: "Claude",
        logo: "/client-logos/claude-color.svg",
        subtitle: "Remote connector",
        prompt:
          '"Sort through my meeting notes and add tasks to the Website Launch project with due dates."',
        resultTitle: "Created 3 tasks in WEB",
        resultBadge: "Done",
        resultLines: [
          "WEB-48 · Update homepage case studies · High",
          "WEB-49 · Approve team photos · Medium",
          "WEB-50 · Send preview link to client · Friday",
        ],
        outcome:
          "Your assistant turns raw notes into structured task cards with zero copy-paste.",
        connectHint: `Claude → Connectors → Add custom connector → ${endpoint}`,
      },
      {
        id: "chatgpt",
        name: "ChatGPT",
        logo: "/client-logos/openai.svg",
        monochrome: true,
        subtitle: "MCP plugin",
        prompt:
          '"Show urgent tasks due this week with no assignee and suggest a plan for tomorrow."',
        resultTitle: "Open task summary",
        resultBadge: "2 found",
        resultLines: [
          "WEB-41 · Approve homepage layout and copy · Due: today",
          "WEB-43 · Write launch email for early customers · Unassigned",
        ],
        outcome:
          "Connect Unidone in ChatGPT Plugins. The assistant only sees projects you have access to.",
        connectHint: `ChatGPT → Plugins → Add custom MCP server → ${endpoint}`,
      },
      {
        id: "claude-code",
        name: "Claude Code",
        logo: "/client-logos/claudecode-color.svg",
        subtitle: "In your terminal",
        prompt:
          '"Close WEB-41, leave a short summary comment, and move the card to Done."',
        resultTitle: "WEB-41 closed",
        resultBadge: "Board updated",
        resultLines: [
          "Column: In progress → Done",
          'Comment: "Copy and mobile layout verified"',
          "Teammates received an inbox notification",
        ],
        outcome:
          "Updates the status, posts a summary for the team, and refreshes the board immediately.",
        connectHint: `claude mcp add --transport http --scope user unidone ${endpoint}`,
      },
      {
        id: "cursor",
        name: "Cursor",
        logo: "/client-logos/cursor.svg",
        monochrome: true,
        subtitle: "In your editor",
        prompt:
          '"Pick the next urgent task in WEB and break it down into clear steps."',
        resultTitle: "Subtasks added",
        resultBadge: "3 subtasks",
        resultLines: [
          "Check homepage layout on mobile",
          "Test the sign-up form",
          "Update Open Graph preview image",
        ],
        outcome:
          "Reads the task description and creates linked subtasks right on the card.",
        connectHint: `Add ${endpoint} to .cursor/mcp.json`,
      },
      {
        id: "copilot",
        name: "GitHub Copilot",
        logo: "/client-logos/githubcopilot.svg",
        monochrome: true,
        subtitle: "In VS Code",
        prompt: '"Draft a short recap of tasks completed in November."',
        resultTitle: "November recap draft",
        resultBadge: "6 tasks",
        resultLines: [
          "Updated studio presentation and screen mockups",
          "Approved December publishing plan",
          "Prepared website launch materials",
        ],
        outcome:
          "Scans completed cards and puts together a concise summary for you.",
        connectHint: `Add ${endpoint} as a remote MCP server in VS Code`,
      },
    ];
  }
  return [
    {
      id: "claude",
      name: "Claude",
      logo: "/client-logos/claude-color.svg",
      subtitle: "Удалённый коннектор",
      prompt:
        "«Разбери заметки после встречи и поставь задачи в проект «Запуск сайта» со сроками.»",
      resultTitle: "Созданы 3 задачи в WEB",
      resultBadge: "Готово",
      resultLines: [
        "WEB-48 · Обновить кейсы на главной · Высокий",
        "WEB-49 · Согласовать фото команды · Средний",
        "WEB-50 · Отправить ссылку клиенту · Пятница",
      ],
      outcome: "Ассистент разложит заметки по карточкам сам, без копипаста.",
      connectHint: `Claude → Connectors → Add custom connector → ${endpoint}`,
    },
    {
      id: "chatgpt",
      name: "ChatGPT",
      logo: "/client-logos/openai.svg",
      monochrome: true,
      subtitle: "MCP-плагин",
      prompt:
        "«Покажи срочные задачи на этой неделе без ответственного и предложи план на завтра.»",
      resultTitle: "Сводка по открытым задачам",
      resultBadge: "Найдено 2",
      resultLines: [
        "WEB-41 · Главная страница и тексты · Срок: сегодня",
        "WEB-43 · Письмо для первых клиентов · Без исполнителя",
      ],
      outcome:
        "Подключаете Unidone в ChatGPT Plugins. Ассистент видит только открытые вам проекты.",
      connectHint: `ChatGPT → Plugins → Add custom MCP server → ${endpoint}`,
    },
    {
      id: "claude-code",
      name: "Claude Code",
      logo: "/client-logos/claudecode-color.svg",
      subtitle: "В терминале",
      prompt:
        "«Закрой WEB-41, напиши короткий итог в комментариях и перенеси карточку в «Готово».»",
      resultTitle: "WEB-41 закрыта",
      resultBadge: "Доска обновлена",
      resultLines: [
        "Колонка: «В работе» → «Готово»",
        "Комментарий: «Тексты и мобильная версия проверены»",
        "Коллеги получили уведомление во входящих",
      ],
      outcome:
        "Поменяет статус, оставит итог для команды и сразу обновит доску.",
      connectHint: `claude mcp add --transport http --scope user unidone ${endpoint}`,
    },
    {
      id: "cursor",
      name: "Cursor",
      logo: "/client-logos/cursor.svg",
      monochrome: true,
      subtitle: "В редакторе",
      prompt:
        "«Возьми из WEB следующую срочную задачу и разбей её на понятные шаги.»",
      resultTitle: "Добавлены подзадачи",
      resultBadge: "3 подзадачи",
      resultLines: [
        "Проверить главную на телефоне",
        "Проверить форму заявки",
        "Обновить обложку для ссылки в чатах",
      ],
      outcome: "Прочитает описание и создаст связанные подзадачи в карточке.",
      connectHint: `Укажите ${endpoint} в .cursor/mcp.json`,
    },
    {
      id: "copilot",
      name: "GitHub Copilot",
      logo: "/client-logos/githubcopilot.svg",
      monochrome: true,
      subtitle: "В VS Code",
      prompt: "«Собери короткий отчёт по закрытым задачам за ноябрь.»",
      resultTitle: "Черновик отчёта за ноябрь",
      resultBadge: "6 задач",
      resultLines: [
        "Обновлена презентация и макеты экранов",
        "Согласован план публикаций на декабрь",
        "Подготовлены материалы к запуску сайта",
      ],
      outcome: "Пройдётся по закрытым карточкам и соберёт короткий итог.",
      connectHint: `Добавьте ${endpoint} как удалённый MCP-сервер в VS Code`,
    },
  ];
}

export function LandingMcp() {
  const { locale, tr } = useTr();
  const origin =
    typeof window !== "undefined"
      ? window.location.origin
      : "https://tasks.example.org";
  const scenarios = buildScenarios(origin, locale);
  const [selectedId, setSelectedId] = useState(scenarios[0]!.id);
  const [showConnect, setShowConnect] = useState(false);
  const [copied, setCopied] = useState(false);

  const active = scenarios.find((s) => s.id === selectedId) ?? scenarios[0]!;

  const copyConnect = () => {
    void navigator.clipboard?.writeText(active.connectHint).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    });
  };

  return (
    <section id="assistants" className="lp-showcase-band">
      <div className="lp-container">
        <div className="lp-showcase-head">
          <div className="lp-section-intro">
            <span className="lp-kicker">
              {tr("Работает с вашим ИИ", "Works with your AI")}
            </span>
            <h2>
              {tr(
                "Подключите своего ассистента по MCP",
                "Connect your assistant via MCP",
              )}
            </h2>
            <p>
              {tr(
                "В Unidone нет встроенного чат-бота и доплат за токены. Вы подключаете свой Claude, ChatGPT, Cursor или Copilot и управляете задачами из своего чата.",
                "Unidone has no built-in chatbot and no token markups. Connect your own Claude, ChatGPT, Cursor, or Copilot and manage tasks right from your chat.",
              )}
            </p>
          </div>
          <button
            type="button"
            className="lp-inv-btn"
            onClick={() => setShowConnect((v) => !v)}
          >
            <Icon name="guide" size={14} />
            <span>
              {showConnect
                ? tr("Скрыть адрес", "Hide endpoint")
                : tr("Как подключить", "How to connect")}
            </span>
          </button>
        </div>

        <div
          className="lp-inv-pills"
          role="tablist"
          aria-label={tr("Поддерживаемые ИИ-клиенты", "Supported AI clients")}
        >
          {scenarios.map((client) => (
            <button
              key={client.id}
              type="button"
              role="tab"
              aria-selected={client.id === active.id}
              className="lp-inv-pill"
              onClick={() => {
                setSelectedId(client.id);
                setCopied(false);
              }}
            >
              <img
                className="lp-inv-logo"
                data-mono={client.monochrome || undefined}
                src={client.logo}
                alt=""
                width={18}
                height={18}
                loading="lazy"
              />
              <span>{client.name}</span>
            </button>
          ))}
        </div>

        <div className="lp-inv-grid" role="tabpanel">
          <div className="lp-inv-prompt">
            <div className="lp-inv-side-tag">
              {tr("Ваш внешний чат", "Your external chat")}
            </div>
            <div className="lp-inv-client">
              <img
                className="lp-inv-logo"
                data-mono={active.monochrome || undefined}
                src={active.logo}
                alt=""
                width={26}
                height={26}
              />
              <div>
                <h3>{active.name}</h3>
                <span>{active.subtitle}</span>
              </div>
            </div>

            <blockquote className="lp-inv-quote">
              <span>
                {tr("Вы пишете в {name}", "You type in {name}", {
                  name: active.name,
                })}
              </span>
              <p>{active.prompt}</p>
            </blockquote>

            <p className="lp-inv-outcome">{active.outcome}</p>
          </div>

          <div className="lp-inv-result">
            <div className="lp-inv-side-tag is-target">
              <span className="lp-live-dot" aria-hidden="true" />
              <span>{tr("Обновление в Unidone", "Update in Unidone")}</span>
            </div>
            <div className="lp-inv-result-head">
              <strong>{active.resultTitle}</strong>
              <span>{active.resultBadge}</span>
            </div>
            <ul className="lp-inv-result-list">
              {active.resultLines.map((line) => (
                <li key={line}>
                  <Icon name="check" size={14} />
                  <span>{line}</span>
                </li>
              ))}
            </ul>
            <div className="lp-inv-security">
              <Icon name="key" size={14} />
              <span>
                {tr(
                  "Работает по вашим правам. Доступ можно отозвать в профиле.",
                  "Uses your existing permissions. Revoke access anytime in your profile.",
                )}
              </span>
            </div>
          </div>
        </div>

        {showConnect && (
          <div className="lp-inv-connect">
            <code>{active.connectHint}</code>
            <button type="button" className="lp-inv-btn" onClick={copyConnect}>
              <Icon name={copied ? "check" : "copy"} size={14} />
              <span>
                {copied
                  ? tr("Скопировано", "Copied")
                  : tr("Копировать", "Copy")}
              </span>
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
