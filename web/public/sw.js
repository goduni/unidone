self.addEventListener("install", (event) => {
  if (typeof self.skipWaiting === "function") {
    event.waitUntil(self.skipWaiting());
  }
});

self.addEventListener("activate", (event) => {
  if (typeof self.clients?.claim === "function") {
    event.waitUntil(self.clients.claim());
  }
});

const LOCALE_CACHE_NAME = "unidone-prefs";
const LOCALE_CACHE_KEY = "/__unidone_locale";

function detectNavigatorLocale() {
  const candidates =
    Array.isArray(self.navigator?.languages) &&
    self.navigator.languages.length > 0
      ? self.navigator.languages
      : self.navigator?.language
        ? [self.navigator.language]
        : [];
  for (const tag of candidates) {
    const primary = String(tag).trim().split(/[-_]/u)[0]?.toLowerCase();
    if (primary === "ru") return "ru";
    if (primary === "en") return "en";
  }
  return candidates.length > 0 ? "en" : "ru";
}

async function readSavedLocale() {
  if (typeof self.caches === "undefined") return null;
  try {
    const cache = await self.caches.open(LOCALE_CACHE_NAME);
    const match = await cache.match(LOCALE_CACHE_KEY);
    if (!match) return null;
    const value = (await match.text()).trim().toLowerCase();
    return value === "ru" || value === "en" ? value : null;
  } catch {
    return null;
  }
}

async function pushBody() {
  const locale = (await readSavedLocale()) ?? detectNavigatorLocale();
  return locale === "ru"
    ? "Во входящих появились новые уведомления."
    : "You have new notifications in your inbox.";
}

self.addEventListener("push", (event) => {
  event.waitUntil(
    pushBody().then((body) =>
      self.registration.showNotification("Unidone", {
        body,
        icon: "/icon-192.png",
        tag: "unidone-inbox",
        renotify: true,
      }),
    ),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(openInbox());
});

async function openInbox() {
  const inbox = new URL("/inbox", self.location.origin).href;
  const windows = await self.clients.matchAll({
    type: "window",
    includeUncontrolled: true,
  });
  const existing = windows.find((client) => client.url === inbox);
  if (existing) {
    const refreshed = await existing.navigate(inbox);
    if (refreshed) return refreshed.focus();
  }
  return self.clients.openWindow(inbox);
}

// Preserve an existing opt-in when the browser replaces its endpoint.
self.addEventListener("pushsubscriptionchange", (event) => {
  if (event.oldSubscription)
    event.waitUntil(renew(event.oldSubscription, event.newSubscription));
});
async function renew(previous, replacement) {
  const session = await fetch("/api/auth/session", {
    credentials: "same-origin",
    cache: "no-store",
  });
  if (!session.ok) return;
  const user = await session.json();
  if (Notification.permission !== "granted") return;
  const next =
    replacement ??
    (await self.registration.pushManager.subscribe(previous.options));
  if (next.endpoint === previous.endpoint) return;
  await fetch("/api/push/subscription", {
    method: "PUT",
    credentials: "same-origin",
    headers: {
      "Content-Type": "application/json",
      "X-Unidone-Account": user.id,
    },
    body: JSON.stringify({
      endpoint: next.endpoint,
      previous_endpoint: previous.endpoint,
    }),
  });
}
