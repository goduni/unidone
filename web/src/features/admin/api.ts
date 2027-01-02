import {
  bool,
  list,
  nullable,
  num,
  object,
  oneOf,
  str,
} from "../../shared/decode";
import { api } from "../../shared/http";
import { avatarUrl } from "../../shared/profile";

export const registrationMode = oneOf("open", "invite", "closed");
export type RegistrationMode = ReturnType<typeof registrationMode>;
export const bannerTone = oneOf("info", "warning");
export type BannerTone = ReturnType<typeof bannerTone>;
export type UserFilter = "all" | "active" | "deactivated" | "admins" | "bots";
export type QuotaMode = "default" | "unlimited" | "custom";

export const announcementBanner = object({
  message: str,
  tone: bannerTone,
  link_url: nullable(str),
  link_label: nullable(str),
  version: num,
});

export type AnnouncementBanner = ReturnType<typeof announcementBanner>;

const storageConsumer = object({
  user_id: str,
  name: str,
  login: str,
  avatar_url: avatarUrl,
  is_active: bool,
  is_bot: bool,
  file_count: num,
  total_bytes: num,
  effective_quota_bytes: nullable(num),
});

export type StorageConsumer = ReturnType<typeof storageConsumer>;

const dailyActivityPoint = object({
  date: str,
  signups: num,
  tasks_created: num,
});

export const instanceOverview = object({
  users: object({
    total: num,
    active: num,
    deactivated: num,
    admins: num,
    bots: num,
  }),
  workspace: object({
    spaces: num,
    projects: num,
    archived_projects: num,
    tasks: num,
    completed_tasks: num,
  }),
  activity: object({
    dau: num,
    wau: num,
    mau: num,
    daily: list(dailyActivityPoint),
  }),
  health: object({
    database_bytes: num,
    uptime_seconds: num,
    push_devices: num,
    telegram_channels: num,
    email_channels: num,
    smtp_configured: bool,
    channels_with_errors: num,
    pending_deliveries: num,
    failed_deliveries: num,
    last_channel_error: nullable(str),
    telegram_last_sync_at: nullable(str),
    active_api_tokens: num,
    active_oauth_grants: num,
  }),
  storage: object({
    total_files: num,
    total_bytes: num,
    task_attachment_files: num,
    task_attachment_bytes: num,
    comment_attachment_files: num,
    comment_attachment_bytes: num,
    avatar_files: num,
    pending_uploads: num,
    pending_upload_bytes: num,
    pending_cleanup: num,
    stale_cleanup: num,
    top_users: list(storageConsumer),
  }),
  runtime: object({
    effective_registration_mode: registrationMode,
    env_registration_mode: registrationMode,
    registration_mode_overridden: bool,
    upload_limit_mib: num,
    env_upload_limit_mib: num,
    upload_limit_overridden: bool,
    default_user_quota_bytes: nullable(num),
    banner: nullable(announcementBanner),
    telegram_configured: bool,
    smtp_configured: bool,
    web_push_ready: bool,
    version: str,
  }),
});

export type InstanceOverview = ReturnType<typeof instanceOverview>;

export const adminUserRow = object({
  id: str,
  name: str,
  login: str,
  email: nullable(str),
  avatar_url: avatarUrl,
  is_active: bool,
  is_admin: bool,
  is_bot: bool,
  created_at: str,
  last_seen_at: nullable(str),
  active_sessions: num,
  api_tokens_count: num,
  oauth_grants_count: num,
  file_count: num,
  storage_bytes: num,
  storage_quota_bytes: nullable(num),
  storage_quota_unlimited: bool,
  effective_quota_bytes: nullable(num),
  spaces_count: num,
});

export type AdminUserRow = ReturnType<typeof adminUserRow>;

export const adminUsersPage = object({
  users: list(adminUserRow),
  counts: object({
    all: num,
    active: num,
    deactivated: num,
    admins: num,
    bots: num,
  }),
  truncated: bool,
});

export type AdminUsersPage = ReturnType<typeof adminUsersPage>;

export const issuedPasswordReset = object({
  token: str,
  expires_at: str,
});

export type IssuedPasswordReset = ReturnType<typeof issuedPasswordReset>;

export const createdAdminUser = object({
  user: adminUserRow,
  reset: issuedPasswordReset,
});

export type CreatedAdminUser = ReturnType<typeof createdAdminUser>;

export const revokedSessions = object({
  revoked_sessions: num,
});

export const revokedTokens = object({
  revoked_api_tokens: num,
  revoked_oauth_grants: num,
});

export type RevokedTokens = ReturnType<typeof revokedTokens>;

export const cleanupSweepReport = object({
  processed: num,
  remaining: num,
});

export type CleanupSweepReport = ReturnType<typeof cleanupSweepReport>;

export const adminSmtpTestResult = object({
  ok: bool,
  error: nullable(str),
});

export type AdminSmtpTestResult = ReturnType<typeof adminSmtpTestResult>;

export const adminSettingsStatus = object({
  effective_registration_mode: registrationMode,
  env_registration_mode: registrationMode,
  registration_mode_overridden: bool,
  upload_limit_mib: num,
  env_upload_limit_mib: num,
  upload_limit_overridden: bool,
  default_user_quota_bytes: nullable(num),
  banner: nullable(announcementBanner),
});

export type AdminSettingsStatus = ReturnType<typeof adminSettingsStatus>;

function rawJson(value: unknown): Record<string, unknown> {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    return value as Record<string, unknown>;
  }
  return {};
}

export const auditLogEntry = object({
  id: str,
  action: str,
  actor_id: nullable(str),
  actor_name: nullable(str),
  actor_login: nullable(str),
  actor_avatar_url: avatarUrl,
  target_user_id: nullable(str),
  target_name: nullable(str),
  target_login: nullable(str),
  details: rawJson,
  created_at: str,
});

export type AuditLogEntry = ReturnType<typeof auditLogEntry>;

export const auditLogPage = object({
  entries: list(auditLogEntry),
});

export type AuditLogPage = ReturnType<typeof auditLogPage>;

function adminRequest(
  accountId: string,
  path: string,
  method: "PATCH" | "POST",
  body?: unknown,
) {
  return api("/api/admin/" + path, {
    method,
    headers: {
      "X-Unidone-Account": accountId,
      ...(body !== undefined ? { "Content-Type": "application/json" } : {}),
    },
    ...(body !== undefined ? { body: JSON.stringify(body) } : {}),
  });
}

export async function fetchAnnouncement(signal?: AbortSignal) {
  const raw = await api("/api/announcement", signal ? { signal } : undefined);
  return raw === null || raw === undefined ? null : announcementBanner(raw);
}

export async function fetchOverview(signal?: AbortSignal) {
  return instanceOverview(
    await api("/api/admin/overview", signal ? { signal } : undefined),
  );
}

export async function fetchUsers(
  filter: UserFilter,
  query: string,
  signal?: AbortSignal,
) {
  const params = new URLSearchParams({ filter });
  if (query.trim()) params.set("q", query.trim());
  return adminUsersPage(
    await api(
      "/api/admin/users?" + params.toString(),
      signal ? { signal } : undefined,
    ),
  );
}

export async function createAdminUser(
  accountId: string,
  draft: {
    name: string;
    login: string;
    email?: string | null;
    is_admin?: boolean;
  },
) {
  return createdAdminUser(
    await adminRequest(accountId, "users", "POST", draft),
  );
}

export async function patchAdminUser(
  accountId: string,
  userId: string,
  changes: {
    is_active?: boolean;
    is_admin?: boolean;
    quota?: { mode: QuotaMode; bytes?: number | null };
  },
) {
  return adminUserRow(
    await adminRequest(
      accountId,
      "users/" + encodeURIComponent(userId),
      "PATCH",
      changes,
    ),
  );
}

export async function revokeUserSessions(accountId: string, userId: string) {
  return revokedSessions(
    await adminRequest(
      accountId,
      "users/" + encodeURIComponent(userId) + "/revoke-sessions",
      "POST",
    ),
  );
}

export async function revokeUserTokens(accountId: string, userId: string) {
  return revokedTokens(
    await adminRequest(
      accountId,
      "users/" + encodeURIComponent(userId) + "/revoke-tokens",
      "POST",
    ),
  );
}

export async function issuePasswordReset(accountId: string, userId: string) {
  return issuedPasswordReset(
    await adminRequest(
      accountId,
      "users/" + encodeURIComponent(userId) + "/password-reset",
      "POST",
    ),
  );
}

export type AdminSettingsPatch = {
  registration_mode?: RegistrationMode | null;
  upload_limit_mib?: number | null;
  default_user_quota_bytes?: number | null;
  banner?: {
    message: string;
    tone: BannerTone;
    link_url?: string | null;
    link_label?: string | null;
  } | null;
};

export async function updateAdminSettings(
  accountId: string,
  patch: AdminSettingsPatch,
) {
  return adminSettingsStatus(
    await adminRequest(accountId, "settings", "PATCH", patch),
  );
}

export async function triggerStorageCleanup(accountId: string) {
  return cleanupSweepReport(
    await adminRequest(accountId, "storage/cleanup", "POST"),
  );
}

export async function sendAdminTestEmail(accountId: string, to: string) {
  return adminSmtpTestResult(
    await adminRequest(accountId, "smtp/test", "POST", { to: to.trim() }),
  );
}

export async function fetchAuditLog(limit = 60, signal?: AbortSignal) {
  return auditLogPage(
    await api(
      `/api/admin/audit?limit=${limit}`,
      signal ? { signal } : undefined,
    ),
  );
}
