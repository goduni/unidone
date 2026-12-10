import { useState, useEffect } from "react";
import { ActionForm } from "../../shared/forms";
import { useTr } from "../../shared/i18n";
import { Button, Dialog } from "../../shared/ui";
import { issueToken } from "./account-api";

export function TokenDialog({
  account,
  close,
  reload,
}: {
  account: string;
  close: () => void;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [shown, show] = useState<Awaited<ReturnType<typeof issueToken>> | null>(
    null,
  );
  const [copyMessage, copied] = useState("");
  const nameLength = [...name.trim()].length;
  useEffect(() => {
    window.addEventListener("pagehide", close);
    return () => window.removeEventListener("pagehide", close);
  }, [close]);
  if (shown)
    return (
      <Dialog key={shown.id} title={shown.name} close={close}>
        <div className="secret">
          <label>
            {tr("Секрет нового ключа", "New token secret")}
            <input
              data-initial-focus
              readOnly
              autoComplete="off"
              spellCheck={false}
              value={shown.token}
            />
          </label>
          <small>
            {tr("ID ключа", "Token ID")} · <code>{shown.id}</code>
          </small>
          <small>
            {tr(
              "Скопируйте секрет сейчас. Он виден один раз.",
              "Copy the secret now. It is shown only once.",
            )}
          </small>
          <div className="profile-key-actions">
            <Button
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(shown.token);
                  copied(tr("Скопировано", "Copied"));
                } catch {
                  copied(
                    tr(
                      "Выделите секрет и скопируйте вручную.",
                      "Select the secret and copy it manually.",
                    ),
                  );
                }
              }}
            >
              {tr("Скопировать", "Copy")}
            </Button>
            <Button variant="quiet" onClick={close}>
              {tr("Скрыть", "Hide")}
            </Button>
            <output>{copyMessage}</output>
          </div>
        </div>
      </Dialog>
    );
  return (
    <Dialog
      title={tr("Новый API-ключ", "New API token")}
      close={() => {
        if (!busy) close();
      }}
    >
      <ActionForm
        className="key-confirm"
        label={tr("Выпустить ключ", "Issue token")}
        onBusy={setBusy}
        canSubmit={nameLength > 0 && nameLength <= 80}
        submit={() => issueToken(account, name)}
        committed={reload}
        done={show}
      >
        <label>
          {tr("Название ключа", "Token name")}
          <input
            data-initial-focus
            required
            name="name"
            autoComplete="off"
            placeholder={tr("Например, сборка сайта", "e.g., Site build")}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        {nameLength > 80 && (
          <small role="alert">
            {tr(
              "Название может содержать до 80 символов.",
              "Name can be up to 80 characters.",
            )}
          </small>
        )}
        <p>
          {tr(
            "Ключ даст приложению доступ к задачам и проектам с вашими правами.",
            "This token gives an application access to tasks and projects with your permissions.",
          )}
        </p>
        <Button variant="quiet" onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}
