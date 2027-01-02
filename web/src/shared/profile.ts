import { bool, nullable, object, str } from "./decode";
import { api } from "./http";
import {
  notifyServerLocaleSynced,
  parseLocale,
  restoreLocaleState,
  setLocale,
  snapshotLocaleState,
  type Locale,
} from "./i18n";

export const avatarUrl = nullable(str);
export function projectMemberPath(project: string, userId: string) {
  return project + "/members/" + encodeURIComponent(userId);
}
const optionalLocale = (value: unknown): Locale => parseLocale(value) ?? "ru";
const optionalBool = (value: unknown) =>
  value === undefined ? false : bool(value);
const optionalEmail = (value: unknown) =>
  value === undefined ? null : nullable(str)(value);

export const accountProfile = object({
  id: str,
  name: str,
  login: str,
  avatar_url: avatarUrl,
  email: optionalEmail,
  locale: optionalLocale,
  is_admin: optionalBool,
});

export async function saveAccountLocale(accountId: string, next: Locale) {
  const previous = snapshotLocaleState();
  setLocale(next);
  try {
    const updated = accountProfile(
      await api("/api/auth/profile", {
        method: "PATCH",
        headers: {
          "Content-Type": "application/json",
          "X-Unidone-Account": accountId,
        },
        body: JSON.stringify({ locale: next }),
      }),
    );
    notifyServerLocaleSynced();
    return updated;
  } catch (cause) {
    restoreLocaleState(previous);
    throw cause;
  }
}
export const memberFields = {
  user_id: str,
  login: str,
  name: str,
  is_active: bool,
  is_bot: optionalBool,
  avatar_url: avatarUrl,
};
