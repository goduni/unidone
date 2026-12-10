import { describe, expect, test } from "bun:test";
import {
  suggestAlternativeLogin,
  suggestBotLogin,
  validateLoginFormat,
} from "../src/features/connections/bot-login";

describe("bot login helpers", () => {
  test("transliterates and normalizes agent names into logins", () => {
    expect(suggestBotLogin("Codex")).toBe("codex");
    expect(suggestBotLogin("  PR Reviewer 2  ")).toBe("pr-reviewer-2");
    expect(suggestBotLogin("ИИ помощник")).toBe("ii-pomoshchnik");
    expect(suggestBotLogin("___")).toBe("");
  });

  test("validates login format", () => {
    expect(validateLoginFormat("")).toBe("empty");
    expect(validateLoginFormat("   ")).toBe("empty");
    expect(validateLoginFormat("codex.bot-1_ok")).toBe("ok");
    expect(validateLoginFormat("a".repeat(80))).toBe("ok");
    expect(validateLoginFormat("bad login!")).toBe("invalid");
    expect(validateLoginFormat("кириллица")).toBe("invalid");
  });

  test("suggests incremented alternative logins", () => {
    expect(suggestAlternativeLogin("codex")).toBe("codex-2");
    expect(suggestAlternativeLogin("codex-2")).toBe("codex-3");
    expect(suggestAlternativeLogin("codex-10")).toBe("codex-11");
    expect(suggestAlternativeLogin("bot-999999999999999999999")).toBe(
      "bot-1000000000000000000000",
    );
  });
});
