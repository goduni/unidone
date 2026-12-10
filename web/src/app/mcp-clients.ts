import { getLocale, type Locale } from "../shared/i18n";

type Step = {
  title: string;
  text?: string;
  code?: string;
  link?: { label: string; href: string };
};

type Client = {
  id: string;
  label: string;
  group: string;
  logo: string;
  summary: string;
  steps: Step[];
  source?: string;
  cloud?: boolean;
};

export function connectionGuides(
  address: string,
  locale: Locale = getLocale(),
): Client[] {
  const url = "'" + address.replaceAll("'", "'\\''") + "'";
  const config = (type?: string) =>
    JSON.stringify(
      { mcpServers: { unidone: { type, url: address } } },
      null,
      2,
    );

  if (locale === "en") {
    const web = "In the browser";
    const dev = "For development";
    const openCode = {
      title: "Register the server in OpenCode",
      text: "Add the remote server named unidone in your terminal.",
      code: "opencode mcp add unidone --url " + url,
    };
    const openCodeLogin = {
      title: "Sign in to Unidone",
      text: "This command opens OAuth consent. Review the app name and permissions, then approve access.",
      code: "opencode mcp auth unidone",
    };
    return [
      {
        id: "manual",
        label: "Manual setup",
        group: "Connection",
        logo: "mcp",
        summary:
          "Remote server settings for your own app, script, or any MCP client.",
        steps: [],
      },
      {
        id: "chatgpt",
        label: "ChatGPT",
        group: web,
        logo: "openai",
        cloud: true,
        summary: "Add Unidone as a personal ChatGPT plugin.",
        source:
          "https://developers.openai.com/api/docs/guides/custom-mcp-server",
        steps: [
          {
            title: "Create a plugin",
            text: 'In Plugins, click "+" → Add custom MCP server. If this option is hidden, check whether custom plugins are enabled in your workspace.',
            link: {
              label: "Open Plugins",
              href: "https://chatgpt.com/plugins",
            },
          },
          {
            title: "Configure server and OAuth",
            text: "Enter Unidone as the name and paste the server address into Server URL. Choose OAuth. If asked for a client registration method, select CIMD.",
          },
          {
            title: "Install and connect",
            text: "Click Create, install the plugin, and select @Unidone in a new chat. On first use, sign in to the tracker and approve access.",
          },
        ],
      },
      {
        id: "claude-web",
        label: "Claude",
        group: web,
        logo: "claude-color",
        cloud: true,
        summary: "Connect the tracker as a remote Claude connector.",
        source:
          "https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp",
        steps: [
          {
            title: "Add a custom connector",
            text: "In a personal account, open Customize → Connectors → Add → Add custom connector. In an organization, an owner or admin with permission adds the connector in Organization settings first.",
            link: {
              label: "Open Connectors",
              href: "https://claude.ai/customize/connectors",
            },
          },
          {
            title: "Set up the connection",
            text: "Name the connector Unidone, paste the MCP address, and click Continue. For OAuth, choose Register automatically.",
          },
          {
            title: "Authorize access",
            text: 'Choose Sign in now or click Connect on the saved connector. Approve access in Unidone. In chat, open "+" → Connectors and enable Unidone.',
          },
        ],
      },
      {
        id: "claude-code",
        label: "Claude Code",
        group: dev,
        logo: "claudecode-color",
        summary:
          "One server in your personal Claude Code config works across all projects.",
        source: "https://code.claude.com/docs/en/mcp",
        steps: [
          {
            title: "Add the HTTP server",
            code: "claude mcp add --transport http --scope user unidone " + url,
          },
          {
            title: "Complete authorization",
            text: "In a Claude Code session, run /mcp, select unidone → Authenticate, and approve access in Unidone.",
          },
          {
            title: "Check status",
            text: "Open /mcp again or inspect the server status in your terminal.",
            code: "claude mcp get unidone",
          },
        ],
      },
      {
        id: "deepseek",
        label: "DeepSeek",
        group: dev,
        logo: "deepseek-color",
        summary:
          "DeepSeek runs as the model inside OpenCode. OpenCode handles the MCP connection itself.",
        source:
          "https://api-docs.deepseek.com/quick_start/agent_integrations/opencode/",
        steps: [
          {
            title: "Select a DeepSeek model",
            text: "Start OpenCode, run /connect, and select DeepSeek. Enter your DeepSeek API key in provider settings and choose an available DeepSeek model. This key is used to call the model.",
          },
          openCode,
          openCodeLogin,
          {
            title: "Call a tool from chat",
            text: "Open a chat with your selected DeepSeek model and ask it to list spaces. Task access follows the account you signed in with in Unidone.",
            link: {
              label: "OpenCode MCP setup",
              href: "https://opencode.ai/docs/mcp-servers/",
            },
          },
        ],
      },
      {
        id: "omp",
        label: "OMP · Oh My Pi",
        group: dev,
        logo: "omp",
        summary:
          "OMP loads servers from the active profile or project configuration.",
        source:
          "https://github.com/can1357/oh-my-pi/blob/main/docs/mcp-config.md",
        steps: [
          {
            title: "Open MCP configuration",
            text: "Use .omp/mcp.json for the current project, or ~/.omp/agent/mcp.json for a personal connection in the default profile.",
          },
          {
            title: "Add the unidone entry",
            text: "If the file already defines other servers, merge the unidone entry into the existing mcpServers object.",
            code: config("http"),
          },
          {
            title: "Connect in OMP",
            text: "In your session, run /mcp reload, then /mcp reauth unidone. Approve OAuth in your browser.",
          },
          {
            title: "Verify the server",
            text: "Run /mcp test unidone. Running /mcp list shows the status and which config file was loaded.",
          },
        ],
      },
      {
        id: "pi",
        label: "Pi",
        group: dev,
        logo: "pi",
        summary:
          "Current Pi versions add servers with the built-in MCP command.",
        source: "https://docs.pi.dev/latest/mcp",
        steps: [
          {
            title: "Add Unidone to Pi",
            code: "pi mcp add unidone --url " + url,
          },
          {
            title: "Approve permissions",
            text: "Open the Unidone sign-in page shown in the terminal and allow the connection.",
            code: "pi mcp login unidone",
          },
          {
            title: "Verify tools",
            text: "Run pi mcp list in your terminal or open /mcp in Pi. If a third-party extension manages /mcp, check which configuration the current session loads.",
          },
        ],
      },
      {
        id: "codex",
        label: "Codex CLI",
        group: dev,
        logo: "codex-color",
        summary:
          "Connect Unidone to Codex tools to manage tasks from your terminal.",
        source: "https://developers.openai.com/codex/mcp",
        steps: [
          {
            title: "Add the server",
            code: "codex mcp add unidone --url " + url,
          },
          {
            title: "Sign in to the tracker",
            text: "If your browser already opened, approve access. To sign in separately, run this command.",
            code: "codex mcp login unidone",
          },
          {
            title: "Open a Codex session",
            text: "Run /mcp and find unidone in the server list. It should expose the list_spaces tool.",
          },
        ],
      },
      {
        id: "cursor",
        label: "Cursor",
        group: dev,
        logo: "cursor",
        summary: "Connect the server to the agent inside the Cursor editor.",
        source: "https://cursor.com/docs/mcp",
        steps: [
          {
            title: "Choose configuration scope",
            text: "Open ~/.cursor/mcp.json for all projects, or .cursor/mcp.json in the project root for the current project only.",
          },
          {
            title: "Add the server URL",
            text: "If the file already exists, merge the unidone entry with the other mcpServers entries.",
            code: config(),
          },
          {
            title: "Authorize tools",
            text: "In Cursor MCP settings, locate unidone and complete OAuth authorization. In chat, switch to Agent mode and ask for your Unidone spaces.",
          },
        ],
      },
      {
        id: "vscode",
        label: "GitHub Copilot in VS Code",
        group: dev,
        logo: "githubcopilot",
        summary:
          "Add the server from the Command Palette and work with tasks in Copilot chat.",
        source:
          "https://code.visualstudio.com/docs/agent-customization/mcp-servers",
        steps: [
          {
            title: "Open the Command Palette",
            text: "Run MCP: Add Server, choose HTTP, and paste the Unidone server address.",
          },
          {
            title: "Save the configuration",
            text: "Name it unidone and select Global for personal setup. If VS Code offers Copilot Global as a location, select it.",
          },
          {
            title: "Confirm sign-in",
            text: "Ask Copilot chat for your spaces. When VS Code prompts to Authenticate, sign in to Unidone. Make sure the unidone tools are enabled in chat.",
          },
        ],
      },
      {
        id: "opencode",
        label: "OpenCode",
        group: dev,
        logo: "opencode",
        summary:
          "Connects to the OpenCode agent with whichever model you choose.",
        source: "https://opencode.ai/docs/mcp-servers/",
        steps: [
          openCode,
          openCodeLogin,
          {
            title: "Test the connection",
            text: "Run this command in your terminal. Then open an OpenCode session and ask it to call list_spaces.",
            code: "opencode mcp list",
          },
        ],
      },
      {
        id: "gemini",
        label: "Gemini CLI",
        group: dev,
        logo: "gemini-color",
        summary: "Add the remote MCP server to Gemini CLI.",
        source: "https://geminicli.com/docs/tools/mcp-server/",
        steps: [
          {
            title: "Add the server to your profile",
            code: "gemini mcp add --scope user --transport http unidone " + url,
          },
          {
            title: "Authorize Unidone",
            text: "In an interactive Gemini CLI session, run /mcp auth unidone, open the link provided, and approve access.",
          },
          {
            title: "Verify connection",
            text: "Run /mcp list and locate unidone. On the first tool call, Gemini CLI may ask for confirmation.",
          },
        ],
      },
    ];
  }

  const web = "В браузере";
  const dev = "Для разработки";
  const openCode = {
    title: "Зарегистрируйте сервер в OpenCode",
    text: "В терминале добавьте удалённый сервер с именем unidone.",
    code: "opencode mcp add unidone --url " + url,
  };
  const openCodeLogin = {
    title: "Войдите в Unidone",
    text: "Команда откроет согласие OAuth. Проверьте название приложения и разрешения, затем подтвердите доступ.",
    code: "opencode mcp auth unidone",
  };
  return [
    {
      id: "manual",
      label: "Без ассистента",
      group: "Подключение",
      logo: "mcp",
      summary:
        "Параметры удалённого сервера для своего приложения, скрипта или любого MCP-клиента.",
      steps: [],
    },
    {
      id: "chatgpt",
      label: "ChatGPT",
      group: web,
      logo: "openai",
      cloud: true,
      summary: "Добавьте Unidone как персональный плагин ChatGPT.",
      source: "https://developers.openai.com/api/docs/guides/custom-mcp-server",
      steps: [
        {
          title: "Создайте плагин",
          text: "В разделе Plugins нажмите «+» → Add custom MCP server. Если пункт скрыт, проверьте, разрешены ли пользовательские плагины в рабочем пространстве.",
          link: {
            label: "Открыть Plugins",
            href: "https://chatgpt.com/plugins",
          },
        },
        {
          title: "Укажите сервер и OAuth",
          text: "Введите имя Unidone и вставьте адрес сервера в Server URL. Выберите OAuth. Если появится выбор регистрации клиента, укажите CIMD.",
        },
        {
          title: "Установите и подключите",
          text: "Нажмите Create, установите плагин и выберите @Unidone в новом чате. При первом обращении войдите в трекер и подтвердите доступ.",
        },
      ],
    },
    {
      id: "claude-web",
      label: "Claude",
      group: web,
      logo: "claude-color",
      cloud: true,
      summary: "Подключите трекер как удалённый коннектор Claude.",
      source:
        "https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp",
      steps: [
        {
          title: "Добавьте свой коннектор",
          text: "В личном аккаунте откройте Customize → Connectors → Add → Add custom connector. В организации владелец или администратор с нужным разрешением сначала добавляет коннектор в Organization settings.",
          link: {
            label: "Открыть Connectors",
            href: "https://claude.ai/customize/connectors",
          },
        },
        {
          title: "Настройте подключение",
          text: "Назовите коннектор Unidone, вставьте адрес MCP и нажмите Continue. Для OAuth выберите Register automatically.",
        },
        {
          title: "Разрешите доступ",
          text: "Выберите Sign in now или нажмите Connect у сохранённого коннектора. Подтвердите доступ в Unidone. В чате откройте «+» → Connectors и включите Unidone.",
        },
      ],
    },
    {
      id: "claude-code",
      label: "Claude Code",
      group: dev,
      logo: "claudecode-color",
      summary:
        "Один сервер в личной конфигурации Claude Code будет доступен в разных проектах.",
      source: "https://code.claude.com/docs/en/mcp",
      steps: [
        {
          title: "Добавьте HTTP-сервер",
          code: "claude mcp add --transport http --scope user unidone " + url,
        },
        {
          title: "Пройдите авторизацию",
          text: "В сессии Claude Code введите /mcp, выберите unidone → Authenticate и подтвердите доступ в Unidone.",
        },
        {
          title: "Проверьте статус",
          text: "Снова откройте /mcp или запросите состояние сервера в терминале.",
          code: "claude mcp get unidone",
        },
      ],
    },
    {
      id: "deepseek",
      label: "DeepSeek",
      group: dev,
      logo: "deepseek-color",
      summary:
        "DeepSeek отвечает как модель в OpenCode. Само MCP-подключение открывает OpenCode.",
      source:
        "https://api-docs.deepseek.com/quick_start/agent_integrations/opencode/",
      steps: [
        {
          title: "Выберите модель DeepSeek",
          text: "Запустите OpenCode, выполните /connect и выберите DeepSeek. Введите API-ключ DeepSeek в настройках провайдера и выберите доступную модель DeepSeek. Этот ключ нужен для вызова модели.",
        },
        openCode,
        openCodeLogin,
        {
          title: "Вызовите инструмент из чата",
          text: "Откройте чат с выбранной моделью DeepSeek и попросите показать пространства. Права на задачи определяет аккаунт, которым вы вошли в Unidone.",
          link: {
            label: "Настройка MCP в OpenCode",
            href: "https://opencode.ai/docs/mcp-servers/",
          },
        },
      ],
    },
    {
      id: "omp",
      label: "OMP · Oh My Pi",
      group: dev,
      logo: "omp",
      summary:
        "OMP читает серверы из конфигурации активного профиля или проекта.",
      source:
        "https://github.com/can1357/oh-my-pi/blob/main/docs/mcp-config.md",
      steps: [
        {
          title: "Откройте конфигурацию MCP",
          text: "Для текущего проекта используйте .omp/mcp.json. Для личного подключения в стандартном профиле — ~/.omp/agent/mcp.json.",
        },
        {
          title: "Добавьте запись unidone",
          text: "Если файл уже содержит другие серверы, добавьте запись в существующий объект mcpServers.",
          code: config("http"),
        },
        {
          title: "Подключитесь в OMP",
          text: "В сессии выполните /mcp reload, затем /mcp reauth unidone. Подтвердите OAuth в браузере.",
        },
        {
          title: "Проверьте сервер",
          text: "Выполните /mcp test unidone. Команда /mcp list покажет статус и файл, из которого загружена настройка.",
        },
      ],
    },
    {
      id: "pi",
      label: "Pi",
      group: dev,
      logo: "pi",
      summary: "В актуальном Pi сервер добавляется встроенной командой MCP.",
      source: "https://docs.pi.dev/latest/mcp",
      steps: [
        {
          title: "Добавьте Unidone в Pi",
          code: "pi mcp add unidone --url " + url,
        },
        {
          title: "Подтвердите права",
          text: "Откройте предложенную страницу входа в Unidone и разрешите подключение.",
          code: "pi mcp login unidone",
        },
        {
          title: "Проверьте инструменты",
          text: "В терминале выполните pi mcp list или откройте /mcp в Pi. Если /mcp управляет стороннее расширение, проверьте, какую конфигурацию загружает текущая сессия.",
        },
      ],
    },
    {
      id: "codex",
      label: "Codex CLI",
      group: dev,
      logo: "codex-color",
      summary:
        "Подключите Unidone к инструментам Codex для работы из терминала.",
      source: "https://developers.openai.com/codex/mcp",
      steps: [
        {
          title: "Добавьте сервер",
          code: "codex mcp add unidone --url " + url,
        },
        {
          title: "Войдите в трекер",
          text: "Если браузер уже открылся, подтвердите доступ. Для отдельного входа выполните команду.",
          code: "codex mcp login unidone",
        },
        {
          title: "Откройте сессию Codex",
          text: "Введите /mcp и найдите unidone в списке серверов. У него должен появиться инструмент list_spaces.",
        },
      ],
    },
    {
      id: "cursor",
      label: "Cursor",
      group: dev,
      logo: "cursor",
      summary: "Подключите сервер к агенту в редакторе Cursor.",
      source: "https://cursor.com/docs/mcp",
      steps: [
        {
          title: "Выберите область настройки",
          text: "Для всех проектов откройте ~/.cursor/mcp.json, для текущего — .cursor/mcp.json в корне проекта.",
        },
        {
          title: "Добавьте URL сервера",
          text: "В существующем файле объедините запись unidone с остальными записями mcpServers.",
          code: config(),
        },
        {
          title: "Авторизуйте инструменты",
          text: "В настройках MCP Cursor найдите unidone и пройдите авторизацию OAuth. В чате выберите Agent и запросите пространства Unidone.",
        },
      ],
    },
    {
      id: "vscode",
      label: "GitHub Copilot в VS Code",
      group: dev,
      logo: "githubcopilot",
      summary:
        "Добавьте сервер через палитру команд и работайте с задачами в чате Copilot.",
      source:
        "https://code.visualstudio.com/docs/agent-customization/mcp-servers",
      steps: [
        {
          title: "Откройте палитру команд",
          text: "Выполните MCP: Add Server, выберите HTTP и вставьте адрес Unidone.",
        },
        {
          title: "Сохраните конфигурацию",
          text: "Укажите имя unidone и выберите Global для личной настройки. Если редактор предлагает место хранения Copilot Global, выберите его.",
        },
        {
          title: "Подтвердите вход",
          text: "Запросите пространства в чате Copilot. Когда VS Code предложит Authenticate, войдите в Unidone. Проверьте, что инструменты unidone включены в чате.",
        },
      ],
    },
    {
      id: "opencode",
      label: "OpenCode",
      group: dev,
      logo: "opencode",
      summary: "Подключение доступно агенту OpenCode с выбранной вами моделью.",
      source: "https://opencode.ai/docs/mcp-servers/",
      steps: [
        openCode,
        openCodeLogin,
        {
          title: "Проверьте соединение",
          text: "Выполните команду в терминале. Затем откройте сессию OpenCode и попросите вызвать list_spaces.",
          code: "opencode mcp list",
        },
      ],
    },
    {
      id: "gemini",
      label: "Gemini CLI",
      group: dev,
      logo: "gemini-color",
      summary: "Добавьте удалённый MCP-сервер в Gemini CLI.",
      source: "https://geminicli.com/docs/tools/mcp-server/",
      steps: [
        {
          title: "Добавьте сервер в свой профиль",
          code: "gemini mcp add --scope user --transport http unidone " + url,
        },
        {
          title: "Авторизуйте Unidone",
          text: "В интерактивной сессии Gemini CLI выполните /mcp auth unidone, откройте предложенную ссылку и подтвердите доступ.",
        },
        {
          title: "Проверьте подключение",
          text: "Введите /mcp list и найдите unidone. При первом вызове инструмента Gemini CLI может запросить подтверждение.",
        },
      ],
    },
  ];
}
