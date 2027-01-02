import { useState } from "react";
import { fileSize } from "../../shared/file-size";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Avatar, Button, Dialog, Feedback, Icon } from "../../shared/ui";
import {
  sendAdminTestEmail,
  triggerStorageCleanup,
  type InstanceOverview,
  type RegistrationMode,
} from "./api";
import { formatAdminDateTime } from "./format";

export function pluralCount(
  count: number,
  ru: readonly [string, string, string],
  en: readonly [string, string],
  locale: "ru" | "en",
) {
  if (locale === "en")
    return count === 1 ? `${count} ${en[0]}` : `${count} ${en[1]}`;
  const mod100 = Math.abs(count) % 100;
  const mod10 = mod100 % 10;
  const form =
    mod100 >= 11 && mod100 <= 19
      ? ru[2]
      : mod10 === 1
        ? ru[0]
        : mod10 >= 2 && mod10 <= 4
          ? ru[1]
          : ru[2];
  return `${count} ${form}`;
}

export function registrationModeLabel(
  mode: RegistrationMode,
  tr: ReturnType<typeof useTr>["tr"],
) {
  if (mode === "open") return tr("Открытая", "Open");
  if (mode === "invite") return tr("По приглашениям", "Invite-only");
  return tr("Закрытая", "Closed");
}

function formatUptime(
  seconds: number,
  tr: ReturnType<typeof useTr>["tr"],
): string {
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days > 0) {
    return tr("{days}д {hours}ч", "{days}d {hours}h", { days, hours });
  }
  if (hours > 0) {
    return tr("{hours}ч {minutes}м", "{hours}h {minutes}m", { hours, minutes });
  }
  return tr("{minutes}м", "{minutes}m", { minutes: Math.max(1, minutes) });
}

export function OverviewTab({
  accountId,
  overview,
  onReload,
}: {
  accountId: string;
  overview: InstanceOverview;
  onReload: () => void;
}) {
  const { locale, tr } = useTr();
  const [cleaning, setCleaning] = useState(false);
  const [cleanupNotice, setCleanupNotice] = useState("");
  const [cleanupError, setCleanupError] = useState("");
  const [smtpDialogOpen, setSmtpDialogOpen] = useState(false);
  const [smtpRecipient, setSmtpRecipient] = useState("");
  const [smtpBusy, setSmtpBusy] = useState(false);
  const [smtpNotice, setSmtpNotice] = useState("");
  const [smtpError, setSmtpError] = useState("");
  const { users, workspace, activity, health, storage, runtime } = overview;
  const pendingTotal = storage.pending_uploads + storage.pending_cleanup;
  const maxConsumerBytes = Math.max(
    1,
    ...storage.top_users.map((entry) => entry.total_bytes),
  );
  const taskShare =
    storage.total_bytes > 0
      ? Math.round((storage.task_attachment_bytes / storage.total_bytes) * 100)
      : 0;
  const commentShare = storage.total_bytes > 0 ? 100 - taskShare : 0;
  const maxDailyTasks = Math.max(
    1,
    ...activity.daily.map((day) => day.tasks_created),
  );
  const maxDailySignups = Math.max(
    1,
    ...activity.daily.map((day) => day.signups),
  );

  async function runCleanup() {
    if (cleaning) return;
    setCleaning(true);
    setCleanupError("");
    setCleanupNotice("");
    try {
      const report = await triggerStorageCleanup(accountId);
      setCleanupNotice(
        tr(
          "Очистка завершена: обработано {processed}, в очереди осталось {remaining}.",
          "Cleanup complete: processed {processed}, remaining {remaining}.",
          { processed: report.processed, remaining: report.remaining },
        ),
      );
      onReload();
    } catch (cause) {
      setCleanupError(problem(cause));
    } finally {
      setCleaning(false);
    }
  }

  async function submitSmtpTest() {
    const trimmed = smtpRecipient.trim();
    if (!trimmed || smtpBusy) return;
    setSmtpBusy(true);
    setSmtpError("");
    setSmtpNotice("");
    try {
      const outcome = await sendAdminTestEmail(accountId, trimmed);
      if (outcome.ok) {
        setSmtpNotice(
          tr(
            "Тестовое письмо отправлено на {to}.",
            "Test email sent to {to}.",
            {
              to: trimmed,
            },
          ),
        );
      } else {
        setSmtpError(
          outcome.error ??
            tr(
              "Не удалось отправить тестовое письмо.",
              "Failed to send test email.",
            ),
        );
      }
    } catch (cause) {
      setSmtpError(problem(cause));
    } finally {
      setSmtpBusy(false);
    }
  }

  return (
    <div className="admin-overview">
      <section
        className="admin-pulse"
        aria-label={tr("Ключевые показатели сервера", "Server metrics")}
      >
        <div className="admin-pulse-cell">
          <span className="admin-pulse-label">
            {tr("Пользователи", "Users")}
          </span>
          <strong className="admin-pulse-value">{users.active}</strong>
          <span className="admin-pulse-sub">
            {tr(
              "{admins} адм. · {bots} ИИ · {deactivated} откл.",
              "{admins} admins · {bots} AI · {deactivated} deactivated",
              {
                admins: users.admins,
                bots: users.bots,
                deactivated: users.deactivated,
              },
            )}
          </span>
        </div>

        <div className="admin-pulse-cell">
          <span className="admin-pulse-label">
            {tr("Пространства и задачи", "Spaces & tasks")}
          </span>
          <strong className="admin-pulse-value">{workspace.tasks}</strong>
          <span className="admin-pulse-sub">
            {tr(
              "{spaces} простр. · {projects} прое. · {done} закрыто",
              "{spaces} spaces · {projects} projects · {done} done",
              {
                spaces: workspace.spaces,
                projects: workspace.projects,
                done: workspace.completed_tasks,
              },
            )}
          </span>
        </div>

        <div className="admin-pulse-cell">
          <span className="admin-pulse-label">
            {tr("Файлы в S3", "Files in S3")}
          </span>
          <strong className="admin-pulse-value">
            {storage.total_files}
            <span className="admin-pulse-unit">
              {fileSize(storage.total_bytes)}
            </span>
          </strong>
          <span className="admin-pulse-sub">
            {tr(
              "{attachments} влож. · {avatars} аватаров",
              "{attachments} attachments · {avatars} avatars",
              {
                attachments:
                  storage.task_attachment_files +
                  storage.comment_attachment_files,
                avatars: storage.avatar_files,
              },
            )}
          </span>
        </div>

        <div className="admin-pulse-cell">
          <span className="admin-pulse-label">
            {tr("Очереди S3", "S3 queues")}
          </span>
          <strong
            className="admin-pulse-value"
            data-tone={
              storage.stale_cleanup > 0
                ? "danger"
                : pendingTotal > 0
                  ? "warm"
                  : "good"
            }
          >
            {pendingTotal === 0 ? tr("Чисто", "Clear") : pendingTotal}
            {storage.pending_upload_bytes > 0 && (
              <span className="admin-pulse-unit">
                {fileSize(storage.pending_upload_bytes)}
              </span>
            )}
          </strong>
          <span className="admin-pulse-sub">
            {storage.stale_cleanup > 0
              ? tr(
                  "{stale} зависших · {uploads} загрузок",
                  "{stale} stale · {uploads} uploading",
                  {
                    stale: storage.stale_cleanup,
                    uploads: storage.pending_uploads,
                  },
                )
              : tr(
                  "{uploads} загрузок · {cleanup} на удаление",
                  "{uploads} uploading · {cleanup} pending delete",
                  {
                    uploads: storage.pending_uploads,
                    cleanup: storage.pending_cleanup,
                  },
                )}
          </span>
        </div>
      </section>

      <section className="admin-panel">
        <div className="admin-panel-head">
          <div>
            <h2>{tr("Пульс активности (14 дней)", "Activity pulse (14d)")}</h2>
            <p className="admin-panel-desc">
              {tr(
                "Активные пользователи и динамика новых регистраций и задач по дням (UTC).",
                "Active users alongside daily sign-ups and newly created tasks (UTC).",
              )}
            </p>
          </div>
          <div className="admin-activity-windows">
            <span className="admin-window-chip">
              <span>DAU</span>
              <b>{activity.dau}</b>
            </span>
            <span className="admin-window-chip">
              <span>WAU</span>
              <b>{activity.wau}</b>
            </span>
            <span className="admin-window-chip">
              <span>MAU</span>
              <b>{activity.mau}</b>
            </span>
          </div>
        </div>

        <ol
          className="admin-spark-grid"
          aria-label={tr(
            "График регистраций и задач за 14 дней",
            "14-day sign-ups and tasks chart",
          )}
        >
          {activity.daily.map((day) => {
            const taskPct =
              day.tasks_created > 0
                ? Math.max(
                    10,
                    Math.round((day.tasks_created / maxDailyTasks) * 100),
                  )
                : 0;
            const signupPct =
              day.signups > 0
                ? Math.max(
                    14,
                    Math.round((day.signups / maxDailySignups) * 100),
                  )
                : 0;
            const label = tr(
              "{date}: {tasks} задач, {signups} регистраций",
              "{date}: {tasks} tasks, {signups} sign-ups",
              {
                date: day.date,
                tasks: day.tasks_created,
                signups: day.signups,
              },
            );
            return (
              <li key={day.date} className="admin-spark-col" title={label}>
                <div className="admin-spark-bars">
                  <span
                    className="admin-spark-bar-tasks"
                    style={{ height: `${taskPct}%` }}
                  />
                  <span
                    className="admin-spark-bar-signups"
                    style={{ height: `${signupPct}%` }}
                  />
                </div>
                <span className="admin-spark-day">{day.date.slice(8)}</span>
              </li>
            );
          })}
        </ol>

        <div className="admin-spark-legend">
          <span>
            <span className="admin-legend-dot" data-kind="tasks" />
            {tr("Создано задач", "Tasks created")}
          </span>
          <span>
            <span className="admin-legend-dot" data-kind="signups" />
            {tr("Новые регистрации", "New sign-ups")}
          </span>
        </div>
      </section>

      <div className="admin-split">
        <section className="admin-panel">
          <div className="admin-panel-head">
            <div>
              <h2>{tr("Хранилище S3", "S3 storage")}</h2>
              <p className="admin-panel-desc">
                {pluralCount(
                  storage.total_files,
                  ["файл", "файла", "файлов"],
                  ["file", "files"],
                  locale,
                )}{" "}
                · {fileSize(storage.total_bytes)}
              </p>
            </div>
            <Button
              variant="quiet"
              disabled={cleaning}
              aria-busy={cleaning || undefined}
              onClick={() => void runCleanup()}
            >
              <Icon name="refresh" size={14} />
              {tr("Очистить очередь", "Run cleanup")}
            </Button>
          </div>

          {cleanupError && <Feedback kind="error">{cleanupError}</Feedback>}
          {cleanupNotice && (
            <output className="admin-notice">
              <Icon name="check" size={14} />
              <span>{cleanupNotice}</span>
            </output>
          )}

          {storage.total_bytes > 0 && (
            <div className="admin-storage-bar" aria-hidden="true">
              {taskShare > 0 && (
                <span
                  className="admin-storage-seg-tasks"
                  style={{ width: `${taskShare}%` }}
                />
              )}
              {commentShare > 0 && (
                <span
                  className="admin-storage-seg-comments"
                  style={{ width: `${commentShare}%` }}
                />
              )}
            </div>
          )}

          <dl className="admin-breakdown">
            <div className="admin-breakdown-row">
              <dt>
                <span className="admin-legend-dot" data-kind="tasks" />
                {tr("Вложения задач", "Task attachments")}
              </dt>
              <dd>
                <span>
                  {pluralCount(
                    storage.task_attachment_files,
                    ["файл", "файла", "файлов"],
                    ["file", "files"],
                    locale,
                  )}
                </span>
                <b>{fileSize(storage.task_attachment_bytes)}</b>
              </dd>
            </div>
            <div className="admin-breakdown-row">
              <dt>
                <span className="admin-legend-dot" data-kind="comments" />
                {tr("Вложения комментариев", "Comment attachments")}
              </dt>
              <dd>
                <span>
                  {pluralCount(
                    storage.comment_attachment_files,
                    ["файл", "файла", "файлов"],
                    ["file", "files"],
                    locale,
                  )}
                </span>
                <b>{fileSize(storage.comment_attachment_bytes)}</b>
              </dd>
            </div>
            <div className="admin-breakdown-row">
              <dt>
                <span className="admin-legend-dot" data-kind="avatars" />
                {tr(
                  "Аватары (профили, пространства, проекты)",
                  "Avatars (profiles, spaces, projects)",
                )}
              </dt>
              <dd>
                <span>
                  {pluralCount(
                    storage.avatar_files,
                    ["файл", "файла", "файлов"],
                    ["file", "files"],
                    locale,
                  )}
                </span>
                <span className="admin-muted-note">
                  {tr("считаются по объектам", "object count")}
                </span>
              </dd>
            </div>
          </dl>

          <div className="admin-subhead">
            <h3>{tr("Крупнейшие загрузчики", "Top storage consumers")}</h3>
          </div>

          {storage.top_users.length === 0 ? (
            <Feedback kind="empty">
              {tr(
                "Файлы в S3 ещё не загружались.",
                "No files have been uploaded to S3 yet.",
              )}
            </Feedback>
          ) : (
            <ul className="admin-consumers">
              {storage.top_users.map((consumer) => {
                const denom =
                  consumer.effective_quota_bytes &&
                  consumer.effective_quota_bytes > 0
                    ? consumer.effective_quota_bytes
                    : maxConsumerBytes;
                const ratio =
                  consumer.total_bytes > 0
                    ? Math.min(
                        100,
                        Math.max(
                          4,
                          Math.round((consumer.total_bytes / denom) * 100),
                        ),
                      )
                    : 0;
                const nearQuota =
                  consumer.effective_quota_bytes !== null &&
                  consumer.effective_quota_bytes > 0 &&
                  consumer.total_bytes / consumer.effective_quota_bytes >= 0.85;
                return (
                  <li key={consumer.user_id} className="admin-consumer-row">
                    <div className="admin-consumer-id">
                      <Avatar name={consumer.name} src={consumer.avatar_url} />
                      <div className="admin-consumer-names">
                        <span className="admin-consumer-title">
                          {consumer.name}
                          {consumer.is_bot && (
                            <span className="bot-badge">AI</span>
                          )}
                          {!consumer.is_active && (
                            <span className="admin-pill" data-tone="muted">
                              {tr("Откл.", "Deactivated")}
                            </span>
                          )}
                        </span>
                        <span className="admin-consumer-login">
                          @{consumer.login}
                        </span>
                      </div>
                    </div>
                    <div className="admin-consumer-usage">
                      <div className="admin-consumer-numbers">
                        <span>
                          {pluralCount(
                            consumer.file_count,
                            ["файл", "файла", "файлов"],
                            ["file", "files"],
                            locale,
                          )}
                        </span>
                        <b>
                          {fileSize(consumer.total_bytes)}
                          {consumer.effective_quota_bytes !== null && (
                            <span className="admin-muted-note">
                              {" "}
                              / {fileSize(consumer.effective_quota_bytes)}
                            </span>
                          )}
                        </b>
                      </div>
                      <div
                        className="admin-consumer-track"
                        data-warn={nearQuota || undefined}
                        aria-hidden="true"
                      >
                        <span style={{ width: `${ratio}%` }} />
                      </div>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}

          <p className="admin-privacy-note">
            <Icon name="shield" size={14} />
            <span>
              {tr(
                "Отображаются только метаданные и агрегаты. Содержимое чужих пространств, задач и комментариев администратору недоступно.",
                "Only metadata and aggregate counts are shown. Private spaces, tasks, and comments remain inaccessible to server administrators.",
              )}
            </span>
          </p>
        </section>

        <section className="admin-panel">
          <div className="admin-panel-head">
            <h2>{tr("Здоровье сервера", "Server health")}</h2>
            <span className="admin-panel-meta">
              v{runtime.version} · {formatUptime(health.uptime_seconds, tr)}
            </span>
          </div>

          <dl className="admin-runtime-list">
            <div className="admin-runtime-row">
              <dt>{tr("База PostgreSQL", "PostgreSQL size")}</dt>
              <dd>
                <b>{fileSize(health.database_bytes)}</b>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Режим регистрации", "Registration mode")}</dt>
              <dd>
                <span className="admin-runtime-value">
                  <span
                    className="admin-status-dot"
                    data-tone={
                      runtime.effective_registration_mode === "open"
                        ? "good"
                        : runtime.effective_registration_mode === "invite"
                          ? "accent"
                          : "muted"
                    }
                  />
                  {registrationModeLabel(
                    runtime.effective_registration_mode,
                    tr,
                  )}
                </span>
                <a className="admin-inline-link" href="/admin/access">
                  {tr("Изменить", "Change")}
                  <Icon name="arrow" size={13} />
                </a>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Лимит файла / квота S3", "File limit / S3 quota")}</dt>
              <dd>
                <b>
                  {runtime.upload_limit_mib} {tr("МБ", "MiB")}
                </b>
                <span className="admin-muted-note">
                  /{" "}
                  {runtime.default_user_quota_bytes !== null
                    ? fileSize(runtime.default_user_quota_bytes)
                    : tr("без квоты", "unlimited")}
                </span>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Telegram-бот и каналы", "Telegram bot & channels")}</dt>
              <dd>
                <span className="admin-runtime-value">
                  <span
                    className="admin-status-dot"
                    data-tone={
                      health.channels_with_errors > 0 ||
                      health.failed_deliveries > 0
                        ? "danger"
                        : runtime.telegram_configured
                          ? "good"
                          : "muted"
                    }
                  />
                  {runtime.telegram_configured
                    ? tr("{count} кан.", "{count} ch.", {
                        count: health.telegram_channels,
                      })
                    : tr("Не задан", "Not configured")}
                </span>
                {runtime.telegram_configured &&
                  health.telegram_last_sync_at && (
                    <span className="admin-muted-note">
                      {tr("синк {time}", "sync {time}", {
                        time: formatAdminDateTime(
                          health.telegram_last_sync_at,
                          locale,
                        ),
                      })}
                    </span>
                  )}
                {(health.pending_deliveries > 0 ||
                  health.channels_with_errors > 0) && (
                  <span
                    className="admin-pill"
                    data-tone={
                      health.channels_with_errors > 0 ||
                      health.failed_deliveries > 0
                        ? "danger"
                        : "muted"
                    }
                  >
                    {health.channels_with_errors > 0
                      ? tr("ошибок: {n}", "{n} errors", {
                          n: health.channels_with_errors,
                        })
                      : tr("в очереди: {n}", "{n} queued", {
                          n: health.pending_deliveries,
                        })}
                  </span>
                )}
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("SMTP / Email", "SMTP / Email")}</dt>
              <dd>
                <span className="admin-runtime-value">
                  <span
                    className="admin-status-dot"
                    data-tone={health.smtp_configured ? "good" : "muted"}
                  />
                  {health.smtp_configured
                    ? tr(
                        "Настроен · {count} кан.",
                        "Configured · {count} ch.",
                        {
                          count: health.email_channels,
                        },
                      )
                    : tr("Не задан", "Not configured")}
                </span>
                {health.smtp_configured && (
                  <button
                    type="button"
                    className="admin-inline-link"
                    onClick={() => {
                      setSmtpDialogOpen(true);
                      setSmtpError("");
                      setSmtpNotice("");
                    }}
                  >
                    {tr("Тест", "Send test")}
                    <Icon name="mail" size={13} />
                  </button>
                )}
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>Web Push (VAPID)</dt>
              <dd>
                <span className="admin-runtime-value">
                  <span
                    className="admin-status-dot"
                    data-tone={runtime.web_push_ready ? "good" : "muted"}
                  />
                  {runtime.web_push_ready
                    ? pluralCount(
                        health.push_devices,
                        ["устройство", "устройства", "устройств"],
                        ["device", "devices"],
                        locale,
                      )
                    : tr("Не активирован", "Inactive")}
                </span>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("API-токены и MCP", "API tokens & MCP")}</dt>
              <dd>
                <span>
                  {health.active_api_tokens} API · {health.active_oauth_grants}{" "}
                  MCP
                </span>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Архивные проекты", "Archived projects")}</dt>
              <dd>{workspace.archived_projects}</dd>
            </div>
          </dl>

          {health.last_channel_error && (
            <p className="admin-health-error">
              <Icon name="alert" size={14} />
              <span>
                {tr("Последняя ошибка канала: ", "Last channel error: ")}
                {health.last_channel_error}
              </span>
            </p>
          )}
        </section>
      </div>

      {smtpDialogOpen && (
        <Dialog
          title={tr("Тестовое письмо SMTP", "SMTP test email")}
          close={() => {
            if (!smtpBusy) setSmtpDialogOpen(false);
          }}
        >
          <form
            className="channel-settings-form"
            onSubmit={(e) => {
              e.preventDefault();
              void submitSmtpTest();
            }}
          >
            <label className="channel-field">
              <span>{tr("Email получателя", "Recipient email")}</span>
              <input
                type="email"
                required
                placeholder="admin@example.org"
                value={smtpRecipient}
                disabled={smtpBusy}
                onChange={(e) => {
                  setSmtpRecipient(e.target.value);
                  setSmtpError("");
                  setSmtpNotice("");
                }}
              />
            </label>
            {smtpError && <Feedback kind="error">{smtpError}</Feedback>}
            {smtpNotice && (
              <output className="admin-notice">
                <Icon name="check" size={14} />
                <span>{smtpNotice}</span>
              </output>
            )}
            <div className="channel-dialog-footer">
              <Button
                variant="quiet"
                disabled={smtpBusy}
                onClick={() => setSmtpDialogOpen(false)}
              >
                {tr("Закрыть", "Close")}
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={smtpBusy || !smtpRecipient.trim()}
                aria-busy={smtpBusy}
              >
                {tr("Отправить тест", "Send test")}
              </Button>
            </div>
          </form>
        </Dialog>
      )}
    </div>
  );
}
