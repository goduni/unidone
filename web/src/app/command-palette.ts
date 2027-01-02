import type { IconName } from "../shared/ui";

export type PaletteGroup = "actions" | "navigation";

export type PaletteCommand = {
  id: string;
  group: PaletteGroup;
  label: string;
  detail?: string | undefined;
  shortcut?: string | undefined;
  icon: IconName;
  image?: string | null | undefined;
  keywords: string;
  href?: string | undefined;
  onSelect?: (() => void) | undefined;
  current?: boolean | undefined;
  showWhenEmpty?: boolean | undefined;
};

export function normalizeSearchText(value: string): string {
  return value.toLocaleLowerCase().replace(/ё/gu, "е").trim();
}

export function filterPaletteCommands(
  commands: readonly PaletteCommand[],
  query: string,
): PaletteCommand[] {
  const normalized = normalizeSearchText(query);
  if (!normalized) {
    return commands.filter((item) => item.showWhenEmpty !== false);
  }
  const tokens = normalized.split(/\s+/u).filter(Boolean);
  return commands.filter((item) => {
    const haystack = normalizeSearchText(
      `${item.label} ${item.detail ?? ""} ${item.keywords}`,
    );
    return tokens.every((token) => haystack.includes(token));
  });
}
