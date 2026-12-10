import { expect, spyOn, test } from "bun:test";
import { fileSize } from "../src/shared/file-size";
import {
  attachment,
  canPreviewImage,
  upload,
} from "../src/features/tasks/files";
for (const size_bytes of [-1, 0.5])
  test("reject impossible file size " + size_bytes, () => {
    expect(() => attachment({ id: "f", file_name: "a", size_bytes })).toThrow(
      "прочитать",
    );
  });
for (const invalid of ["url", "headers"])
  test("invalid upload " + invalid + " fails before PUT", async () => {
    const fetcher = spyOn(globalThis, "fetch").mockResolvedValueOnce(
      Response.json({
        id: "r",
        url: invalid === "url" ? "bad" : "https://example.org/file",
        headers: invalid === "headers" ? { "bad header": "x" } : {},
      }),
    );
    try {
      await expect(upload("/s", new File(["a"], "a"), "task")).rejects.toThrow(
        invalid === "url" ? "адрес" : "заголовки",
      );
      expect(fetcher).toHaveBeenCalledTimes(1);
    } finally {
      fetcher.mockRestore();
    }
  });

test("task and board previews share supported image formats and size limit", () => {
  const base = { id: "f", file_name: "cover", size_bytes: 2 * 1024 * 1024 };
  expect(
    canPreviewImage(attachment({ ...base, content_type: "image/jpeg" })),
  ).toBe(true);
  expect(
    canPreviewImage(
      attachment({
        ...base,
        content_type: "image/png",
        size_bytes: base.size_bytes + 1,
      }),
    ),
  ).toBe(false);
  expect(
    canPreviewImage(attachment({ ...base, content_type: "image/svg+xml" })),
  ).toBe(false);
  expect(canPreviewImage(attachment(base))).toBe(false);
});

test("file sizes use the largest fitting unit and round to two decimal places", () => {
  expect(
    [0, 999, 1024, 1274, 1024 ** 2, 1.25 * 1024 ** 3, 1024 ** 4].map(fileSize),
  ).toEqual(["0 Б", "999 Б", "1 КБ", "1,24 КБ", "1 МБ", "1,25 ГБ", "1 ТБ"]);
});
