import { Fragment, type ReactNode } from "react";

type TextRenderer = (text: string, keyPrefix: string) => ReactNode;

type ListBlock =
  | { type: "ul"; items: ListItem[] }
  | { type: "ol"; start: number; items: ListItem[] };

type Block =
  | { type: "heading"; level: 1 | 2 | 3 | 4 | 5 | 6; text: string }
  | { type: "code"; lang: string; code: string }
  | { type: "hr" }
  | { type: "quote"; lines: string[] }
  | ListBlock
  | { type: "paragraph"; lines: string[] };

type ListItem = {
  text: string;
  checkbox?: { checked: boolean; index: number };
  children: ListBlock[];
};

const FENCE_RE = /^\s*(```+|~~~+)(.*)$/;
const HEADING_RE = /^(#{1,6})\s+(.+?)\s*#*\s*$/;
const HR_RE = /^\s*(?:---+|\*\*\*+|___+)\s*$/;
const QUOTE_RE = /^\s*>\s?(.*)$/;
const UL_RE = /^([ \t]*)[-*+]\s+(.*)$/;
const OL_RE = /^([ \t]*)(\d+)[.)]\s+(.*)$/;
const CHECKBOX_PREFIX_RE = /^\[([ xX])\](?:\s+(.*)|$)/;
const TASK_LINE_RE = /^(\s*(?:[-*+]|\d+[.)])\s+\[)([ xX])(\](?:\s|$))/;

export function toggleMarkdownCheckbox(source: string, targetIndex: number) {
  if (targetIndex < 0) return source;
  const lines = source.split("\n");
  let fence: { char: string; len: number } | null = null;
  let index = 0;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (fence) {
      if (isClosingFence(line, fence)) fence = null;
      continue;
    }
    const open = matchOpenFence(line);
    if (open) {
      fence = open;
      continue;
    }
    const match = TASK_LINE_RE.exec(line);
    if (!match) continue;
    if (index === targetIndex) {
      const nextMark = match[2] === " " ? "x" : " ";
      lines[i] = match[1]! + nextMark + match[3]! + line.slice(match[0].length);
      return lines.join("\n");
    }
    index++;
  }
  return source;
}

function indentWidth(leading: string) {
  let width = 0;
  for (const ch of leading) width += ch === "\t" ? 2 : 1;
  return width;
}

function matchListLine(line: string) {
  const ul = UL_RE.exec(line);
  if (ul) {
    return {
      kind: "ul" as const,
      indent: indentWidth(ul[1]!),
      start: 1,
      text: ul[2]!,
    };
  }
  const ol = OL_RE.exec(line);
  if (ol) {
    return {
      kind: "ol" as const,
      indent: indentWidth(ol[1]!),
      start: Number.parseInt(ol[2]!, 10) || 1,
      text: ol[3]!,
    };
  }
  return null;
}

function matchOpenFence(line: string) {
  const match = FENCE_RE.exec(line);
  if (!match) return null;
  const marker = match[1]!;
  const info = match[2] ?? "";
  if (marker[0] === "`" && info.includes("`")) return null;
  const lang = info.trim().split(/\s+/)[0] ?? "";
  return { char: marker[0]!, len: marker.length, lang };
}

function isClosingFence(line: string, fence: { char: string; len: number }) {
  const trimmed = line.trim();
  if (trimmed.length < fence.len) return false;
  for (let i = 0; i < trimmed.length; i++) {
    if (trimmed[i] !== fence.char) return false;
  }
  return true;
}

function isBlockStart(line: string) {
  return (
    FENCE_RE.test(line) ||
    HEADING_RE.test(line) ||
    HR_RE.test(line) ||
    QUOTE_RE.test(line) ||
    UL_RE.test(line) ||
    OL_RE.test(line)
  );
}

function parseListItem(
  raw: string,
  checkboxCounter: { next: number },
): ListItem {
  const check = CHECKBOX_PREFIX_RE.exec(raw);
  if (!check) return { text: raw, children: [] };
  return {
    text: check[2] ?? "",
    checkbox: {
      checked: check[1] !== " ",
      index: checkboxCounter.next++,
    },
    children: [],
  };
}

function parseList(
  lines: string[],
  startIndex: number,
  checkboxCounter: { next: number },
): { block: ListBlock; nextIndex: number } {
  const first = matchListLine(lines[startIndex]!)!;
  const baseIndent = first.indent;
  const kind = first.kind;
  const start = first.start;
  const items: ListItem[] = [];
  let i = startIndex;

  while (i < lines.length) {
    const matched = matchListLine(lines[i]!);
    if (!matched) break;
    if (matched.indent < baseIndent) break;
    if (matched.indent > baseIndent) {
      const parent = items.at(-1);
      if (!parent) break;
      const nested = parseList(lines, i, checkboxCounter);
      parent.children.push(nested.block);
      i = nested.nextIndex;
      continue;
    }
    if (matched.kind !== kind) break;
    items.push(parseListItem(matched.text, checkboxCounter));
    i++;
  }

  return {
    block: kind === "ul" ? { type: "ul", items } : { type: "ol", start, items },
    nextIndex: i,
  };
}

function parseBlocks(
  source: string,
  checkboxCounter: { next: number },
): Block[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i]!;
    if (!line.trim()) {
      i++;
      continue;
    }

    const fence = matchOpenFence(line);
    if (fence) {
      const codeLines: string[] = [];
      i++;
      while (i < lines.length && !isClosingFence(lines[i]!, fence)) {
        codeLines.push(lines[i]!);
        i++;
      }
      if (i < lines.length) i++;
      blocks.push({
        type: "code",
        lang: fence.lang,
        code: codeLines.join("\n"),
      });
      continue;
    }

    const heading = HEADING_RE.exec(line);
    if (heading) {
      const level = heading[1]!.length as 1 | 2 | 3 | 4 | 5 | 6;
      blocks.push({ type: "heading", level, text: heading[2]! });
      i++;
      continue;
    }

    if (HR_RE.test(line)) {
      blocks.push({ type: "hr" });
      i++;
      continue;
    }

    if (QUOTE_RE.test(line)) {
      const quoteLines: string[] = [];
      while (i < lines.length) {
        const match = QUOTE_RE.exec(lines[i]!);
        if (!match) break;
        quoteLines.push(match[1]!);
        i++;
      }
      blocks.push({ type: "quote", lines: quoteLines });
      continue;
    }

    if (matchListLine(line)) {
      const parsed = parseList(lines, i, checkboxCounter);
      blocks.push(parsed.block);
      i = parsed.nextIndex;
      continue;
    }

    const paragraphLines: string[] = [line];
    i++;
    while (i < lines.length && lines[i]!.trim() && !isBlockStart(lines[i]!)) {
      paragraphLines.push(lines[i]!);
      i++;
    }
    blocks.push({ type: "paragraph", lines: paragraphLines });
  }

  return blocks;
}

function safeHref(raw: string): { href: string; external: boolean } | null {
  if (raw.startsWith("/") && !raw.startsWith("//")) {
    return { href: raw, external: false };
  }
  try {
    const parsed = new URL(raw);
    if (
      parsed.protocol === "https:" ||
      parsed.protocol === "http:" ||
      parsed.protocol === "mailto:"
    ) {
      return { href: parsed.href, external: true };
    }
  } catch {
    return null;
  }
  return null;
}

function trimUrlSuffix(raw: string) {
  let url = raw;
  while (url.length > 0) {
    const last = url.at(-1)!;
    if (/[.,;:!?]/.test(last)) {
      url = url.slice(0, -1);
      continue;
    }
    if (last === ")") {
      const opens = (url.match(/\(/g) ?? []).length;
      const closes = (url.match(/\)/g) ?? []).length;
      if (closes > opens) {
        url = url.slice(0, -1);
        continue;
      }
    }
    break;
  }
  return url;
}

const INLINE_RE =
  /`([^`\n]+)`|\[([^\]\n]+)\]\(([^)\s]+)\)|(https?:\/\/[^\s<]+)|\*\*([^*\n]+?)\*\*|~~([^~\n]+?)~~|(?<!\*)\*(?!\s)([^*\n]+?)(?<!\s)\*(?!\*)/g;

function renderInline(
  text: string,
  keyPrefix: string,
  renderText?: TextRenderer,
): ReactNode {
  const nodes: ReactNode[] = [];
  let cursor = 0;
  let tokenIndex = 0;

  for (const match of text.matchAll(INLINE_RE)) {
    const start = match.index;
    if (start > cursor) {
      const plain = text.slice(cursor, start);
      nodes.push(
        <Fragment key={keyPrefix + "t" + tokenIndex++}>
          {renderText ? renderText(plain, keyPrefix + "r" + tokenIndex) : plain}
        </Fragment>,
      );
    }

    const [full, code, linkLabel, linkUrl, bareUrl, strong, strike, italic] =
      match;
    const key = keyPrefix + "m" + tokenIndex++;

    if (code !== undefined) {
      nodes.push(
        <code key={key} className="md-code">
          {code}
        </code>,
      );
      cursor = start + full.length;
    } else if (linkLabel !== undefined && linkUrl !== undefined) {
      const link = safeHref(linkUrl);
      if (link) {
        nodes.push(
          <a
            key={key}
            className="md-link"
            href={link.href}
            target={link.external ? "_blank" : undefined}
            rel={link.external ? "noopener noreferrer" : undefined}
            onClick={(e) => e.stopPropagation()}
          >
            {renderInline(linkLabel, key + "-")}
          </a>,
        );
      } else {
        nodes.push(full);
      }
      cursor = start + full.length;
    } else if (bareUrl !== undefined) {
      const trimmed = trimUrlSuffix(bareUrl);
      const link = safeHref(trimmed);
      if (link) {
        nodes.push(
          <a
            key={key}
            className="md-link"
            href={link.href}
            target="_blank"
            rel="noopener noreferrer"
            onClick={(e) => e.stopPropagation()}
          >
            {trimmed}
          </a>,
        );
        cursor = start + trimmed.length;
      } else {
        nodes.push(bareUrl);
        cursor = start + full.length;
      }
    } else if (strong !== undefined) {
      nodes.push(
        <strong key={key}>
          {renderInline(strong, key + "-", renderText)}
        </strong>,
      );
      cursor = start + full.length;
    } else if (strike !== undefined) {
      nodes.push(
        <del key={key}>{renderInline(strike, key + "-", renderText)}</del>,
      );
      cursor = start + full.length;
    } else if (italic !== undefined) {
      nodes.push(
        <em key={key}>{renderInline(italic, key + "-", renderText)}</em>,
      );
      cursor = start + full.length;
    } else {
      nodes.push(full);
      cursor = start + full.length;
    }
  }

  if (cursor < text.length) {
    const rest = text.slice(cursor);
    nodes.push(
      <Fragment key={keyPrefix + "end"}>
        {renderText ? renderText(rest, keyPrefix + "e") : rest}
      </Fragment>,
    );
  }
  return nodes;
}

function renderLines(
  lines: string[],
  keyPrefix: string,
  renderText?: TextRenderer,
) {
  return lines.map((line, idx) => (
    <Fragment key={keyPrefix + "l" + idx}>
      {idx > 0 && <br />}
      {renderInline(line, keyPrefix + "l" + idx + "-", renderText)}
    </Fragment>
  ));
}

function renderListBlock(
  block: ListBlock,
  key: string,
  renderText?: TextRenderer,
  onToggleCheckbox?: (index: number) => void,
): ReactNode {
  if (block.type === "ol") {
    return (
      <ol key={key} className="md-list md-ol" start={block.start}>
        {renderListItems(block.items, key + "-", renderText, onToggleCheckbox)}
      </ol>
    );
  }
  const hasChecks = block.items.some((entry) => entry.checkbox);
  return (
    <ul key={key} className={hasChecks ? "md-list md-checklist" : "md-list"}>
      {renderListItems(block.items, key + "-", renderText, onToggleCheckbox)}
    </ul>
  );
}

function renderListItems(
  items: ListItem[],
  keyPrefix: string,
  renderText?: TextRenderer,
  onToggleCheckbox?: (index: number) => void,
) {
  return items.map((entry, idx) => {
    const key = keyPrefix + "i" + idx;
    const inline = renderInline(entry.text, key + "-", renderText);
    const nested = entry.children.map((child, childIdx) =>
      renderListBlock(
        child,
        key + "n" + childIdx,
        renderText,
        onToggleCheckbox,
      ),
    );
    if (!entry.checkbox) {
      return (
        <li key={key}>
          {inline}
          {nested}
        </li>
      );
    }
    const { checked, index } = entry.checkbox;
    return (
      <li
        key={key}
        className="md-check-item"
        data-checked={checked || undefined}
      >
        <label className="md-check">
          <input
            type="checkbox"
            checked={checked}
            disabled={!onToggleCheckbox}
            onChange={() => onToggleCheckbox?.(index)}
          />
          <span>{inline}</span>
        </label>
        {nested}
      </li>
    );
  });
}

const MAX_QUOTE_DEPTH = 12;

function renderBlocks(
  blocks: Block[],
  keyPrefix: string,
  renderText?: TextRenderer,
  onToggleCheckbox?: (index: number) => void,
  quoteDepth = 0,
): ReactNode {
  return blocks.map((block, idx) => {
    const key = keyPrefix + "b" + idx;
    switch (block.type) {
      case "heading": {
        const inner = renderInline(block.text, key + "-", renderText);
        if (block.level === 1)
          return (
            <h3 key={key} className="md-heading" data-level="1">
              {inner}
            </h3>
          );
        if (block.level === 2)
          return (
            <h4 key={key} className="md-heading" data-level="2">
              {inner}
            </h4>
          );
        if (block.level === 3)
          return (
            <h5 key={key} className="md-heading" data-level="3">
              {inner}
            </h5>
          );
        return (
          <h6 key={key} className="md-heading" data-level="3">
            {inner}
          </h6>
        );
      }
      case "code":
        return (
          <pre key={key} className="md-pre">
            <code data-lang={block.lang || undefined}>{block.code}</code>
          </pre>
        );
      case "hr":
        return <hr key={key} className="md-hr" />;
      case "quote": {
        if (quoteDepth >= MAX_QUOTE_DEPTH) {
          return (
            <blockquote key={key} className="md-quote">
              <p className="md-p">
                {renderLines(block.lines, key + "q-", renderText)}
              </p>
            </blockquote>
          );
        }
        const quotedCounter = { next: 0 };
        return (
          <blockquote key={key} className="md-quote">
            {renderBlocks(
              parseBlocks(block.lines.join("\n"), quotedCounter),
              key + "q",
              renderText,
              undefined,
              quoteDepth + 1,
            )}
          </blockquote>
        );
      }
      case "ul":
      case "ol":
        return renderListBlock(block, key, renderText, onToggleCheckbox);
      case "paragraph":
        return (
          <p key={key} className="md-p">
            {renderLines(block.lines, key + "-", renderText)}
          </p>
        );
    }
  });
}

export function Markdown({
  text,
  renderText,
  onToggleCheckbox,
  className,
}: {
  text: string;
  renderText?: TextRenderer | undefined;
  onToggleCheckbox?: ((index: number) => void) | undefined;
  className?: string | undefined;
}) {
  const checkboxCounter = { next: 0 };
  const blocks = parseBlocks(text, checkboxCounter);
  return (
    <div className={className ? "markdown " + className : "markdown"}>
      {renderBlocks(blocks, "md-", renderText, onToggleCheckbox)}
    </div>
  );
}
