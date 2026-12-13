import { useEffect, useId, useRef, useState, type FormEvent } from "react";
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
  createAdminUser,
  fetchUsers,
  issuePasswordReset,
  patchAdminUser,
  revokeUserSessions,
  revokeUserTokens,
  type AdminUserRow,
  type IssuedPasswordReset,
  type QuotaMode,
  type UserFilter,
} from "./api";
import {
  BYTES_PER_MIB,
  MAX_QUOTA_MIB,
  formatAdminDateTime,
  formatQuotaMib,
} from "./format";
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

export function csvCell(value: string | number | boolean | null): string {
  const raw = value === null ? "" : String(value);
  const safe = /^[=+\-@\t\r]/.test(raw) ? `'${raw}` : raw;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

function exportUsersCsv(users: readonly AdminUserRow[]) {
  const header = [
    "id",
    "login",
    "name",
    "email",
    "is_active",
    "is_admin",
    "is_bot",
    "file_count",
    "storage_bytes",
    "effective_quota_bytes",
    "spaces_count",
    "active_sessions",
    "api_tokens_count",
    "oauth_grants_count",
    "created_at",
    "last_seen_at",
  ];
  const lines = [
    header.join(","),
    ...users.map((u) =>
      [
        u.id,
        u.login,
        u.name,
        u.email,
        u.is_active,
        u.is_admin,
        u.is_bot,
        u.file_count,
        u.storage_bytes,
        u.effective_quota_bytes,
        u.spaces_count,
        u.active_sessions,
        u.api_tokens_count,
        u.oauth_grants_count,
        u.created_at,
        u.last_seen_at,
      ]
        .map(csvCell)
        .join(","),
    ),
  ];
  const blob = new Blob([lines.join("\r\n")], {
    type: "text/csv;charset=utf-8",
  });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = `unidone-users-${new Date().toISOString().slice(0, 10)}.csv`;
  link.click();
  URL.revokeObjectURL(url);
}

type ConfirmAction =
  | { kind: "deactivate"; user: AdminUserRow }
  | { kind: "reactivate"; user: AdminUserRow }
  | { kind: "promote"; user: AdminUserRow }
  | { kind: "demote"; user: AdminUserRow };

type ResetDialogState = {
  user: AdminUserRow;
  issued: IssuedPasswordReset;
  created: boolean;
};

type ConfirmSpec = {
  changes: { is_active?: boolean; is_admin?: boolean };
  title: string;
  body: string;
  actionLabel: string;
  variant: "primary" | "danger";
};

function describeConfirm(
  action: ConfirmAction,
  tr: ReturnType<typeof useTr>["tr"],
): ConfirmSpec {
  const login = action.user.login;
  switch (action.kind) {
    case "deactivate":
      return {
        changes: { is_active: false },
        title: tr("Деактивировать @{login}?", "Deactivate @{login}?", {
          login,
        }),
        body: tr(
          "Аккаунт потеряет доступ к серверу: все активные сессии, API-токены, OAuth-подключения и права администратора будут отозваны. История задач и комментариев сохранится.",
          "This account will lose server access immediately: all active sessions, API tokens, OAuth connections, and server admin rights will be revoked. Past task and comment history is preserved.",
        ),
        actionLabel: tr("Деактивировать", "Deactivate"),
        variant: "danger",
      };
    case "reactivate":
      return {
        changes: { is_active: true },
        title: tr("Восстановить @{login}?", "Reactivate @{login}?", { login }),
        body: tr(
          "Пользователь снова сможет войти со своим паролем и работать в своих пространствах.",
          "This user will be able to sign in again and access their spaces.",
        ),
        actionLabel: tr("Восстановить", "Reactivate"),
        variant: "primary",
      };
    case "promote":
      return {
        changes: { is_admin: true },
        title: tr(
          "Назначить @{login} администратором?",
          "Grant server admin to @{login}?",
          { login },
        ),
        body: tr(
          "Пользователь получит доступ к разделу «Администрирование»: сможет управлять аккаунтами, приглашениями и политикой регистрации.",
          "This user will gain access to Server Admin to manage accounts, invites, and registration policy.",
        ),
        actionLabel: tr("Назначить админом", "Grant admin"),
        variant: "primary",
      };
    case "demote":
      return {
        changes: { is_admin: false },
        title: tr(
          "Снять права администратора у @{login}?",
          "Remove server admin from @{login}?",
          { login },
        ),
        body: tr(
          "Пользователь потеряет доступ к разделу «Администрирование», но сохранит все свои роли в пространствах и проектах.",
          "This user will lose access to Server Admin while keeping their space and project roles.",
        ),
        actionLabel: tr("Снять права", "Remove admin"),
        variant: "danger",
      };
  }
}

export function UsersTab({
  accountId,
  refreshTick,
  onStatsChanged,
}: {
  accountId: string;
  refreshTick: number;
  onStatsChanged: () => void;
}) {
  const { locale, tr } = useTr();
  const [filter, setFilter] = useState<UserFilter>("all");
  const [query, setQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [confirm, setConfirm] = useState<ConfirmAction | null>(null);
  const [quotaTarget, setQuotaTarget] = useState<AdminUserRow | null>(null);
  const [quotaMode, setQuotaMode] = useState<QuotaMode>("default");
  const [quotaMib, setQuotaMib] = useState("");
  const [creating, setCreating] = useState(false);
  const [resetDialog, setResetDialog] = useState<ResetDialogState | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [actionError, setActionError] = useState("");
  const [notice, setNotice] = useState("");
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    const trimmed = query.trim();
    if (trimmed === debouncedQuery) return;
    const timer = setTimeout(() => setDebouncedQuery(trimmed), 250);
    return () => clearTimeout(timer);
  }, [query, debouncedQuery]);

  const data = useRead(
    `admin:users:${filter}:${debouncedQuery}`,
    (signal) => fetchUsers(filter, debouncedQuery, signal),
    true,
    refreshTick,
  );

  const confirmSpec = confirm ? describeConfirm(confirm, tr) : null;

  async function runConfirm() {
    if (!confirm || !confirmSpec || actionBusy) return;
    setActionBusy(true);
    setActionError("");
    setNotice("");
    try {
      await patchAdminUser(accountId, confirm.user.id, confirmSpec.changes);
      setConfirm(null);
      data.reload();
      onStatsChanged();
    } catch (cause) {
      setActionError(problem(cause));
    } finally {
      setActionBusy(false);
    }
  }

  function openQuotaDialog(user: AdminUserRow) {
    setActionError("");
    setQuotaTarget(user);
    if (user.storage_quota_unlimited) {
      setQuotaMode("unlimited");
      setQuotaMib("");
    } else if (user.storage_quota_bytes !== null) {
      setQuotaMode("custom");
      setQuotaMib(formatQuotaMib(user.storage_quota_bytes));
    } else {
      setQuotaMode("default");
      setQuotaMib("");
    }
  }

  async function saveQuota(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!quotaTarget || actionBusy) return;
    let bytes: number | null = null;
    if (quotaMode === "custom") {
      const parsed = Number(quotaMib.trim());
      if (!Number.isFinite(parsed) || parsed < 0 || parsed > MAX_QUOTA_MIB) {
        setActionError(
          tr(
            "Укажите число от 0 до 1 048 576 МБ (1 ТБ).",
            "Enter a number between 0 and 1,048,576 MiB (1 TiB).",
          ),
        );
        return;
      }
      bytes = Math.round(parsed * BYTES_PER_MIB);
    }
    setActionBusy(true);
    setActionError("");
    setNotice("");
    try {
      await patchAdminUser(accountId, quotaTarget.id, {
        quota: { mode: quotaMode, bytes },
      });
      setNotice(
        tr(
          "Квота S3 обновлена для @{login}.",
          "S3 quota updated for @{login}.",
          { login: quotaTarget.login },
        ),
      );
      setQuotaTarget(null);
      data.reload();
      onStatsChanged();
    } catch (cause) {
      setActionError(problem(cause));
    } finally {
      setActionBusy(false);
    }
  }

  async function submitCreateUser(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (actionBusy) return;
    const fields = new FormData(e.currentTarget);
    const name = String(fields.get("name") ?? "").trim();
    const login = String(fields.get("login") ?? "").trim();
    const email = String(fields.get("email") ?? "").trim();
    const isAdminFlag = fields.get("is_admin") === "on";
    setActionBusy(true);
    setActionError("");
    setNotice("");
    setCopied(false);
    try {
      const created = await createAdminUser(accountId, {
        name,
        login,
        email: email || null,
        is_admin: isAdminFlag,
      });
      setCreating(false);
      setResetDialog({
        user: created.user,
        issued: created.reset,
        created: true,
      });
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

  async function handleRevokeTokens(user: AdminUserRow) {
    setActionError("");
    setNotice("");
    try {
      const outcome = await revokeUserTokens(accountId, user.id);
      setNotice(
        tr(
          "Для @{login} отозвано API-токенов: {api}, MCP-подключений: {oauth}.",
          "Revoked for @{login}: {api} API tokens, {oauth} MCP connections.",
          {
            login: user.login,
            api: outcome.revoked_api_tokens,
            oauth: outcome.revoked_oauth_grants,
          },
        ),
      );
      data.reload();
      onStatsChanged();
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
      setResetDialog({ user, issued, created: false });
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
    { key: "deactivated", label: tr("Отключённые", "Deactivated") },
    { key: "admins", label: tr("Админы", "Admins") },
    { key: "bots", label: tr("ИИ-агенты", "AI agents") },
  ];

  function closeCreating() {
    if (actionBusy) return;
    setCreating(false);
    setActionError("");
  }

  function closeQuota() {
    if (actionBusy) return;
    setQuotaTarget(null);
    setActionError("");
  }

  function closeConfirm() {
    if (actionBusy) return;
    setConfirm(null);
    setActionError("");
  }

  const loadedPage = data.state.status === "ready" ? data.state.value : null;
  const counts = loadedPage?.counts ?? null;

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
        <div className="admin-users-toolbar-actions">
          {loadedPage && loadedPage.users.length > 0 && (
            <Button
              variant="quiet"
              onClick={() => exportUsersCsv(loadedPage.users)}
            >
              <Icon name="download" size={14} />
              CSV
            </Button>
          )}
          <Button
            variant="primary"
            onClick={() => {
              setActionError("");
              setCreating(true);
            }}
          >
            <Icon name="plus" size={14} />
            {tr("Создать пользователя", "Create user")}
          </Button>
        </div>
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

      {actionError && !confirm && !quotaTarget && !creating && (
        <Feedback kind="error">{actionError}</Feedback>
      )}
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
                <span>{tr("Файлы и квота S3", "S3 files & quota")}</span>
                <span>{tr("Доступ и токены", "Access & tokens")}</span>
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
                    onEditQuota={() => openQuotaDialog(user)}
                    onRevokeSessions={() => void handleRevokeSessions(user)}
                    onRevokeTokens={() => void handleRevokeTokens(user)}
                    onIssueReset={() => void handleIssueReset(user)}
                  />
                ))}
              </ul>
              {page.truncated && (
                <p className="admin-table-note">
                  {tr(
                    "Показаны первые 500 аккаунтов. Уточните поиск или фильтр.",
                    "Showing the first 500 accounts. Narrow your search or filter.",
                  )}
                </p>
              )}
            </div>
          )
        }
      </Result>

      {creating && (
        <Dialog
          title={tr("Новый пользователь", "Create user account")}
          close={closeCreating}
        >
          <p className="admin-dialog-copy">
            {tr(
              "Аккаунт создаётся сразу, даже при закрытой регистрации. После создания вы получите одноразовую ссылку, чтобы пользователь сам задал пароль.",
              "Creates an account immediately even when registration is closed. You will get a one-time link so the user can choose their password.",
            )}
          </p>
          <form
            className="admin-modal-form"
            onSubmit={(e) => void submitCreateUser(e)}
          >
            <label>
              {tr("Имя", "Display name")}
              <input name="name" required maxLength={80} />
            </label>
            <label>
              {tr("Логин", "Login")}
              <input
                name="login"
                required
                minLength={3}
                maxLength={40}
                placeholder="alice"
              />
            </label>
            <label>
              {tr("Email (необязательно)", "Email (optional)")}
              <input name="email" type="email" maxLength={160} />
            </label>
            <label className="tick">
              <input type="checkbox" name="is_admin" />
              <span>
                {tr("Назначить администратором сервера", "Grant server admin")}
              </span>
            </label>
            {actionError && <Feedback kind="error">{actionError}</Feedback>}
            <div className="admin-dialog-actions">
              <Button
                variant="quiet"
                disabled={actionBusy}
                onClick={closeCreating}
              >
                {tr("Отмена", "Cancel")}
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={actionBusy}
                aria-busy={actionBusy || undefined}
              >
                {tr("Создать и получить ссылку", "Create & get link")}
              </Button>
            </div>
          </form>
        </Dialog>
      )}

      {quotaTarget && (
        <Dialog
          title={tr("Квота S3 для @{login}", "S3 quota for @{login}", {
            login: quotaTarget.login,
          })}
          close={closeQuota}
        >
          <p className="admin-dialog-copy">
            {tr("Сейчас занято: {size}.", "Current usage: {size}.", {
              size: fileSize(quotaTarget.storage_bytes),
            })}
          </p>
          <form
            className="admin-modal-form"
            onSubmit={(e) => void saveQuota(e)}
          >
            <label>
              <input
                type="radio"
                name="quota-mode"
                checked={quotaMode === "default"}
                onChange={() => setQuotaMode("default")}
              />
              <span>{tr("По умолчанию сервера", "Server default")}</span>
            </label>
            <label>
              <input
                type="radio"
                name="quota-mode"
                checked={quotaMode === "unlimited"}
                onChange={() => setQuotaMode("unlimited")}
              />
              <span>{tr("Без лимита", "Unlimited")}</span>
            </label>
            <label>
              <input
                type="radio"
                name="quota-mode"
                checked={quotaMode === "custom"}
                onChange={() => setQuotaMode("custom")}
              />
              <span>{tr("Свой лимит (МБ)", "Custom limit (MiB)")}</span>
            </label>
            {quotaMode === "custom" && (
              <label>
                {tr("Лимит в МБ", "Limit in MiB")}
                <input
                  type="number"
                  min={0}
                  max={MAX_QUOTA_MIB}
                  step="any"
                  value={quotaMib}
                  onChange={(e) => setQuotaMib(e.target.value)}
                  required
                />
              </label>
            )}
            {actionError && <Feedback kind="error">{actionError}</Feedback>}
            <div className="admin-dialog-actions">
              <Button
                variant="quiet"
                disabled={actionBusy}
                onClick={closeQuota}
              >
                {tr("Отмена", "Cancel")}
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={actionBusy}
                aria-busy={actionBusy || undefined}
              >
                {tr("Сохранить квоту", "Save quota")}
              </Button>
            </div>
          </form>
        </Dialog>
      )}

      {confirm && confirmSpec && (
        <Dialog title={confirmSpec.title} close={closeConfirm}>
          <p className="admin-dialog-copy">{confirmSpec.body}</p>
          {actionError && <Feedback kind="error">{actionError}</Feedback>}
          <div className="admin-dialog-actions">
            <Button
              variant="quiet"
              disabled={actionBusy}
              onClick={closeConfirm}
            >
              {tr("Отмена", "Cancel")}
            </Button>
            <Button
              variant={confirmSpec.variant}
              disabled={actionBusy}
              aria-busy={actionBusy || undefined}
              onClick={() => void runConfirm()}
            >
              {confirmSpec.actionLabel}
            </Button>
          </div>
        </Dialog>
      )}

      {resetDialog && (
        <Dialog
          title={
            resetDialog.created
              ? tr("Аккаунт @{login} создан", "Account @{login} created", {
                  login: resetDialog.user.login,
                })
              : tr(
                  "Ссылка сброса пароля для @{login}",
                  "Password reset link for @{login}",
                  { login: resetDialog.user.login },
                )
          }
          close={() => {
            setResetDialog(null);
            setCopied(false);
          }}
        >
          <p className="admin-dialog-copy">
            {tr(
              "Отправьте эту одноразовую ссылку пользователю. Она действует до {expires}. После установки пароля прежние сессии аккаунта закроются.",
              "Send this one-time link to the user. It expires at {expires}. Existing sessions will be signed out once the password is set.",
              {
                expires: formatAdminDateTime(
                  resetDialog.issued.expires_at,
                  locale,
                ),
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
  onEditQuota,
  onRevokeSessions,
  onRevokeTokens,
  onIssueReset,
}: {
  user: AdminUserRow;
  isSelf: boolean;
  locale: "ru" | "en";
  onConfirm: (action: ConfirmAction) => void;
  onEditQuota: () => void;
  onRevokeSessions: () => void;
  onRevokeTokens: () => void;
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
  const canRevokeSessions = user.active_sessions > 0;
  const tokenTotal = user.api_tokens_count + user.oauth_grants_count;
  const canRevokeTokens = tokenTotal > 0;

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
                {tr("Отключён", "Deactivated")}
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
          <strong>
            {pluralCount(
              user.file_count,
              ["файл", "файла", "файлов"],
              ["file", "files"],
              locale,
            )}{" "}
            · {fileSize(user.storage_bytes)}
          </strong>
        ) : (
          <span className="admin-muted-note">{tr("0 файлов", "0 files")}</span>
        )}
        <span className="admin-muted-note">
          {user.storage_quota_unlimited
            ? tr("квота: без лимита", "quota: unlimited")
            : user.effective_quota_bytes !== null
              ? tr("лимит {size}", "limit {size}", {
                  size: fileSize(user.effective_quota_bytes),
                })
              : tr("без лимита", "no limit")}
        </span>
      </div>

      <div className="admin-user-cell">
        <span>
          {pluralCount(
            user.spaces_count,
            ["простр.", "простр.", "простр."],
            ["space", "spaces"],
            locale,
          )}{" "}
          ·{" "}
          {pluralCount(
            user.active_sessions,
            ["сессия", "сессии", "сессий"],
            ["session", "sessions"],
            locale,
          )}
        </span>
        <span className="admin-muted-note">
          {tokenTotal > 0
            ? `${user.api_tokens_count} API · ${user.oauth_grants_count} MCP`
            : tr("нет токенов", "no tokens")}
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
          <Button
            variant="quiet"
            onClick={() => {
              menu.close();
              onEditQuota();
            }}
          >
            <Icon name="settings" size={14} />
            {tr("Квота S3…", "S3 quota…")}
          </Button>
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
          {canRevokeSessions && (
            <Button
              variant="quiet"
              onClick={() => {
                menu.close();
                onRevokeSessions();
              }}
            >
              <Icon name="refresh" size={14} />
              {tr("Завершить сессии ({count})", "Sign out sessions ({count})", {
                count: user.active_sessions,
              })}
            </Button>
          )}
          {canRevokeTokens && (
            <Button
              variant="danger"
              onClick={() => {
                menu.close();
                onRevokeTokens();
              }}
            >
              <Icon name="alert" size={14} />
              {tr(
                "Отозвать токены и MCP ({count})",
                "Revoke tokens & MCP ({count})",
                { count: tokenTotal },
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
      </div>
    </li>
  );
}
