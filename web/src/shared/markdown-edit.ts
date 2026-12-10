export type SelectionRange = {
  start: number;
  end: number;
};

export type EditResult = {
  text: string;
  start: number;
  end: number;
};

export type FormatAction =
  "bold" | "italic" | "strike" | "code" | "link" | "ul" | "checklist" | "quote";

type LineAction = "ul" | "checklist" | "quote";

const LINE_FORMATS: Record<LineAction, { pattern: RegExp; prefix: string }> = {
  ul: { pattern: /^([ \t]*)[-*+]\s+/, prefix: "- " },
  checklist: {
    pattern: /^([ \t]*)(?:[-*+]|\d+[.)])\s+\[[ xX]\]\s+/,
    prefix: "- [ ] ",
  },
  quote: { pattern: /^([ \t]*)>\s+/, prefix: "> " },
};

function isHttpUrl(raw: string) {
  try {
    const parsed = new URL(raw);
    return parsed.protocol === "https:" || parsed.protocol === "http:";
  } catch {
    return false;
  }
}

function lineStartOf(text: string, offset: number) {
  if (offset <= 0) return 0;
  return text.lastIndexOf("\n", offset - 1) + 1;
}

function countAdjacent(
  text: string,
  index: number,
  char: string,
  step: -1 | 1,
) {
  let count = 0;
  let pos = index;
  while (pos >= 0 && pos < text.length && text[pos] === char) {
    count++;
    pos += step;
  }
  return count;
}

function hasSurroundingMarker(
  text: string,
  { start, end }: SelectionRange,
  marker: string,
) {
  const len = marker.length;
  if (
    start < len ||
    text.slice(start - len, start) !== marker ||
    text.slice(end, end + len) !== marker
  ) {
    return false;
  }
  if (marker === "*") {
    const left = countAdjacent(text, start - 1, "*", -1);
    const right = countAdjacent(text, end, "*", 1);
    return left % 2 === 1 && right % 2 === 1;
  }
  return true;
}

function hasInnerMarker(selected: string, marker: string) {
  const len = marker.length;
  if (
    selected.length < len * 2 ||
    !selected.startsWith(marker) ||
    !selected.endsWith(marker)
  ) {
    return false;
  }
  if (marker === "*") {
    const left = countAdjacent(selected, 0, "*", 1);
    const right = countAdjacent(selected, selected.length - 1, "*", -1);
    return left % 2 === 1 && right % 2 === 1;
  }
  return true;
}

function toggleInlineWrap(
  text: string,
  range: SelectionRange,
  marker: string,
): EditResult {
  const len = marker.length;
  const { start, end } = range;
  const selected = text.slice(start, end);
  if (hasSurroundingMarker(text, range, marker)) {
    return {
      text: text.slice(0, start - len) + selected + text.slice(end + len),
      start: start - len,
      end: end - len,
    };
  }
  if (hasInnerMarker(selected, marker)) {
    const inner = selected.slice(len, selected.length - len);
    return {
      text: text.slice(0, start) + inner + text.slice(end),
      start,
      end: start + inner.length,
    };
  }
  return {
    text: text.slice(0, start) + marker + selected + marker + text.slice(end),
    start: start + len,
    end: end + len,
  };
}

function applyCodeFormat(text: string, range: SelectionRange): EditResult {
  const selected = text.slice(range.start, range.end);
  if (!selected.includes("\n")) return toggleInlineWrap(text, range, "`");
  const prefix = "```\n";
  const suffix = "\n```";
  const next =
    text.slice(0, range.start) +
    prefix +
    selected +
    suffix +
    text.slice(range.end);
  return {
    text: next,
    start: range.start + prefix.length,
    end: range.start + prefix.length + selected.length,
  };
}

function applyLinkFormat(text: string, range: SelectionRange): EditResult {
  const selected = text.slice(range.start, range.end);
  if (selected && isHttpUrl(selected.trim())) {
    const url = selected.trim();
    const insertion = `[](${url})`;
    return {
      text: text.slice(0, range.start) + insertion + text.slice(range.end),
      start: range.start + 1,
      end: range.start + 1,
    };
  }
  const placeholder = "https://";
  const insertion = `[${selected}](${placeholder})`;
  const urlStart = range.start + selected.length + 3;
  return {
    text: text.slice(0, range.start) + insertion + text.slice(range.end),
    start: urlStart,
    end: urlStart + placeholder.length,
  };
}

function applyLinePrefix(
  text: string,
  range: SelectionRange,
  action: LineAction,
): EditResult {
  const blockStart = lineStartOf(text, range.start);
  const afterEnd = text.indexOf("\n", range.end);
  const blockEnd = afterEnd === -1 ? text.length : afterEnd;
  const lines = text.slice(blockStart, blockEnd).split("\n");
  const { pattern, prefix } = LINE_FORMATS[action];

  const nonEmpty = lines.filter((line) => line.trim().length > 0);
  const allMatched =
    nonEmpty.length > 0 && nonEmpty.every((line) => pattern.test(line));

  const updated = lines.map((line) => {
    if (allMatched) return line.replace(pattern, "$1");
    if (!line.trim() && lines.length > 1) return line;
    return prefix + line;
  });

  const replacement = updated.join("\n");
  const nextText =
    text.slice(0, blockStart) + replacement + text.slice(blockEnd);
  if (range.start === range.end && lines.length === 1) {
    const delta = replacement.length - (blockEnd - blockStart);
    const caret = Math.max(blockStart, range.start + delta);
    return { text: nextText, start: caret, end: caret };
  }
  return {
    text: nextText,
    start: blockStart,
    end: blockStart + replacement.length,
  };
}

export function applyMarkdownFormat(
  text: string,
  range: SelectionRange,
  action: FormatAction,
): EditResult {
  switch (action) {
    case "bold":
      return toggleInlineWrap(text, range, "**");
    case "italic":
      return toggleInlineWrap(text, range, "*");
    case "strike":
      return toggleInlineWrap(text, range, "~~");
    case "code":
      return applyCodeFormat(text, range);
    case "link":
      return applyLinkFormat(text, range);
    case "ul":
    case "checklist":
    case "quote":
      return applyLinePrefix(text, range, action);
  }
}

const CHECKLIST_LINE_RE = /^([ \t]*(?:[-*+]|\d+[.)])\s+)\[[ xX]\](\s+)(.*)$/;
const UL_LINE_RE = /^([ \t]*[-*+]\s+)(.*)$/;
const OL_LINE_RE = /^([ \t]*)(\d+)([.)]\s+)(.*)$/;
const QUOTE_LINE_RE = /^([ \t]*>\s+)(.*)$/;

function matchLineContinuation(
  beforeCaret: string,
): { rest: string; nextPrefix: string } | null {
  const check = CHECKLIST_LINE_RE.exec(beforeCaret);
  if (check) {
    return { rest: check[3]!, nextPrefix: check[1]! + "[ ]" + check[2]! };
  }
  const ul = UL_LINE_RE.exec(beforeCaret);
  if (ul) {
    return { rest: ul[2]!, nextPrefix: ul[1]! };
  }
  const ol = OL_LINE_RE.exec(beforeCaret);
  if (ol) {
    const nextNum = (Number.parseInt(ol[2]!, 10) || 1) + 1;
    return { rest: ol[4]!, nextPrefix: `${ol[1]!}${nextNum}${ol[3]!}` };
  }
  const quote = QUOTE_LINE_RE.exec(beforeCaret);
  if (quote) {
    return { rest: quote[2]!, nextPrefix: quote[1]! };
  }
  return null;
}

export function continueMarkdownList(
  text: string,
  range: SelectionRange,
): EditResult | null {
  if (range.start !== range.end) return null;
  const lineStart = lineStartOf(text, range.start);
  const lineEndIndex = text.indexOf("\n", range.start);
  const lineEnd = lineEndIndex === -1 ? text.length : lineEndIndex;
  const beforeCaret = text.slice(lineStart, range.start);
  const afterCaret = text.slice(range.start, lineEnd);

  const matched = matchLineContinuation(beforeCaret);
  if (!matched) return null;

  if (!(matched.rest + afterCaret).trim() && !afterCaret) {
    return {
      text: text.slice(0, lineStart) + text.slice(lineEnd),
      start: lineStart,
      end: lineStart,
    };
  }
  const insertion = "\n" + matched.nextPrefix;
  return {
    text: text.slice(0, range.start) + insertion + text.slice(range.start),
    start: range.start + insertion.length,
    end: range.start + insertion.length,
  };
}

export function pasteUrlAsMarkdownLink(
  text: string,
  range: SelectionRange,
  pasted: string,
): EditResult | null {
  if (range.start === range.end) return null;
  const url = pasted.trim();
  if (!url || /\s/.test(url) || !isHttpUrl(url)) return null;
  const selected = text.slice(range.start, range.end);
  if (!selected.trim() || isHttpUrl(selected.trim())) return null;
  const insertion = `[${selected}](${url})`;
  const end = range.start + insertion.length;
  return {
    text: text.slice(0, range.start) + insertion + text.slice(range.end),
    start: end,
    end,
  };
}

export function markdownShortcutAction(event: {
  key: string;
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}): FormatAction | null {
  if (!(event.ctrlKey || event.metaKey) || event.altKey) return null;
  const key = event.key.toLowerCase();
  const code = event.code ?? "";
  if (!event.shiftKey) {
    if (key === "b" || code === "KeyB") return "bold";
    if (key === "i" || code === "KeyI") return "italic";
    if (key === "e" || code === "KeyE") return "code";
    if (key === "k" || code === "KeyK") return "link";
  } else if (key === "x" || code === "KeyX") {
    return "strike";
  }
  return null;
}
