import { getLocale, intlLocale, type Locale } from "./i18n";

const unitsByLocale: Record<Locale, readonly string[]> = {
  ru: ["Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ"],
  en: ["B", "KB", "MB", "GB", "TB", "PB"],
};

const formatters: Record<Locale, Intl.NumberFormat> = {
  ru: new Intl.NumberFormat(intlLocale("ru"), { maximumFractionDigits: 2 }),
  en: new Intl.NumberFormat(intlLocale("en"), { maximumFractionDigits: 2 }),
};

export function fileSize(bytes: number) {
  const locale = getLocale();
  const units = unitsByLocale[locale];
  let unit = 0;
  let value = bytes;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return formatters[locale].format(value) + " " + units[unit];
}
