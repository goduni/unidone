import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Avatar, Button, Dialog, Icon, type IconName } from "./ui";
import { centered, CropControl, cropThumbnail, type Crop } from "./avatar-crop";
import { api, problem, write } from "./http";
import { tr, useTr } from "./i18n";

const avatarTypes = "image/jpeg,image/png,image/webp,image/avif,image/gif";
function validate(file: File) {
  if (
    !(file.type
      ? avatarTypes.split(",").includes(file.type)
      : /\.(jpe?g|png|webp|avif|gif)$/i.test(file.name))
  )
    throw Error(
      tr(
        "Выберите изображение в формате JPG, PNG, WebP, AVIF или GIF.",
        "Choose a JPG, PNG, WebP, AVIF, or GIF image.",
      ),
    );
  if (!file.size || file.size > 32 * 1024 * 1024)
    throw Error(
      tr(
        "Выберите непустой файл размером до 32 МБ.",
        "Choose a non-empty file up to 32 MB.",
      ),
    );
}

type Selection = { original: Blob; crop: Crop; thumbnail: Blob };
type AvatarProps = {
  label: string;
  icon?: IconName;
  name?: string;
} & (
  | { draft?: (photo: Blob | null) => void }
  | {
      src: string | null;
      save: (photo: Blob) => Promise<void>;
      remove?: (() => Promise<void>) | undefined;
    }
);

export function AvatarFile(props: AvatarProps) {
  const { tr: t } = useTr();
  const [open, setOpen] = useState(false);
  const [selection, select] = useState<(Selection & { url: string }) | null>(
    null,
  );
  useEffect(() => {
    if (selection) return () => URL.revokeObjectURL(selection.url);
  }, [selection]);
  const editor =
    "src" in props
      ? {
          src: props.src,
          original: props.src,
          initial: centered,
          applyLabel: t("Сохранить фото", "Save photo"),
          save: (next: Selection) => props.save(next.thumbnail),
          remove: props.remove,
        }
      : {
          src: selection?.url,
          original: selection?.original ?? null,
          initial: selection?.crop ?? centered,
          applyLabel: t("Применить", "Apply"),
          save: (next: Selection) => {
            select({ ...next, url: URL.createObjectURL(next.thumbnail) });
            props.draft?.(next.thumbnail);
          },
          remove: selection
            ? () => {
                select(null);
                props.draft?.(null);
              }
            : undefined,
        };
  return (
    <>
      <Button
        className="avatar-trigger"
        title={props.label}
        aria-label={props.label}
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        {props.name ? (
          <Avatar name={props.name} src={editor.src} />
        ) : editor.src ? (
          <img src={editor.src} alt="" referrerPolicy="no-referrer" />
        ) : (
          <Icon name={props.icon ?? "person"} size={23} />
        )}
        <span className="avatar-edit-mark">
          <Icon name="edit" size={11} />
        </span>
      </Button>
      {open &&
        createPortal(
          <AvatarEditor
            title={props.label}
            {...editor}
            close={() => setOpen(false)}
          />,
          document.body,
        )}
    </>
  );
}

function AvatarEditor({
  title,
  original,
  initial,
  applyLabel,
  save,
  remove,
  close,
}: {
  title: string;
  original: Blob | string | null;
  initial: Crop;
  applyLabel: string;
  save: (selection: Selection) => void | Promise<void>;
  remove: (() => void | Promise<void>) | undefined;
  close: () => void;
}) {
  const { tr: t } = useTr();
  const [source, setSource] = useState(original);
  const [loaded, setLoaded] = useState<{
    source: Blob | string;
    image: ImageBitmap;
    blob: Blob;
  } | null>(null);
  const [crop, setCrop] = useState(initial);
  const [error, setError] = useState("");
  const [attempt, retry] = useState(0);
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const [removing, setRemoving] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const ready = loaded && loaded.source === source ? loaded : null;
  useEffect(() => {
    if (!source) return;
    const controller = new AbortController();
    let bitmap: ImageBitmap | undefined;
    async function read(value: Blob | string) {
      let blob: Blob;
      if (typeof value === "string") {
        const response = await fetch(value, {
          signal: controller.signal,
          referrerPolicy: "no-referrer",
          credentials: "same-origin",
        });
        if (!response.ok)
          throw Error(
            tr("Не удалось загрузить фото.", "Could not load photo."),
          );
        blob = await response.blob();
      } else blob = value;
      const image = await createImageBitmap(blob);
      if (controller.signal.aborted) {
        image.close();
        return;
      }
      bitmap = image;
      setLoaded({ source: value, image, blob });
    }
    void read(source).catch(() => {
      if (!controller.signal.aborted)
        setError(
          typeof source === "string"
            ? tr(
                "Не удалось загрузить текущее фото.",
                "Could not load the current photo.",
              )
            : tr(
                "Не удалось прочитать изображение. Выберите другой файл.",
                "Could not read the image. Choose another file.",
              ),
        );
    });
    return () => {
      controller.abort();
      bitmap?.close();
    };
  }, [source, attempt]);
  async function commit() {
    if (pending.current || (!removing && !ready)) return;
    pending.current = true;
    setBusy(true);
    setError("");
    try {
      if (removing && remove) await remove();
      else if (ready)
        await save({
          original: ready.blob,
          crop,
          thumbnail: await cropThumbnail(ready.image, crop),
        });
      close();
    } catch (e) {
      setError(problem(e));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }
  return (
    <Dialog title={title} close={close} dismissible={!busy}>
      <div className="avatar-editor">
        <fieldset disabled={busy}>
          {removing ? (
            <p>{t("Убрать текущую аватарку?", "Remove the current avatar?")}</p>
          ) : (
            <>
              {ready && (
                <CropControl image={ready.image} crop={crop} change={setCrop} />
              )}
              {!ready && source && !error && (
                <output>{t("Загрузка фото…", "Loading photo…")}</output>
              )}
              <div className="avatar-choose">
                <Button
                  data-initial-focus={!original || undefined}
                  onClick={() => picker.current?.click()}
                >
                  <Icon name="plus" />
                  {source
                    ? t("Выбрать другое фото", "Choose another photo")
                    : t("Выбрать фото", "Choose photo")}
                </Button>
                <input
                  hidden
                  type="file"
                  ref={picker}
                  accept={avatarTypes}
                  aria-label={t("Файл аватара", "Avatar file")}
                  onChange={(e) => {
                    const file = e.currentTarget.files?.[0];
                    e.currentTarget.value = "";
                    if (!file) return;
                    try {
                      validate(file);
                      setError("");
                      setCrop(centered);
                      setSource(file);
                    } catch (reason) {
                      setSource(null);
                      setError(problem(reason));
                    }
                  }}
                />
                <small>
                  {t(
                    "JPG, PNG, WebP, AVIF или GIF до 32 МБ.",
                    "JPG, PNG, WebP, AVIF, or GIF up to 32 MB.",
                  )}
                </small>
              </div>
            </>
          )}
          {error && <p role="alert">{error}</p>}
          {error && !ready && typeof source === "string" && !removing && (
            <Button
              onClick={() => {
                setError("");
                retry((n) => n + 1);
              }}
            >
              {t("Повторить загрузку", "Try again")}
            </Button>
          )}
        </fieldset>
        <div className="avatar-editor-actions">
          {remove && !removing && (
            <Button
              variant="quiet"
              disabled={busy}
              onClick={() => setRemoving(true)}
            >
              <Icon name="trash" />
              {t("Убрать", "Remove")}
            </Button>
          )}
          <Button
            disabled={busy}
            onClick={removing ? () => setRemoving(false) : close}
          >
            {t("Отмена", "Cancel")}
          </Button>
          <Button
            variant={removing ? "danger" : "primary"}
            aria-busy={busy}
            disabled={busy || (!removing && !ready)}
            onClick={() => void commit()}
          >
            {busy && <span aria-hidden="true" className="action-progress" />}
            {removing ? t("Убрать аватар", "Remove avatar") : applyLabel}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}

export async function createWithAvatar(
  path: string,
  details: object,
  photo: Blob | null,
) {
  if (!photo) return write(path, "POST", details);
  const data = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () =>
      reject(
        Error(
          tr(
            "Не удалось прочитать миниатюру.",
            "Could not read the thumbnail.",
          ),
        ),
      );
    reader.readAsDataURL(photo);
  });
  return api(path, {
    method: "POST",
    headers: { "Content-Type": "application/vnd.unidone.avatar+json" },
    body: JSON.stringify({ details, avatar_png: data }),
  });
}
