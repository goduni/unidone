import { fileSize } from "../../shared/file-size";
import { useTr } from "../../shared/i18n";
import { Avatar, Feedback, Icon } from "../../shared/ui";
import type { InstanceOverview, RegistrationMode } from "./api";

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

export function OverviewTab({ overview }: { overview: InstanceOverview }) {
  const { locale, tr } = useTr();
  const { users, workspace, storage, runtime } = overview;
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
            data-tone={pendingTotal > 0 ? "warm" : "good"}
          >
            {pendingTotal === 0 ? tr("Чисто", "Clear") : pendingTotal}
            {storage.pending_upload_bytes > 0 && (
              <span className="admin-pulse-unit">
                {fileSize(storage.pending_upload_bytes)}
              </span>
            )}
          </strong>
          <span className="admin-pulse-sub">
            {tr(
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

      <div className="admin-split">
        <section className="admin-panel">
          <div className="admin-panel-head">
            <h2>{tr("Хранилище S3", "S3 storage")}</h2>
            <span className="admin-panel-meta">
              {pluralCount(
                storage.total_files,
                ["файл", "файла", "файлов"],
                ["file", "files"],
                locale,
              )}{" "}
              · {fileSize(storage.total_bytes)}
            </span>
          </div>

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
                const ratio =
                  consumer.total_bytes > 0
                    ? Math.max(
                        4,
                        Math.round(
                          (consumer.total_bytes / maxConsumerBytes) * 100,
                        ),
                      )
                    : 0;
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
                        <b>{fileSize(consumer.total_bytes)}</b>
                      </div>
                      <div className="admin-consumer-track" aria-hidden="true">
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
            <h2>{tr("Состояние сервера", "Server runtime")}</h2>
            <span className="admin-panel-meta">v{runtime.version}</span>
          </div>

          <dl className="admin-runtime-list">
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
                  {runtime.registration_mode_overridden && (
                    <span className="admin-pill" data-tone="accent">
                      {tr("из БД", "override")}
                    </span>
                  )}
                </span>
                <a className="admin-inline-link" href="/admin/access">
                  {tr("Изменить", "Change")}
                  <Icon name="arrow" size={13} />
                </a>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Лимит загрузки файла", "Max upload size")}</dt>
              <dd>
                <b>
                  {runtime.upload_limit_mib} {tr("МБ", "MiB")}
                </b>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Telegram-бот", "Telegram bot")}</dt>
              <dd>
                <span className="admin-runtime-value">
                  <span
                    className="admin-status-dot"
                    data-tone={runtime.telegram_configured ? "good" : "muted"}
                  />
                  {runtime.telegram_configured
                    ? tr("Подключён", "Configured")
                    : tr("Не задан", "Not configured")}
                </span>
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
                    ? tr("Ключ активен", "Key ready")
                    : tr(
                        "Создастся при подписке",
                        "Created on first subscribe",
                      )}
                </span>
              </dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Архивные проекты", "Archived projects")}</dt>
              <dd>{workspace.archived_projects}</dd>
            </div>

            <div className="admin-runtime-row">
              <dt>{tr("Всего аккаунтов", "Total accounts")}</dt>
              <dd>{users.total}</dd>
            </div>
          </dl>
        </section>
      </div>
    </div>
  );
}
