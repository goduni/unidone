import { useId, useRef } from "react";
import { hasPopover, useActionPopup } from "../../shared/action-popup";
import { ActionForm } from "../../shared/forms";
import { intlLocale, useTr, type Locale } from "../../shared/i18n";
import { Button, IconButton } from "../../shared/ui";

const scheduleLabels: Record<Locale, Intl.DateTimeFormat> = {
  ru: new Intl.DateTimeFormat(intlLocale("ru"), {
    dateStyle: "medium",
    timeStyle: "medium",
  }),
  en: new Intl.DateTimeFormat(intlLocale("en"), {
    dateStyle: "medium",
    timeStyle: "medium",
  }),
};

export function ReminderActions({
  subject,
  when,
  position,
  cancel,
  removed,
}: {
  subject: string;
  when: string;
  position?: number;
  cancel: () => Promise<unknown>;
  removed: () => void;
}) {
  const { locale, tr } = useTr();
  const id = useId();
  const panel = useRef<HTMLDialogElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useActionPopup(trigger, panel);
  const formattedWhen = scheduleLabels[locale].format(new Date(when));
  const schedule = subject + " · " + formattedWhen;
  const ordinal = position
    ? tr(", № {position}", ", #{position}", { position })
    : "";
  return (
    <div className="reminder-actions">
      <IconButton
        ref={trigger}
        icon="more"
        label={tr(
          "Открыть действия с напоминанием {schedule}{ordinal}",
          "Open actions for reminder {schedule}{ordinal}",
          { schedule, ordinal },
        )}
        aria-expanded={popup.open}
        aria-controls={id}
        onClick={popup.toggle}
        aria-haspopup="dialog"
      />
      <dialog
        id={id}
        ref={panel}
        popover={hasPopover() ? "manual" : undefined}
        open={popup.open && !hasPopover()}
        hidden={!popup.open}
        aria-labelledby={id + "-question"}
        aria-describedby={id + "-schedule"}
        className="reminder-confirm"
      >
        <strong id={id + "-question"}>
          {tr("Удалить напоминание?", "Delete reminder?")}
        </strong>
        <small id={id + "-schedule"}>
          <span className="reminder-confirm-subject">{subject}</span>
          {formattedWhen}
          <span className="sr">{ordinal}</span>
        </small>
        <ActionForm
          label={tr("Удалить", "Delete")}
          leadingIcon="trash"
          variant="danger"
          className="workspace-dialog-form"
          submit={cancel}
          done={() => {
            popup.close();
            removed();
          }}
        >
          <Button variant="quiet" onClick={popup.close}>
            {tr("Отмена", "Cancel")}
          </Button>
        </ActionForm>
      </dialog>
    </div>
  );
}
