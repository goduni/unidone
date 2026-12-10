const CYRILLIC_MAP: Record<string, string> = {
  а: "a",
  б: "b",
  в: "v",
  г: "g",
  д: "d",
  е: "e",
  ё: "e",
  ж: "zh",
  з: "z",
  и: "i",
  й: "y",
  к: "k",
  л: "l",
  м: "m",
  н: "n",
  о: "o",
  п: "p",
  р: "r",
  с: "s",
  т: "t",
  у: "u",
  ф: "f",
  х: "kh",
  ц: "ts",
  ч: "ch",
  ш: "sh",
  щ: "shch",
  ъ: "",
  ы: "y",
  ь: "",
  э: "e",
  ю: "yu",
  я: "ya",
};

const LOGIN_PATTERN = /^[a-z0-9_.-]+$/;

export function suggestBotLogin(name: string): string {
  const lower = name.trim().toLowerCase();
  let ascii = "";
  for (const ch of lower) {
    if (ch in CYRILLIC_MAP) {
      ascii += CYRILLIC_MAP[ch];
    } else if (/[a-z0-9_.-]/.test(ch)) {
      ascii += ch;
    } else {
      ascii += "-";
    }
  }
  return ascii
    .replace(/-+/g, "-")
    .replace(/^[._-]+|[._-]+$/g, "")
    .slice(0, 32);
}

export function validateLoginFormat(raw: string): "empty" | "invalid" | "ok" {
  const trimmed = raw.trim().toLowerCase();
  if (!trimmed) return "empty";
  if (!LOGIN_PATTERN.test(trimmed)) return "invalid";
  return "ok";
}

export function suggestAlternativeLogin(raw: string): string {
  const base = raw.trim().toLowerCase();
  const match = /^(.*?)-(\d+)$/.exec(base);
  if (match) {
    const prefix = match[1]!;
    const next = (BigInt(match[2]!) + 1n).toString();
    return `${prefix}-${next}`;
  }
  return `${base}-2`;
}
