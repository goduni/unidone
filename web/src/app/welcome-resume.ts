const STORAGE_KEY = "unidone-welcome-resume";

export function saveWelcomeResume(accountId: string, nextHref: string) {
  try {
    sessionStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ accountId, href: nextHref }),
    );
  } catch {
    /* Storage may be unavailable in restricted contexts. */
  }
}

export function readWelcomeResume(accountId: string): string | null {
  try {
    const raw = sessionStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    if (
      typeof parsed === "object" &&
      parsed !== null &&
      "accountId" in parsed &&
      "href" in parsed &&
      parsed.accountId === accountId &&
      typeof parsed.href === "string" &&
      parsed.href.startsWith("/welcome?")
    ) {
      return parsed.href;
    }
  } catch {
    /* Ignore malformed or inaccessible session storage. */
  }
  return null;
}

export function clearWelcomeResume() {
  try {
    sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    /* Storage may be unavailable in restricted contexts. */
  }
}
