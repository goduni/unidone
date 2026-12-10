import { expect, test } from "bun:test";
import { suggestedProjectKey } from "../src/features/spaces/project-key";
test("project key suggestions transliterate the first three letters", () => {
  for (const [name, key] of [
    ["Дизайн", "DIZ"],
    ["ёж", "YOZ"],
    [" 42 / web", "WEB"],
    ["Équipe", "EQU"],
    ["UI", "UI"],
    ["", ""],
    ["123 ✨", ""],
  ] as const)
    expect(suggestedProjectKey(name)).toBe(key);
});
