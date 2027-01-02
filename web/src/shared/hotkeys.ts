export type BoardShortcutAction = "create" | "filter" | "help";

const EDITABLE_SELECTOR = [
  "input",
  "textarea",
  "select",
  '[contenteditable=""]',
  '[contenteditable="true"]',
  '[contenteditable="plaintext-only"]',
  '[role="textbox"]',
  '[role="searchbox"]',
  '[role="combobox"]',
  '[role="spinbutton"]',
].join(", ");

const OPEN_OVERLAY_SELECTOR = [
  "dialog[open]",
  ".board-settings-popover[data-open]",
  ".row-menu-popover[data-open]",
  ".picker-menu",
].join(", ");

const ASCII_LETTER = /^[a-z]$/i;

export function isEditableTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== "object") return false;
  const candidate = target as {
    nodeType?: number;
    isContentEditable?: boolean;
    tagName?: string;
    closest?: (selector: string) => unknown;
    parentElement?: EventTarget | null;
  };
  if (candidate.nodeType === 3) {
    return isEditableTarget(candidate.parentElement ?? null);
  }
  if (candidate.isContentEditable) return true;
  if (typeof candidate.closest === "function") {
    return Boolean(candidate.closest(EDITABLE_SELECTOR));
  }
  const tag = candidate.tagName?.toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select";
}

export function isTypingContext(event: Pick<KeyboardEvent, "target">): boolean {
  if (isEditableTarget(event.target)) return true;
  if (typeof document !== "undefined") {
    return isEditableTarget(document.activeElement);
  }
  return false;
}

export function hasOpenOverlay(): boolean {
  if (typeof document === "undefined") return false;
  return Boolean(document.querySelector(OPEN_OVERLAY_SELECTOR));
}

export function isCommandPaletteShortcut(
  event: Pick<
    KeyboardEvent,
    | "defaultPrevented"
    | "ctrlKey"
    | "metaKey"
    | "altKey"
    | "shiftKey"
    | "key"
    | "code"
  >,
): boolean {
  if (
    event.defaultPrevented ||
    !(event.ctrlKey || event.metaKey) ||
    event.altKey ||
    event.shiftKey
  ) {
    return false;
  }
  const lower = event.key.toLowerCase();
  return (
    lower === "k" ||
    lower === "л" ||
    (event.code === "KeyK" && !ASCII_LETTER.test(event.key))
  );
}

export function matchBoardShortcut(
  event: Pick<
    KeyboardEvent,
    | "defaultPrevented"
    | "isComposing"
    | "ctrlKey"
    | "metaKey"
    | "altKey"
    | "shiftKey"
    | "repeat"
    | "key"
    | "code"
  >,
): BoardShortcutAction | null {
  if (
    event.defaultPrevented ||
    event.isComposing ||
    event.ctrlKey ||
    event.metaKey ||
    event.altKey ||
    event.repeat
  ) {
    return null;
  }
  if (event.key === "?" || (event.shiftKey && event.code === "Slash")) {
    return "help";
  }
  if (event.key === "/" || (!event.shiftKey && event.code === "Slash")) {
    return "filter";
  }
  if (event.shiftKey) return null;
  const lower = event.key.toLowerCase();
  if (
    lower === "c" ||
    lower === "с" ||
    (event.code === "KeyC" && !ASCII_LETTER.test(event.key))
  ) {
    return "create";
  }
  return null;
}

export function isMacPlatform(): boolean {
  return (
    typeof navigator !== "undefined" &&
    /Mac|iPhone|iPad/u.test(navigator.platform)
  );
}
