import { api, write } from "./http";
import { bool, count, list, nullable, object, str } from "./decode";
import { tr, type Locale } from "./i18n";

const isId = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
function uuid(value: unknown) {
  if (typeof value !== "string" || !isId.test(value))
    throw Error(
      tr(
        "Не удалось прочитать идентификатор сервера.",
        "Could not read server ID.",
      ),
    );
  return value;
}

const previewProject = object({
  project_id: uuid,
  project_key: str,
  project_name: str,
  role: str,
});

const previewSpace = object({
  id: uuid,
  name: str,
  role: str,
  projects: list(previewProject),
});

const invitePreview = object({
  label: str,
  space: nullable(previewSpace),
});

const acceptedInvite = object({
  space_id: uuid,
  space_name: str,
  role: str,
  projects_added: count,
  already_member: bool,
});

export type InvitePreview = ReturnType<typeof invitePreview>;
export type AcceptedInvite = ReturnType<typeof acceptedInvite>;

const roleLabels: Record<string, readonly [ru: string, en: string]> = {
  observer: ["Наблюдатель", "Observer"],
  member: ["Участник", "Member"],
  administrator: ["Администратор", "Administrator"],
  owner: ["Владелец", "Owner"],
};

export function inviteRoleLabel(role: string, locale?: Locale) {
  const pair = roleLabels[role];
  return pair ? tr(pair[0], pair[1], undefined, locale) : role;
}

export function previewInvite(code: string, signal?: AbortSignal) {
  return api("/api/auth/invites/preview", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ code: code.trim() }),
    ...(signal ? { signal } : {}),
  }).then(invitePreview);
}

export function acceptInvite(code: string) {
  return write("/api/auth/invites/accept", "POST", {
    code: code.trim(),
  }).then(acceptedInvite);
}
