import { useId, useRef, useState } from "react";
import { hasPopover, useActionPopup } from "../../shared/action-popup";
import { fileSize } from "../../shared/file-size";
import { problem } from "../../shared/http";
import { intlLocale, useTr } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import {
  Avatar,
  Button,
  Dialog,
  Feedback,
  Icon,
  IconButton,
} from "../../shared/ui";
import {
  fetchUsers,
  issuePasswordReset,
  patchAdminUser,
  revokeUserSessions,
  type AdminUserRow,
  type IssuedPasswordReset,
  type UserFilter,
} from "./api";
import { pluralCount } from "./overview-tab";

function formatShortTimestamp(iso: string, locale: "ru" | "en") {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(intlLocale(locale), {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(date);
}

function formatDateTime(iso: string, locale: "ru" | "en") {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(intlLocale(locale), {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

type ConfirmAction =
  | { kind: "deactivate"; user: AdminUserRow }
  | { kind: "reactivate"; user: AdminUserRow }
  | { kind: "promote"; user: AdminUserRow }
  | { kind: "demote"; user: AdminUserRow };

type ResetDialogState = {
  user: AdminUserRow;
  issued: IssuedPasswordReset;
};

export function UsersTab({
  accountId,
  onStatsChanged,
}: {
  accountId: string;
  onStatsChanged: () => void;
}) {
  const { locale, tr } = useTr();
  const [filter, setFilter] = useState<UserFilter>("all");
  const [query, setQuery] = useState("");
  const [confirm, setConfirm] = useState<ConfirmAction | null>(null);
  const [resetDialog, setResetDialog] = useState<ResetDialogState | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [actionError, setActionError] = useState("");
  const [notice, setNotice] = useState("");
  const [copied, setCopied] = useState(false);

  const data = useRead(
    `admin:users:${filter}:${query.trim()}`,
    (signal) => fetchUsers(filter, query, signal),
    true,
  );

  async function runConfirm() {
    if (!confirm || actionBusy) return;
    setActionBusy(true);
    setActionError("");
    setNotice("");
    try {
      const changes =
        confirm.kind === "deactivate"
          ? { is_active: false }
          : confirm.kind === "reactivate"
            ? { is_active: true }
            : confirm.kind === "promote"
              ? { is_admin: true }
              : { is_admin: false };
      await patchAdminUser(accountId, confirm.user.id, changes);
      setConfirm(null);
      data.reload();
      onStatsChanged();
    } catch (cause) {
      setActionError(problem(cause));
    } finally {
      setActionBusy(false);
    }
  }

  async function handleRevokeSessions(user: AdminUserRow) {
    setActionError("");
    setNotice("");
    try {
      const outcome = await revokeUserSessions(accountId, user.id);
      setNotice(
        tr(
          "Завершено сессий для @{login}: {count}.",
          "Revoked sessions for @{login}: {count}.",
          { login: user.login, count: outcome.revoked_sessions },
        ),
      );
      data.reload();
    } catch (cause) {
      setActionError(problem(cause));
    }
  }

  async function handleIssueReset(user: AdminUserRow) {
    setActionError("");
    setNotice("");
    setCopied(false);
    try {
      const issued = await issuePasswordReset(accountId, user.id);
      setResetDialog({ user, issued });
    } catch (cause) {
      setActionError(problem(cause));
    }
  }

  const resetUrl =
    resetDialog && typeof location !== "undefined"
      ? `${location.origin}/reset-password?token=${encodeURIComponent(resetDialog.issued.token)}`
      : "";

  async function copyResetUrl() {
    if (!resetUrl) return;
    try {
      await navigator.clipboard.writeText(resetUrl);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  const filterTabs: readonly { key: UserFilter; label: string }[] = [
    { key: "all", label: tr("Все", "All") },
    { key: "active", label: tr("Активные", "Active") },
    { key: "deactivated", label: tr("Отключённые", "Inactive") },
    { key: "admins", label: tr("Админы", "Admins") },
    { key: "bots", label: tr("ИИ-агенты", "AI agents") },
  ];

  const counts = data.state.status === "ready" ? data.state.value.counts : null;

  return (
    <div className="admin-users">
      <div className="admin-users-toolbar">
        <div className="admin-search-box">
          <Icon name="search" size={15} />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={tr(
              "Поиск по имени, @логину или email…",
              "Search by name, @login, or email…",
            )}
            aria-label={tr("Поиск пользователей", "Search users")}
          />
        </div>
        <div
          className="admin-filter-pills"
          role="tablist"
          aria-label={tr("Фильтр пользователей", "Filter users")}
        >
          {filterTabs.map((tab) => (
            <button
              key={tab.key}
              type="button"
              role="tab"
              aria-selected={filter === tab.key}
              className="admin-filter-pill"
              data-active={filter === tab.key || undefined}
              onClick={() => setFilter(tab.key)}
            >
              <span>{tab.label}</span>
              {counts && (
                <span className="admin-filter-count">{counts[tab.key]}</span>
              )}
            </button>
          ))}
        </div>
      </div>

      {actionError && <Feedback kind="error">{actionError}</Feedback>}
      {notice && (
        <output className="admin-notice">
          <Icon name="check" size={14} />
          <span>{notice}</span>
        </output>
      )}

      <Result data={data}>
        {(page) =>
          page.users.length === 0 ? (
            <Feedback kind="empty">
              {query.trim()
                ? tr(
                    "По этому запросу пользователей не найдено.",
                    "No users match this search.",
                  )
                : tr(
                    "В этой категории пока нет пользователей.",
                    "No users in this filter yet.",
                  )}
            </Feedback>
          ) : (
            <div className="admin-user-table">
              <div className="admin-user-head" aria-hidden="true">
                <span>{tr("Пользователь", "User")}</span>
                <span>{tr("Файлы в S3", "S3 files")}</span>
                <span>{tr("Пространства и сессии", "Spaces & sessions")}</span>
                <span>{tr("Активность", "Activity")}</span>
                <span />
              </div>
              <ul className="admin-user-list">
                {page.users.map((user) => (
                  <UserRow
                    key={user.id}
                    user={user}
                    isSelf={user.id === accountId}
                    locale={locale}
                    onConfirm={(next) => {
                      setActionError("");
                      setConfirm(next);
                    }}
                    onRevokeSessions={() => void handleRevokeSessions(user)}
                    onIssueReset={() => void handleIssueReset(user)}
                  />
                ))}
              </ul>
            </div>
          )
        }
      </Result>

      {confirm && (
        <Dialog
          title={
            confirm.kind === "deactivate"
              ? tr("Деактивировать @{login}?", "Deactivate @{login}?", {
                  login: confirm.user.login,
                })
              : confirm.kind === "reactivate"
                ? tr("Восстановить @{login}?", "Reactivate @{login}?", {
                    login: confirm.user.login,
                  })
                : confirm.kind === "promote"
                  ? tr(
                      "Назначить @{login} администратором?",
                      "Grant server admin to @{login}?",
                      { login: confirm.user.login },
                    )
                  : tr(
                      "Снять права администратора у @{login}?",
                      "Remove server admin from @{login}?",
                      { login: confirm.user.login },
                    )
          }
          close={() => {
            if (!actionBusy) {
              setConfirm(null);
              setActionError("");
            }
          }}
        >
          <p className="admin-dialog-copy">
            {confirm.kind === "deactivate"
              ? tr(
                  "Аккаунт потеряет доступ к серверу: все активные сессии, API-токены и OAuth-подключения будут немедленно отозваны. История задач и комментариев сохранится.",
                  "This account will lose server access immediately: all active sessions, API tokens, and OAuth connections will be revoked. Past task and comment history is preserved.",
                )
              : confirm.kind === "reactivate"
                ? tr(
                    "Пользователь снова сможет войти со своим паролем и работать в своих пространствах.",
                    "This user will be able to sign in again and access their spaces.",
                  )
                : confirm.kind === "promote"
                  ? tr(
                      "Пользователь получит доступ к разделу «Администрирование»: сможет управлять аккаунтами, инвайтами и политикой регистрации.",
                      "This user will gain access to Instance Admin to manage accounts, invites, and registration policy.",
                    )
                  : tr(
                      "Пользователь потеряет доступ к разделу «Администрирование», но сохранит все свои роли в пространствах и проектах.",
                      "This user will lose access to Instance Admin while keeping their space and project roles.",
                    )}
          </p>
          {actionError && <Feedback kind="error">{actionError}</Feedback>}
          <div className="admin-dialog-actions">
            <Button
              variant="quiet"
              disabled={actionBusy}
              onClick={() => setConfirm(null)}
            >
              {tr("Отмена", "Cancel")}
            </Button>
            <Button
              variant={
                confirm.kind === "deactivate" || confirm.kind === "demote"
                  ? "danger"
                  : "primary"
              }
              disabled={actionBusy}
              aria-busy={actionBusy || undefined}
              onClick={() => void runConfirm()}
            >
              {confirm.kind === "deactivate"
                ? tr("Деактивировать", "Deactivate")
                : confirm.kind === "reactivate"
                  ? tr("Восстановить", "Reactivate")
                  : confirm.kind === "promote"
                    ? tr("Назначить админом", "Grant admin")
                    : tr("Снять права", "Remove admin")}
            </Button>
          </div>
        </Dialog>
      )}

      {resetDialog && (
        <Dialog
          title={tr(
            "Ссылка сброса пароля для @{login}",
            "Password reset link for @{login}",
            { login: resetDialog.user.login },
          )}
          close={() => {
            setResetDialog(null);
            setCopied(false);
          }}
        >
          <p className="admin-dialog-copy">
            {tr(
              "Отправьте эту одноразовую ссылку пользователю. Она действует до {expires}. После смены пароля все текущие сессии аккаунта закроются.",
              "Send this one-time link to the user. It expires at {expires}. All existing sessions will be signed out once the password is changed.",
              {
                expires: formatDateTime(resetDialog.issued.expires_at, locale),
              },
            )}
          </p>
          <div className="admin-reset-box">
            <input
              type="text"
              readOnly
              value={resetUrl}
              aria-label={tr("Одноразовая ссылка сброса", "One-time reset URL")}
              onFocus={(e) => e.currentTarget.select()}
            />
            <Button variant="primary" onClick={() => void copyResetUrl()}>
              <Icon name={copied ? "check" : "copy"} size={14} />
              {copied ? tr("Скопировано", "Copied") : tr("Копировать", "Copy")}
            </Button>
          </div>
        </Dialog>
      )}
    </div>
  );
}

function UserRow({
  user,
  isSelf,
  locale,
  onConfirm,
  onRevokeSessions,
  onIssueReset,
}: {
  user: AdminUserRow;
  isSelf: boolean;
  locale: "ru" | "en";
  onConfirm: (action: ConfirmAction) => void;
  onRevokeSessions: () => void;
  onIssueReset: () => void;
}) {
  const { tr } = useTr();
  const menuId = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const menu = useActionPopup(trigger, popup);

  const canReset = user.is_active && !user.is_bot;
  const canToggleAdmin = !isSelf && !user.is_bot && user.is_active;
  const canToggleActive = !isSelf;
  const canRevoke = user.active_sessions > 0;
  const hasActions = canReset || canToggleAdmin || canToggleActive || canRevoke;

  return (
    <li className="admin-user-row" data-inactive={!user.is_active || undefined}>
      <div className="admin-user-identity">
        <Avatar name={user.name} src={user.avatar_url} />
        <div className="admin-user-meta">
          <div className="admin-user-name-line">
            <strong className="admin-user-name">{user.name}</strong>
            {user.is_admin && (
              <span className="admin-pill" data-tone="accent">
                {tr("Админ", "Admin")}
              </span>
            )}
            {user.is_bot && <span className="bot-badge">AI</span>}
            {!user.is_active && (
              <span className="admin-pill" data-tone="danger">
                {tr("Отключён", "Inactive")}
              </span>
            )}
            {isSelf && (
              <span className="admin-pill" data-tone="muted">
                {tr("Вы", "You")}
              </span>
            )}
          </div>
          <div className="admin-user-sub">
            <span>@{user.login}</span>
            {user.email && (
              <>
                <span aria-hidden="true">·</span>
                <span>{user.email}</span>
              </>
            )}
          </div>
        </div>
      </div>

      <div className="admin-user-cell admin-user-files">
        {user.file_count > 0 ? (
          <>
            <strong>
              {pluralCount(
                user.file_count,
                ["файл", "файла", "файлов"],
                ["file", "files"],
                locale,
              )}
            </strong>
            <span>{fileSize(user.storage_bytes)}</span>
          </>
        ) : (
          <span className="admin-muted-note">{tr("0 файлов", "0 files")}</span>
        )}
      </div>

      <div className="admin-user-cell">
        <span>
          {pluralCount(
            user.spaces_count,
            ["простр.", "простр.", "простр."],
            ["space", "spaces"],
            locale,
          )}
        </span>
        <span className="admin-muted-note">
          {pluralCount(
            user.active_sessions,
            ["сессия", "сессии", "сессий"],
            ["session", "sessions"],
            locale,
          )}
        </span>
      </div>

      <div className="admin-user-cell">
        <span>{formatShortTimestamp(user.created_at, locale)}</span>
        <span className="admin-muted-note">
          {user.last_seen_at
            ? tr("Был {date}", "Seen {date}", {
                date: formatShortTimestamp(user.last_seen_at, locale),
              })
            : tr("Не входил", "Never signed in")}
        </span>
      </div>

      <div className="admin-user-actions">
        {hasActions && (
          <>
            <IconButton
              ref={trigger}
              icon="more"
              label={tr("Действия с @{login}", "Actions for @{login}", {
                login: user.login,
              })}
              aria-expanded={menu.open}
              aria-controls={menuId}
              onClick={menu.toggle}
            />
            <div
              popover={hasPopover() ? "manual" : undefined}
              hidden={!menu.open}
              data-open={menu.open || undefined}
              id={menuId}
              ref={popup}
              className="admin-row-popover"
            >
              {canReset && (
                <Button
                  variant="quiet"
                  onClick={() => {
                    menu.close();
                    onIssueReset();
                  }}
                >
                  <Icon name="key" size={14} />
                  {tr("Сбросить пароль", "Reset password")}
                </Button>
              )}
              {canRevoke && (
                <Button
                  variant="quiet"
                  onClick={() => {
                    menu.close();
                    onRevokeSessions();
                  }}
                >
                  <Icon name="refresh" size={14} />
                  {tr(
                    "Завершить сессии ({count})",
                    "Sign out sessions ({count})",
                    {
                      count: user.active_sessions,
                    },
                  )}
                </Button>
              )}
              {canToggleAdmin && (
                <Button
                  variant="quiet"
                  onClick={() => {
                    menu.close();
                    onConfirm({
                      kind: user.is_admin ? "demote" : "promote",
                      user,
                    });
                  }}
                >
                  <Icon name="shield" size={14} />
                  {user.is_admin
                    ? tr("Снять права админа", "Remove admin")
                    : tr("Назначить админом", "Make admin")}
                </Button>
              )}
              {canToggleActive && (
                <Button
                  variant={user.is_active ? "danger" : "quiet"}
                  onClick={() => {
                    menu.close();
                    onConfirm({
                      kind: user.is_active ? "deactivate" : "reactivate",
                      user,
                    });
                  }}
                >
                  <Icon name={user.is_active ? "alert" : "check"} size={14} />
                  {user.is_active
                    ? tr("Деактивировать", "Deactivate")
                    : tr("Восстановить", "Reactivate")}
                </Button>
              )}
            </div>
          </>
        )}
      </div>
    </li>
  );
}
