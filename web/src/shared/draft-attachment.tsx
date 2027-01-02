import { useCallback, useState, type ReactNode } from "react";
import { Dialog, Icon, IconButton } from "./ui";
import { Result, useRead } from "./read";
import { fileSize } from "./file-size";
import { useTr } from "./i18n";

const previewActions = {
  image: ["Увеличить", "Enlarge"],
  pdf: ["Открыть PDF ↗", "Open PDF ↗"],
  video: ["Воспроизвести", "Play"],
  audio: ["Воспроизвести", "Play"],
  text: ["Прочитать", "Read"],
} as const;

function previewKind(file: File) {
  if (
    [
      "image/jpeg",
      "image/png",
      "image/gif",
      "image/webp",
      "image/avif",
      "image/bmp",
    ].includes(file.type)
  )
    return "image";
  if (file.type === "application/pdf" && navigator.pdfViewerEnabled)
    return "pdf";
  if (file.type.startsWith("audio/")) return "audio";
  if (file.type.startsWith("video/")) return "video";
  if (file.type.startsWith("text/") || file.type === "application/json")
    return "text";
  return null;
}

function TextExcerpt({ file }: { file: File }) {
  const { tr } = useTr();
  const limit = 32 * 1024;
  const data = useRead("excerpt", () => file.slice(0, limit).text());
  return (
    <Result data={data}>
      {(text) => (
        <>
          <pre className="draft-text">{text}</pre>
          {file.size > limit && (
            <small>{tr("Первые 32 КиБ файла", "First 32 KiB of file")}</small>
          )}
        </>
      )}
    </Result>
  );
}

function PreviewLink({
  file,
  kind,
  url,
}: {
  file: File;
  kind: NonNullable<ReturnType<typeof previewKind>>;
  url: string;
}) {
  const { tr } = useTr();
  const [open, setOpen] = useState(false);
  const [failed, setFailed] = useState(false);
  const showFailure = () => setFailed(true);
  const label = tr("Предпросмотр {name}", "Preview {name}", {
    name: file.name,
  });
  const content = (
    <DraftLabel
      file={file}
      image={
        kind === "image" && !failed ? (
          <img src={url} alt="" onError={showFailure} />
        ) : undefined
      }
      action={
        failed
          ? tr("Предпросмотр недоступен", "Preview unavailable")
          : tr(previewActions[kind][0], previewActions[kind][1])
      }
    />
  );
  if (kind === "pdf")
    return (
      <a
        className="draft-open"
        href={url}
        target="_blank"
        rel="noopener noreferrer"
        aria-label={tr(
          "Предпросмотр {name} в новой вкладке",
          "Preview {name} in a new tab",
          { name: file.name },
        )}
      >
        {content}
      </a>
    );
  return (
    <>
      <button
        type="button"
        className="draft-open"
        aria-label={label}
        onClick={() => setOpen(true)}
      >
        {content}
      </button>
      {open && (
        <Dialog title={file.name} variant="image" close={() => setOpen(false)}>
          {failed ? (
            <output>
              {tr(
                "Браузер не смог открыть файл.",
                "The browser could not open this file.",
              )}
            </output>
          ) : kind === "image" ? (
            <img
              className="attachment-original"
              src={url}
              alt={file.name}
              onError={showFailure}
            />
          ) : kind === "video" ? (
            // oxlint-disable-next-line jsx-a11y/media-has-caption -- The local draft can only provide its embedded tracks.
            <video
              className="attachment-original"
              src={url}
              controls
              preload="metadata"
              onError={showFailure}
            />
          ) : kind === "audio" ? (
            // oxlint-disable-next-line jsx-a11y/media-has-caption -- This previews the selected recording before upload.
            <audio
              className="draft-audio"
              src={url}
              controls
              onError={showFailure}
            />
          ) : (
            <TextExcerpt file={file} />
          )}
        </Dialog>
      )}
    </>
  );
}

function DraftLabel({
  file,
  image,
  action,
}: {
  file: File;
  image?: ReactNode;
  action?: string;
}) {
  return (
    <>
      <span className="draft-symbol">
        {image ?? <Icon name="file" size={20} />}
      </span>
      <span className="draft-caption">
        <strong title={file.name}>{file.name}</strong>
        <small>
          {fileSize(file.size)}
          {action && " · " + action}
        </small>
      </span>
    </>
  );
}

export function DraftAttachment({
  file,
  remove,
  removeLabel,
}: {
  file: File;
  remove?: (() => void) | undefined;
  removeLabel?: string | undefined;
}) {
  const { tr } = useTr();
  const kind = previewKind(file);
  const [source, setSource] = useState<{ file: File; url: string } | null>(
    null,
  );
  const attachSource = useCallback(
    (element: HTMLDivElement | null) => {
      if (!element || !kind) return;
      const url = URL.createObjectURL(file);
      setSource({ file, url });
      return () => URL.revokeObjectURL(url);
    },
    [file, kind],
  );
  return (
    <div className="draft-attachment" ref={attachSource}>
      {kind && source?.file === file ? (
        <PreviewLink
          key={source.url}
          file={file}
          kind={kind}
          url={source.url}
        />
      ) : (
        <span className="draft-info">
          <DraftLabel file={file} />
        </span>
      )}
      {remove && (
        <IconButton
          label={
            removeLabel ??
            tr("Убрать {name}", "Remove {name}", { name: file.name })
          }
          icon="close"
          onClick={remove}
        />
      )}
    </div>
  );
}
