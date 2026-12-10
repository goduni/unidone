import { useState, type ReactNode } from "react";
import { ActionForm } from "./forms";
import { ApiError } from "./http";
import { Button, Dialog } from "./ui";
import { useTr } from "./i18n";

export function FormDialog({
  title,
  label,
  children,
  danger,
  submit,
  committed,
  done,
  close,
  cascade,
  canSubmit = true,
}: {
  title: string;
  label: string;
  children: ReactNode;
  danger?: boolean;
  submit: (form: FormData) => Promise<unknown>;
  committed?: () => void;
  canSubmit?: boolean;
  done?: () => void;
  close: () => void;
  cascade?: {
    code: string;
    acknowledgement: string;
    submit: () => Promise<unknown>;
  };
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [hasContents, setHasContents] = useState(false);
  const [consent, setConsent] = useState(false);
  const additional = hasContents ? cascade : undefined;
  return (
    <Dialog
      key={String(hasContents)}
      title={title}
      close={close}
      dismissible={!busy}
    >
      <ActionForm
        className="workspace-dialog-form"
        label={
          additional
            ? tr("Удалить с содержимым", "Delete with contents")
            : label
        }
        variant={danger ? "danger" : "primary"}
        canSubmit={canSubmit && (!additional || consent)}
        onBusy={setBusy}
        submit={async (form) => {
          try {
            if (additional) await additional.submit();
            else await submit(form);
          } catch (error) {
            if (
              !additional &&
              cascade &&
              error instanceof ApiError &&
              error.code === cascade.code
            ) {
              return false;
            }
            throw error;
          }
          committed?.();
          return true;
        }}
        done={(complete) => {
          if (complete) {
            close();
            done?.();
          } else setHasContents(true);
        }}
      >
        {additional ? (
          <label className="tick">
            <input
              type="checkbox"
              checked={consent}
              onChange={(e) => setConsent(e.target.checked)}
            />
            {additional.acknowledgement}
          </label>
        ) : (
          children
        )}
        <Button variant="quiet" data-initial-focus onClick={close}>
          {tr("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}
