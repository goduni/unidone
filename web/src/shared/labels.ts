import { object, oneOf, str } from "./decode";
import { tr, type Locale } from "./i18n";

export const priority = oneOf("none", "low", "medium", "high", "urgent");
export type TaskPriority = ReturnType<typeof priority>;

export const labelColor = oneOf(
  "gray",
  "blue",
  "green",
  "yellow",
  "orange",
  "red",
  "purple",
  "pink",
);
export type LabelColor = ReturnType<typeof labelColor>;

export const projectLabel = object({
  id: str,
  project_id: str,
  name: str,
  color: labelColor,
});
export type ProjectLabel = ReturnType<typeof projectLabel>;

const PRIORITY_DEFS: readonly {
  value: TaskPriority;
  ru: string;
  en: string;
  rank: number;
}[] = [
  { value: "none", ru: "Без приоритета", en: "No priority", rank: 0 },
  { value: "low", ru: "Низкий", en: "Low", rank: 1 },
  { value: "medium", ru: "Средний", en: "Medium", rank: 2 },
  { value: "high", ru: "Высокий", en: "High", rank: 3 },
  { value: "urgent", ru: "Срочный", en: "Urgent", rank: 4 },
];

const LABEL_COLOR_DEFS: readonly {
  value: LabelColor;
  ru: string;
  en: string;
}[] = [
  { value: "gray", ru: "Серый", en: "Gray" },
  { value: "blue", ru: "Синий", en: "Blue" },
  { value: "green", ru: "Зелёный", en: "Green" },
  { value: "yellow", ru: "Жёлтый", en: "Yellow" },
  { value: "orange", ru: "Оранжевый", en: "Orange" },
  { value: "red", ru: "Красный", en: "Red" },
  { value: "purple", ru: "Фиолетовый", en: "Purple" },
  { value: "pink", ru: "Розовый", en: "Pink" },
];

export const PRIORITIES: readonly {
  value: TaskPriority;
  label: string;
  rank: number;
}[] = PRIORITY_DEFS.map((item) => ({
  value: item.value,
  rank: item.rank,
  get label() {
    return tr(item.ru, item.en);
  },
}));

export const LABEL_COLORS: readonly { value: LabelColor; label: string }[] =
  LABEL_COLOR_DEFS.map((item) => ({
    value: item.value,
    get label() {
      return tr(item.ru, item.en);
    },
  }));

export function priorityLabel(value: TaskPriority, locale?: Locale) {
  const item = PRIORITY_DEFS.find((p) => p.value === value);
  return item
    ? tr(item.ru, item.en, undefined, locale)
    : tr("Без приоритета", "No priority", undefined, locale);
}

export function priorityRank(value: TaskPriority) {
  return PRIORITY_DEFS.find((p) => p.value === value)?.rank ?? 0;
}
