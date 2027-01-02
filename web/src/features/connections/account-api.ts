import { ApiError, api } from "../../shared/http";
import { tr } from "../../shared/i18n";
import {
  bool,
  count,
  list,
  nullable,
  object,
  oneOf,
  str,
  timestamp,
} from "../../shared/decode";

const isId = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
function id(value: unknown) {
  if (typeof value !== "string" || !isId.test(value))
    throw Error(
      tr(
        "Не удалось прочитать идентификатор сервера.",
        "Could not read server ID.",
      ),
    );
  return value;
}

function integer(value: unknown) {
  if (typeof value !== "number" || !Number.isInteger(value))
    throw Error(
      tr(
        "Не удалось прочитать числовой идентификатор.",
        "Could not read numeric ID.",
      ),
    );
  return value;
}

const connection = object({
  id,
  client_id: str,
  client_name: str,
  scope: str,
  account_id: id,
  account_name: str,
  account_login: str,
  account_is_bot: bool,
});
export type OAuthConnection = ReturnType<typeof connection>;
const token = object({ id, name: str, created_at: timestamp });
const activeSession = object({
  id,
  created_at: timestamp,
  last_seen_at: timestamp,
  expires_at: timestamp,
  user_agent: nullable(str),
  is_current: bool,
});
export type ActiveSession = ReturnType<typeof activeSession>;

const inviteProject = object({
  project_id: id,
  project_key: str,
  project_name: str,
  role: str,
});

const inviteFields = {
  id,
  label: str,
  max_uses: nullable(count),
  uses_count: count,
  expires_at: nullable(timestamp),
  revoked_at: nullable(timestamp),
  created_at: timestamp,
  space_id: nullable(id),
  space_name: nullable(str),
  space_role: nullable(str),
  projects: list(inviteProject),
};

const invite = object(inviteFields);
const issuedInvite = object({
  ...inviteFields,
  code: str,
});

export type ServerInviteProject = ReturnType<typeof inviteProject>;
export type ServerInvite = ReturnType<typeof invite>;
export type IssuedServerInvite = ReturnType<typeof issuedInvite>;

export function accountRequest(
  account: string,
  path: string,
  method: string,
  signal?: AbortSignal,
) {
  return api("/api/auth/" + path, {
    method,
    headers: { "X-Unidone-Account": account },
    ...(signal ? { signal } : {}),
  });
}

export const connections = (account: string, signal: AbortSignal) =>
  accountRequest(account, "connections", "GET", signal).then(list(connection));

const issued = object({
  id,
  name: str,
  token: (v: unknown) => {
    const value = str(v);
    if (!value.trim())
      throw new Error(
        tr(
          "Не удалось прочитать выданный секрет.",
          "Could not read issued secret.",
        ),
      );
    return value;
  },
});

export const issueToken = (account: string, name: string) =>
  api("/api/auth/tokens", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ name: name.trim() }),
  }).then(issued);

export const listTokens = (account: string, signal: AbortSignal) =>
  accountRequest(account, "tokens", "GET", signal).then(list(token));

export const listSessions = (account: string, signal: AbortSignal) =>
  accountRequest(account, "sessions", "GET", signal).then(list(activeSession));

export const revokeOtherSessions = (account: string) =>
  accountRequest(account, "sessions", "DELETE");

export const revokeSession = (account: string, sessionId: string) =>
  accountRequest(
    account,
    "sessions/" + encodeURIComponent(sessionId),
    "DELETE",
  );

export async function listInvites(
  account: string,
  signal: AbortSignal,
  spaceId?: string,
): Promise<ServerInvite[] | null> {
  const path = spaceId
    ? "invites?space_id=" + encodeURIComponent(spaceId)
    : "invites";
  try {
    return list(invite)(await accountRequest(account, path, "GET", signal));
  } catch (e) {
    if (e instanceof ApiError && e.status === 403) return null;
    throw e;
  }
}

export const createInvite = (
  account: string,
  draft: {
    label: string;
    max_uses: number | null;
    expires_in_hours: number | null;
    space_id?: string | null;
    space_role?: string | null;
    projects?: { project_id: string; role: string }[];
  },
) =>
  api("/api/auth/invites", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(draft),
  }).then(issuedInvite);

const serviceAccountFields = {
  id,
  name: str,
  login: str,
  avatar_url: nullable(str),
  is_active: bool,
  active_tokens: count,
  active_oauth: count,
  created_at: timestamp,
};

const serviceAccount = object(serviceAccountFields);

const issuedServiceAccount = object({
  ...serviceAccountFields,
  token: issued,
});

export type LoginAvailability =
  | { status: "available"; canonical: string }
  | { status: "taken"; canonical: string }
  | { status: "invalid" };

function decodeLoginAvailability(value: unknown): LoginAvailability {
  const base = object({ status: str })(value);
  if (base.status === "invalid") return { status: "invalid" };
  if (base.status === "available" || base.status === "taken") {
    const { canonical } = object({ canonical: str })(value);
    return { status: base.status, canonical };
  }
  throw Error(
    tr("Не удалось прочитать статус логина.", "Could not read login status."),
  );
}

export type ServiceAccountItem = ReturnType<typeof serviceAccount>;
export type IssuedServiceAccountItem = ReturnType<typeof issuedServiceAccount>;
export type IssuedTokenItem = ReturnType<typeof issued>;

export const checkBotLogin = (
  account: string,
  login: string,
  signal?: AbortSignal,
) =>
  accountRequest(
    account,
    "bots/check-login?login=" + encodeURIComponent(login),
    "GET",
    signal,
  ).then(decodeLoginAvailability);

export async function listBots(
  account: string,
  signal: AbortSignal,
): Promise<ServiceAccountItem[] | null> {
  try {
    return list(serviceAccount)(
      await accountRequest(account, "bots", "GET", signal),
    );
  } catch (e) {
    if (e instanceof ApiError && e.status === 403) return null;
    throw e;
  }
}

export const createBot = (
  account: string,
  draft: { name: string; login: string; token_name?: string },
) =>
  api("/api/auth/bots", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(draft),
  }).then(issuedServiceAccount);

export const renameBot = (account: string, botId: string, name: string) =>
  api("/api/auth/bots/" + botId, {
    method: "PATCH",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ name: name.trim() }),
  }).then(serviceAccount);

export const uploadBotAvatar = (account: string, botId: string, image: Blob) =>
  api("/api/auth/bots/" + botId + "/avatar", {
    method: "PUT",
    headers: {
      "Content-Type": "image/png",
      "X-Unidone-Account": account,
    },
    body: image,
  });

export const clearBotAvatar = (account: string, botId: string) =>
  accountRequest(account, "bots/" + botId + "/avatar", "DELETE");

export const issueBotToken = (
  account: string,
  botId: string,
  name: string,
  revokeExisting = false,
) =>
  api("/api/auth/bots/" + botId + "/tokens", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify({
      name: name.trim(),
      revoke_existing: revokeExisting,
    }),
  }).then(issued);

// --- External Notification Channels (5.3) ---

const channelKind = oneOf("telegram", "webhook", "email");
const setupMode = oneOf("link", "direct");
const linkTargetKind = oneOf("private", "group", "channel");

export type ChannelKind = ReturnType<typeof channelKind>;
export type ProviderSetupMode = ReturnType<typeof setupMode>;

export type ProviderDetails =
  | {
      provider: "telegram";
      bot_username: string | null;
      bot_name: string | null;
    }
  | {
      provider: "webhook";
      allow_http: boolean;
    }
  | {
      provider: "email";
      from_address: string | null;
    };

function decodeProviderDetails(value: unknown): ProviderDetails {
  const base = object({ provider: str })(value);
  if (base.provider === "telegram") {
    const { bot_username, bot_name } = object({
      bot_username: nullable(str),
      bot_name: nullable(str),
    })(value);
    return { provider: "telegram", bot_username, bot_name };
  }
  if (base.provider === "webhook") {
    const { allow_http } = object({ allow_http: bool })(value);
    return { provider: "webhook", allow_http };
  }
  if (base.provider === "email") {
    const { from_address } = object({ from_address: nullable(str) })(value);
    return { provider: "email", from_address };
  }
  throw Error(
    tr(
      "Не удалось прочитать настройки провайдера.",
      "Could not read provider settings.",
    ),
  );
}

export type ChannelMetadata =
  | {
      provider: "telegram";
      chat_type: string;
      chat_title: string | null;
      chat_username: string | null;
      message_thread_id: number | null;
    }
  | {
      provider: "webhook";
      url: string;
      secret_hint: string;
      timeout_secs: number;
    }
  | {
      provider: "email";
      email: string;
    };

function decodeChannelMetadata(value: unknown): ChannelMetadata {
  const base = object({ provider: str })(value);
  if (base.provider === "telegram") {
    const { chat_type, chat_title, chat_username, message_thread_id } = object({
      chat_type: str,
      chat_title: nullable(str),
      chat_username: nullable(str),
      message_thread_id: nullable(integer),
    })(value);
    return {
      provider: "telegram",
      chat_type,
      chat_title,
      chat_username,
      message_thread_id,
    };
  }
  if (base.provider === "webhook") {
    const { url, secret_hint, timeout_secs } = object({
      url: str,
      secret_hint: str,
      timeout_secs: count,
    })(value);
    return { provider: "webhook", url, secret_hint, timeout_secs };
  }
  if (base.provider === "email") {
    const { email } = object({ email: str })(value);
    return { provider: "email", email };
  }
  throw Error(
    tr(
      "Не удалось прочитать метаданные канала.",
      "Could not read channel metadata.",
    ),
  );
}

const channelProvider = object({
  kind: channelKind,
  configured: bool,
  setup_mode: setupMode,
  details: decodeProviderDetails,
});

const channelFields = {
  id,
  kind: channelKind,
  space_id: nullable(id),
  project_id: nullable(id),
  label: str,
  enabled: bool,
  events: list(str),
  metadata: decodeChannelMetadata,
  last_error: nullable(str),
  last_delivered_at: nullable(timestamp),
  created_at: timestamp,
};

const channelView = object(channelFields);
const channelWithSecret = object({
  ...channelFields,
  signing_secret: nullable(str),
});

const issuedLink = object({
  id,
  kind: channelKind,
  target_kind: linkTargetKind,
  token: str,
  deep_link: nullable(str),
  command: str,
  bot_username: nullable(str),
  expires_at: timestamp,
});

const testDelivery = object({
  ok: bool,
  error: nullable(str),
});

export type ChannelProviderStatus = ReturnType<typeof channelProvider>;
export type NotificationChannel = ReturnType<typeof channelView>;
export type NotificationChannelWithSecret = ReturnType<
  typeof channelWithSecret
>;
export type IssuedChannelLink = ReturnType<typeof issuedLink>;
export type LinkTargetKind = ReturnType<typeof linkTargetKind>;
export type TestChannelResult = ReturnType<typeof testDelivery>;

export const listChannelProviders = (account: string, signal?: AbortSignal) =>
  api("/api/channels/providers", {
    headers: { "X-Unidone-Account": account },
    ...(signal ? { signal } : {}),
  }).then(list(channelProvider));

export const listChannels = (
  account: string,
  signal?: AbortSignal,
  scope?: { spaceId?: string; projectId?: string },
) => {
  const params = new URLSearchParams();
  if (scope?.spaceId) params.set("space_id", scope.spaceId);
  if (scope?.projectId) params.set("project_id", scope.projectId);
  const query = params.toString();
  return api("/api/channels" + (query ? "?" + query : ""), {
    headers: { "X-Unidone-Account": account },
    ...(signal ? { signal } : {}),
  }).then(list(channelView));
};

export type CreateChannelDraft =
  | {
      kind: "webhook";
      label: string;
      url: string;
      events?: string[];
      timeout_secs?: number;
      space_id?: string | null;
      project_id?: string | null;
    }
  | {
      kind: "email";
      label?: string;
      email: string;
      events?: string[];
      space_id?: string | null;
      project_id?: string | null;
    };

export const createChannel = (account: string, draft: CreateChannelDraft) =>
  api("/api/channels", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(draft),
  }).then(channelWithSecret);

export const createChannelLink = (
  account: string,
  draft: {
    kind: "telegram";
    target_kind: LinkTargetKind;
    space_id?: string | null;
    project_id?: string | null;
  },
) =>
  api("/api/channels/link", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(draft),
  }).then(issuedLink);

export const updateChannel = (
  account: string,
  channelId: string,
  patch: {
    label?: string;
    enabled?: boolean;
    events?: string[];
    url?: string;
    timeout_secs?: number;
    rotate_secret?: boolean;
    email?: string;
  },
) =>
  api("/api/channels/" + channelId, {
    method: "PATCH",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(patch),
  }).then(channelWithSecret);

export const deleteChannel = (account: string, channelId: string) =>
  api("/api/channels/" + channelId, {
    method: "DELETE",
    headers: { "X-Unidone-Account": account },
  });

export const testChannel = (account: string, channelId: string) =>
  api("/api/channels/" + channelId + "/test", {
    method: "POST",
    headers: { "X-Unidone-Account": account },
  }).then(testDelivery);

// Helper space/project readers for InviteDialog in Profile (avoids cross-feature import)
const manageableSpace = object({
  id,
  name: str,
  role: oneOf("owner", "administrator", "member", "observer"),
});
const manageableProject = object({
  id,
  key: str,
  name: str,
  role: oneOf("administrator", "member", "observer"),
  archived_at: nullable(timestamp),
});

export type InviteSpaceOption = ReturnType<typeof manageableSpace>;
export type InviteProjectOption = ReturnType<typeof manageableProject>;

export const listManageableSpaces = (signal?: AbortSignal) =>
  api("/api/spaces", signal ? { signal } : {})
    .then(list(manageableSpace))
    .then((spaces) =>
      spaces.filter((s) => s.role === "owner" || s.role === "administrator"),
    );

export const listManageableProjects = (spaceId: string, signal?: AbortSignal) =>
  api("/api/spaces/" + spaceId + "/projects", signal ? { signal } : {})
    .then(list(manageableProject))
    .then((projects) =>
      projects.filter((p) => !p.archived_at && p.role === "administrator"),
    );

// --- Revocable iCalendar (.ics) Feed ---

const calendarFeedScope = oneOf("mine", "all");

export type CalendarFeedScope = ReturnType<typeof calendarFeedScope>;

const calendarFeedStatus = object({
  id,
  scope: calendarFeedScope,
  include_reminders: bool,
  created_at: timestamp,
});

const calendarFeedStatusResponse = object({
  feed: nullable(calendarFeedStatus),
});

const updatedCalendarFeedResponse = object({
  feed: calendarFeedStatus,
});

const issuedCalendarFeed = object({
  feed: calendarFeedStatus,
  token: str,
  path: str,
  url: nullable(str),
});

export type CalendarFeedStatus = ReturnType<typeof calendarFeedStatus>;
export type IssuedCalendarFeed = ReturnType<typeof issuedCalendarFeed>;

export function resolveCalendarFeedUrl(
  issued: Pick<IssuedCalendarFeed, "path" | "url">,
  origin: string,
): string {
  if (issued.url) return issued.url;
  const cleanOrigin = origin.replace(/\/+$/u, "");
  return `${cleanOrigin}${issued.path}`;
}

export const getCalendarFeed = (account: string, signal?: AbortSignal) =>
  api("/api/calendar/feed", {
    headers: { "X-Unidone-Account": account },
    ...(signal ? { signal } : {}),
  })
    .then(calendarFeedStatusResponse)
    .then((response) => response.feed);

export const issueCalendarFeed = (
  account: string,
  draft: { scope: CalendarFeedScope; include_reminders: boolean },
) =>
  api("/api/calendar/feed", {
    method: "POST",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(draft),
  }).then(issuedCalendarFeed);

export const updateCalendarFeed = (
  account: string,
  patch: { scope?: CalendarFeedScope; include_reminders?: boolean },
) =>
  api("/api/calendar/feed", {
    method: "PATCH",
    headers: {
      "X-Unidone-Account": account,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(patch),
  })
    .then(updatedCalendarFeedResponse)
    .then((response) => response.feed);

export const revokeCalendarFeed = (account: string) =>
  api("/api/calendar/feed", {
    method: "DELETE",
    headers: { "X-Unidone-Account": account },
  });
