import { createRoot } from "react-dom/client";
import { useState } from "react";
import { AvatarFile, createWithAvatar } from "../../src/shared/avatar-file";
import { Button, Dialog } from "../../src/shared/ui";
import { waitFor } from "./wait-for";

const originalFetch = window.fetch.bind(window);
let submitted = 0;
const captured = Promise.withResolvers<string>();
const browser: Window = window;
browser.fetch = async (path, init) => {
  if (path !== "/api/spaces") return originalFetch(path, init);
  submitted++;
  captured.resolve(JSON.parse(String(init?.body)).avatar_png);
  return Response.json({ id: "created" });
};

function TestForm() {
  const [photo, setPhoto] = useState<Blob | null>(null);
  return (
    <Dialog title="Пространство" close={() => {}}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void createWithAvatar("/api/spaces", { name: "Студия" }, photo);
        }}
      >
        <AvatarFile label="Аватар" draft={setPhoto} />
        <Button type="submit">Создать</Button>
      </form>
    </Dialog>
  );
}

async function check() {
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <TestForm />,
  );
  const trigger = await waitFor(
    () => document.querySelector<HTMLButtonElement>(".avatar-trigger"),
    "missing picker",
  );
  trigger.focus();
  trigger.click();
  const editor = await waitFor(
    () => document.querySelector<HTMLElement>(".avatar-editor"),
    "missing crop editor",
  );
  const source = document.createElement("canvas");
  source.width = 900;
  source.height = 300;
  const ctx = source.getContext("2d")!;
  for (const [i, color] of ["red", "green", "blue"].entries()) {
    ctx.fillStyle = color;
    ctx.fillRect(i * 300, 0, 300, 300);
  }
  const blob = await new Promise<Blob>((resolve) =>
    source.toBlob((photo) => resolve(photo!)),
  );
  const file = editor.querySelector<HTMLInputElement>('input[type="file"]')!;
  const transfer = new DataTransfer();
  transfer.items.add(new File([blob], "stripes.png", { type: "image/png" }));
  file.files = transfer.files;
  file.dispatchEvent(new Event("change", { bubbles: true }));
  const canvas = await waitFor(
    () => editor.querySelector("canvas"),
    "missing crop preview",
  );
  canvas.focus();
  for (let i = 0; i < 12; i++) {
    canvas.dispatchEvent(
      new KeyboardEvent("keydown", {
        bubbles: true,
        key: "ArrowLeft",
        shiftKey: true,
      }),
    );
    await new Promise(requestAnimationFrame);
  }
  const apply = editor.querySelector<HTMLButtonElement>(
    'button[data-variant="primary"]',
  )!;
  apply.click();
  await waitFor(
    () =>
      !document.querySelector(".avatar-editor") && trigger.querySelector("img"),
    "crop not applied",
  );
  if (submitted || document.activeElement !== trigger)
    throw Error("applying the crop submitted the parent form or lost focus");
  trigger.focus();
  trigger.click();
  const reopened = await waitFor(
    () => document.querySelector<HTMLCanvasElement>(".avatar-editor canvas"),
    "missing original on reopen",
  );
  reopened.dispatchEvent(
    new KeyboardEvent("keydown", {
      bubbles: true,
      key: "ArrowRight",
      shiftKey: true,
    }),
  );
  reopened
    .closest("dialog")!
    .dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(
    () => !document.querySelector(".avatar-editor"),
    "cancel did not close the crop editor",
  );
  document.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
  const png = await captured.promise;
  const image = await createImageBitmap(
    await (await originalFetch("data:image/png;base64," + png)).blob(),
  );
  if (image.width !== 300 || image.height !== 300)
    throw Error("crop enlarged the source");
  ctx.clearRect(0, 0, source.width, source.height);
  ctx.drawImage(image, 0, 0);
  image.close();
  if (ctx.getImageData(0, 0, 1, 1).data[3] !== 0)
    throw Error("the saved PNG exposed pixels outside the chosen circle");
  const pixel = ctx.getImageData(8, 150, 1, 1).data;
  if (pixel[2] !== 255 || pixel[1] !== 0 || pixel[0] !== 0)
    throw Error("submitted thumbnail did not preserve the selected right edge");
  return "ok";
}
void check().then(
  (body) => originalFetch("/result", { method: "POST", body }),
  (error: unknown) =>
    originalFetch("/result", { method: "POST", body: String(error) }),
);
