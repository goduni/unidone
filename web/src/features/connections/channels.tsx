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
  createChannelLink,
  deleteChannel,
  listChannelProviders,
  listChannels,
  testChannel,
  updateChannel,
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

function TelegramLinkDialog({
  account,
  spaceId,
  projectId,
  existingIds,
  reload,
  close,
}: {
  account: string;
  spaceId?: string;
  projectId?: string;
  existingIds: readonly string[];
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

  return (
    <Dialog
      title={t("Подключить Telegram", "Connect Telegram")}
      close={() => {
        if (!busy) close();
      }}
    >
      {linked ? (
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
      ) : !link ? (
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
            <Button variant="quiet" disabled={busy} onClick={close}>
              {t("Отмена", "Cancel")}
            </Button>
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
      ) : (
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
            {copyError && (
              <small className="channel-error-text">{copyError}</small>
            )}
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
  const { locale, tr: t } = useTr();
  const [label, setLabel] = useState(channel.label);
  const [enabled, setEnabled] = useState(channel.enabled);
  const [events, setEvents] = useState<string[]>(channel.events);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState("");

  const availableCategories = isPersonal
    ? (["tasks", "comments", "deadlines", "team", "reminders"] as const)
    : (["tasks", "comments", "deadlines", "team"] as const);

  const trimmedLabel = label.trim();
  const eventsChanged =
    events.length !== channel.events.length ||
    events.some((item) => !channel.events.includes(item));
  const hasChanges =
    trimmedLabel !== channel.label ||
    enabled !== channel.enabled ||
    eventsChanged;

  function toggleCategory(cat: string) {
    setError("");
    setEvents((prev) =>
      prev.includes(cat) ? prev.filter((item) => item !== cat) : [...prev, cat],
    );
  }

  async function save() {
    if (!trimmedLabel || saving || deleting) return;
    if (!hasChanges) {
      close();
      return;
    }
    setSaving(true);
    setError("");
    try {
      await updateChannel(account, channel.id, {
        label: trimmedLabel,
        enabled,
        events,
      });
      reload();
      close();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setSaving(false);
    }
  }

  async function remove() {
    if (saving || deleting) return;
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
        if (!saving && !deleting) close();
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
            disabled={saving || deleting}
            onChange={(e) => {
              setLabel(e.target.value);
              setError("");
            }}
          />
        </label>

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
              disabled={saving || deleting}
              onClick={() => {
                setEvents([]);
                setError("");
              }}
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
                  disabled={saving || deleting}
                  onClick={() => toggleCategory(cat)}
                >
                  {active && <Icon name="check" size={12} />}
                  {eventCategoryLabels[locale][cat]}
                </button>
              );
            })}
          </div>
        </div>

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
            disabled={saving || deleting}
            onClick={() => setEnabled((prev) => !prev)}
          >
            <span className="channel-switch-thumb" aria-hidden="true" />
          </button>
        </div>

        {error && <Feedback kind="error">{error}</Feedback>}

        <div className="channel-dialog-footer">
          {confirmDelete ? (
            <div className="channel-delete-confirm">
              <Button
                variant="danger"
                disabled={saving || deleting}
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
              disabled={saving || deleting}
              onClick={() => setConfirmDelete(true)}
            >
              <Icon name="trash" size={14} />
              {t("Удалить", "Delete")}
            </Button>
          )}
          <Button
            type="submit"
            variant="primary"
            disabled={saving || deleting || !trimmedLabel}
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

  return (
    <li className="channel-card" data-enabled={channel.enabled}>
      <div className="channel-card-top">
        <div className="channel-provider-badge" data-health={health}>
          <Icon name="telegram" size={16} />
          <span className="channel-status-dot" aria-hidden="true" />
        </div>
        <div className="channel-card-info">
          <div className="channel-card-title">
            <b>{channel.label}</b>
            {channel.chat_type && (
              <span className="channel-kind-pill">
                {chatTypeLabels[locale][channel.chat_type] ?? channel.chat_type}
              </span>
            )}
            {!channel.enabled && (
              <span className="channel-kind-pill" data-muted="true">
                {t("Пауза", "Paused")}
              </span>
            )}
          </div>
          <small className="channel-card-meta">
            {channel.chat_username && <span>@{channel.chat_username}</span>}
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
    configured: boolean;
    hasChannels: boolean;
    botUsername: string | null;
  }) => void;
}) {
  const { tr: t } = useTr();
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
  const telegram = ready?.providers.find((p) => p.kind === "telegram");
  const configured = Boolean(telegram?.configured);
  const hasChannels = Boolean(ready && ready.channels.length > 0);
  const botUsername = telegram?.bot_username ?? null;

  useEffect(() => {
    if (!ready || !onMetaChange) return;
    onMetaChange({ configured, hasChannels, botUsername });
  }, [ready, configured, hasChannels, botUsername, onMetaChange]);

  return (
    <Result data={data}>
      {({ channels }) => (
        <div className="channels-content">
          {!configured ? (
            <div className="channel-setup-note">
              <span className="channel-provider-badge" data-health="paused">
                <Icon name="telegram" size={16} />
              </span>
              <div>
                <b>
                  {t(
                    "Telegram не настроен на сервере",
                    "Telegram is not configured on the server",
                  )}
                </b>
                <small>
                  {t(
                    "Чтобы включить уведомления в Telegram, администратор должен указать переменную ",
                    "To enable Telegram notifications, an administrator must set the ",
                  )}
                  <code>TELEGRAM_BOT_TOKEN</code>
                  {t(".", " variable.")}
                </small>
              </div>
            </div>
          ) : channels.length === 0 ? (
            <div className="channel-empty-card">
              <span className="channel-provider-badge" data-health="idle">
                <Icon name="telegram" size={18} />
              </span>
              <div className="channel-empty-copy">
                <b>Telegram</b>
                <small>
                  {spaceId
                    ? t(
                        "Подключите группу, тему форума или канал для уведомлений команды",
                        "Connect a group, forum topic, or channel for team notifications",
                      )
                    : t(
                        "Получайте личные входящие, сроки и напоминания прямо в Telegram",
                        "Receive your personal inbox, deadlines, and reminders in Telegram",
                      )}
                  {botUsername ? ` · @${botUsername}` : ""}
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
                  <small>
                    {botUsername
                      ? t("Бот @{bot}", "Bot @{bot}", { bot: botUsername })
                      : t("Telegram-бот", "Telegram bot")}
                  </small>
                  <Button
                    variant="secondary"
                    onClick={() => setConnecting(true)}
                  >
                    <Icon name="plus" size={14} />
                    {t("Подключить чат", "Connect chat")}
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
          {connecting && configured && (
            <TelegramLinkDialog
              account={account}
              {...(spaceId ? { spaceId } : {})}
              {...(projectId ? { projectId } : {})}
              existingIds={channels.map((ch) => ch.id)}
              reload={data.reload}
              close={() => setConnecting(false)}
            />
          )}
        </div>
      )}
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
    configured: boolean;
    hasChannels: boolean;
    botUsername: string | null;
  }>({ configured: false, hasChannels: false, botUsername: null });

  if (spaceId) {
    return (
      <Disclosure
        open={open}
        onToggle={(e) => setOpen(e.currentTarget.open)}
        icon="telegram"
        label={t("Уведомления в Telegram", "Telegram notifications")}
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
          <Icon name="telegram" />
          {t("Внешние каналы", "External channels")}
        </h2>
        {meta.configured && meta.hasChannels && (
          <Button variant="secondary" onClick={() => setConnecting(true)}>
            <Icon name="plus" size={14} />
            {t("Подключить", "Connect")}
          </Button>
        )}
      </div>
      {meta.hasChannels && (
        <p className="profile-section-note">
          {t("Уведомления в Telegram", "Telegram notifications")}
          {meta.botUsername ? ` · @${meta.botUsername}` : ""}
        </p>
      )}
      <ChannelsContent
        account={account}
        connecting={connecting}
        setConnecting={setConnecting}
        onMetaChange={setMeta}
      />
    </section>
  );
}
