import { describe, expect, test } from "bun:test";
import {
  filterPaletteCommands,
  normalizeSearchText,
  type PaletteCommand,
} from "../src/app/command-palette";
import {
  isCommandPaletteShortcut,
  isEditableTarget,
  matchBoardShortcut,
} from "../src/shared/hotkeys";

function keyEvent(
  overrides: Partial<{
    defaultPrevented: boolean;
    isComposing: boolean;
    ctrlKey: boolean;
    metaKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
    repeat: boolean;
    key: string;
    code: string;
  }> = {},
) {
  return {
    defaultPrevented: false,
    isComposing: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    repeat: false,
    key: "",
    code: "",
    ...overrides,
  };
}

describe("hotkeys matching", () => {
  test("matches create, filter and help in EN and RU layouts", () => {
    expect(matchBoardShortcut(keyEvent({ key: "c", code: "KeyC" }))).toBe(
      "create",
    );
    expect(matchBoardShortcut(keyEvent({ key: "с", code: "KeyC" }))).toBe(
      "create",
    );
    expect(matchBoardShortcut(keyEvent({ key: "с" }))).toBe("create");
    expect(matchBoardShortcut(keyEvent({ key: "/", code: "Slash" }))).toBe(
      "filter",
    );
    expect(matchBoardShortcut(keyEvent({ key: ".", code: "Slash" }))).toBe(
      "filter",
    );
    expect(
      matchBoardShortcut(
        keyEvent({ key: "/", code: "Backslash", shiftKey: true }),
      ),
    ).toBe("filter");
    expect(
      matchBoardShortcut(keyEvent({ key: "?", code: "Slash", shiftKey: true })),
    ).toBe("help");
    expect(
      matchBoardShortcut(
        keyEvent({ key: "?", code: "Digit7", shiftKey: true }),
      ),
    ).toBe("help");
    expect(
      matchBoardShortcut(keyEvent({ key: ",", code: "Slash", shiftKey: true })),
    ).toBe("help");
  });

  test("ignores modifiers, repeat, composition, defaultPrevented and non-matching ASCII keys", () => {
    expect(
      matchBoardShortcut(keyEvent({ key: "c", code: "KeyC", ctrlKey: true })),
    ).toBeNull();
    expect(
      matchBoardShortcut(keyEvent({ key: "c", code: "KeyC", metaKey: true })),
    ).toBeNull();
    expect(
      matchBoardShortcut(keyEvent({ key: "c", code: "KeyC", altKey: true })),
    ).toBeNull();
    expect(
      matchBoardShortcut(keyEvent({ key: "C", code: "KeyC", shiftKey: true })),
    ).toBeNull();
    expect(
      matchBoardShortcut(keyEvent({ key: "c", code: "KeyC", repeat: true })),
    ).toBeNull();
    expect(
      matchBoardShortcut(
        keyEvent({ key: "c", code: "KeyC", isComposing: true }),
      ),
    ).toBeNull();
    expect(
      matchBoardShortcut(
        keyEvent({ key: "c", code: "KeyC", defaultPrevented: true }),
      ),
    ).toBeNull();
    // Dvorak layout where physical KeyC types "j"
    expect(matchBoardShortcut(keyEvent({ key: "j", code: "KeyC" }))).toBeNull();
  });

  test("matches command palette shortcut in EN and RU layouts", () => {
    expect(
      isCommandPaletteShortcut(
        keyEvent({ key: "k", code: "KeyK", metaKey: true }),
      ),
    ).toBe(true);
    expect(
      isCommandPaletteShortcut(
        keyEvent({ key: "k", code: "KeyK", ctrlKey: true }),
      ),
    ).toBe(true);
    expect(
      isCommandPaletteShortcut(
        keyEvent({ key: "л", code: "KeyK", ctrlKey: true }),
      ),
    ).toBe(true);
    expect(
      isCommandPaletteShortcut(keyEvent({ key: "л", ctrlKey: true })),
    ).toBe(true);
    expect(
      isCommandPaletteShortcut(
        keyEvent({ key: "k", code: "KeyK", ctrlKey: true, shiftKey: true }),
      ),
    ).toBe(false);
    expect(
      isCommandPaletteShortcut(
        keyEvent({ key: "v", code: "KeyK", ctrlKey: true }),
      ),
    ).toBe(false);
  });

  test("detects editable targets safely", () => {
    expect(isEditableTarget(null)).toBe(false);
    expect(
      isEditableTarget({ tagName: "INPUT" } as unknown as EventTarget),
    ).toBe(true);
    expect(
      isEditableTarget({ tagName: "TEXTAREA" } as unknown as EventTarget),
    ).toBe(true);
    expect(
      isEditableTarget({
        isContentEditable: true,
        tagName: "DIV",
      } as unknown as EventTarget),
    ).toBe(true);
    expect(
      isEditableTarget({
        tagName: "DIV",
        closest: (selector: string) => selector.includes('[role="textbox"]'),
      } as unknown as EventTarget),
    ).toBe(true);
    expect(
      isEditableTarget({
        tagName: "BUTTON",
        closest: () => null,
      } as unknown as EventTarget),
    ).toBe(false);
  });
});

describe("command palette filtering", () => {
  const sample: PaletteCommand[] = [
    {
      id: "action:create",
      group: "actions",
      label: "Создать задачу",
      icon: "plus",
      keywords: "создать задачу новая create new task",
      showWhenEmpty: true,
    },
    {
      id: "action:theme",
      group: "actions",
      label: "Тёмная тема",
      icon: "moon",
      keywords: "тема темная dark mode appearance",
      showWhenEmpty: true,
    },
    {
      id: "nav:inbox",
      group: "navigation",
      label: "Входящие",
      detail: "/inbox",
      icon: "inbox",
      href: "/inbox",
      keywords: "входящие уведомления inbox",
      showWhenEmpty: true,
    },
    {
      id: "nav:board:2",
      group: "navigation",
      label: "Спринт 2",
      detail: "Книги · Доска",
      icon: "board",
      href: "/spaces/s/projects/q/boards/second",
      keywords: "спринт 2 книги BK доска board",
      showWhenEmpty: false,
    },
  ];

  test("normalizes case and yo/ye", () => {
    expect(normalizeSearchText("  Тёмная  Ёлка ")).toBe("темная  елка");
  });

  test("empty query respects showWhenEmpty", () => {
    expect(filterPaletteCommands(sample, "").map((c) => c.id)).toEqual([
      "action:create",
      "action:theme",
      "nav:inbox",
    ]);
  });

  test("filters bilingual RU and EN multi-token queries including hidden empty items", () => {
    expect(filterPaletteCommands(sample, "темная").map((c) => c.id)).toEqual([
      "action:theme",
    ]);
    expect(filterPaletteCommands(sample, "dark mode").map((c) => c.id)).toEqual(
      ["action:theme"],
    );
    expect(filterPaletteCommands(sample, "inbox").map((c) => c.id)).toEqual([
      "nav:inbox",
    ]);
    expect(filterPaletteCommands(sample, "спринт bk").map((c) => c.id)).toEqual(
      ["nav:board:2"],
    );
    expect(
      filterPaletteCommands(sample, "create task").map((c) => c.id),
    ).toEqual(["action:create"]);
    expect(filterPaletteCommands(sample, "несуществующий")).toEqual([]);
  });
});
