import { useEffect, useId, useRef, useState } from "react";
import { AvatarFile } from "../../shared/avatar-file";
import { ActionForm } from "../../shared/forms";
import { useTr } from "../../shared/i18n";
import { InlineField } from "../../shared/inline-field";
import { Result, useRead } from "../../shared/read";
import { Avatar, Button, Dialog, Feedback, Icon } from "../../shared/ui";
import {
  accountRequest,
  checkBotLogin,
  clearBotAvatar,
  createBot,
  issueBotToken,
  listBots,
  renameBot,
  uploadBotAvatar,
  type IssuedTokenItem,
  type ServiceAccountItem,
} from "./account-api";
import {
  suggestAlternativeLogin,
  suggestBotLogin,
  validateLoginFormat,
} from "./bot-login";

type LoginCheck =
  | { kind: "idle" }
  | { kind: "invalid" }
  | { kind: "checking"; canonical: string }
  | { kind: "available"; canonical: string }
  | { kind: "taken"; canonical: string }
  | { kind: "error" };

function useBotLoginCheck(
  account: string,
  rawLogin: string,
  revision: number,
): LoginCheck {
  const [resolved, setResolved] = useState<{
    revision: number;
    canonical: string;
    outcome: "available" | "taken" | "invalid" | "error";
  } | null>(null);
  const format = validateLoginFormat(rawLogin);
  const canonical = rawLogin.trim().toLowerCase();

  useEffect(() => {
    if (format !== "ok") return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      checkBotLogin(account, canonical, controller.signal).then(
        (res) => {
          if (controller.signal.aborted) return;
          setResolved({ revision, canonical, outcome: res.status });
        },
        () => {
          if (!controller.signal.aborted) {
            setResolved({ revision, canonical, outcome: "error" });
          }
        },
      );
    }, 260);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [account, canonical, format, revision]);

  if (format === "empty") return { kind: "idle" };
  if (format === "invalid") return { kind: "invalid" };
  if (resolved?.revision === revision && resolved.canonical === canonical) {
    if (resolved.outcome === "available")
      return { kind: "available", canonical };
    if (resolved.outcome === "taken") return { kind: "taken", canonical };
    if (resolved.outcome === "invalid") return { kind: "invalid" };
    return { kind: "error" };
  }
  return { kind: "checking", canonical };
}

function SecretTokenDialog({
  title,
  login,
  issued,
  close,
  showOAuthTip = false,
}: {
  title: string;
  login: string;
  issued: IssuedTokenItem;
  close: () => void;
  showOAuthTip?: boolean;
}) {
  const { tr } = useTr();
  const [copyMessage, setCopyMessage] = useState("");
  const endpoint = `${location.origin}/mcp`;

  useEffect(() => {
    window.addEventListener("pagehide", close);
    return () => window.removeEventListener("pagehide", close);
  }, [close]);

  async function copy(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopyMessage(label);
    } catch {
      setCopyMessage(
        tr("Скопируйте значение вручную.", "Copy the value manually."),
      );
    }
  }

  return (
    <Dialog title={title} close={close}>
      <div className="secret">
        <label>
          {tr(
            "MCP-ключ (Authorization: Bearer)",
            "MCP token (Authorization: Bearer)",
          )}
          <input
            data-initial-focus
            readOnly
            autoComplete="off"
            spellCheck={false}
            value={issued.token}
          />
        </label>
        <small>
          {tr("Адрес MCP", "MCP endpoint")} · <code>{endpoint}</code>
        </small>
        {showOAuthTip && (
          <small>
            {tr(
              "Для Claude, ChatGPT и Cursor ключ можно не копировать: при подключении по OAuth выберите ",
              "For Claude, ChatGPT, and Cursor you don't need to copy the token: choose ",
            )}
            <code>@{login}</code>
            {tr(
              " прямо на экране доступа.",
              " directly on the OAuth authorization screen.",
            )}
          </small>
        )}
        <small>
          {tr(
            "Ключ показывается один раз. Добавьте ",
            "This token is shown only once. Add ",
          )}
          <code>@{login}</code>
          {tr(
            " в нужное пространство и проект как участника, чтобы агент видел задачи, а его изменения приходили вам в уведомления.",
            " to a space and project as a member so the agent can view tasks and its changes appear in your notifications.",
          )}
        </small>
        <div className="profile-key-actions">
          <Button
            onClick={() =>
              void copy(issued.token, tr("Ключ скопирован", "Token copied"))
            }
          >
            <Icon name="copy" size={14} />
            {tr("Скопировать ключ", "Copy token")}
          </Button>
          <Button
            variant="quiet"
            onClick={() =>
              void copy(
                `@${login}`,
                tr("Логин @{login} скопирован", "Login @{login} copied", {
                  login,
                }),
              )
            }
          >
            {tr("Скопировать @{login}", "Copy @{login}", { login })}
          </Button>
          <Button variant="quiet" onClick={close}>
            {tr("Готово", "Done")}
          </Button>
          <output>{copyMessage}</output>
        </div>
      </div>
    </Dialog>
  );
}

function CreateBotDialog({
  account,
  close,
  reload,
}: {
  account: string;
  close: () => void;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [login, setLogin] = useState("");
  const [loginTouched, setLoginTouched] = useState(false);
  const [loginRevision, setLoginRevision] = useState(0);
  const [tokenName, setTokenName] = useState("MCP");
  const [created, setCreated] = useState<{
    name: string;
    login: string;
    token: IssuedTokenItem;
  } | null>(null);
  const loginStatusId = useId();

  const loginCheck = useBotLoginCheck(account, login, loginRevision);

  const updateLogin = (next: string, touched: boolean) => {
    if (touched) setLoginTouched(true);
    setLogin(next);
    setLoginRevision((r) => r + 1);
  };

  if (created) {
    return (
      <SecretTokenDialog
        title={tr("Агент {name} создан", "Agent {name} created", {
          name: created.name,
        })}
        login={created.login}
        issued={created.token}
        close={close}
        showOAuthTip
      />
    );
  }

  const nameLength = [...name.trim()].length;
  const tokenNameLength = [...tokenName.trim()].length;
  const loginInvalid =
    loginCheck.kind === "invalid" || loginCheck.kind === "taken";
  const loginReady =
    validateLoginFormat(login) === "ok" &&
    !loginInvalid &&
    loginCheck.kind !== "checking";

  return (
    <Dialog
      title={tr("Новый ИИ-агент", "New AI Agent")}
      close={() => {
        if (!busy) close();
      }}
    >
      <ActionForm
        className="key-confirm"
        label={tr("Создать агента", "Create agent")}
        onBusy={setBusy}
        canSubmit={
          nameLength > 0 &&
          nameLength <= 80 &&
          loginReady &&
          tokenNameLength > 0 &&
          tokenNameLength <= 80
        }
        submit={async () => {
          try {
            return await createBot(account, {
              name: name.trim(),
              login: login.trim().toLowerCase(),
              token_name: tokenName.trim(),
            });
          } catch (error) {
            setLoginRevision((r) => r + 1);
            throw error;
          }
        }}
        committed={reload}
        done={(result) =>
          setCreated({
            name: result.name,
            login: result.login,
            token: result.token,
          })
        }
      >
        <label>
          {tr("Имя агента", "Agent name")}
          <input
            data-initial-focus
            required
            value={name}
            placeholder={tr(
              "Например, Codex или Агент релизов",
              "e.g., Codex or Release Agent",
            )}
            onChange={(e) => {
              const nextName = e.target.value;
              setName(nextName);
              if (!loginTouched) {
                updateLogin(suggestBotLogin(nextName), false);
              }
            }}
          />
        </label>
        {nameLength > 80 && (
          <small role="alert">
            {tr(
              "Имя может содержать до 80 символов.",
              "Name can be up to 80 characters.",
            )}
          </small>
        )}
        <label>
          {tr(
            "Логин для упоминаний и проектов",
            "Login for mentions and projects",
          )}
          <span className="login-input-wrap" data-state={loginCheck.kind}>
            <span className="login-prefix" aria-hidden="true">
              @
            </span>
            <input
              required
              autoComplete="off"
              spellCheck={false}
              aria-describedby={loginStatusId}
              aria-invalid={loginInvalid || undefined}
              value={login}
              placeholder="codex"
              onChange={(e) => updateLogin(e.target.value, true)}
            />
          </span>
        </label>
        <LoginStatus
          id={loginStatusId}
          check={loginCheck}
          pickSuggestion={(next) => updateLogin(next, true)}
        />
        <label>
          {tr("Название первого MCP-ключа", "First MCP token name")}
          <input
            required
            value={tokenName}
            placeholder="MCP"
            onChange={(e) => setTokenName(e.target.value)}
          />
        </label>
        {tokenNameLength > 80 && (
          <small role="alert">
            {tr(
              "Название ключа может содержать до 80 символов.",
              "Token name can be up to 80 characters.",
            )}
          </small>
        )}
      </ActionForm>
    </Dialog>
  );
}

function LoginStatus({
  id,
  check,
  pickSuggestion,
}: {
  id: string;
  check: LoginCheck;
  pickSuggestion: (next: string) => void;
}) {
  const { tr } = useTr();
  if (check.kind === "idle") {
    return (
      <small id={id} className="login-status" data-state="idle">
        {tr(
          "Латиница, цифры, точки, дефисы и подчёркивания.",
          "ASCII letters, digits, periods, hyphens, and underscores.",
        )}
      </small>
    );
  }
  if (check.kind === "invalid") {
    return (
      <small id={id} className="login-status" data-state="invalid" role="alert">
        {tr(
          "Допустимы только латинские буквы, цифры, точки, дефисы и подчёркивания.",
          "Only ASCII letters, digits, periods, hyphens, and underscores are allowed.",
        )}
      </small>
    );
  }
  if (check.kind === "checking") {
    return (
      <small
        id={id}
        className="login-status"
        data-state="checking"
        aria-live="polite"
      >
        {tr("Проверяем @{login}…", "Checking @{login}…", {
          login: check.canonical,
        })}
      </small>
    );
  }
  if (check.kind === "available") {
    return (
      <small
        id={id}
        className="login-status"
        data-state="available"
        aria-live="polite"
      >
        <Icon name="check" size={13} />
        {tr("Логин @{login} свободен", "Login @{login} is available", {
          login: check.canonical,
        })}
      </small>
    );
  }
  if (check.kind === "taken") {
    const alt = suggestAlternativeLogin(check.canonical);
    return (
      <small id={id} className="login-status" data-state="taken" role="alert">
        <span>
          {tr("Логин @{login} уже занят.", "Login @{login} is already taken.", {
            login: check.canonical,
          })}
        </span>
        <button
          type="button"
          className="login-suggest"
          onClick={() => pickSuggestion(alt)}
        >
          {tr("Попробовать @{alt}", "Try @{alt}", { alt })}
        </button>
      </small>
    );
  }
  return (
    <small id={id} className="login-status" data-state="idle">
      {tr(
        "Не удалось проверить заранее — проверим при создании.",
        "Could not check in advance — we will verify on creation.",
      )}
    </small>
  );
}

function RotateBotTokenDialog({
  account,
  bot,
  close,
  reload,
}: {
  account: string;
  bot: ServiceAccountItem;
  close: () => void;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [keyName, setKeyName] = useState("");
  const [revokeExisting, setRevokeExisting] = useState(true);
  const [issued, setIssued] = useState<IssuedTokenItem | null>(null);
  const keyNameLength = [...keyName.trim()].length;

  if (issued) {
    return (
      <SecretTokenDialog
        title={tr("Новый ключ для {name}", "New token for {name}", {
          name: bot.name,
        })}
        login={bot.login}
        issued={issued}
        close={close}
      />
    );
  }

  return (
    <Dialog
      title={tr("Ключ · {name}", "Token · {name}", { name: bot.name })}
      close={() => {
        if (!busy) close();
      }}
    >
      <ActionForm
        className="key-confirm"
        label={
          revokeExisting
            ? tr("Заменить ключ", "Replace token")
            : tr("Выдать дополнительный ключ", "Issue additional token")
        }
        onBusy={setBusy}
        canSubmit={keyNameLength > 0 && keyNameLength <= 80}
        submit={() => issueBotToken(account, bot.id, keyName, revokeExisting)}
        committed={reload}
        done={setIssued}
      >
        <label>
          {tr("Название ключа", "Token name")}
          <input
            data-initial-focus
            required
            value={keyName}
            placeholder={tr("Например, Ночной воркер", "e.g., Nightly worker")}
            onChange={(e) => setKeyName(e.target.value)}
          />
        </label>
        {keyNameLength > 80 && (
          <small role="alert">
            {tr(
              "Название ключа может содержать до 80 символов.",
              "Token name can be up to 80 characters.",
            )}
          </small>
        )}
        <label>
          <input
            type="checkbox"
            checked={revokeExisting}
            onChange={(e) => setRevokeExisting(e.target.checked)}
          />
          {tr("Отозвать прежние ключи агента", "Revoke previous agent tokens")}
        </label>
      </ActionForm>
    </Dialog>
  );
}

function DisableBotDialog({
  account,
  bot,
  close,
  done,
}: {
  account: string;
  bot: ServiceAccountItem;
  close: () => void;
  done: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);

  return (
    <Dialog
      title={tr("Отключить {name}?", "Disable {name}?", { name: bot.name })}
      close={() => {
        if (!busy) close();
      }}
    >
      <ActionForm
        className="key-confirm"
        label={tr("Отключить агента", "Disable agent")}
        variant="danger"
        onBusy={setBusy}
        submit={() => accountRequest(account, "bots/" + bot.id, "DELETE")}
        committed={() => {
          done();
          close();
        }}
      >
        <p>
          {tr("Агент ", "Agent ")}
          <code>@{bot.login}</code>
          {tr(
            " перестанет работать: все его API-ключи и OAuth-подключения будут немедленно отозваны. Задачи и комментарии агента останутся в истории.",
            " will stop working: all of its API tokens and OAuth connections will be revoked immediately. Tasks and comments created by the agent will remain in history.",
          )}
        </p>
        <Button variant="quiet" onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}

function BotRow({
  account,
  bot,
  onChanged,
  onRotate,
  onDisable,
}: {
  account: string;
  bot: ServiceAccountItem;
  onChanged: () => void;
  onRotate: () => void;
  onDisable: () => void;
}) {
  const { tr } = useTr();
  const [copiedHandle, setCopiedHandle] = useState(false);
  const copyTimer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(copyTimer.current), []);

  async function copyHandle() {
    try {
      await navigator.clipboard.writeText(`@${bot.login}`);
      setCopiedHandle(true);
      window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopiedHandle(false), 1600);
    } catch {
      /* Clipboard may be unavailable in restricted contexts. */
    }
  }

  return (
    <li className="profile-entry bot-entry" data-active={bot.is_active}>
      <div className="bot-row-main">
        {bot.is_active ? (
          <AvatarFile
            label={tr("Изменить фото {name}", "Change photo for {name}", {
              name: bot.name,
            })}
            name={bot.name}
            src={bot.avatar_url}
            save={async (photo) => {
              await uploadBotAvatar(account, bot.id, photo);
              onChanged();
            }}
            remove={
              bot.avatar_url
                ? async () => {
                    await clearBotAvatar(account, bot.id);
                    onChanged();
                  }
                : undefined
            }
          />
        ) : (
          <Avatar name={bot.name} src={bot.avatar_url} />
        )}
        <div className="bot-row-copy">
          {bot.is_active ? (
            <div className="bot-name-edit">
              <InlineField
                label={tr("Имя агента {name}", "Agent name {name}", {
                  name: bot.name,
                })}
                required
                value={bot.name}
                save={async (value) => {
                  const trimmed = value.trim();
                  if ([...trimmed].length > 80) {
                    throw Error(
                      tr(
                        "Имя может содержать до 80 символов.",
                        "Name can be up to 80 characters.",
                      ),
                    );
                  }
                  await renameBot(account, bot.id, trimmed);
                  onChanged();
                }}
              />
              <span className="bot-badge">AI</span>
            </div>
          ) : (
            <b>
              {bot.name}
              <span className="bot-badge">AI</span>
            </b>
          )}
          <small className="bot-row-meta">
            <button
              type="button"
              className="bot-handle"
              title={tr("Скопировать логин агента", "Copy agent login")}
              onClick={() => void copyHandle()}
            >
              @{bot.login}
              <Icon name={copiedHandle ? "check" : "copy"} size={11} />
            </button>
            {bot.is_active ? (
              <>
                <span>
                  ·{" "}
                  {tr("ключей: {count}", "tokens: {count}", {
                    count: bot.active_tokens,
                  })}
                </span>
                {bot.active_oauth > 0 && (
                  <span>· OAuth: {bot.active_oauth}</span>
                )}
              </>
            ) : (
              <span>· {tr("Отключён", "Disabled")}</span>
            )}
          </small>
        </div>
      </div>
      {bot.is_active && (
        <div className="profile-entry-actions">
          <Button variant="quiet" onClick={onRotate}>
            {tr("Заменить ключ", "Replace token")}
          </Button>
          <Button variant="danger" onClick={onDisable}>
            {tr("Отключить", "Disable")}
          </Button>
        </div>
      )}
    </li>
  );
}

export function ServiceAccounts({
  account,
  refreshKey = 0,
  reloadConnections,
}: {
  account: string;
  refreshKey?: number;
  reloadConnections?: () => void;
}) {
  const { tr } = useTr();
  const data = useRead(
    `bots:${account}:${refreshKey}`,
    (signal) => listBots(account, signal),
    true,
  );
  const [creating, setCreating] = useState(false);
  const [issuingFor, setIssuingFor] = useState<ServiceAccountItem | null>(null);
  const [disabling, setDisabling] = useState<ServiceAccountItem | null>(null);

  if (
    data.state.status === "loading" ||
    (data.state.status === "ready" && data.state.value === null)
  )
    return null;

  const reloadAll = () => {
    data.reload();
    reloadConnections?.();
  };

  return (
    <section>
      <div className="profile-section-head">
        <h2>
          <Icon name="branch" />
          {tr("ИИ-агенты", "AI Agents")}
        </h2>
        <Button variant="primary" onClick={() => setCreating(true)}>
          <Icon name="plus" />
          {tr("Новый агент", "New agent")}
        </Button>
      </div>
      <p className="profile-section-note">
        {tr(
          "Сервисные аккаунты для MCP (через OAuth или API-ключ). Работают от своего имени, чтобы вы получали уведомления об их действиях.",
          "Service accounts for MCP (via OAuth or API token). They act under their own identity so you receive notifications for their changes.",
        )}
      </p>
      {creating && (
        <CreateBotDialog
          account={account}
          close={() => setCreating(false)}
          reload={data.reload}
        />
      )}
      {issuingFor && (
        <RotateBotTokenDialog
          account={account}
          bot={issuingFor}
          close={() => setIssuingFor(null)}
          reload={data.reload}
        />
      )}
      {disabling && (
        <DisableBotDialog
          account={account}
          bot={disabling}
          close={() => setDisabling(null)}
          done={reloadAll}
        />
      )}
      <Result data={data}>
        {(items) => {
          if (!items || items.length === 0) {
            return (
              <Feedback kind="empty">
                {tr(
                  "ИИ-агентов пока нет. Создайте сервисный аккаунт, чтобы подключить MCP по OAuth или ключу и получать уведомления.",
                  "No AI agents yet. Create a service account to connect MCP via OAuth or API token and receive notifications.",
                )}
              </Feedback>
            );
          }

          const active = items.filter((bot) => bot.is_active);
          const disabled = items.filter((bot) => !bot.is_active);

          return (
            <>
              {active.length > 0 ? (
                <ul>
                  {active.map((bot) => (
                    <BotRow
                      key={bot.id}
                      account={account}
                      bot={bot}
                      onChanged={reloadAll}
                      onRotate={() => setIssuingFor(bot)}
                      onDisable={() => setDisabling(bot)}
                    />
                  ))}
                </ul>
              ) : (
                <Feedback kind="empty">
                  {tr(
                    "Активных агентов сейчас нет.",
                    "No active agents right now.",
                  )}
                </Feedback>
              )}
              {disabled.length > 0 && (
                <details className="bot-archived">
                  <summary>
                    {tr("Отключённые ({count})", "Disabled ({count})", {
                      count: disabled.length,
                    })}
                  </summary>
                  <ul>
                    {disabled.map((bot) => (
                      <BotRow
                        key={bot.id}
                        account={account}
                        bot={bot}
                        onChanged={reloadAll}
                        onRotate={() => setIssuingFor(bot)}
                        onDisable={() => setDisabling(bot)}
                      />
                    ))}
                  </ul>
                </details>
              )}
            </>
          );
        }}
      </Result>
    </section>
  );
}
