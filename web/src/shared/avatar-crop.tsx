import { useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { tr, useTr } from "./i18n";

export type Crop = { x: number; y: number; zoom: number };
export const centered: Crop = { x: 0.5, y: 0.5, zoom: 1 };
const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));
function side(image: ImageBitmap, zoom: number) {
  return Math.min(image.width, image.height) / zoom;
}
function bounded(image: ImageBitmap, crop: Crop) {
  const size = side(image, crop.zoom);
  const dx = size / (2 * image.width),
    dy = size / (2 * image.height);
  return {
    zoom: crop.zoom,
    x: clamp(crop.x, dx, 1 - dx),
    y: clamp(crop.y, dy, 1 - dy),
  };
}
function paint(canvas: HTMLCanvasElement, image: ImageBitmap, crop: Crop) {
  const size = side(image, crop.zoom);
  const context = canvas.getContext("2d");
  if (!context)
    throw Error(
      tr("Не удалось подготовить изображение.", "Could not prepare the image."),
    );
  context.clearRect(0, 0, canvas.width, canvas.height);
  context.save();
  const radius = canvas.width / 2;
  context.beginPath();
  context.arc(radius, radius, radius, 0, 2 * Math.PI);
  context.clip();
  context.imageSmoothingQuality = "high";
  context.drawImage(
    image,
    crop.x * image.width - size / 2,
    crop.y * image.height - size / 2,
    size,
    size,
    0,
    0,
    canvas.width,
    canvas.height,
  );
  context.restore();
}
export function cropThumbnail(image: ImageBitmap, crop: Crop) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = Math.max(
    1,
    Math.min(512, Math.round(side(image, crop.zoom))),
  );
  paint(canvas, image, crop);
  return new Promise<Blob>((resolve, reject) =>
    canvas.toBlob(
      (blob) =>
        blob
          ? resolve(blob)
          : reject(
              Error(
                tr(
                  "Не удалось сохранить миниатюру.",
                  "Could not save the thumbnail.",
                ),
              ),
            ),
      "image/png",
    ),
  );
}

export function CropControl({
  image,
  crop,
  change,
}: {
  image: ImageBitmap;
  crop: Crop;
  change: (next: Crop) => void;
}) {
  const { tr: t } = useTr();
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<{ id: number; x: number; y: number; start: Crop } | null>(
    null,
  );
  useLayoutEffect(() => {
    if (canvas.current) paint(canvas.current, image, crop);
  }, [image, crop]);
  function move(start: Crop, dx: number, dy: number) {
    const size = side(image, start.zoom);
    change(
      bounded(image, {
        ...start,
        x: start.x - (dx * size) / image.width,
        y: start.y - (dy * size) / image.height,
      }),
    );
  }
  function key(event: KeyboardEvent<HTMLCanvasElement>) {
    const step = event.shiftKey ? 0.1 : 0.02;
    const offsets: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    const offset = offsets[event.key];
    if (offset) {
      event.preventDefault();
      move(crop, ...offset);
    }
  }
  return (
    <>
      <canvas
        className="avatar-crop"
        width={512}
        height={512}
        ref={canvas}
        tabIndex={0}
        aria-label={t(
          "Область аватара. Перемещайте фото мышью или стрелками.",
          "Avatar area. Drag the photo or move it with arrow keys.",
        )}
        onKeyDown={key}
        onPointerDown={(event) => {
          if (!event.isPrimary || event.button !== 0) return;
          event.currentTarget.focus();
          event.currentTarget.setPointerCapture(event.pointerId);
          drag.current = {
            id: event.pointerId,
            x: event.clientX,
            y: event.clientY,
            start: crop,
          };
        }}
        onPointerMove={(event) => {
          const gesture = drag.current;
          if (!gesture || gesture.id !== event.pointerId) return;
          const width = event.currentTarget.getBoundingClientRect().width;
          move(
            gesture.start,
            (event.clientX - gesture.x) / width,
            (event.clientY - gesture.y) / width,
          );
        }}
        onLostPointerCapture={() => {
          drag.current = null;
        }}
      />
      <small>
        {t(
          "Перетащите фото или сдвиньте его стрелками.",
          "Drag the photo or move it with arrow keys.",
        )}
      </small>
      <label className="crop-zoom">
        <span>{t("Масштаб", "Zoom")}</span>
        <input
          aria-label={t("Масштаб", "Zoom")}
          type="range"
          min="1"
          max="4"
          step="0.05"
          value={crop.zoom}
          onChange={(e) =>
            change(bounded(image, { ...crop, zoom: e.target.valueAsNumber }))
          }
        />
        <output>{Math.round(crop.zoom * 100)}%</output>
      </label>
    </>
  );
}
