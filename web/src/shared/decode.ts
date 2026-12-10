import { tr } from "./i18n";

type Decoder<T> = (value: unknown) => T;
function invalid(): never {
  throw new Error(
    tr("Не удалось прочитать данные сервера.", "Could not read server data."),
  );
}
export const str: Decoder<string> = (v) =>
  typeof v === "string" ? v : invalid();
export const bool: Decoder<boolean> = (v) =>
  typeof v === "boolean" ? v : invalid();
export const num: Decoder<number> = (v) =>
  typeof v === "number" && Number.isFinite(v) ? v : invalid();
export const nullable =
  <T>(read: Decoder<T>): Decoder<T | null> =>
  (v) =>
    v === null ? null : read(v);
export const list =
  <T>(read: Decoder<T>): Decoder<T[]> =>
  (v) =>
    Array.isArray(v) ? v.map(read) : invalid();
export function object<S extends Record<string, Decoder<unknown>>>(
  schema: S,
): Decoder<{ [K in keyof S]: ReturnType<S[K]> }> {
  return (value) => {
    if (!value || typeof value !== "object" || Array.isArray(value))
      return invalid();
    const result = Object.fromEntries(
      Object.entries(schema).map(([k, read]) => [
        k,
        read(Reflect.get(value, k)),
      ]),
    );
    return result as { [K in keyof S]: ReturnType<S[K]> };
  };
}
export const count: Decoder<number> = (v) =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= 0 ? v : invalid();
export const oneOf =
  <const T extends readonly string[]>(...values: T): Decoder<T[number]> =>
  (value) =>
    typeof value === "string" && values.includes(value) ? value : invalid();
export const timestamp: Decoder<string> = (value) => {
  const text = str(value);
  if (
    !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)$/i.test(
      text,
    ) ||
    !Number.isFinite(Date.parse(text))
  )
    return invalid();
  return text;
};
