import { useId, useRef, useState } from "react";
import { useTr } from "../shared/i18n";
import { Icon, IconButton } from "../shared/ui";
import { Picker } from "../shared/picker";
import { connectionGuides } from "./mcp-clients";
import "./mcp-guide.css";

function Logo({ name }: { name: string }) {
  const mono = !name.endsWith("-color") && name !== "omp";
  return (
    <img
      className={"mcp-logo" + (mono ? " mono" : "")}
      src={"/client-logos/" + name + ".svg"}
      alt=""
      width={22}
      height={22}
    />
  );
}

function CopyField({
  label,
  value,
  address = false,
}: {
  label: string;
  value: string;
  address?: boolean;
}) {
  const { tr } = useTr();
  const id = useId();
  const field = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState<null | "copied" | "selected">(null);
  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      setStatus("copied");
    } catch {
      const element = field.current?.querySelector("input, pre");
      if (element instanceof HTMLInputElement) {
        element.focus();
        element.select();
      } else if (element instanceof HTMLElement) {
        element.focus();
        const range = document.createRange();
        range.selectNodeContents(element);
        const selection = window.getSelection();
        selection?.removeAllRanges();
        selection?.addRange(range);
      }
      setStatus("selected");
    }
  }
  return (
    <div className="mcp-field" ref={field}>
      <div className="mcp-field-top">
        <span id={id}>{label}</span>
        <output>
          {status === "copied"
            ? tr("Скопировано", "Copied")
            : status === "selected"
              ? tr("Текст выделен для копирования", "Text selected to copy")
              : ""}
        </output>
        <IconButton
          icon="copy"
          label={tr("Скопировать · {label}", "Copy · {label}", { label })}
          onClick={() => void copy()}
        />
      </div>
      {address ? (
        <input aria-labelledby={id} readOnly spellCheck={false} value={value} />
      ) : (
        <pre tabIndex={-1} aria-labelledby={id}>
          <code>{value}</code>
        </pre>
      )}
    </div>
  );
}

function Manual({ address }: { address: string }) {
  const { tr } = useTr();
  const [auth, setAuth] = useState<"oauth" | "bearer">("oauth");
  const example = [
    "curl --request POST '" + address.replaceAll("'", "'\\''") + "'",
    '  --header "Authorization: Bearer ${UNIDONE_TOKEN}"',
    "  --header 'Content-Type: application/json'",
    "  --header 'Accept: application/json, text/event-stream'",
    "  --header 'MCP-Protocol-Version: 2025-11-25'",
    '  --data \'{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_spaces","arguments":{}}}\'',
  ].join(" \\\n");
  return (
    <section className="mcp-manual">
      <h4 id="mcp-auth-title">
        {tr("Способ авторизации", "Authorization method")}
      </h4>
      <fieldset className="mcp-methods" aria-labelledby="mcp-auth-title">
        <button
          type="button"
          aria-pressed={auth === "oauth"}
          onClick={() => setAuth("oauth")}
        >
          OAuth
        </button>
        <button
          type="button"
          aria-pressed={auth === "bearer"}
          onClick={() => setAuth("bearer")}
        >
          {tr("API-ключ", "API token")}
        </button>
      </fieldset>
      {auth === "oauth" ? (
        <>
          <p>
            {tr(
              "Добавьте адрес в своё MCP-приложение как удалённый сервер. Выберите OAuth и откройте предложенную страницу Unidone. Войдите в аккаунт, выберите личный профиль или отдельного ИИ-агента и подтвердите доступ.",
              "Add the address to your MCP app as a remote server. Choose OAuth and open the Unidone page it provides. Sign in, choose your personal profile or a dedicated AI agent, and approve access.",
            )}
          </p>
          <details>
            <summary>
              {tr(
                "Параметры для своего клиента",
                "Parameters for custom clients",
              )}
            </summary>
            <p>
              {tr(
                "Сервер публикует адрес метаданных в заголовке WWW-Authenticate ответа 401. Используйте Authorization Code с PKCE S256. В запросах авторизации и обмена кода указывайте адрес MCP как resource.",
                "The server publishes its metadata URL in the WWW-Authenticate header of 401 responses. Use Authorization Code with PKCE S256, and pass the MCP URL as resource in both authorization and token requests.",
              )}
            </p>
            <p>
              {tr("Запросите scope ", "Request the ")}
              <code>mcp</code>
              {tr(" для задач. Добавьте ", " scope for tasks. Add ")}
              <code>mcp.manage</code>
              {tr(
                ", если нужен полный каталог. Права пользователя на пространства и проекты продолжают действовать.",
                " if you need full directory access. Your space and project permissions continue to apply.",
              )}
            </p>
            <a
              href="/.well-known/oauth-protected-resource/mcp"
              target="_blank"
              rel="noreferrer"
            >
              {tr("Метаданные MCP-сервера", "MCP server metadata")}{" "}
              <Icon name="arrow" size={13} />
            </a>
          </details>
        </>
      ) : (
        <>
          <p>
            {tr(
              "В профиле нажмите «Новый ключ», укажите имя и подтвердите выпуск. Сохраните показанный секрет в хранилище своего клиента. В HTTP-запросах передавайте его в заголовке.",
              'In your profile, click "New token", enter a name, and issue it. Store the secret in your client and pass it in the HTTP Authorization header.',
            )}
          </p>
          <CopyField
            label={tr("Заголовок авторизации", "Authorization header")}
            value={tr(
              "Authorization: Bearer <ваш API-ключ>",
              "Authorization: Bearer <your API token>",
            )}
          />
          <details>
            <summary>
              {tr(
                "Проверить подключение через curl",
                "Test connection with curl",
              )}
            </summary>
            <p>
              {tr(
                "Передайте ключ в переменную окружения UNIDONE_TOKEN. Этот запрос вернёт ваши пространства.",
                "Pass your token in the UNIDONE_TOKEN environment variable. This request returns your spaces.",
              )}
            </p>
            <CopyField
              label={tr("Запрос list_spaces", "list_spaces request")}
              value={example}
            />
          </details>
        </>
      )}
    </section>
  );
}

export default function ConnectionGuide({ initial }: { initial: string }) {
  const { locale, tr } = useTr();
  const address = location.origin + "/mcp";
  const guides = connectionGuides(address, locale);
  const [selected, select] = useState(initial);
  const client = guides.find((item) => item.id === selected) ?? guides[0]!;
  const groups = [...new Set(guides.map((c) => c.group))];
  const options = guides.map((c) => ({
    value: c.id,
    label: c.label,
    group: c.group,
    leading: <Logo name={c.logo} />,
  }));
  return (
    <div className="mcp-layout">
      <nav
        aria-label={tr("Варианты подключения", "Connection options")}
        className="mcp-menu"
      >
        {groups.map((group) => (
          <div key={group} className="mcp-group">
            <h3>{group}</h3>
            {guides
              .filter((c) => c.group === group)
              .map((c) => (
                <button
                  key={c.id}
                  aria-pressed={c === client}
                  onClick={() => select(c.id)}
                  type="button"
                >
                  <Logo name={c.logo} />
                  <span>{c.label}</span>
                </button>
              ))}
          </div>
        ))}
      </nav>
      <div className="mcp-mobile">
        <Picker
          label={tr("Вариант подключения", "Connection option")}
          hideLabel
          showGroupInValue={false}
          options={options}
          value={client.id}
          onChange={select}
        />
      </div>
      <section
        key={client.id}
        className="mcp-detail"
        aria-labelledby="mcp-detail-title"
      >
        <div className="mcp-title">
          <Logo name={client.logo} />
          <h3 id="mcp-detail-title">{client.label}</h3>
        </div>
        <p className="mcp-intro">{client.summary}</p>
        <CopyField
          label={tr("Адрес MCP-сервера", "MCP server URL")}
          value={address}
          address
        />
        <p className="mcp-transport">
          {tr("Транспорт", "Transport")} <strong>Streamable HTTP</strong>
        </p>
        {client.cloud && (
          <p className="mcp-note">
            {tr(
              "Сервис подключается из облака. Для прямого подключения ему нужен публичный HTTPS-адрес с доверенным сертификатом.",
              "This service connects from the cloud. Direct access requires a public HTTPS URL with a trusted certificate.",
            )}
          </p>
        )}
        {client.id === "manual" ? (
          <Manual address={address} />
        ) : (
          <>
            <ol className="mcp-steps">
              {client.steps.map((step) => (
                <li key={step.title}>
                  <h4>{step.title}</h4>
                  {step.text && <p>{step.text}</p>}
                  {step.code && (
                    <CopyField
                      label={
                        step.code.startsWith("{")
                          ? tr("Конфигурация JSON", "JSON configuration")
                          : tr("Команда в терминале", "Terminal command")
                      }
                      value={step.code}
                    />
                  )}
                  {step.link && (
                    <a href={step.link.href} target="_blank" rel="noreferrer">
                      {step.link.label} <Icon name="arrow" size={13} />
                    </a>
                  )}
                </li>
              ))}
            </ol>
            <p className="mcp-test">
              <strong>{tr("Проверка в чате", "Test in chat")}</strong>{" "}
              {tr(
                "«Покажи мои пространства в Unidone».",
                '"Show my spaces in Unidone."',
              )}
            </p>
            <a href={client.source} target="_blank" rel="noreferrer">
              {tr("Документация {name}", "{name} documentation", {
                name: client.label,
              })}{" "}
              <Icon name="arrow" size={13} />
            </a>
          </>
        )}
        <div className="mcp-access-link">
          <a href="/account/connections">
            {tr(
              "Управлять ключами и доступом в профиле",
              "Manage tokens and access in your profile",
            )}{" "}
            <Icon name="arrow" size={13} />
          </a>
        </div>
      </section>
    </div>
  );
}
