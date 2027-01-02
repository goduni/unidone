import { Picker, type Choice } from "./picker";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { problem } from "./http";
import { useTr } from "./i18n";

type Props = {
  label: string;
  value: string;
  save: (value: string) => Promise<void>;
  placeholder?: string;
  required?: boolean;
  showLabel?: boolean;
  step?: number;
  kind?: "title" | "text" | "datetime-local";
  options?: Choice[];
  searchable?: boolean | undefined;
  showGroupInValue?: boolean | undefined;
  focusOnMount?: boolean;
  onFinish?: () => void;
};

export function InlineField({
  label,
  value,
  save,
  placeholder,
  required,
  showLabel,
  step,
  options,
  searchable,
  showGroupInValue,
  focusOnMount,
  onFinish,
  kind = "title",
}: Props) {
  const { tr } = useTr();
  const [draft, setDraft] = useState<string | null>(null);
  const [confirmed, setConfirmed] = useState(value);
  const [previous, setPrevious] = useState(value);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [canRetry, setCanRetry] = useState(false);
  const pending = useRef(false);
  const cancelBlur = useRef(false);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const errorId = useId();
  const fieldId = useId();
  useEffect(() => {
    if (focusOnMount && textareaRef.current) {
      textareaRef.current.focus();
      const len = textareaRef.current.value.length;
      textareaRef.current.setSelectionRange(len, len);
    }
  }, [focusOnMount]);
  if (previous !== value) {
    setPrevious(value);
    setConfirmed(value);
  }
  const shown = draft ?? confirmed;
  async function commit(next: string) {
    if (pending.current) return;
    if (required && !next.trim()) {
      setCanRetry(false);
      setError(tr("Введите значение.", "Enter a value."));
      return;
    }
    if (next === confirmed) {
      setDraft(null);
      setError("");
      onFinish?.();
      return;
    }
    pending.current = true;
    setBusy(true);
    setError("");
    try {
      await save(next);
      setConfirmed(next);
      setDraft(null);
      onFinish?.();
    } catch (cause) {
      setDraft(next);
      setCanRetry(true);
      setError(problem(cause));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }
  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement | HTMLInputElement>) {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      cancelBlur.current = true;
      e.currentTarget.value = confirmed;
      setDraft(null);
      setError("");
      e.currentTarget.blur();
      onFinish?.();
    } else if (
      e.key === "Enter" &&
      (kind !== "text" || e.metaKey || e.ctrlKey)
    ) {
      e.preventDefault();
      e.currentTarget.blur();
    }
  }
  const common = {
    id: fieldId,
    "aria-label": label,
    "aria-invalid": error ? true : undefined,
    "aria-describedby": error ? errorId : undefined,
    required,
    value: shown,
  };
  const textProps = {
    ...common,
    placeholder,
    readOnly: busy,
    onKeyDown,
    onChange: (
      e: React.ChangeEvent<HTMLTextAreaElement | HTMLInputElement>,
    ) => {
      setDraft(e.target.value);
      setError("");
    },
    onBlur: (e: React.FocusEvent<HTMLTextAreaElement | HTMLInputElement>) => {
      if (cancelBlur.current) cancelBlur.current = false;
      else if (
        e.currentTarget.validity.badInput ||
        e.currentTarget.validity.stepMismatch
      ) {
        setCanRetry(false);
        setError(
          tr(
            "Введите дату и время полностью.",
            "Enter a complete date and time.",
          ),
        );
      } else void commit(e.currentTarget.value);
    },
  };
  return (
    <span className="inline-field" aria-busy={busy}>
      {showLabel && !options && <label htmlFor={fieldId}>{label}</label>}
      {options ? (
        <Picker
          label={label}
          hideLabel={!showLabel}
          options={options}
          searchable={searchable}
          showGroupInValue={showGroupInValue}
          value={shown}
          required={required}
          disabled={busy}
          invalid={Boolean(error)}
          describedBy={error ? errorId : undefined}
          onChange={(next) => {
            setDraft(next);
            void commit(next);
          }}
        />
      ) : kind === "datetime-local" ? (
        <input type="datetime-local" step={step} {...textProps} />
      ) : (
        <span
          className="growing-text"
          data-mirror={(shown || placeholder || "") + " "}
        >
          <textarea ref={textareaRef} rows={1} cols={1} {...textProps} />
        </span>
      )}
      {error && (
        <span id={errorId} className="inline-error" role="alert">
          {error}{" "}
          {canRetry && (
            <button type="button" onClick={() => void commit(shown)}>
              {tr("Повторить", "Retry")}
            </button>
          )}
        </span>
      )}
    </span>
  );
}
