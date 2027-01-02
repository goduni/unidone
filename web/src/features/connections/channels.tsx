import { useEffect, useRef, useState } from "react";
import { Disclosure } from "../../shared/controls";
import { useLiveEvents } from "../../shared/events";
import { problem } from "../../shared/http";
import { intlLocale, tr, useTr, type Locale } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import {
  Button,
  Dialog,
  Feedback,
  Icon,
  IconButton,
  type IconName,
} from "../../shared/ui";
import {
  createChannel,
  createChannelLink,
  deleteChannel,
  listChannelProviders,
  listChannels,
  testChannel,
  updateChannel,
  type ChannelKind,
  type ChannelProviderStatus,
  type IssuedChannelLink,
  type LinkTargetKind,
  type NotificationChannel,
} from "./account-api";

const eventCategoryLabels: Record<Locale, Record<string, string>> = {
  ru: {
    tasks: "Задачи",
    comments: "Комментарии",
    deadlines: "Сроки",
    team: "Команда",
    reminders: "Напоминания",
  },
  en: {
    tasks: "Tasks",
    comments: "Comments",
    deadlines: "Deadlines",
    team: "Team",
    reminders: "Reminders",
  },
};

const chatTypeLabels: Record<Locale, Record<string, string>> = {
  ru: {
    private: "Личка",
    group: "Группа",
    supergroup: "Группа",
    channel: "Канал",
  },
  en: {
    private: "Direct chat",
    group: "Group",
    supergroup: "Group",
    channel: "Channel",
  },
};

const targetMeta: Record<
  Locale,
  Record<LinkTargetKind, { title: string; hint: string; icon: IconName }>
> = {
  ru: {
    private: {
      title: "Личка с ботом",
      hint: "Ваши входящие, сроки и напоминания",
      icon: "person",
    },
    group: {
      title: "Группа или тема",
      hint: "Общий чат команды или ветка форума",
      icon: "people",
    },
    channel: {
      title: "Telegram-канал",
      hint: "Публикация событий от имени бота-админа",
      icon: "bell",
    },
  },
  en: {
    private: {
      title: "Direct chat with bot",
      hint: "Your inbox, deadlines, and reminders",
      icon: "person",
    },
    group: {
      title: "Group or forum topic",
      hint: "Shared team chat or forum thread",
      icon: "people",
    },
    channel: {
      title: "Telegram channel",
      hint: "Post events via the bot administrator",
      icon: "bell",
    },
  },
};

function providerIcon(kind: ChannelKind): IconName {
  if (kind === "telegram") return "telegram";
  if (kind === "email") return "mail";
  return "webhook";
}

function providerTitle(kind: ChannelKind, locale: Locale): string {
  if (kind === "telegram") return "Telegram";
  if (kind === "email") return "Email";
  return tr("Вебхук", "Webhook", undefined, locale);
}

function providerDescription(
  provider: ChannelProviderStatus,
  locale: Locale,
  isTeam: boolean,
): string {
  if (provider.details.provider === "telegram") {
    if (!provider.configured) {
      return tr(
        "Не настроен на сервере (нужна переменная TELEGRAM_BOT_TOKEN)",
        "Not configured on this server (requires TELEGRAM_BOT_TOKEN)",
        undefined,
        locale,
      );
    }
    const bot = provider.details.bot_username
      ? ` · @${provider.details.bot_username}`
      : "";
    return (
      (isTeam
        ? tr(
            "Группа, тема форума или канал команды",
            "Team group, forum topic, or channel",
            undefined,
            locale,
          )
        : tr(
            "Личка с ботом, группа или канал",
            "Direct chat, group, or channel",
            undefined,
            locale,
          )) + bot
    );
  }
  if (provider.details.provider === "email") {
    if (!provider.configured) {
      return tr(
        "Не настроен на сервере (нужна переменная SMTP_HOST)",
        "Not configured on this server (requires SMTP_HOST)",
        undefined,
        locale,
      );
    }
    const from = provider.details.from_address
      ? ` · ${provider.details.from_address}`
      : "";
    return (
      tr(
        "Письма по выбранным категориям событий",
        "Localized emails for selected event categories",
        undefined,
        locale,
      ) + from
    );
  }
  return tr(
    "HTTP POST с JSON-нагрузкой и подписью HMAC-SHA256",
    "Signed HTTP POST JSON deliveries with HMAC-SHA256",
    undefined,
    locale,
  );
}

function displayWebhookUrl(raw: string): string {
  try {
    const parsed = new URL(raw);
    const path = parsed.pathname === "/" ? "" : parsed.pathname;
    return `${parsed.host}${path}`;
  } catch {
    return raw;
  }
}

function formatDeliveredAt(iso: string, locale: Locale) {
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toLocaleString(intlLocale(locale), {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function summarizeEvents(events: readonly string[], locale: Locale) {
  if (!events.length) return tr("Все события", "All events", undefined, locale);
  const labels = eventCategoryLabels[locale];
  return events.map((cat) => labels[cat] ?? cat).join(", ");
}

function EventCategoryPicker({
  events,
  isPersonal,
  disabled,
  onChange,
}: {
  events: readonly string[];
  isPersonal: boolean;
  disabled: boolean;
  onChange: (next: string[]) => void;
}) {
  const { locale, tr: t } = useTr();
  const availableCategories = isPersonal
    ? (["tasks", "comments", "deadlines", "team", "reminders"] as const)
    : (["tasks", "comments", "deadlines", "team"] as const);

  function toggleCategory(cat: string) {
    onChange(
      events.includes(cat)
        ? events.filter((item) => item !== cat)
        : [...events, cat],
    );
  }

  return (
    <div className="channel-field">
      <div className="channel-field-head">
        <span>{t("Какие события присылать", "Events to send")}</span>
        <small>
          {events.length === 0
            ? t("Приходят все", "All events")
            : t("Выбрано: {count}", "Selected: {count}", {
                count: events.length,
              })}
        </small>
      </div>
      <div className="channel-event-pills">
        <button
          type="button"
          className="channel-event-pill"
          aria-pressed={events.length === 0}
          disabled={disabled}
          onClick={() => onChange([])}
        >
          {events.length === 0 && <Icon name="check" size={12} />}
          {t("Все события", "All events")}
        </button>
        {availableCategories.map((cat) => {
          const active = events.includes(cat);
          return (
            <button
              key={cat}
              type="button"
              className="channel-event-pill"
              aria-pressed={active}
              disabled={disabled}
              onClick={() => toggleCategory(cat)}
            >
              {active && <Icon name="check" size={12} />}
              {eventCategoryLabels[locale][cat]}
            </button>
          );
        })}
      </div>
    </div>
  );
}

function SigningSecretBox({
  secret,
  title,
  note,
}: {
  secret: string;
  title: string;
  note: string;
}) {
  const { tr: t } = useTr();
  const [copied, setCopied] = useState(false);
  const [copyError, setCopyError] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(timer);
  }, [copied]);

  async function copySecret() {
    setCopyError("");
    try {
      await navigator.clipboard.writeText(secret);
      setCopied(true);
    } catch {
      setCopyError(
        t(
          "Не удалось скопировать — выделите секрет вручную.",
          "Could not copy — select the secret manually.",
        ),
      );
    }
  }

  return (
    <div className="channel-secret-reveal">
      <div className="channel-secret-head">
        <Icon name="shield" size={15} />
        <strong>{title}</strong>
      </div>
      <div className="channel-code-box">
        <code>{secret}</code>
        <Button
          variant="quiet"
          className="channel-copy-btn"
          onClick={() => void copySecret()}
        >
          <Icon name={copied ? "check" : "copy"} size={14} />
          {copied ? t("Скопировано", "Copied") : t("Копировать", "Copy")}
        </Button>
      </div>
      {copyError && <small className="channel-error-text">{copyError}</small>}
      <small className="channel-expiry-note">{note}</small>
    </div>
  );
}

function TelegramLinkStep({
  account,
  spaceId,
  projectId,
  existingIds,
  canGoBack,
  onBack,
  onBusyChange,
  reload,
  close,
}: {
  account: string;
  spaceId?: string;
  projectId?: string;
  existingIds: readonly string[];
  canGoBack: boolean;
  onBack: () => void;
  onBusyChange: (busy: boolean) => void;
  reload: () => void;
  close: () => void;
}) {
  const { locale, tr: t } = useTr();
  const defaultTarget: LinkTargetKind = spaceId ? "group" : "private";
  const [target, setTarget] = useState<LinkTargetKind>(defaultTarget);
  const [link, setLink] = useState<IssuedChannelLink | null>(null);
  const [copied, setCopied] = useState(false);
  const [copyError, setCopyError] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [linked, setLinked] = useState(false);
  const baselineIds = useRef(new Set(existingIds));

  useEffect(() => {
    onBusyChange(busy);
  }, [busy, onBusyChange]);

  useEffect(() => {
    if (!link || linked) return;
    const timer = setInterval(() => {
      listChannels(account, undefined, {
        ...(spaceId ? { spaceId } : {}),
        ...(projectId ? { projectId } : {}),
      })
        .then((items) => {
          if (items.some((item) => !baselineIds.current.has(item.id))) {
            setLinked(true);
            reload();
          }
        })
        .catch(() => {});
    }, 2500);
    return () => clearInterval(timer);
  }, [account, spaceId, projectId, link, linked, reload]);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(timer);
  }, [copied]);

  async function issue(nextTarget: LinkTargetKind) {
    setBusy(true);
    setError("");
    setCopied(false);
    setCopyError("");
    try {
      const created = await createChannelLink(account, {
        kind: "telegram",
        target_kind: nextTarget,
        ...(spaceId ? { space_id: spaceId } : {}),
        ...(projectId ? { project_id: projectId } : {}),
      });
      setLink(created);
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  async function copyCommand(command: string) {
    setCopyError("");
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
    } catch {
      setCopyError(
        t(
          "Не удалось скопировать — выделите команду вручную.",
          "Could not copy — select the command manually.",
        ),
      );
    }
  }

  const targetChoices: LinkTargetKind[] = spaceId
    ? ["group", "channel"]
    : ["private", "group", "channel"];

  if (linked) {
    return (
      <div className="channel-link-done">
        <div className="channel-done-badge" aria-hidden="true">
          <Icon name="check" size={20} />
        </div>
        <div className="channel-done-copy">
          <strong>{t("Telegram подключён", "Telegram connected")}</strong>
          <p>
            {t(
              "Уведомления начнут приходить автоматически.",
              "Notifications will start arriving automatically.",
            )}
          </p>
        </div>
        <div className="channel-dialog-footer">
          <Button variant="primary" onClick={close}>
            {t("Готово", "Done")}
          </Button>
        </div>
      </div>
    );
  }

  if (!link) {
    return (
      <div className="channel-link-flow">
        <p className="channel-dialog-lead">
          {t(
            "Выберите, куда бот будет присылать уведомления:",
            "Choose where the bot should send notifications:",
          )}
        </p>
        <div
          className="channel-target-cards"
          role="radiogroup"
          aria-label={t(
            "Куда отправлять уведомления",
            "Where to send notifications",
          )}
        >
          {targetChoices.map((choice) => {
            const info = targetMeta[locale][choice];
            const selected = target === choice;
            return (
              <label
                key={choice}
                className="channel-target-card"
                data-selected={selected || undefined}
              >
                <input
                  className="sr"
                  type="radio"
                  name="tg_target"
                  value={choice}
                  checked={selected}
                  disabled={busy}
                  onChange={() => {
                    setTarget(choice);
                    setError("");
                  }}
                />
                <span className="channel-target-icon" aria-hidden="true">
                  <Icon name={info.icon} size={16} />
                </span>
                <span className="channel-target-copy">
                  <b>{info.title}</b>
                  <small>{info.hint}</small>
                </span>
                <span className="channel-target-radio" aria-hidden="true" />
              </label>
            );
          })}
        </div>
        {error && <Feedback kind="error">{error}</Feedback>}
        <div className="channel-dialog-footer">
          {canGoBack ? (
            <Button
              variant="quiet"
              className="channel-footer-start"
              disabled={busy}
              onClick={onBack}
            >
              <Icon name="back" size={14} />
              {t("Назад", "Back")}
            </Button>
          ) : (
            <Button variant="quiet" disabled={busy} onClick={close}>
              {t("Отмена", "Cancel")}
            </Button>
          )}
          <Button
            variant="primary"
            disabled={busy}
            aria-busy={busy}
            onClick={() => void issue(target)}
          >
            {t("Продолжить", "Continue")}
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="channel-link-flow">
      <output className="channel-waiting-pill">
        <span className="channel-waiting-dot" aria-hidden="true" />
        <span>
          {t(
            "Ждём подтверждения от бота · окно обновится автоматически",
            "Waiting for bot confirmation · this dialog updates automatically",
          )}
        </span>
      </output>

      {link.deep_link && (
        <a
          className="channel-deep-link"
          href={link.deep_link}
          target="_blank"
          rel="noreferrer"
        >
          <Icon name="telegram" size={16} />
          {target === "private"
            ? t("Открыть @{bot} в Telegram", "Open @{bot} in Telegram", {
                bot: link.bot_username ?? t("бота", "bot"),
              })
            : t("Добавить @{bot} в группу", "Add @{bot} to group", {
                bot: link.bot_username ?? t("бота", "bot"),
              })}
        </a>
      )}

      <div className="channel-manual-box">
        <span className="channel-manual-label">
          {target === "channel"
            ? t(
                "Добавьте бота администратором канала и опубликуйте команду:",
                "Add the bot as a channel administrator and post this command:",
              )
            : target === "group"
              ? t(
                  "Или отправьте команду в нужной группе / теме форума:",
                  "Or send the command in the target group or forum topic:",
                )
              : t(
                  "Или отправьте команду боту вручную:",
                  "Or send the command to the bot manually:",
                )}
        </span>
        <div className="channel-code-box">
          <code>{link.command}</code>
          <Button
            variant="quiet"
            className="channel-copy-btn"
            onClick={() => void copyCommand(link.command)}
          >
            <Icon name={copied ? "check" : "copy"} size={14} />
            {copied ? t("Скопировано", "Copied") : t("Копировать", "Copy")}
          </Button>
        </div>
        {copyError && <small className="channel-error-text">{copyError}</small>}
        <small className="channel-expiry-note">
          {t(
            "Одноразовый код действует 15 минут.",
            "The one-time code is valid for 15 minutes.",
          )}
        </small>
      </div>

      <div className="channel-dialog-footer">
        <Button
          variant="quiet"
          className="channel-footer-start"
          onClick={() => {
            setLink(null);
            setError("");
            setCopied(false);
            setCopyError("");
          }}
        >
          <Icon name="back" size={14} />
          {t("Назад", "Back")}
        </Button>
        <Button
          variant="secondary"
          onClick={() => {
            reload();
            close();
          }}
        >
          {t("Закрыть", "Close")}
        </Button>
      </div>
    </div>
  );
}

function WebhookCreateStep({
  account,
  spaceId,
  projectId,
  allowHttp,
  canGoBack,
  onBack,
  onBusyChange,
  onCreated,
  close,
}: {
  account: string;
  spaceId?: string;
  projectId?: string;
  allowHttp: boolean;
  canGoBack: boolean;
  onBack: () => void;
  onBusyChange: (busy: boolean) => void;
  onCreated: () => void;
  close: () => void;
}) {
  const { tr: t } = useTr();
  const [label, setLabel] = useState("");
  const [url, setUrl] = useState("");
  const [events, setEvents] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [createdSecret, setCreatedSecret] = useState<string | null>(null);

  useEffect(() => {
    onBusyChange(busy);
  }, [busy, onBusyChange]);

  const trimmedLabel = label.trim();
  const trimmedUrl = url.trim();

  async function submit() {
    if (!trimmedLabel || !trimmedUrl || busy) return;
    setBusy(true);
    setError("");
    try {
      const created = await createChannel(account, {
        kind: "webhook",
        label: trimmedLabel,
        url: trimmedUrl,
        events,
        ...(spaceId ? { space_id: spaceId } : {}),
        ...(projectId ? { project_id: projectId } : {}),
      });
      onCreated();
      if (created.signing_secret) {
        setCreatedSecret(created.signing_secret);
      } else {
        close();
      }
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  if (createdSecret) {
    return (
      <div className="channel-link-flow">
        <div className="channel-link-done">
          <div className="channel-done-badge" aria-hidden="true">
            <Icon name="check" size={20} />
          </div>
          <div className="channel-done-copy">
            <strong>{t("Вебхук создан", "Webhook created")}</strong>
            <p>
              {t(
                "Сохраните секрет подписи — повторно он не будет показан.",
                "Save the signing secret now — it will not be shown again.",
              )}
            </p>
          </div>
        </div>
        <SigningSecretBox
          secret={createdSecret}
          title={t(
            "Секрет подписи (HMAC-SHA256)",
            "Signing secret (HMAC-SHA256)",
          )}
          note={t(
            "Заголовок X-Unidone-Signature-256 содержит sha256=<hmac_hex> от строки «{X-Unidone-Timestamp}.{тело запроса}».",
            "Header X-Unidone-Signature-256 contains sha256=<hmac_hex> computed over “{X-Unidone-Timestamp}.{request body}”.",
          )}
        />
        <div className="channel-dialog-footer">
          <Button variant="primary" onClick={close}>
            {t("Готово", "Done")}
          </Button>
        </div>
      </div>
    );
  }

  return (
    <form
      className="channel-settings-form"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <label className="channel-field">
        <span>{t("Название", "Name")}</span>
        <input
          type="text"
          required
          maxLength={120}
          placeholder={t("Например, Сборка CI", "For example, CI build")}
          value={label}
          disabled={busy}
          onChange={(e) => {
            setLabel(e.target.value);
            setError("");
          }}
        />
      </label>

      <label className="channel-field">
        <span>{t("URL получателя", "Endpoint URL")}</span>
        <input
          type="url"
          required
          maxLength={2048}
          placeholder="https://hooks.example.com/unidone"
          value={url}
          disabled={busy}
          onChange={(e) => {
            setUrl(e.target.value);
            setError("");
          }}
        />
        <small className="channel-expiry-note">
          {allowHttp
            ? t(
                "Поддерживаются публичные HTTPS и HTTP адреса. Редиректы и внутренние IP заблокированы.",
                "Public HTTPS and HTTP endpoints are accepted. Redirects and private IPs are blocked.",
              )
            : t(
                "Только публичные HTTPS-адреса. Редиректы и внутренние IP заблокированы.",
                "Public HTTPS endpoints only. Redirects and private IPs are blocked.",
              )}
        </small>
      </label>

      <EventCategoryPicker
        events={events}
        isPersonal={!spaceId}
        disabled={busy}
        onChange={(next) => {
          setEvents(next);
          setError("");
        }}
      />

      {error && <Feedback kind="error">{error}</Feedback>}

      <div className="channel-dialog-footer">
        {canGoBack ? (
          <Button
            variant="quiet"
            className="channel-footer-start"
            disabled={busy}
            onClick={onBack}
          >
            <Icon name="back" size={14} />
            {t("Назад", "Back")}
          </Button>
        ) : (
          <Button variant="quiet" disabled={busy} onClick={close}>
            {t("Отмена", "Cancel")}
          </Button>
        )}
        <Button
          type="submit"
          variant="primary"
          disabled={busy || !trimmedLabel || !trimmedUrl}
          aria-busy={busy}
        >
          {t("Создать вебхук", "Create webhook")}
        </Button>
      </div>
    </form>
  );
}

function EmailCreateStep({
  account,
  spaceId,
  projectId,
  fromAddress,
  canGoBack,
  onBack,
  onBusyChange,
  reload,
  close,
}: {
  account: string;
  spaceId?: string;
  projectId?: string;
  fromAddress: string | null;
  canGoBack: boolean;
  onBack: () => void;
  onBusyChange: (busy: boolean) => void;
  reload: () => void;
  close: () => void;
}) {
  const { tr: t } = useTr();
  const [email, setEmail] = useState("");
  const [label, setLabel] = useState("");
  const [events, setEvents] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    onBusyChange(busy);
    return () => onBusyChange(false);
  }, [busy, onBusyChange]);

  const trimmedEmail = email.trim();

  async function submit() {
    if (!trimmedEmail || busy) return;
    setBusy(true);
    setError("");
    try {
      await createChannel(account, {
        kind: "email",
        email: trimmedEmail,
        label: label.trim() || trimmedEmail,
        events,
        ...(spaceId ? { space_id: spaceId } : {}),
        ...(projectId ? { project_id: projectId } : {}),
      });
      reload();
      close();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="channel-settings-form"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <p className="channel-dialog-lead">
        {fromAddress
          ? t(
              "Уведомления будут отправляться с адреса {from}.",
              "Notifications will be sent from {from}.",
              { from: fromAddress },
            )
          : t(
              "Укажите адрес электронной почты, на который будут приходить уведомления.",
              "Enter the email address that should receive notifications.",
            )}
      </p>

      <label className="channel-field">
        <span>{t("Email получателя", "Recipient email")}</span>
        <input
          type="email"
          required
          placeholder="team@example.org"
          value={email}
          disabled={busy}
          onChange={(e) => {
            setEmail(e.target.value);
            setError("");
          }}
        />
      </label>

      <label className="channel-field">
        <span>{t("Название (необязательно)", "Name (optional)")}</span>
        <input
          type="text"
          maxLength={120}
          placeholder={
            trimmedEmail || t("Например, Рабочая почта", "e.g. Work inbox")
          }
          value={label}
          disabled={busy}
          onChange={(e) => {
            setLabel(e.target.value);
            setError("");
          }}
        />
      </label>

      <EventCategoryPicker
        events={events}
        isPersonal={!spaceId}
        disabled={busy}
        onChange={(next) => {
          setEvents(next);
          setError("");
        }}
      />

      {error && <Feedback kind="error">{error}</Feedback>}

      <div className="channel-dialog-footer">
        {canGoBack ? (
          <Button
            variant="quiet"
            className="channel-footer-start"
            disabled={busy}
            onClick={onBack}
          >
            <Icon name="back" size={14} />
            {t("Назад", "Back")}
          </Button>
        ) : (
          <Button variant="quiet" disabled={busy} onClick={close}>
            {t("Отмена", "Cancel")}
          </Button>
        )}
        <Button
          type="submit"
          variant="primary"
          disabled={busy || !trimmedEmail}
          aria-busy={busy}
        >
          {t("Подключить", "Connect")}
        </Button>
      </div>
    </form>
  );
}

function ConnectChannelDialog({
  account,
  providers,
  spaceId,
  projectId,
  existingIds,
  reload,
  close,
}: {
  account: string;
  providers: readonly ChannelProviderStatus[];
  spaceId?: string;
  projectId?: string;
  existingIds: readonly string[];
  reload: () => void;
  close: () => void;
}) {
  const { locale, tr: t } = useTr();
  const configuredProviders = providers.filter((p) => p.configured);
  const [selected, setSelected] = useState<ChannelKind | null>(
    providers.length === 1 && configuredProviders.length === 1
      ? (configuredProviders[0]?.kind ?? null)
      : null,
  );
  const [busy, setBusy] = useState(false);
  const needsReloadRef = useRef(false);

  function finishAndClose() {
    if (needsReloadRef.current) {
      needsReloadRef.current = false;
      reload();
    }
    close();
  }

  const selectedProvider = selected
    ? providers.find((p) => p.kind === selected)
    : null;
  const dialogTitle =
    selected === "telegram"
      ? t("Подключить Telegram", "Connect Telegram")
      : selected === "webhook"
        ? t("Подключить вебхук", "Connect webhook")
        : selected === "email"
          ? t("Подключить Email", "Connect Email")
          : t("Подключить канал", "Connect channel");

  return (
    <Dialog
      title={dialogTitle}
      close={() => {
        if (!busy) finishAndClose();
      }}
    >
      {!selectedProvider ? (
        <div className="channel-link-flow">
          <p className="channel-dialog-lead">
            {t(
              "Выберите способ доставки уведомлений:",
              "Choose a notification delivery channel:",
            )}
          </p>
          <div className="channel-target-cards">
            {providers.map((provider) => (
              <button
                key={provider.kind}
                type="button"
                className="channel-target-card"
                disabled={!provider.configured}
                onClick={() => setSelected(provider.kind)}
              >
                <span
                  className="channel-provider-badge"
                  data-provider={provider.kind}
                  data-health={provider.configured ? "idle" : "paused"}
                  aria-hidden="true"
                >
                  <Icon name={providerIcon(provider.kind)} size={16} />
                </span>
                <span className="channel-target-copy">
                  <b>{providerTitle(provider.kind, locale)}</b>
                  <small>
                    {providerDescription(provider, locale, Boolean(spaceId))}
                  </small>
                </span>
                {provider.configured && (
                  <span className="channel-provider-arrow" aria-hidden="true">
                    <Icon name="arrow" size={14} />
                  </span>
                )}
              </button>
            ))}
          </div>
          <div className="channel-dialog-footer">
            <Button variant="quiet" onClick={close}>
              {t("Отмена", "Cancel")}
            </Button>
          </div>
        </div>
      ) : selectedProvider.kind === "telegram" ? (
        <TelegramLinkStep
          account={account}
          {...(spaceId ? { spaceId } : {})}
          {...(projectId ? { projectId } : {})}
          existingIds={existingIds}
          canGoBack={providers.length > 1}
          onBack={() => setSelected(null)}
          onBusyChange={setBusy}
          reload={reload}
          close={close}
        />
      ) : selectedProvider.kind === "email" ? (
        <EmailCreateStep
          account={account}
          {...(spaceId ? { spaceId } : {})}
          {...(projectId ? { projectId } : {})}
          fromAddress={
            selectedProvider.details.provider === "email"
              ? selectedProvider.details.from_address
              : null
          }
          canGoBack={providers.length > 1}
          onBack={() => setSelected(null)}
          onBusyChange={setBusy}
          reload={reload}
          close={close}
        />
      ) : (
        <WebhookCreateStep
          account={account}
          {...(spaceId ? { spaceId } : {})}
          {...(projectId ? { projectId } : {})}
          allowHttp={
            selectedProvider.details.provider === "webhook" &&
            selectedProvider.details.allow_http
          }
          canGoBack={providers.length > 1}
          onBack={() => setSelected(null)}
          onBusyChange={setBusy}
          onCreated={() => {
            needsReloadRef.current = true;
          }}
          close={finishAndClose}
        />
      )}
    </Dialog>
  );
}

function ChannelSettingsDialog({
  account,
  channel,
  isPersonal,
  reload,
  close,
}: {
  account: string;
  channel: NotificationChannel;
  isPersonal: boolean;
  reload: () => void;
  close: () => void;
}) {
  const { tr: t } = useTr();
  const webhookMeta =
    channel.metadata.provider === "webhook" ? channel.metadata : null;
  const emailMeta =
    channel.metadata.provider === "email" ? channel.metadata : null;
  const [label, setLabel] = useState(channel.label);
  const [url, setUrl] = useState(webhookMeta?.url ?? "");
  const [email, setEmail] = useState(emailMeta?.email ?? "");
  const [enabled, setEnabled] = useState(channel.enabled);
  const [events, setEvents] = useState<string[]>(channel.events);
  const [saving, setSaving] = useState(false);
  const [rotating, setRotating] = useState(false);
  const [confirmRotate, setConfirmRotate] = useState(false);
  const [rotated, setRotated] = useState(false);
  const [rotatedSecret, setRotatedSecret] = useState<string | null>(null);
  const [secretHint, setSecretHint] = useState(webhookMeta?.secret_hint ?? "");
  const [deleting, setDeleting] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState("");

  const trimmedLabel = label.trim();
  const trimmedUrl = url.trim();
  const trimmedEmail = email.trim();
  const eventsChanged =
    events.length !== channel.events.length ||
    events.some((item) => !channel.events.includes(item));
  const urlChanged = Boolean(webhookMeta && trimmedUrl !== webhookMeta.url);
  const emailChanged = Boolean(emailMeta && trimmedEmail !== emailMeta.email);
  const hasChanges =
    trimmedLabel !== channel.label ||
    enabled !== channel.enabled ||
    eventsChanged ||
    urlChanged ||
    emailChanged;
  const busy = saving || deleting || rotating;

  function finishAndClose() {
    if (rotated) reload();
    close();
  }

  async function save() {
    if (
      !trimmedLabel ||
      (webhookMeta && !trimmedUrl) ||
      (emailMeta && !trimmedEmail) ||
      busy
    )
      return;
    if (!hasChanges) {
      finishAndClose();
      return;
    }
    setSaving(true);
    setError("");
    try {
      await updateChannel(account, channel.id, {
        label: trimmedLabel,
        enabled,
        events,
        ...(urlChanged ? { url: trimmedUrl } : {}),
        ...(emailChanged ? { email: trimmedEmail } : {}),
      });
      reload();
      close();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setSaving(false);
    }
  }

  async function rotateSecret() {
    if (busy) return;
    setRotating(true);
    setError("");
    try {
      const updated = await updateChannel(account, channel.id, {
        rotate_secret: true,
      });
      setConfirmRotate(false);
      setRotated(true);
      setRotatedSecret(updated.signing_secret);
      if (updated.metadata.provider === "webhook") {
        setSecretHint(updated.metadata.secret_hint);
      }
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setRotating(false);
    }
  }

  async function remove() {
    if (busy) return;
    setDeleting(true);
    setError("");
    try {
      await deleteChannel(account, channel.id);
      reload();
      close();
    } catch (cause) {
      setError(problem(cause));
      setDeleting(false);
    }
  }

  return (
    <Dialog
      title={t("Настройки канала", "Channel settings")}
      close={() => {
        if (!busy) finishAndClose();
      }}
    >
      <form
        className="channel-settings-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <label className="channel-field">
          <span>{t("Название", "Name")}</span>
          <input
            type="text"
            required
            maxLength={120}
            value={label}
            disabled={busy}
            onChange={(e) => {
              setLabel(e.target.value);
              setError("");
            }}
          />
        </label>

        {webhookMeta && (
          <label className="channel-field">
            <span>{t("URL получателя", "Endpoint URL")}</span>
            <input
              type="url"
              required
              maxLength={2048}
              value={url}
              disabled={busy}
              onChange={(e) => {
                setUrl(e.target.value);
                setError("");
              }}
            />
          </label>
        )}

        {emailMeta && (
          <label className="channel-field">
            <span>{t("Email получателя", "Recipient email")}</span>
            <input
              type="email"
              required
              value={email}
              disabled={busy}
              onChange={(e) => {
                setEmail(e.target.value);
                setError("");
              }}
            />
          </label>
        )}

        <EventCategoryPicker
          events={events}
          isPersonal={isPersonal}
          disabled={busy}
          onChange={(next) => {
            setEvents(next);
            setError("");
          }}
        />

        <div className="channel-toggle-card">
          <div className="channel-toggle-copy">
            <strong>
              {t("Отправка уведомлений", "Notification delivery")}
            </strong>
            <small>
              {enabled
                ? t(
                    "Канал активен и получает сообщения",
                    "Channel is active and receiving messages",
                  )
                : t(
                    "Канал на паузе, новые сообщения не отправляются",
                    "Channel is paused; no new messages will be sent",
                  )}
            </small>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={enabled}
            aria-label={t("Отправка уведомлений", "Notification delivery")}
            className="channel-switch"
            disabled={busy}
            onClick={() => setEnabled((prev) => !prev)}
          >
            <span className="channel-switch-thumb" aria-hidden="true" />
          </button>
        </div>

        {webhookMeta && (
          <div className="channel-secret-section">
            <div className="channel-toggle-card">
              <div className="channel-toggle-copy">
                <strong>{t("Секрет подписи", "Signing secret")}</strong>
                <small>
                  <code>{secretHint}</code>
                </small>
              </div>
              {confirmRotate ? (
                <div className="channel-inline-actions">
                  <Button
                    variant="primary"
                    disabled={busy}
                    aria-busy={rotating}
                    onClick={() => void rotateSecret()}
                  >
                    {t("Ротировать", "Rotate")}
                  </Button>
                  <Button
                    variant="quiet"
                    disabled={busy}
                    onClick={() => setConfirmRotate(false)}
                  >
                    {t("Отмена", "Cancel")}
                  </Button>
                </div>
              ) : (
                <Button
                  variant="secondary"
                  disabled={busy}
                  onClick={() => setConfirmRotate(true)}
                >
                  <Icon name="refresh" size={13} />
                  {t("Обновить секрет", "Rotate secret")}
                </Button>
              )}
            </div>
            {rotatedSecret && (
              <SigningSecretBox
                secret={rotatedSecret}
                title={t("Новый секрет подписи", "New signing secret")}
                note={t(
                  "Прежний секрет больше не действует. Сохраните новый — повторно он не показывается.",
                  "The previous secret is no longer valid. Save this new one now — it will not be shown again.",
                )}
              />
            )}
          </div>
        )}

        {error && <Feedback kind="error">{error}</Feedback>}

        <div className="channel-dialog-footer">
          {confirmDelete ? (
            <div className="channel-delete-confirm">
              <Button
                variant="danger"
                disabled={busy}
                aria-busy={deleting}
                onClick={() => void remove()}
              >
                {t("Точно удалить", "Confirm delete")}
              </Button>
              <Button
                variant="quiet"
                disabled={deleting}
                onClick={() => setConfirmDelete(false)}
              >
                {t("Отмена", "Cancel")}
              </Button>
            </div>
          ) : (
            <Button
              variant="quiet"
              className="channel-delete-trigger"
              disabled={busy}
              onClick={() => setConfirmDelete(true)}
            >
              <Icon name="trash" size={14} />
              {t("Удалить", "Delete")}
            </Button>
          )}
          <Button
            type="submit"
            variant="primary"
            disabled={
              busy ||
              !trimmedLabel ||
              (Boolean(webhookMeta) && !trimmedUrl) ||
              (Boolean(emailMeta) && !trimmedEmail)
            }
            aria-busy={saving}
          >
            {hasChanges ? t("Сохранить", "Save") : t("Готово", "Done")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function ChannelCard({
  account,
  channel,
  isPersonal,
  reload,
}: {
  account: string;
  channel: NotificationChannel;
  isPersonal: boolean;
  reload: () => void;
}) {
  const { locale, tr: t } = useTr();
  const [toggling, setToggling] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testFeedback, setTestFeedback] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

  useEffect(() => {
    if (testFeedback?.kind !== "ok") return;
    const timer = window.setTimeout(() => setTestFeedback(null), 4000);
    return () => window.clearTimeout(timer);
  }, [testFeedback]);

  async function toggleEnabled() {
    if (toggling) return;
    setToggling(true);
    setTestFeedback(null);
    try {
      await updateChannel(account, channel.id, { enabled: !channel.enabled });
      reload();
    } catch (cause) {
      setTestFeedback({ kind: "error", text: problem(cause) });
    } finally {
      setToggling(false);
    }
  }

  async function runTest() {
    if (testing) return;
    setTesting(true);
    setTestFeedback(null);
    try {
      const outcome = await testChannel(account, channel.id);
      setTestFeedback(
        outcome.ok
          ? {
              kind: "ok",
              text: t("Тестовое сообщение отправлено", "Test message sent"),
            }
          : {
              kind: "error",
              text:
                outcome.error ??
                t(
                  "Не удалось доставить тестовое сообщение",
                  "Failed to deliver test message",
                ),
            },
      );
      reload();
    } catch (cause) {
      setTestFeedback({ kind: "error", text: problem(cause) });
    } finally {
      setTesting(false);
    }
  }

  const health = !channel.enabled
    ? "paused"
    : channel.last_error
      ? "error"
      : "active";
  const deliveredLabel = channel.last_delivered_at
    ? formatDeliveredAt(channel.last_delivered_at, locale)
    : null;
  const { metadata } = channel;

  return (
    <li className="channel-card" data-enabled={channel.enabled}>
      <div className="channel-card-top">
        <div
          className="channel-provider-badge"
          data-provider={channel.kind}
          data-health={health}
        >
          <Icon name={providerIcon(channel.kind)} size={16} />
          <span className="channel-status-dot" aria-hidden="true" />
        </div>
        <div className="channel-card-info">
          <div className="channel-card-title">
            <b>{channel.label}</b>
            {metadata.provider === "telegram" ? (
              <span className="channel-kind-pill">
                {chatTypeLabels[locale][metadata.chat_type] ??
                  metadata.chat_type}
              </span>
            ) : metadata.provider === "email" ? (
              <span className="channel-kind-pill">Email</span>
            ) : (
              <span className="channel-kind-pill">
                {t("Вебхук", "Webhook")}
              </span>
            )}
            {!channel.enabled && (
              <span className="channel-kind-pill" data-muted="true">
                {t("Пауза", "Paused")}
              </span>
            )}
          </div>
          <small className="channel-card-meta">
            {metadata.provider === "telegram" && metadata.chat_username && (
              <span>@{metadata.chat_username}</span>
            )}
            {metadata.provider === "email" && <span>{metadata.email}</span>}
            {metadata.provider === "webhook" && (
              <>
                <span className="channel-url-meta" title={metadata.url}>
                  {displayWebhookUrl(metadata.url)}
                </span>
                <span>{metadata.secret_hint}</span>
              </>
            )}
            <span>{summarizeEvents(channel.events, locale)}</span>
            {deliveredLabel && (
              <span>
                {t("Доставлено {when}", "Delivered {when}", {
                  when: deliveredLabel,
                })}
              </span>
            )}
          </small>
        </div>
        <div className="channel-card-controls">
          <button
            type="button"
            className="channel-test-btn"
            disabled={testing}
            aria-busy={testing}
            title={t("Отправить тестовое сообщение", "Send test message")}
            onClick={() => void runTest()}
          >
            {testing ? "…" : t("Тест", "Test")}
          </button>
          <IconButton
            icon="gear"
            size={15}
            className="channel-gear-btn"
            label={t(
              "Настройки канала {label}",
              "Settings for channel {label}",
              {
                label: channel.label,
              },
            )}
            aria-haspopup="dialog"
            onClick={() => setSettingsOpen(true)}
          />
          <button
            type="button"
            role="switch"
            aria-checked={channel.enabled}
            aria-label={
              channel.enabled
                ? t(
                    "Поставить канал {label} на паузу",
                    "Pause channel {label}",
                    {
                      label: channel.label,
                    },
                  )
                : t("Включить канал {label}", "Enable channel {label}", {
                    label: channel.label,
                  })
            }
            className="channel-switch"
            disabled={toggling}
            onClick={() => void toggleEnabled()}
          >
            <span className="channel-switch-thumb" aria-hidden="true" />
          </button>
        </div>
      </div>

      {channel.last_error && (
        <div className="channel-alert" data-kind="error">
          <Icon name="alert" size={13} />
          <span>{channel.last_error}</span>
        </div>
      )}

      {testFeedback && (
        <output className="channel-alert" data-kind={testFeedback.kind}>
          <Icon
            name={testFeedback.kind === "ok" ? "check" : "alert"}
            size={13}
          />
          <span>{testFeedback.text}</span>
        </output>
      )}

      {settingsOpen && (
        <ChannelSettingsDialog
          account={account}
          channel={channel}
          isPersonal={isPersonal}
          reload={reload}
          close={() => setSettingsOpen(false)}
        />
      )}
    </li>
  );
}

function ChannelsContent({
  account,
  spaceId,
  projectId,
  connecting,
  setConnecting,
  onMetaChange,
}: {
  account: string;
  spaceId?: string;
  projectId?: string;
  connecting: boolean;
  setConnecting: (open: boolean) => void;
  onMetaChange?: (meta: {
    hasConfiguredProvider: boolean;
    hasChannels: boolean;
  }) => void;
}) {
  const { locale, tr: t } = useTr();
  const key = `${account}:channels:${spaceId ?? "personal"}:${projectId ?? ""}`;
  const data = useRead(
    key,
    async (signal) => {
      const [providers, channels] = await Promise.all([
        listChannelProviders(account, signal),
        listChannels(account, signal, {
          ...(spaceId ? { spaceId } : {}),
          ...(projectId ? { projectId } : {}),
        }),
      ]);
      return { providers, channels };
    },
    true,
  );
  useLiveEvents(
    (event) =>
      spaceId
        ? event.scope === "space" || event.scope === "project"
        : event.scope === "inbox",
    data.reload,
  );

  const ready = data.state.status === "ready" ? data.state.value : null;
  const hasConfiguredProvider = Boolean(
    ready?.providers.some((p) => p.configured),
  );
  const hasChannels = Boolean(ready && ready.channels.length > 0);

  useEffect(() => {
    if (!ready || !onMetaChange) return;
    onMetaChange({ hasConfiguredProvider, hasChannels });
  }, [ready, hasConfiguredProvider, hasChannels, onMetaChange]);

  return (
    <Result data={data}>
      {({ providers, channels }) => {
        const availableLabels = providers
          .filter((p) => p.configured)
          .map((p) => providerTitle(p.kind, locale))
          .join(" · ");
        return (
          <div className="channels-content">
            {!hasConfiguredProvider ? (
              <div className="channel-setup-note">
                <span className="channel-provider-badge" data-health="paused">
                  <Icon name="bell" size={16} />
                </span>
                <div>
                  <b>
                    {t(
                      "Внешние каналы не настроены на сервере",
                      "External channels are not configured on the server",
                    )}
                  </b>
                  <small>
                    {t(
                      "Администратор может включить вебхуки или настроить ",
                      "An administrator can enable webhooks or configure ",
                    )}
                    <code>TELEGRAM_BOT_TOKEN</code> / <code>SMTP_HOST</code>
                    {t(".", ".")}
                  </small>
                </div>
              </div>
            ) : channels.length === 0 ? (
              <div className="channel-empty-card">
                <span
                  className="channel-provider-badge"
                  data-provider="webhook"
                  data-health="idle"
                >
                  <Icon name="webhook" size={18} />
                </span>
                <div className="channel-empty-copy">
                  <b>{t("Внешние каналы", "External channels")}</b>
                  <small>
                    {spaceId
                      ? t(
                          "Подключите исходящий вебхук, Telegram или Email для уведомлений команды",
                          "Connect an outgoing webhook, Telegram, or Email for team notifications",
                        )
                      : t(
                          "Получайте личные входящие, сроки и напоминания в вебхук, Telegram или Email",
                          "Receive personal inbox alerts, deadlines, and reminders via webhook, Telegram, or Email",
                        )}
                  </small>
                </div>
                <Button variant="primary" onClick={() => setConnecting(true)}>
                  {t("Подключить", "Connect")}
                </Button>
              </div>
            ) : (
              <>
                {spaceId && (
                  <div className="channels-toolbar">
                    <small>{availableLabels}</small>
                    <Button
                      variant="secondary"
                      onClick={() => setConnecting(true)}
                    >
                      <Icon name="plus" size={14} />
                      {t("Подключить канал", "Connect channel")}
                    </Button>
                  </div>
                )}
                <ul className="channel-list">
                  {channels.map((channel) => (
                    <ChannelCard
                      key={channel.id}
                      account={account}
                      channel={channel}
                      isPersonal={!spaceId}
                      reload={data.reload}
                    />
                  ))}
                </ul>
              </>
            )}
            {connecting && hasConfiguredProvider && (
              <ConnectChannelDialog
                account={account}
                providers={providers}
                {...(spaceId ? { spaceId } : {})}
                {...(projectId ? { projectId } : {})}
                existingIds={channels.map((ch) => ch.id)}
                reload={data.reload}
                close={() => setConnecting(false)}
              />
            )}
          </div>
        );
      }}
    </Result>
  );
}

export function NotificationChannels({
  account,
  spaceId,
  projectId,
}: {
  account: string;
  spaceId?: string;
  projectId?: string;
}) {
  const { tr: t } = useTr();
  const [open, setOpen] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [meta, setMeta] = useState<{
    hasConfiguredProvider: boolean;
    hasChannels: boolean;
  }>({ hasConfiguredProvider: false, hasChannels: false });

  if (spaceId) {
    return (
      <Disclosure
        open={open}
        onToggle={(e) => setOpen(e.currentTarget.open)}
        icon="bell"
        label={t("Внешние каналы", "External channels")}
      >
        {open && (
          <ChannelsContent
            account={account}
            spaceId={spaceId}
            {...(projectId ? { projectId } : {})}
            connecting={connecting}
            setConnecting={setConnecting}
          />
        )}
      </Disclosure>
    );
  }
  return (
    <section aria-labelledby="channels-heading">
      <div className="profile-section-head">
        <h2 id="channels-heading">
          <Icon name="bell" />
          {t("Внешние каналы", "External channels")}
        </h2>
        {meta.hasConfiguredProvider && meta.hasChannels && (
          <Button variant="secondary" onClick={() => setConnecting(true)}>
            <Icon name="plus" size={14} />
            {t("Подключить", "Connect")}
          </Button>
        )}
      </div>
      <ChannelsContent
        account={account}
        connecting={connecting}
        setConnecting={setConnecting}
        onMetaChange={setMeta}
      />
    </section>
  );
}
