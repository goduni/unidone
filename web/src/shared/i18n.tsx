import { useSyncExternalStore } from "react";

export type Locale = "ru" | "en";

export const LOCALE_STORAGE_KEY = "unidone_locale";
export const LOCALE_CACHE_NAME = "unidone-prefs";
export const LOCALE_CACHE_KEY = "/__unidone_locale";
export const SUPPORTED_LOCALES: readonly Locale[] = ["ru", "en"];

const listeners = new Set<() => void>();
const serverSyncListeners = new Set<() => void>();
let userOverrodeInSession = false;
let serverLocaleVersion = 0;

export function parseLocale(raw: unknown): Locale | null {
  if (typeof raw !== "string") return null;
  const primary = raw.trim().split(/[-_]/u)[0]?.toLowerCase() ?? "";
  if (primary === "ru") return "ru";
  if (primary === "en") return "en";
  return null;
}

export function detectInitialLocale(): Locale {
  if (typeof localStorage !== "undefined") {
    try {
      const stored = parseLocale(localStorage.getItem(LOCALE_STORAGE_KEY));
      if (stored) return stored;
    } catch {
      /* Storage may be unavailable in restricted contexts. */
    }
  }
  if (typeof document === "undefined" || typeof navigator === "undefined") {
    return "ru";
  }
  const candidates =
    Array.isArray(navigator.languages) && navigator.languages.length > 0
      ? navigator.languages
      : navigator.language
        ? [navigator.language]
        : [];
  for (const tag of candidates) {
    const matched = parseLocale(tag);
    if (matched) return matched;
  }
  return candidates.length > 0 ? "en" : "ru";
}

let currentLocale: Locale = detectInitialLocale();

function persistLocaleForServiceWorker(locale: Locale) {
  if (typeof caches === "undefined" || typeof Response === "undefined") return;
  void caches
    .open(LOCALE_CACHE_NAME)
    .then((cache) => cache.put(LOCALE_CACHE_KEY, new Response(locale)))
    .catch(() => {
      /* CacheStorage may be unavailable in restricted contexts. */
    });
}

function applyDocumentLocale(locale: Locale) {
  persistLocaleForServiceWorker(locale);
  if (typeof document === "undefined") return;
  document.documentElement.lang = locale;
  document.documentElement.dataset.locale = locale;
}

applyDocumentLocale(currentLocale);

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getLocale(): Locale {
  return currentLocale;
}

export function setLocale(next: Locale, markManual = true) {
  if (markManual) userOverrodeInSession = true;
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem(LOCALE_STORAGE_KEY, next);
    } catch {
      /* Ignore storage quota/privacy mode errors. */
    }
  }
  applyDocumentLocale(next);
  if (next === currentLocale) return;
  currentLocale = next;
  for (const listener of listeners) listener();
}

export function syncLocaleFromAccount(locale: Locale | undefined) {
  if (!locale || userOverrodeInSession) return;
  setLocale(locale, false);
}

export type LocaleSnapshot = {
  locale: Locale;
  manualOverride: boolean;
  stored: string | null;
};

export function snapshotLocaleState(): LocaleSnapshot {
  let stored: string | null = null;
  if (typeof localStorage !== "undefined") {
    try {
      stored = localStorage.getItem(LOCALE_STORAGE_KEY);
    } catch {
      stored = null;
    }
  }
  return {
    locale: currentLocale,
    manualOverride: userOverrodeInSession,
    stored,
  };
}

export function restoreLocaleState(snapshot: LocaleSnapshot) {
  userOverrodeInSession = snapshot.manualOverride;
  if (typeof localStorage !== "undefined") {
    try {
      if (snapshot.stored === null) {
        localStorage.removeItem(LOCALE_STORAGE_KEY);
      } else {
        localStorage.setItem(LOCALE_STORAGE_KEY, snapshot.stored);
      }
    } catch {
      /* Ignore storage quota/privacy mode errors. */
    }
  }
  applyDocumentLocale(snapshot.locale);
  if (snapshot.locale === currentLocale) return;
  currentLocale = snapshot.locale;
  for (const listener of listeners) listener();
}

export function notifyServerLocaleSynced() {
  serverLocaleVersion += 1;
  for (const listener of serverSyncListeners) listener();
}

function subscribeServerSync(listener: () => void) {
  serverSyncListeners.add(listener);
  return () => {
    serverSyncListeners.delete(listener);
  };
}

export function useSyncedLocaleVersion(): number {
  return useSyncExternalStore(
    subscribeServerSync,
    () => serverLocaleVersion,
    () => serverLocaleVersion,
  );
}

export function resetLocaleForTests(locale: Locale) {
  userOverrodeInSession = false;
  serverLocaleVersion = 0;
  setLocale(locale, false);
}

export function useLocale(): Locale {
  return useSyncExternalStore(subscribe, getLocale, getLocale);
}

export function intlLocale(locale: Locale = currentLocale): "ru-RU" | "en-US" {
  return locale === "en" ? "en-US" : "ru-RU";
}

export function pick<T>(
  values: Record<Locale, T>,
  locale: Locale = currentLocale,
): T {
  return values[locale];
}

function interpolate(
  template: string,
  vars?: Record<string, string | number>,
): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/gu, (_, key: string) =>
    key in vars ? String(vars[key]) : `{${key}}`,
  );
}

export function tr(
  ru: string,
  en: string,
  vars?: Record<string, string | number>,
  locale: Locale = currentLocale,
): string {
  return interpolate(locale === "en" ? en : ru, vars);
}

const ruPluralRules = new Intl.PluralRules("ru-RU");
const enPluralRules = new Intl.PluralRules("en-US");

export function plural(
  count: number,
  ru: readonly [one: string, few: string, many: string],
  en: readonly [one: string, other: string],
  locale: Locale = currentLocale,
): string {
  const abs = Math.abs(count);
  if (locale === "en") {
    return enPluralRules.select(abs) === "one" ? en[0] : en[1];
  }
  const cat = ruPluralRules.select(abs);
  if (cat === "one") return ru[0];
  if (cat === "few") return ru[1];
  return ru[2];
}

export function useTr() {
  const locale = useLocale();
  return {
    locale,
    intl: intlLocale(locale),
    pick: <T,>(values: Record<Locale, T>) => values[locale],
    tr: (ru: string, en: string, vars?: Record<string, string | number>) =>
      tr(ru, en, vars, locale),
    plural: (
      count: number,
      ru: readonly [string, string, string],
      en: readonly [string, string],
    ) => plural(count, ru, en, locale),
  };
}

export function LocaleSwitch({
  onChange,
  className,
}: {
  onChange?: ((next: Locale) => void) | undefined;
  className?: string | undefined;
}) {
  const locale = useLocale();
  const next: Locale = locale === "ru" ? "en" : "ru";
  const label =
    locale === "ru"
      ? "Switch language to English"
      : "Переключить язык на русский";
  return (
    <button
      type="button"
      className={className ? `locale-switch ${className}` : "locale-switch"}
      aria-label={label}
      title={label}
      onClick={() => {
        if (onChange) {
          onChange(next);
        } else {
          setLocale(next);
        }
      }}
    >
      {locale.toUpperCase()}
    </button>
  );
}
