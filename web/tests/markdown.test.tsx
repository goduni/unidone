import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { Markdown, toggleMarkdownCheckbox } from "../src/shared/markdown";
import {
  applyMarkdownFormat,
  continueMarkdownList,
  markdownShortcutAction,
  pasteUrlAsMarkdownLink,
} from "../src/shared/markdown-edit";
import { TaskRichText } from "../src/features/tasks/rich-text";
import {
  activityPage,
  describeActivity,
  taskActivity,
} from "../src/features/tasks/activity";
import {
  comment,
  compareTimestamps,
} from "../src/features/tasks/comment-threads";

test("toggleMarkdownCheckbox toggles nested and top-level checkboxes outside code fences", () => {
  const source = [
    "- [ ] First",
    "  - [ ] Nested",
    '```md title="demo.md"',
    "- [ ] Code example",
    "```",
    "- [x] Second",
    "1. [ ] Third",
  ].join("\n");

  expect(toggleMarkdownCheckbox(source, 0)).toContain("- [x] First");
  expect(toggleMarkdownCheckbox(source, 1)).toContain("  - [x] Nested");
  expect(toggleMarkdownCheckbox(source, 2)).toContain("- [ ] Second");
  expect(toggleMarkdownCheckbox(source, 2)).toContain("- [ ] Code example");
  expect(toggleMarkdownCheckbox(source, 3)).toContain("1. [x] Third");
  expect(toggleMarkdownCheckbox(source, 99)).toBe(source);
});

test("Markdown renders h1-h6, nested lists, checklists, code blocks, quotes, and internal/external links", () => {
  const html = renderToStaticMarkup(
    <Markdown
      text={[
        "# Заголовок",
        "#### Подзаголовок",
        "",
        "Текст с **жирным**, *курсивом*, ~~зачёркнутым~~ и `кодом`.",
        "",
        "- [ ] Сделать шаг",
        "  - [x] Вложенный шаг",
        "- [x] Готово",
        "",
        "> Цитата",
        "",
        '```ts title="sample.ts"',
        "const x = 1;",
        "```",
        "",
        "[Docs](https://example.com), [Внутри](/spaces/s1/projects/p1) и [Bad](javascript:alert(1))",
      ].join("\n")}
    />,
  );
  expect(html).toContain(
    '<h3 class="md-heading" data-level="1">Заголовок</h3>',
  );
  expect(html).toContain(
    '<h6 class="md-heading" data-level="3">Подзаголовок</h6>',
  );
  expect(html).toContain("<strong>жирным</strong>");
  expect(html).toContain("<em>курсивом</em>");
  expect(html).toContain("<del>зачёркнутым</del>");
  expect(html).toContain('<code class="md-code">кодом</code>');
  expect(html).toContain("Вложенный шаг");
  expect(html).toContain('<blockquote class="md-quote">');
  expect(html).toContain('data-lang="ts"');
  expect(html).toContain(
    '<a class="md-link" href="https://example.com/" target="_blank" rel="noopener noreferrer">Docs</a>',
  );
  expect(html).toContain(
    '<a class="md-link" href="/spaces/s1/projects/p1">Внутри</a>',
  );
  expect(html).not.toContain('href="javascript:');
});

test("TaskRichText renders @mentions and local task key chips with status, without nesting anchors", () => {
  const html = renderToStaticMarkup(
    <TaskRichText
      text="Смотри WEB-42, `WEB-42`, [WEB-42](https://example.com) и уточни у @alex."
      context={{
        project: "/spaces/s1/projects/p1",
        people: [
          {
            user_id: "u1",
            login: "alex",
            name: "Alex",
            is_active: true,
            is_bot: false,
            avatar_url: null,
          },
        ],
        tasks: [
          {
            id: "t42",
            reference: "WEB-42",
            title: "Починить верстку",
            column_id: "col-progress",
            is_complete: false,
          },
        ],
        columnsById: new Map([["col-progress", "В работе"]]),
      }}
      mentionIds={["u1"]}
    />,
  );
  expect(html).toContain('href="/spaces/s1/projects/p1/tasks/t42"');
  expect(html).toContain("Починить верстку");
  expect(html).toContain('<span class="task-key-status">В работе</span>');
  expect(html).toContain('<code class="md-code">WEB-42</code>');
  expect(html).toContain(
    '<a class="md-link" href="https://example.com/" target="_blank" rel="noopener noreferrer">WEB-42</a>',
  );
  expect(html).toContain('href="/spaces/s1/projects/p1/members/u1"');
  expect(html).toContain("@alex");
});

test("comment decoder strictly requires reactions array and preserves sub-millisecond order", () => {
  const base = {
    id: "c1",
    body: "Привет",
    mention_ids: [],
    author: { user_id: "u1", name: "Alex", login: "alex", is_bot: false },
    created_at: "2026-12-06T03:00:00.000100Z",
    edited_at: null,
    reply_to_id: null,
    attachments: [],
    reactions: [
      { emoji: "👍", count: 2, reacted: true, user_ids: ["u1", "u2"] },
    ],
    permissions: { update: { allowed: true }, delete: { allowed: true } },
  };
  expect(comment(base).reactions).toEqual([
    { emoji: "👍", count: 2, reacted: true, user_ids: ["u1", "u2"] },
  ]);
  expect(
    compareTimestamps(
      "2026-12-06T03:00:00.000100Z",
      "z",
      "2026-12-06T03:00:00.000200Z",
      "a",
    ),
  ).toBeLessThan(0);
});

test("activityPage decodes paginated activity and describeActivity formats entries in Russian", () => {
  const actor = { user_id: "u1", login: "alex", name: "Alex", is_bot: false };
  const make = (kind: string, details: Record<string, unknown>) =>
    taskActivity({
      id: "a1",
      kind,
      actor,
      details,
      created_at: "2026-12-06T03:00:00Z",
    });

  const page = activityPage({
    activities: [
      {
        id: "a1",
        kind: "created",
        actor,
        details: { column: "К работе" },
        created_at: "2026-12-06T03:00:00Z",
      },
    ],
    next_cursor: "123_a1",
  });
  expect(page.next_cursor).toBe("123_a1");
  expect(describeActivity(page.activities[0]!)).toBe(
    "создал(а) задачу в колонке «К работе»",
  );
  expect(
    describeActivity(
      make("status_changed", { from: "К работе", to: "В работе" }),
    ),
  ).toBe("перенёс(ла) задачу из «К работе» в «В работе»");
  expect(
    describeActivity(make("priority_changed", { from: "low", to: "urgent" })),
  ).toContain("→");
  expect(
    describeActivity(
      make("labels_changed", { added: ["bug"], removed: ["wip"] }),
    ),
  ).toBe("добавил(а) метки: bug; убрал(а) метки: wip");
});

test("applyMarkdownFormat toggles inline markers, code blocks, links, and list prefixes", () => {
  const bold = applyMarkdownFormat("привет мир", { start: 7, end: 10 }, "bold");
  expect(bold.text).toBe("привет **мир**");
  const unbold = applyMarkdownFormat(
    bold.text,
    { start: bold.start, end: bold.end },
    "bold",
  );
  expect(unbold.text).toBe("привет мир");

  const block = applyMarkdownFormat("a\nb", { start: 0, end: 3 }, "code");
  expect(block.text).toBe("```\na\nb\n```");

  const link = applyMarkdownFormat("дока", { start: 0, end: 4 }, "link");
  expect(link.text).toBe("[дока](https://)");
  expect(link.text.slice(link.start, link.end)).toBe("https://");

  const checklist = applyMarkdownFormat(
    "первый\nвторой",
    { start: 0, end: 13 },
    "checklist",
  );
  expect(checklist.text).toBe("- [ ] первый\n- [ ] второй");
  const unchecked = applyMarkdownFormat(
    checklist.text,
    { start: 0, end: checklist.text.length },
    "checklist",
  );
  expect(unchecked.text).toBe("первый\nвторой");

  // Leading newline at start=0 must not corrupt text.
  const leadingNewline = applyMarkdownFormat(
    "\nfoo",
    { start: 0, end: 0 },
    "ul",
  );
  expect(leadingNewline.text).toBe("- \nfoo");

  // Bold + italic must combine into ***word*** and toggle italic back to **word**.
  const boldItalic = applyMarkdownFormat(
    "**мир**",
    { start: 2, end: 5 },
    "italic",
  );
  expect(boldItalic.text).toBe("***мир***");
  const backToBold = applyMarkdownFormat(
    boldItalic.text,
    { start: boldItalic.start, end: boldItalic.end },
    "italic",
  );
  expect(backToBold.text).toBe("**мир**");
});

test("continueMarkdownList continues and exits checklists, lists, and quotes", () => {
  const nextCheck = continueMarkdownList("- [x] Готово", {
    start: 12,
    end: 12,
  });
  expect(nextCheck?.text).toBe("- [x] Готово\n- [ ] ");

  const exitCheck = continueMarkdownList("- [ ] ", { start: 6, end: 6 });
  expect(exitCheck?.text).toBe("");

  const nextOrdered = continueMarkdownList("2. Второй", {
    start: 9,
    end: 9,
  });
  expect(nextOrdered?.text).toBe("2. Второй\n3. ");

  const nextQuote = continueMarkdownList("> мысль", { start: 7, end: 7 });
  expect(nextQuote?.text).toBe("> мысль\n> ");
});

test("pasteUrlAsMarkdownLink wraps selected text and markdownShortcutAction maps hotkeys", () => {
  const linked = pasteUrlAsMarkdownLink(
    "смотри доку тут",
    { start: 7, end: 11 },
    "https://example.com/docs",
  );
  expect(linked?.text).toBe("смотри [доку](https://example.com/docs) тут");
  expect(
    pasteUrlAsMarkdownLink(
      "https://a.com",
      { start: 0, end: 13 },
      "https://b.com",
    ),
  ).toBeNull();
  expect(
    markdownShortcutAction({
      key: "b",
      ctrlKey: false,
      metaKey: true,
      shiftKey: false,
      altKey: false,
    }),
  ).toBe("bold");
  expect(
    markdownShortcutAction({
      key: "k",
      ctrlKey: true,
      metaKey: false,
      shiftKey: false,
      altKey: false,
    }),
  ).toBe("link");
  // Russian keyboard layout matches via physical event.code.
  expect(
    markdownShortcutAction({
      key: "и",
      code: "KeyB",
      ctrlKey: true,
      metaKey: false,
      shiftKey: false,
      altKey: false,
    }),
  ).toBe("bold");
  expect(
    markdownShortcutAction({
      key: "л",
      code: "KeyK",
      ctrlKey: false,
      metaKey: true,
      shiftKey: false,
      altKey: false,
    }),
  ).toBe("link");
});

test("caps deeply nested blockquotes to prevent recursion overflow", () => {
  const deeplyNested = `${"> ".repeat(2000)}deep`;
  const html = renderToStaticMarkup(<Markdown text={deeplyNested} />);
  expect(html).toContain("deep");
  const count = (html.match(/<blockquote/g) ?? []).length;
  expect(count).toBeLessThanOrEqual(13);
});
