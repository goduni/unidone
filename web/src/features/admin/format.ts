import { intlLocale } from "../../shared/i18n";

export const BYTES_PER_MIB = 1024 * 1024;
export const MAX_QUOTA_MIB = 1_048_576;

export function formatQuotaMib(bytes: number | null): string {
  if (bytes === null) return "";
  if (bytes === 0) return "0";
  const mib = bytes / BYTES_PER_MIB;
  if (Number.isInteger(mib)) return String(mib);
  return String(Number(mib.toFixed(mib < 0.01 ? 4 : 2)));
}

export function formatAdminDateTime(iso: string, locale: "ru" | "en"): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(intlLocale(locale), {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}
