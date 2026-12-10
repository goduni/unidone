import type { ReactNode } from "react";
import { AttachmentPreview } from "../../shared/controls";
import { useRef, useState } from "react";
import { api, write } from "../../shared/http";
import { tr as translate, useTr } from "../../shared/i18n";
import { list, object, str, count } from "../../shared/decode";
import { Button, Icon, Feedback } from "../../shared/ui";
import { fileSize } from "../../shared/file-size";
import { ActionForm } from "../../shared/forms";
import { Result, useRead } from "../../shared/read";
import { DraftAttachment } from "../../shared/draft-attachment";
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
) {
  const ticket = uploadTicket(
    await write("/api" + path + "/attachments/uploads", "POST", {
      purpose,
      file_name: file.name,
      content_type: file.type || "application/octet-stream",
      size_bytes: file.size,
    }),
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
    body: file,
    headers: ticket.headers,
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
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
function DirectUpload({ path, reload }: { path: string; reload: () => void }) {
  const { tr } = useTr();
  const [file, setFile] = useState<File | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const [pending, setPending] = useState<{ id: string; name: string } | null>(
      null,
    ),
    [busy, setBusy] = useState(false);
  return (
    <div className="attach-file">
      <div className="file-heading">
        <h2>{tr("Файлы задачи", "Task files")}</h2>
        <Button
          data-pick-file
          type="button"
          disabled={busy}
          onClick={() => input.current?.click()}
        >
          <Icon name="clip" size={15} /> {tr("Прикрепить файл", "Attach file")}
        </Button>
      </div>
      <input
        ref={input}
        type="file"
        hidden
        aria-label={tr("Файл задачи", "Task file")}
        onChange={(event) => {
          const next = event.currentTarget.files?.[0];
          if (next) {
            setFile(next);
            setPending(null);
          }
          event.currentTarget.value = "";
        }}
      />
      {file && (
        <ActionForm
          key={file.name}
          label={
            pending
              ? tr("Повторить подтверждение", "Retry confirmation")
              : tr("Загрузить файл", "Upload file")
          }
          onBusy={setBusy}
          submit={async () => {
            let id = pending?.id;
            if (!id) {
              id = await upload(path, file, "task");
              setPending({ id, name: file.name });
            }
            return attachment(
              await write(
                "/api" + path + "/attachments/uploads/" + id + "/complete",
                "POST",
              ),
            );
          }}
          done={() => {
            setFile(null);
            setPending(null);
          }}
          committed={reload}
        >
          {pending && (
            <p>
              {tr(
                "Файл «{name}» передан в хранилище.",
                "File “{name}” uploaded to storage.",
                { name: pending.name },
              )}
            </p>
          )}
          <DraftAttachment
            file={file}
            remove={() => {
              setPending(null);
              setFile(null);
            }}
          />
        </ActionForm>
      )}
    </div>
  );
}
export function Files({ path, writable }: { path: string; writable: boolean }) {
  const { tr } = useTr();
  const data = useRead(path, (s) => readAttachments(path, s), true);
  const [expanded, setExpanded] = useState(false);
  return (
    <section className="task-files">
      {writable ? (
        <DirectUpload path={path} reload={data.reload} />
      ) : (
        <h2>{tr("Файлы задачи", "Task files")}</h2>
      )}
      <Result data={data}>
        {(files) => {
          if (!files.length)
            return (
              <Feedback kind="empty">
                {tr("Файлов пока нет.", "No files yet.")}
              </Feedback>
            );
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
