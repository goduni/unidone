import { useSyncExternalStore } from "react";
import { useTr } from "./i18n";
import { IconButton } from "./ui";

export type ThemeMode = "light" | "dark";

const listeners = new Set<() => void>();

export function getTheme(): ThemeMode {
  if (typeof document === "undefined") return "light";
  return document.documentElement.dataset.theme === "dark" ? "dark" : "light";
}

export function setTheme(next: ThemeMode): void {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = next;
  }
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem("theme", next);
    } catch {
      /* Storage may be unavailable in restricted contexts. */
    }
  }
  for (const listener of listeners) listener();
}

export function toggleTheme(): ThemeMode {
  const next: ThemeMode = getTheme() === "dark" ? "light" : "dark";
  setTheme(next);
  return next;
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useTheme(): ThemeMode {
  return useSyncExternalStore(subscribe, getTheme, () => "light");
}

export function Theme() {
  const { tr } = useTr();
  const dark = useTheme() === "dark";
  return (
    <IconButton
      icon={dark ? "sun" : "moon"}
      label={
        dark
          ? tr("Светлая тема", "Light theme")
          : tr("Тёмная тема", "Dark theme")
      }
      onClick={() => {
        toggleTheme();
      }}
    />
  );
}
