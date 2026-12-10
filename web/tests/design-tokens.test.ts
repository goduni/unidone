import { expect, test } from "bun:test";

const sheet = await Bun.file(
  new URL("../src/shared/tokens.css", import.meta.url),
).text();

function luminance(hex: string) {
  const rgb = hex.length === 3 ? [...hex].map((c) => c + c).join("") : hex;
  const linear = (offset: number) => {
    const channel = Number.parseInt(rgb.slice(offset, offset + 2), 16) / 255;
    return channel <= 0.04045
      ? channel / 12.92
      : ((channel + 0.055) / 1.055) ** 2.4;
  };
  return linear(0) * 0.2126 + linear(2) * 0.7152 + linear(4) * 0.0722;
}

for (const [theme, selector] of [
  ["light", ":root"],
  ["dark", ':root[data-theme="dark"]'],
] as const) {
  test(
    theme + " theme keeps text, focus and field boundaries distinguishable",
    () => {
      const block = sheet.split(selector + " {")[1]?.split("}")[0];
      if (!block) throw new Error("Missing palette for " + theme);
      const palette = new Map<string, number>();
      // A dark theme inherits the roles it does not override.
      const base = sheet.split(":root {")[1]?.split("}")[0] ?? "";
      for (const [, name, hex] of (base + block).matchAll(
        /--([\w-]+):\s*#([\da-f]+);/gi,
      )) {
        if (name && hex) palette.set(name, luminance(hex));
      }
      function contrast(
        foreground: string,
        background: string,
        minimum: number,
      ) {
        const a = palette.get(foreground),
          b = palette.get(background);
        if (a === undefined || b === undefined)
          throw new Error("Missing " + foreground + " or " + background);
        expect(
          (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05),
          foreground + " on " + background,
        ).toBeGreaterThanOrEqual(minimum);
      }
      for (const surface of [
        "canvas",
        "surface-subtle",
        "search-fill",
        "hover",
        "selected",
      ]) {
        for (const text of ["text", "text-secondary", "text-muted"])
          contrast(text, surface, 4.5);
        contrast("focus", surface, 3);
      }
      for (const text of ["danger", "overdue"]) contrast(text, "canvas", 4.5);
      contrast("danger", "danger-bg", 4.5);
      contrast("danger", "danger-pressed", 4.5);
      contrast("text", "active", 4.5);
      contrast("focus", "active", 3);
      contrast("good", "canvas", 4.5);
      contrast("overdue", "danger-bg", 4.5);
      contrast("accent", "selected", 4.5);
      contrast("accent", "canvas", 4.5);
      contrast("accent", "hover", 4.5);
      contrast("space-ink", "space-bg", 4.5);
      contrast("primary-edge", "canvas", 3);
      contrast("on-primary", "primary", 4.5);
      contrast("on-primary", "primary-hover", 4.5);
      contrast("on-primary", "primary-active", 4.5);
      contrast("input-edge", "canvas", 3);
      for (const status of ["good", "warm", "review"])
        contrast(status, "canvas", 3);
      for (let i = 0; i < 4; i++)
        contrast("avatar-" + i + "-ink", "avatar-" + i + "-bg", 4.5);
    },
  );
}
