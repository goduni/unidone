import {
  useEffect,
  useEffectEvent,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { AttachmentPreview } from "../../shared/controls";
import { api, problem, write } from "../../shared/http";
import { tr as translate, useTr } from "../../shared/i18n";
import { list, object, str, count } from "../../shared/decode";
import { Button, Icon, Feedback } from "../../shared/ui";
import { fileSize } from "../../shared/file-size";
import { ActionForm } from "../../shared/forms";
import { Result, useRead } from "../../shared/read";
import { DraftAttachment } from "../../shared/draft-attachment";

const MAX_CONCURRENT_UPLOADS = 3;
const handledPasteEvents = new WeakSet<Event>();

const fallbackExtensions: Record<string, string> = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/webp": "webp",
  "image/gif": "gif",
  "image/avif": "avif",
  "image/bmp": "bmp",
  "application/pdf": "pdf",
  "text/plain": "txt",
};

export function clipboardFiles(data: DataTransfer | null): File[] {
  if (!data) return [];
  if (data.files.length > 0) return Array.from(data.files);
  const items: File[] = [];
  for (const item of Array.from(data.items ?? [])) {
    if (item.kind !== "file") continue;
    const file = item.getAsFile();
    if (file) items.push(file);
  }
  return items;
}

export function normalizeUploadFile(file: File): File {
  if (file.name.trim()) return file;
  const ext = fallbackExtensions[file.type];
  const fallbackName = ext
    ? (file.type.startsWith("image/") ? "screenshot." : "clipboard.") + ext
    : "clipboard-file";
  return new File([file], fallbackName, {
    type: file.type || "application/octet-stream",
    lastModified: file.lastModified,
  });
}

export function markPasteHandled(event: Event) {
  handledPasteEvents.add(event);
}

export function isPasteHandled(event: Event) {
  return handledPasteEvents.has(event);
}

export function isPasteHandledElsewhere(target: EventTarget | null) {
  if (
    typeof document !== "undefined" &&
    document.querySelector("dialog[open]")
  ) {
    return true;
  }
  const element =
    target instanceof Element
      ? target
      : typeof document !== "undefined"
        ? document.activeElement
        : null;
  if (!element) return false;
  if (element.closest(".comment-composer, .description-editor")) return true;
  if (
    element.closest(
      'input, textarea, [contenteditable=""], [contenteditable="true"]',
    )
  ) {
    return true;
  }
  return element instanceof HTMLElement && element.isContentEditable;
}

export const attachment = object({
  id: str,
  file_name: str,
  size_bytes: count,
  content_type: (v: unknown) => (v == null ? null : str(v)),
});
export type Attachment = ReturnType<typeof attachment>;
export function canPreviewImage(
  file: Pick<Attachment, "content_type" | "size_bytes">,
) {
  return (
    file.content_type !== null &&
    ["image/jpeg", "image/png", "image/webp", "image/avif"].includes(
      file.content_type,
    ) &&
    file.size_bytes <= 2 * 1024 * 1024
  );
}
export function readAttachments(path: string, signal: AbortSignal) {
  return api("/api" + path + "/attachments", { signal }).then(list(attachment));
}
function signedHeaders(value: unknown) {
  if (!value || typeof value !== "object" || Array.isArray(value))
    throw Error(
      translate(
        "Сервер вернул некорректные заголовки загрузки.",
        "The server returned invalid upload headers.",
      ),
    );
  const headers = new Headers();
  for (const [name, item] of Object.entries(value)) {
    const text = str(item);
    if (name.toLowerCase() !== "content-length") {
      try {
        headers.set(name, text);
      } catch {
        throw Error(
          translate(
            "Сервер вернул некорректные заголовки загрузки.",
            "The server returned invalid upload headers.",
          ),
        );
      }
    }
  }
  return headers;
}
const uploadTicket = object({ id: str, url: str, headers: signedHeaders });
export async function upload(
  path: string,
  file: File,
  purpose: "task" | "comment",
  signal?: AbortSignal,
) {
  const normalized = normalizeUploadFile(file);
  const ticket = uploadTicket(
    await write(
      "/api" + path + "/attachments/uploads",
      "POST",
      {
        purpose,
        file_name: normalized.name,
        content_type: normalized.type || "application/octet-stream",
        size_bytes: normalized.size,
      },
      signal,
    ),
  );
  let url: URL;
  try {
    url = new URL(ticket.url);
  } catch {
    throw Error(
      translate("Некорректный адрес загрузки.", "Invalid upload URL."),
    );
  }
  if (!["http:", "https:"].includes(url.protocol))
    throw Error(
      translate("Некорректный адрес загрузки.", "Invalid upload URL."),
    );
  const response = await fetch(ticket.url, {
    method: "PUT",
    body: normalized,
    headers: ticket.headers,
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
    ...(signal ? { signal } : {}),
  });
  if (!response.ok)
    throw Error(
      translate(
        "Хранилище отклонило файл (HTTP {status}).",
        "Storage rejected the file (HTTP {status}).",
        { status: response.status },
      ),
    );
  return ticket.id;
}
export function AttachmentItem({
  path,
  file,
  children,
}: {
  path: string;
  file: Attachment;
  children?: ReactNode;
}) {
  const src = "/api" + path + "/attachments/" + file.id;
  return (
    <div className="attachment-item">
      {canPreviewImage(file) && (
        <AttachmentPreview name={file.file_name} src={src} />
      )}
      <div className="file-bar">
        <a className="file-link" download={file.file_name} href={src}>
          <span className="file-symbol">
            <Icon name="file" size={17} />
          </span>
          <span title={file.file_name}>{file.file_name}</span>{" "}
          <small>{fileSize(file.size_bytes)}</small>
        </a>
        {children}
      </div>
    </div>
  );
}

type UploadStatus = "queued" | "uploading" | "confirming" | "error";

type UploadItem = {
  key: number;
  file: File;
  status: UploadStatus;
  uploadId: string | null;
  error: string | null;
};

export type TaskFilesHandle = {
  addFiles: (files: File[]) => void;
};

function DirectUpload({
  uploads,
  draggingFiles,
  onPickFiles,
  onRetry,
  onRemove,
}: {
  uploads: UploadItem[];
  draggingFiles: boolean;
  onPickFiles: (files: File[]) => void;
  onRetry: (key: number) => void;
  onRemove: (key: number) => void;
}) {
  const { tr } = useTr();
  const input = useRef<HTMLInputElement>(null);

  function statusLabel(status: Exclude<UploadStatus, "error">) {
    if (status === "queued") return tr("В очереди…", "Queued…");
    if (status === "confirming") return tr("Подтверждение…", "Confirming…");
    return tr("Загрузка…", "Uploading…");
  }

  return (
    <div className="attach-file">
      <div className="file-heading">
        <h2>{tr("Файлы задачи", "Task files")}</h2>
        <Button
          data-pick-file
          type="button"
          onClick={() => input.current?.click()}
        >
          <Icon name="clip" size={15} />{" "}
          {draggingFiles
            ? tr("Отпустите файлы", "Drop files")
            : tr("Прикрепить файлы", "Attach files")}
        </Button>
      </div>
      <input
        ref={input}
        type="file"
        multiple
        hidden
        aria-label={tr("Файлы задачи", "Task files")}
        onChange={(event) => {
          const picked = Array.from(event.currentTarget.files ?? []);
          if (picked.length) onPickFiles(picked);
          event.currentTarget.value = "";
        }}
      />
      {uploads.length > 0 && (
        <ul
          className="queued-files task-upload-queue"
          aria-label={tr("Загрузка файлов", "Uploading files")}
        >
          {uploads.map((item) => (
            <li
              key={item.key}
              className="task-upload-item"
              data-upload-status={item.status}
            >
              <DraftAttachment
                file={item.file}
                remove={() => onRemove(item.key)}
                removeLabel={
                  item.status === "error"
                    ? undefined
                    : tr("Отменить загрузку {name}", "Cancel upload {name}", {
                        name: item.file.name,
                      })
                }
              />
              {item.status === "error" ? (
                <div className="upload-error" role="alert">
                  <div className="upload-error-copy">
                    <span>{item.error}</span>
                    {item.uploadId && (
                      <small>
                        {tr(
                          "Файл уже передан в хранилище — повтор выполнит только подтверждение.",
                          "File already uploaded to storage — retry will only confirm it.",
                        )}
                      </small>
                    )}
                  </div>
                  <Button
                    data-retry-upload
                    type="button"
                    variant="secondary"
                    aria-label={tr(
                      "Повторить загрузку {name}",
                      "Retry upload {name}",
                      { name: item.file.name },
                    )}
                    onClick={() => onRetry(item.key)}
                  >
                    <Icon name="refresh" size={14} /> {tr("Повторить", "Retry")}
                  </Button>
                </div>
              ) : (
                <output className="upload-status">
                  <span className="action-progress" aria-hidden="true" />
                  <span>{statusLabel(item.status)}</span>
                </output>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function FilesSection({
  path,
  writable,
  uploadRef,
}: {
  path: string;
  writable: boolean;
  uploadRef?: RefObject<TaskFilesHandle | null> | undefined;
}) {
  const { tr } = useTr();
  const data = useRead(path, (s) => readAttachments(path, s), true);
  const [expanded, setExpanded] = useState(false);
  const [uploads, setUploads] = useState<UploadItem[]>([]);
  const [draggingFiles, setDraggingFiles] = useState(false);
  const dragDepth = useRef(0);
  const itemsRef = useRef<UploadItem[]>([]);
  const activeKeysRef = useRef(new Set<number>());
  const controllersRef = useRef(new Map<number, AbortController>());
  const nextKeyRef = useRef(1);
  const mountedRef = useRef(true);

  const reloadRef = useRef(data.reload);
  const enqueueRef = useRef<(incoming: File[]) => void>(() => {});
  useLayoutEffect(() => {
    reloadRef.current = data.reload;
  }, [data.reload]);

  useEffect(() => {
    mountedRef.current = true;
    const controllers = controllersRef.current;
    const activeKeys = activeKeysRef.current;
    return () => {
      mountedRef.current = false;
      for (const controller of controllers.values()) {
        controller.abort();
      }
      controllers.clear();
      activeKeys.clear();
      itemsRef.current = [];
    };
  }, []);

  function updateItems(updater: (current: UploadItem[]) => UploadItem[]) {
    const next = updater(itemsRef.current);
    itemsRef.current = next;
    setUploads(next);
  }

  function startItem(item: UploadItem) {
    const { key, file } = item;
    if (activeKeysRef.current.has(key)) return;
    const controller = new AbortController();
    activeKeysRef.current.add(key);
    controllersRef.current.set(key, controller);
    const { signal } = controller;

    let id = item.uploadId;
    updateItems((current) =>
      current.map((entry) =>
        entry.key === key
          ? {
              ...entry,
              status: id ? "confirming" : "uploading",
              error: null,
            }
          : entry,
      ),
    );

    void (async () => {
      try {
        if (!id) {
          id = await upload(path, file, "task", signal);
          if (signal.aborted || !mountedRef.current) return;
          updateItems((current) =>
            current.map((entry) =>
              entry.key === key
                ? { ...entry, uploadId: id, status: "confirming" }
                : entry,
            ),
          );
        }
        attachment(
          await write(
            "/api" + path + "/attachments/uploads/" + id + "/complete",
            "POST",
            undefined,
            signal,
          ),
        );
        if (signal.aborted || !mountedRef.current) return;
        updateItems((current) => current.filter((entry) => entry.key !== key));
        reloadRef.current();
      } catch (cause) {
        if (signal.aborted || !mountedRef.current) return;
        const message = problem(cause);
        updateItems((current) =>
          current.map((entry) =>
            entry.key === key
              ? {
                  ...entry,
                  uploadId: id ?? entry.uploadId,
                  status: "error",
                  error: message,
                }
              : entry,
          ),
        );
      } finally {
        activeKeysRef.current.delete(key);
        if (controllersRef.current.get(key) === controller) {
          controllersRef.current.delete(key);
        }
        if (mountedRef.current) pumpQueue();
      }
    })();
  }

  function pumpQueue() {
    while (activeKeysRef.current.size < MAX_CONCURRENT_UPLOADS) {
      const next = itemsRef.current.find(
        (entry) =>
          entry.status === "queued" && !activeKeysRef.current.has(entry.key),
      );
      if (!next) break;
      startItem(next);
    }
  }

  function enqueue(incoming: File[]) {
    if (!writable || !incoming.length) return;
    const added: UploadItem[] = incoming.map((raw) => ({
      key: nextKeyRef.current++,
      file: normalizeUploadFile(raw),
      status: "queued",
      uploadId: null,
      error: null,
    }));
    updateItems((current) => [...current, ...added]);
    pumpQueue();
  }

  function retryUpload(key: number) {
    if (!writable || activeKeysRef.current.has(key)) return;
    updateItems((current) =>
      current.map((entry) =>
        entry.key === key && entry.status === "error"
          ? { ...entry, status: "queued", error: null }
          : entry,
      ),
    );
    pumpQueue();
  }

  function removeUpload(key: number) {
    controllersRef.current.get(key)?.abort();
    controllersRef.current.delete(key);
    activeKeysRef.current.delete(key);
    updateItems((current) => current.filter((entry) => entry.key !== key));
    pumpQueue();
  }

  useLayoutEffect(() => {
    enqueueRef.current = enqueue;
  });

  const onPasteFiles = useEffectEvent((incoming: File[]) => {
    enqueue(incoming);
  });

  useImperativeHandle(
    uploadRef,
    () => ({
      addFiles: (incoming: File[]) => enqueueRef.current(incoming),
    }),
    [],
  );

  useEffect(() => {
    if (!writable) return;
    function onDocumentPaste(event: ClipboardEvent) {
      if (
        event.defaultPrevented ||
        isPasteHandled(event) ||
        isPasteHandledElsewhere(event.target)
      ) {
        return;
      }
      const files = clipboardFiles(event.clipboardData);
      if (!files.length) return;
      event.preventDefault();
      markPasteHandled(event);
      onPasteFiles(files);
    }
    document.addEventListener("paste", onDocumentPaste);
    return () => document.removeEventListener("paste", onDocumentPaste);
  }, [writable]);

  return (
    <section
      className="task-files"
      data-drop-target={writable && draggingFiles ? "" : undefined}
      onDragEnter={
        writable
          ? (e) => {
              if (!e.dataTransfer.types.includes("Files")) return;
              e.preventDefault();
              dragDepth.current++;
              setDraggingFiles(true);
            }
          : undefined
      }
      onDragLeave={
        writable
          ? () => {
              if (!dragDepth.current) return;
              dragDepth.current = Math.max(0, dragDepth.current - 1);
              if (!dragDepth.current) setDraggingFiles(false);
            }
          : undefined
      }
      onDragOver={
        writable
          ? (e) => {
              if (e.dataTransfer.types.includes("Files")) {
                e.preventDefault();
                e.dataTransfer.dropEffect = "copy";
              }
            }
          : undefined
      }
      onDrop={
        writable
          ? (e) => {
              dragDepth.current = 0;
              setDraggingFiles(false);
              if (e.dataTransfer.files.length) {
                e.preventDefault();
                enqueue(Array.from(e.dataTransfer.files));
              }
            }
          : undefined
      }
      onPaste={
        writable
          ? (e) => {
              if (
                e.defaultPrevented ||
                isPasteHandled(e.nativeEvent) ||
                isPasteHandledElsewhere(e.target)
              ) {
                return;
              }
              const files = clipboardFiles(e.clipboardData);
              if (!files.length) return;
              e.preventDefault();
              markPasteHandled(e.nativeEvent);
              enqueue(files);
            }
          : undefined
      }
    >
      {writable ? (
        <DirectUpload
          uploads={uploads}
          draggingFiles={draggingFiles}
          onPickFiles={enqueue}
          onRetry={retryUpload}
          onRemove={removeUpload}
        />
      ) : (
        <h2>{tr("Файлы задачи", "Task files")}</h2>
      )}
      <Result data={data}>
        {(files) => {
          if (!files.length) {
            if (uploads.length > 0) return null;
            return (
              <Feedback kind="empty">
                {writable
                  ? tr(
                      "Файлов пока нет. Перетащите файлы сюда или вставьте скриншот (Ctrl+V).",
                      "No files yet. Drop files here or paste a screenshot (Ctrl+V).",
                    )
                  : tr("Файлов пока нет.", "No files yet.")}
              </Feedback>
            );
          }
          const shown = expanded ? files : files.slice(0, 3);
          const groups = [
            {
              key: "images",
              label: tr("Изображения", "Images"),
              preview: true,
              items: shown.filter(canPreviewImage),
            },
            {
              key: "documents",
              label: tr(
                "Документы и другие файлы",
                "Documents and other files",
              ),
              preview: false,
              items: shown.filter((f) => !canPreviewImage(f)),
            },
          ];
          return (
            <>
              <section
                className="task-file-list"
                aria-label={tr("Вложения задачи", "Task attachments")}
              >
                {groups.map(
                  ({ key, label, preview, items }) =>
                    items.length > 0 && (
                      <ul
                        key={key}
                        aria-label={label}
                        className={
                          "files attachment-list " +
                          (preview ? "image-files" : "document-files")
                        }
                      >
                        {items.map((f) => (
                          <li key={f.id}>
                            <AttachmentItem path={path} file={f}>
                              {writable && (
                                <ActionForm
                                  variant="danger"
                                  icon="trash"
                                  label={tr(
                                    "Удалить файл {name}",
                                    "Delete file {name}",
                                    { name: f.file_name },
                                  )}
                                  submit={() =>
                                    write(
                                      "/api" + path + "/attachments/" + f.id,
                                      "DELETE",
                                    )
                                  }
                                  committed={data.reload}
                                />
                              )}
                            </AttachmentItem>
                          </li>
                        ))}
                      </ul>
                    ),
                )}
              </section>
              {files.length > 3 && (
                <Button
                  aria-expanded={expanded}
                  onClick={() => setExpanded(!expanded)}
                >
                  {expanded
                    ? tr("Свернуть список", "Collapse list")
                    : tr(
                        "Показать все файлы ({count})",
                        "Show all files ({count})",
                        { count: files.length },
                      )}
                </Button>
              )}
            </>
          );
        }}
      </Result>
    </section>
  );
}

export function Files(props: {
  path: string;
  writable: boolean;
  uploadRef?: RefObject<TaskFilesHandle | null> | undefined;
}) {
  return <FilesSection key={props.path} {...props} />;
}
