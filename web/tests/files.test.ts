import { expect, spyOn, test } from "bun:test";
import { fileSize } from "../src/shared/file-size";
import {
  attachment,
  canPreviewImage,
  clipboardFiles,
  isPasteHandled,
  markPasteHandled,
  normalizeUploadFile,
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

test("normalizeUploadFile preserves named files and names unnamed clipboard files", () => {
  const named = new File(["ok"], "spec.pdf", { type: "application/pdf" });
  expect(normalizeUploadFile(named)).toBe(named);

  const png = normalizeUploadFile(new File(["img"], "", { type: "image/png" }));
  expect(png.name).toBe("screenshot.png");
  expect(png.type).toBe("image/png");

  const blank = normalizeUploadFile(
    new File(["doc"], "   ", { type: "application/pdf" }),
  );
  expect(blank.name).toBe("clipboard.pdf");

  const unknown = normalizeUploadFile(new File(["bin"], "", { type: "" }));
  expect(unknown.name).toBe("clipboard-file");
  expect(unknown.type).toBe("application/octet-stream");
});

test("clipboardFiles reads files list and falls back to clipboard items", () => {
  expect(clipboardFiles(null)).toEqual([]);
  const first = new File(["1"], "a.png", { type: "image/png" });
  const second = new File(["2"], "b.txt", { type: "text/plain" });

  const fromFiles = {
    files: [first],
    items: [{ kind: "file", getAsFile: () => second }],
  } as unknown as DataTransfer;
  expect(clipboardFiles(fromFiles)).toEqual([first]);

  const fromItems = {
    files: [],
    items: [
      { kind: "string", getAsFile: () => null },
      { kind: "file", getAsFile: () => second },
    ],
  } as unknown as DataTransfer;
  expect(clipboardFiles(fromItems)).toEqual([second]);
});

test("markPasteHandled tracks native events without mutating them", () => {
  const event = new Event("paste");
  expect(isPasteHandled(event)).toBe(false);
  markPasteHandled(event);
  expect(isPasteHandled(event)).toBe(true);
});

test("upload normalizes unnamed files and forwards AbortSignal", async () => {
  const controller = new AbortController();
  const fetcher = spyOn(globalThis, "fetch")
    .mockResolvedValueOnce(
      Response.json({
        id: "t1",
        url: "https://example.org/put",
        headers: {},
      }),
    )
    .mockResolvedValueOnce(new Response(null, { status: 204 }));
  try {
    const id = await upload(
      "/spaces/s/projects/p/tasks/1",
      new File(["png"], "", { type: "image/png" }),
      "task",
      controller.signal,
    );
    expect(id).toBe("t1");
    expect(fetcher).toHaveBeenCalledTimes(2);
    const ticketInit = fetcher.mock.calls[0]?.[1];
    const putInit = fetcher.mock.calls[1]?.[1];
    expect(JSON.parse(String(ticketInit?.body ?? "{}"))).toEqual({
      purpose: "task",
      file_name: "screenshot.png",
      content_type: "image/png",
      size_bytes: 3,
    });
    expect(ticketInit?.signal).toBe(controller.signal);
    expect(putInit?.signal).toBe(controller.signal);
  } finally {
    fetcher.mockRestore();
  }
});
