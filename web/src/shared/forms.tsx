import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import {
  Button,
  Feedback,
  Icon,
  IconButton,
  type IconName,
  type ButtonVariant,
} from "./ui";
import { problem } from "./http";
import { useTr } from "./i18n";
export function ActionForm<T>({
  children,
  submit,
  done,
  committed,
  cancel,
  onBusy,
  label,
  variant = "primary",
  icon,
  leadingIcon,
  className,
  canSubmit = true,
}: {
  canSubmit?: boolean;
  className?: string;
  children?: ReactNode;
  submit: (form: FormData) => Promise<T>;
  done?: (value: T) => void;
  committed?: () => void;
  cancel?: () => void;
  label: string;
  variant?: ButtonVariant;
  icon?: IconName;
  leadingIcon?: IconName;
  onBusy?: (pending: boolean) => void;
}) {
  const [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  const mounted = useRef(true),
    pending = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  async function handle(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (pending.current || !canSubmit) return;
    pending.current = true;
    setBusy(true);
    onBusy?.(true);
    setError("");
    try {
      const form = e.currentTarget;
      const result = await submit(new FormData(form));
      committed?.();
      if (mounted.current) {
        form.reset();
        done?.(result);
      }
    } catch (err) {
      if (mounted.current) setError(problem(err));
    } finally {
      pending.current = false;
      if (mounted.current) {
        setBusy(false);
        onBusy?.(false);
      }
    }
  }
  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- The native form handles Escape from each focusable control in an inline editor.
    <form
      className={className}
      onSubmit={handle}
      aria-busy={busy}
      onKeyDown={
        cancel &&
        ((event) => {
          if (
            !busy &&
            event.key === "Escape" &&
            !event.nativeEvent.isComposing
          ) {
            event.preventDefault();
            event.stopPropagation();
            cancel();
          }
        })
      }
    >
      <fieldset disabled={busy}>{children}</fieldset>
      {error && <Feedback kind="error">{error}</Feedback>}
      <Button
        type="submit"
        variant={variant}
        disabled={busy || !canSubmit}
        aria-busy={busy}
        className={icon ? "icon-button" : undefined}
        aria-label={icon ? label : undefined}
        title={icon ? label : undefined}
      >
        {busy && <span className="action-progress" aria-hidden="true" />}
        {!busy && leadingIcon && <Icon name={leadingIcon} size={15} />}
        {icon ? !busy && <Icon name={icon} size={15} /> : label}
      </Button>
    </form>
  );
}
export function InlineNameForm<T>({
  initialValue = "",
  label,
  action,
  cancelLabel,
  mark,
  leadingControl,
  save,
  cancel,
  ...events
}: {
  initialValue?: string;
  label: string;
  action: string;
  cancelLabel: string;
  mark?: ReactNode;
  leadingControl?: ReactNode;
  save: (name: string) => Promise<T>;
  cancel: () => void;
  done: (value: T) => void;
  committed?: () => void;
}) {
  const [name, setName] = useState(initialValue);
  const input = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  return (
    <ActionForm
      className="inline-name-form"
      label={action}
      icon="check"
      canSubmit={Boolean(name.trim())}
      cancel={cancel}
      submit={() => save(name.trim())}
      {...events}
    >
      {leadingControl}
      <label>
        {mark}
        <input
          ref={input}
          name="name"
          aria-label={label}
          placeholder={label}
          required
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
      </label>
      <IconButton icon="close" label={cancelLabel} onClick={cancel} />
    </ActionForm>
  );
}
export function Field({
  label,
  name,
  type = "text",
  required = false,
}: {
  label: string;
  name: string;
  type?: string;
  required?: boolean;
}) {
  return (
    <label>
      {label}
      <input name={name} type={type} required={required} />
    </label>
  );
}
export function optional(form: FormData, key: string) {
  return String(form.get(key) ?? "").trim() || null;
}

export function TaskTextFields({
  title,
  description,
}: {
  title: string;
  description: string;
}) {
  const { tr } = useTr();
  const titleInput = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const field = titleInput.current,
      dialog = field?.closest("dialog");
    if (
      dialog?.open &&
      (document.activeElement === dialog ||
        document.activeElement === dialog.querySelector(".dialog-head button"))
    )
      field?.focus();
  }, []);

  return (
    <>
      {" "}
      <label>
        {tr("Название задачи", "Task title")}
        <input
          ref={titleInput}
          data-initial-focus
          placeholder={tr("Что нужно сделать?", "What needs to be done?")}
          name="title"
          defaultValue={title}
          required
        />
      </label>
      <label>
        {tr("Описание", "Description")}
        <textarea
          aria-label={tr("Описание", "Description")}
          name="description"
          defaultValue={description}
        />
      </label>
    </>
  );
}
