import { describe, expect, test } from "bun:test";
import {
  builtinColumnTemplates,
  columnBatchOutcome,
  planColumnAdditions,
  spaceColumnTemplates,
  spaceIdFromPath,
} from "../src/shared/column-templates";

describe("column templates", () => {
  test("built-in presets are concise, localized, and each includes a completion column", () => {
    for (const locale of ["ru", "en"] as const) {
      const presets = builtinColumnTemplates(locale);
      expect(presets.length).toBe(6);
      for (const preset of presets) {
        expect(preset.columns.length).toBeGreaterThanOrEqual(3);
        expect(preset.columns.length).toBeLessThanOrEqual(5);
        expect(preset.columns.some((col) => col.is_complete)).toBe(true);
        const unique = new Set(
          preset.columns.map((col) => col.name.trim().toLowerCase()),
        );
        expect(unique.size).toBe(preset.columns.length);
      }
    }
  });

  test("planColumnAdditions skips existing board columns, duplicates, and blanks", () => {
    const planned = planColumnAdditions(
      [
        { name: "  бэклог ", is_complete: false },
        { name: "В работе", is_complete: false },
        { name: "в работе", is_complete: false },
        { name: "   ", is_complete: false },
        { name: "Готово", is_complete: true },
      ],
      ["Бэклог"],
    );
    expect(planned.rows.map((r) => r.duplicate)).toEqual([
      true,
      false,
      true,
      false,
      false,
    ]);
    expect(planned.addable).toEqual([
      { name: "В работе", is_complete: false },
      { name: "Готово", is_complete: true },
    ]);
  });

  test("decoders validate space templates, board layouts, and batch outcome", () => {
    const payload = spaceColumnTemplates({
      templates: [
        {
          id: "t1",
          name: "Контент",
          columns: [
            { name: "Идеи", is_complete: false },
            { name: "Вышло", is_complete: true },
          ],
          can_delete: true,
          created_at: "2026-12-14T07:00:00Z",
        },
      ],
      boards: [
        {
          board_id: "b1",
          board_name: "Основная",
          project_id: "p1",
          project_name: "Блог",
          columns: [{ name: "Черновик", is_complete: false }],
        },
      ],
    });
    expect(payload.templates[0]?.columns.length).toBe(2);
    expect(payload.boards[0]?.project_name).toBe("Блог");
    expect(columnBatchOutcome({ added: 4, skipped: 1 })).toEqual({
      added: 4,
      skipped: 1,
    });
    expect(spaceIdFromPath("/spaces/sp-1/projects/pr-2/boards/b-3")).toBe(
      "sp-1",
    );
    expect(spaceIdFromPath("/invalid")).toBe("");
  });
});
