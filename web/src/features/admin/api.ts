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
export type UserFilter = "all" | "active" | "deactivated" | "admins" | "bots";

const storageConsumer = object({
  user_id: str,
  name: str,
  login: str,
  avatar_url: avatarUrl,
  is_active: bool,
  is_bot: bool,
  file_count: num,
  total_bytes: num,
});

export type StorageConsumer = ReturnType<typeof storageConsumer>;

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
    top_users: list(storageConsumer),
  }),
  runtime: object({
    effective_registration_mode: registrationMode,
    env_registration_mode: registrationMode,
    registration_mode_overridden: bool,
    upload_limit_mib: num,
    telegram_configured: bool,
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
  file_count: num,
  storage_bytes: num,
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

export const revokedSessions = object({
  revoked_sessions: num,
});

export const registrationPolicyStatus = object({
  effective_registration_mode: registrationMode,
  env_registration_mode: registrationMode,
  registration_mode_overridden: bool,
});

export type RegistrationPolicyStatus = ReturnType<
  typeof registrationPolicyStatus
>;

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

export async function patchAdminUser(
  accountId: string,
  userId: string,
  changes: { is_active?: boolean; is_admin?: boolean },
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

export async function issuePasswordReset(accountId: string, userId: string) {
  return issuedPasswordReset(
    await adminRequest(
      accountId,
      "users/" + encodeURIComponent(userId) + "/password-reset",
      "POST",
    ),
  );
}

export async function updateRegistrationPolicy(
  accountId: string,
  mode: RegistrationMode | null,
) {
  return registrationPolicyStatus(
    await adminRequest(accountId, "settings", "PATCH", {
      registration_mode: mode,
    }),
  );
}
