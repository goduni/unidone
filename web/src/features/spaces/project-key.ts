const transliteration: Record<string, string> = {
  А: "A",
  Б: "B",
  В: "V",
  Г: "G",
  Д: "D",
  Е: "E",
  Ё: "YO",
  Ж: "ZH",
  З: "Z",
  И: "I",
  Й: "Y",
  К: "K",
  Л: "L",
  М: "M",
  Н: "N",
  О: "O",
  П: "P",
  Р: "R",
  С: "S",
  Т: "T",
  У: "U",
  Ф: "F",
  Х: "KH",
  Ц: "TS",
  Ч: "CH",
  Ш: "SH",
  Щ: "SHCH",
  Ы: "Y",
  Э: "E",
  Ю: "YU",
  Я: "YA",
};
export function suggestedProjectKey(name: string) {
  return Array.from(
    name.normalize("NFC").toUpperCase(),
    (letter) =>
      transliteration[letter] ?? letter.normalize("NFD").replace(/[^A-Z]/g, ""),
  )
    .join("")
    .slice(0, 3);
}
