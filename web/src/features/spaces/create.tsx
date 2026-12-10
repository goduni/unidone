import { AvatarFile, createWithAvatar } from "../../shared/avatar-file";
import { ActionForm, optional } from "../../shared/forms";
import { object, str } from "../../shared/decode";
import { ApiError } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { suggestedProjectKey } from "./project-key";
import { useState } from "react";
import { Button, Dialog } from "../../shared/ui";
import type { Space } from "./data";
const created = object({ id: str });
export function CreateSpaceDialog({
  open,
  reload,
  close,
}: {
  open: (id: string) => void;
  reload: () => void;
  close: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [photo, setPhoto] = useState<Blob | null>(null);
  return (
    <Dialog
      title={tr("Новое пространство", "New space")}
      close={close}
      dismissible={!busy}
    >
      <ActionForm
        className="workspace-dialog-form"
        label={tr("Создать пространство", "Create space")}
        onBusy={setBusy}
        canSubmit={Boolean(name.trim())}
        committed={reload}
        submit={async () =>
          created(
            await createWithAvatar("/api/spaces", { name: name.trim() }, photo),
          )
        }
        done={(v) => open(v.id)}
      >
        <div className="identity-field">
          <AvatarFile
            label={tr("Аватар пространства", "Space avatar")}
            icon="space"
            draft={setPhoto}
          />
          <label>
            {tr("Название пространства", "Space name")}
            <input
              data-initial-focus
              name="name"
              required
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
          </label>
        </div>
        <Button variant="quiet" onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}
export function CreateProjectDialog({
  space,
  open,
  close,
  reload,
}: {
  space: Space;
  open: (id: string) => void;
  close: () => void;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [photo, setPhoto] = useState<Blob | null>(null);
  const [manualKey, setManualKey] = useState<string | null>(null);
  const key = manualKey ?? suggestedProjectKey(name);
  return (
    <Dialog
      title={tr("Новый проект", "New project")}
      close={close}
      dismissible={!busy}
    >
      <ActionForm
        className="workspace-dialog-form"
        label={tr("Создать проект", "Create project")}
        onBusy={setBusy}
        canSubmit={Boolean(name.trim() && key.trim())}
        committed={reload}
        submit={async (f) => {
          try {
            return created(
              await createWithAvatar(
                "/api/spaces/" + space.id + "/projects",
                {
                  name: name.trim(),
                  key: key.trim(),
                  description: optional(f, "description"),
                },
                photo,
              ),
            );
          } catch (err) {
            if (err instanceof ApiError && err.code === "project_key_taken")
              throw Error(
                tr(
                  "Этот ключ уже занят в пространстве. Введите другой ключ проекта.",
                  "This key is already taken in this space. Enter a different project key.",
                ),
              );
            throw err;
          }
        }}
        done={(v) => open(v.id)}
      >
        <p>
          {tr("Пространство «{name}»", "Space “{name}”", { name: space.name })}
        </p>
        <div className="identity-field">
          <AvatarFile
            label={tr("Аватар проекта", "Project avatar")}
            icon="folder"
            draft={setPhoto}
          />
          <label>
            {tr("Название проекта", "Project name")}
            <input
              data-initial-focus
              name="name"
              required
              value={name}
              onChange={(e) => {
                setName(e.target.value);
                if (manualKey === "") setManualKey(null);
              }}
            />
          </label>
        </div>
        <label>
          {tr("Ключ проекта", "Project key")}
          <input
            name="key"
            required
            pattern={"\\s*[A-Za-z][A-Za-z0-9]{0,31}\\s*"}
            placeholder="WEB"
            title={tr(
              "До 32 латинских букв и цифр, первый символ — буква",
              "Up to 32 ASCII letters and digits, starting with a letter",
            )}
            value={key}
            onChange={(e) => setManualKey(e.target.value)}
          />
        </label>
        <label>
          {tr("Описание", "Description")}
          <textarea name="description" rows={2} />
        </label>
        <Button variant="quiet" onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}
