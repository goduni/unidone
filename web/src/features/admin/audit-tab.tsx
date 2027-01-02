import { fileSize } from "../../shared/file-size";
import { useTr } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import { Avatar, Feedback, Icon } from "../../shared/ui";
import { fetchAuditLog, type AuditLogEntry } from "./api";
import { formatAdminDateTime } from "./format";
import { registrationModeLabel } from "./overview-tab";

function actionLabel(
  action: string,
  tr: ReturnType<typeof useTr>["tr"],
): { text: string; tone: "accent" | "good" | "danger" | "muted" } {
  switch (action) {
    case "user.created":
      return { text: tr("Создан аккаунт", "Created account"), tone: "good" };
    case "user.deactivated":
      return {
        text: tr("Деактивирован аккаунт", "Deactivated account"),
        tone: "danger",
      };
    case "user.reactivated":
      return {
        text: tr("Восстановлен аккаунт", "Reactivated account"),
        tone: "good",
      };
    case "user.promoted":
      return {
        text: tr("Выданы права админа", "Granted server admin"),
        tone: "accent",
      };
    case "user.demoted":
      return {
        text: tr("Сняты права админа", "Removed server admin"),
        tone: "danger",
      };
    case "user.quota_updated":
      return {
        text: tr("Изменена квота S3", "Updated S3 quota"),
        tone: "accent",
      };
    case "user.sessions_revoked":
      return {
        text: tr("Завершены сессии", "Revoked sessions"),
        tone: "muted",
      };
    case "user.tokens_revoked":
      return {
        text: tr("Отозваны токены и MCP", "Revoked tokens & MCP"),
        tone: "danger",
      };
    case "user.password_reset_issued":
      return {
        text: tr("Выдана ссылка сброса пароля", "Issued password reset"),
        tone: "accent",
      };
    case "settings.registration_mode":
      return {
        text: tr("Изменён режим регистрации", "Updated registration mode"),
        tone: "accent",
      };
    case "settings.storage_limits":
      return {
        text: tr("Обновлены лимиты S3", "Updated S3 limits"),
        tone: "accent",
      };
    case "settings.banner_updated":
      return {
        text: tr("Обновлён системный баннер", "Updated server banner"),
        tone: "muted",
      };
    case "storage.cleanup_triggered":
      return {
        text: tr("Запущена очистка S3", "Triggered S3 cleanup"),
        tone: "good",
      };
    case "smtp.test_sent":
      return {
        text: tr("Проверка SMTP-почты", "SMTP test email"),
        tone: "accent",
      };
    default:
      return { text: action, tone: "muted" };
  }
}

function detailSummary(
  entry: AuditLogEntry,
  tr: ReturnType<typeof useTr>["tr"],
): string {
  const details = entry.details;
  if (entry.action === "settings.registration_mode") {
    const mode = details["registration_mode"];
    if (mode === "open" || mode === "invite" || mode === "closed") {
      return registrationModeLabel(mode, tr);
    }
    return tr("сброс к .env", "reset to .env");
  }
  if (entry.action === "settings.storage_limits") {
    const parts: string[] = [];
    const mib = details["upload_limit_mib"];
    if (typeof mib === "number")
      parts.push(tr("файл ≤ {mib} МБ", "file ≤ {mib} MiB", { mib }));
    const quota = details["default_user_quota_bytes"];
    if (typeof quota === "number")
      parts.push(tr("квота {size}", "quota {size}", { size: fileSize(quota) }));
    else parts.push(tr("квота без лимита", "quota unlimited"));
    return parts.join(" · ");
  }
  if (entry.action === "user.quota_updated") {
    if (details["storage_quota_unlimited"] === true) {
      return tr("без лимита", "unlimited");
    }
    const bytes = details["storage_quota_bytes"];
    if (typeof bytes === "number") return fileSize(bytes);
    return tr("по умолчанию сервера", "server default");
  }
  if (entry.action === "user.sessions_revoked") {
    const count = details["revoked_sessions"];
    if (typeof count === "number") {
      return tr("сессий: {count}", "sessions: {count}", { count });
    }
  }
  if (entry.action === "smtp.test_sent") {
    const recipient = details["to"];
    const ok = details["ok"];
    if (typeof recipient === "string") {
      return ok === true
        ? tr("{to} · доставлено", "{to} · delivered", { to: recipient })
        : tr("{to} · ошибка", "{to} · failed", { to: recipient });
    }
  }
  if (entry.action === "user.tokens_revoked") {
    const apiCount =
      typeof details["revoked_api_tokens"] === "number"
        ? details["revoked_api_tokens"]
        : 0;
    const oauthCount =
      typeof details["revoked_oauth_grants"] === "number"
        ? details["revoked_oauth_grants"]
        : 0;
    return tr("API: {api} · MCP: {oauth}", "API: {api} · MCP: {oauth}", {
      api: apiCount,
      oauth: oauthCount,
    });
  }
  if (entry.action === "storage.cleanup_triggered") {
    const processed =
      typeof details["processed"] === "number" ? details["processed"] : 0;
    const remaining =
      typeof details["remaining"] === "number" ? details["remaining"] : 0;
    return tr(
      "обработано: {processed} · осталось: {remaining}",
      "processed: {processed} · remaining: {remaining}",
      { processed, remaining },
    );
  }
  if (entry.action === "settings.banner_updated") {
    return details["active"] === true
      ? tr("опубликован", "published")
      : tr("снят", "cleared");
  }
  return "";
}

export function AuditTab({ refreshTick }: { refreshTick: number }) {
  const { locale, tr } = useTr();
  const data = useRead(
    "admin:audit",
    (signal) => fetchAuditLog(80, signal),
    true,
    refreshTick,
  );

  return (
    <div className="admin-audit">
      <Result data={data}>
        {(page) =>
          page.entries.length === 0 ? (
            <Feedback kind="empty">
              {tr(
                "Записей в журнале пока нет. Здесь появятся все действия администраторов сервера.",
                "No audit entries yet. All server administrator actions will appear here.",
              )}
            </Feedback>
          ) : (
            <section className="admin-panel">
              <div className="admin-panel-head">
                <div>
                  <h2>{tr("Журнал действий", "Audit log")}</h2>
                  <p className="admin-panel-desc">
                    {tr(
                      "Последние изменения прав, аккаунтов, квот S3 и настроек сервера.",
                      "Recent changes to accounts, admin roles, S3 quotas, and server settings.",
                    )}
                  </p>
                </div>
                <span className="admin-panel-meta">{page.entries.length}</span>
              </div>

              <ul className="admin-audit-list">
                {page.entries.map((entry) => {
                  const meta = actionLabel(entry.action, tr);
                  const detail = detailSummary(entry, tr);
                  const actorName = entry.actor_name ?? tr("Система", "System");
                  return (
                    <li key={entry.id} className="admin-audit-row">
                      <div className="admin-audit-actor">
                        <Avatar name={actorName} src={entry.actor_avatar_url} />
                        <div className="admin-audit-body">
                          <div className="admin-audit-line">
                            <strong>{actorName}</strong>
                            {entry.actor_login && (
                              <span className="admin-muted-note">
                                @{entry.actor_login}
                              </span>
                            )}
                            <span className="admin-pill" data-tone={meta.tone}>
                              {meta.text}
                            </span>
                            {entry.target_login && (
                              <span className="admin-audit-target">
                                <Icon name="arrow" size={12} />
                                {entry.target_name ?? entry.target_login} (@
                                {entry.target_login})
                              </span>
                            )}
                          </div>
                          {detail && (
                            <span className="admin-audit-detail">{detail}</span>
                          )}
                        </div>
                      </div>
                      <time
                        className="admin-audit-time"
                        dateTime={entry.created_at}
                      >
                        {formatAdminDateTime(entry.created_at, locale)}
                      </time>
                    </li>
                  );
                })}
              </ul>
            </section>
          )
        }
      </Result>
    </div>
  );
}
