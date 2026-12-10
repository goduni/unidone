import {
  useCallback,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { hasPopover } from "../../shared/action-popup";
import { instant, localInput } from "../../shared/date";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import type { Choice } from "../../shared/picker";
import { Button, Icon, shortDate } from "../../shared/ui";

function positionMenu(
  menu: HTMLElement,
  anchor: HTMLElement,
  minWidth: number,
  align: "start" | "end",
) {
  const rect = anchor.getBoundingClientRect(),
    gap = 5,
    edge = 8;
  const viewport = window.visualViewport;
  const left = viewport?.offsetLeft ?? 0,
    top = viewport?.offsetTop ?? 0;
  const width = viewport?.width ?? innerWidth,
    height = viewport?.height ?? innerHeight;
  const below = Math.max(0, top + height - rect.bottom - gap - edge),
    above = Math.max(0, rect.top - top - gap - edge);
  const menuWidth = Math.min(Math.max(rect.width, minWidth), width - 2 * edge);
  menu.style.width = menuWidth + "px";
  menu.style.maxHeight = Math.min(340, Math.max(below, above)) + "px";
  const up = below < Math.min(menu.scrollHeight + 2, 340) && above > below;
  menu.style.maxHeight = Math.min(340, up ? above : below) + "px";
  const preferredLeft = align === "end" ? rect.right - menuWidth : rect.left;
  menu.style.left =
    Math.max(
      left + edge,
      Math.min(preferredLeft, left + width - edge - menuWidth),
    ) + "px";
  menu.style.top =
    (up ? rect.top - gap - menu.offsetHeight : rect.bottom + gap) + "px";
}

function useRowEditorPopover(
  trigger: RefObject<HTMLButtonElement | null>,
  popup: RefObject<HTMLElement | null>,
  options: {
    minWidth: number;
    align: "start" | "end";
  },
) {
  const [container, setContainer] = useState<Element | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const pending = useRef(false);
  const restoreFocus = useRef(false);
  const open = container !== null;

  const openPopover = useCallback(() => {
    setError("");
    setContainer(trigger.current?.closest("dialog[open]") ?? document.body);
  }, [trigger]);

  const closePopover = useCallback((shouldRestoreFocus = false) => {
    restoreFocus.current = shouldRestoreFocus;
    setContainer(null);
  }, []);

  useLayoutEffect(() => {
    if (!open && !busy && restoreFocus.current) {
      restoreFocus.current = false;
      trigger.current?.focus({ preventScroll: true });
    }
  }, [busy, open, trigger]);

  const runSave = useCallback(
    async <T,>(
      unchanged: boolean,
      nextValue: T,
      save: (value: T) => Promise<void>,
    ) => {
      if (pending.current) return;
      if (unchanged) {
        closePopover(true);
        return;
      }
      pending.current = true;
      setBusy(true);
      setError("");
      try {
        await save(nextValue);
        closePopover(true);
      } catch (cause) {
        setError(problem(cause));
      } finally {
        pending.current = false;
        setBusy(false);
      }
    },
    [closePopover],
  );

  const { minWidth, align } = options;
  useLayoutEffect(() => {
    const menu = popup.current,
      anchor = trigger.current;
    if (!open || !menu || !anchor) return;
    if (hasPopover()) menu.showPopover();
    function place() {
      if (menu && anchor) positionMenu(menu, anchor, minWidth, align);
    }
    function outside(e: Event) {
      if (pending.current) return;
      if (
        e.target instanceof Node &&
        !anchor?.contains(e.target) &&
        !menu?.contains(e.target)
      ) {
        restoreFocus.current = false;
        setContainer(null);
      }
    }
    function escape(e: globalThis.KeyboardEvent) {
      if (e.key !== "Escape" || pending.current) return;
      e.preventDefault();
      e.stopPropagation();
      closePopover(true);
    }
    place();
    const observer = new ResizeObserver(place);
    observer.observe(menu);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside, true);
    document.addEventListener("keydown", escape, true);
    window.addEventListener("scroll", place, true);
    window.addEventListener("resize", place);
    window.visualViewport?.addEventListener("resize", place);
    window.visualViewport?.addEventListener("scroll", place);
    return () => {
      observer.disconnect();
      if (hasPopover() && menu.matches(":popover-open")) menu.hidePopover();
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside, true);
      document.removeEventListener("keydown", escape, true);
      window.removeEventListener("scroll", place, true);
      window.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("scroll", place);
    };
  }, [align, closePopover, minWidth, open, popup, trigger]);

  return {
    container,
    open,
    busy,
    error,
    setError,
    openPopover,
    closePopover,
    runSave,
  };
}

export function RowChoiceEditor({
  label,
  title,
  value,
  options,
  searchable = false,
  minWidth = 224,
  save,
  children,
}: {
  label: string;
  title?: string | undefined;
  value: string;
  options: Choice[];
  searchable?: boolean;
  minWidth?: number;
  save: (value: string) => Promise<void>;
  children: ReactNode;
}) {
  const { tr } = useTr();
  const id = useId();
  const listId = id + "-list";
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState<string | undefined>(value);

  const { container, open, busy, error, openPopover, closePopover, runSave } =
    useRowEditorPopover(trigger, popup, { minWidth, align: "start" });

  const needle = query.trim().toLocaleLowerCase();
  const matches =
    searchable && needle
      ? options.filter((o) =>
          [o.label, o.detail].some((s) =>
            s?.toLocaleLowerCase().includes(needle),
          ),
        )
      : options;
  const activeIndex = Math.max(
    0,
    matches.findIndex((o) => o.value === active),
  );
  const activeChoice = matches[activeIndex];

  useLayoutEffect(() => {
    if (!open) return;
    if (searchable) searchInput.current?.focus({ preventScroll: true });
    else listRef.current?.focus({ preventScroll: true });
  }, [open, searchable]);

  useLayoutEffect(() => {
    if (!open) return;
    document
      .getElementById(listId + "-" + activeIndex)
      ?.scrollIntoView({ block: "nearest" });
  }, [activeIndex, listId, open]);

  function expand() {
    setQuery("");
    setActive(value);
    openPopover();
  }

  function handleMenuKeys(e: KeyboardEvent<HTMLElement>) {
    if (e.nativeEvent.isComposing || e.metaKey || e.ctrlKey) return;
    if (e.key === "Tab") {
      trigger.current?.focus({ preventScroll: true });
      closePopover(false);
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!matches.length) return;
      const nextIndex = Math.max(
        0,
        Math.min(
          matches.length - 1,
          activeIndex + (e.key === "ArrowDown" ? 1 : -1),
        ),
      );
      const next = matches[nextIndex];
      if (next) setActive(next.value);
      return;
    }
    if (!searchable && (e.key === "Home" || e.key === "End")) {
      e.preventDefault();
      const target = e.key === "Home" ? matches[0] : matches.at(-1);
      if (target) setActive(target.value);
      return;
    }
    if (e.key === "Enter" || (!searchable && e.key === " ")) {
      e.preventDefault();
      if (activeChoice)
        void runSave(activeChoice.value === value, activeChoice.value, save);
    }
  }

  return (
    <>
      <button
        ref={trigger}
        type="button"
        className="row-cell-trigger"
        aria-label={label}
        title={title}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-busy={busy || undefined}
        disabled={busy}
        onClick={() => {
          if (open) closePopover(false);
          else expand();
        }}
        onKeyDown={(e) => {
          if (!open && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
            e.preventDefault();
            expand();
          }
        }}
      >
        {children}
      </button>
      {open &&
        container &&
        createPortal(
          <div
            ref={popup}
            popover={hasPopover() ? "manual" : undefined}
            className="picker-menu row-editor-menu"
            aria-busy={busy || undefined}
          >
            {searchable && (
              <div className="row-editor-search">
                <Icon name="search" size={14} />
                <input
                  ref={searchInput}
                  type="text"
                  role="combobox"
                  aria-label={tr("Поиск: {label}", "Search: {label}", {
                    label,
                  })}
                  aria-expanded={true}
                  aria-autocomplete="list"
                  aria-controls={listId}
                  aria-activedescendant={
                    activeChoice ? listId + "-" + activeIndex : undefined
                  }
                  placeholder={tr("Найти…", "Find…")}
                  value={query}
                  disabled={busy}
                  autoComplete="off"
                  spellCheck={false}
                  onChange={(e) => {
                    setQuery(e.target.value);
                    setActive(undefined);
                  }}
                  onKeyDown={handleMenuKeys}
                />
              </div>
            )}
            <div
              ref={listRef}
              id={listId}
              className="row-editor-options"
              // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- Options carry avatars, priority dots and secondary login text.
              role="listbox"
              aria-label={label}
              tabIndex={searchable ? undefined : -1}
              aria-activedescendant={
                !searchable && activeChoice
                  ? listId + "-" + activeIndex
                  : undefined
              }
              onKeyDown={searchable ? undefined : handleMenuKeys}
            >
              {matches.map((option, index) => (
                <button
                  key={option.value}
                  id={listId + "-" + index}
                  type="button"
                  tabIndex={-1}
                  // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- Custom listbox option with leading icon/avatar and checkmark.
                  role="option"
                  className="picker-option"
                  aria-selected={option.value === value}
                  aria-label={[option.label, option.detail]
                    .filter(Boolean)
                    .join(" · ")}
                  data-active={index === activeIndex || undefined}
                  disabled={busy}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() =>
                    void runSave(option.value === value, option.value, save)
                  }
                >
                  {option.leading && (
                    <span aria-hidden="true" className="picker-symbol">
                      {option.leading}
                    </span>
                  )}
                  <span className="picker-copy">
                    <span>{option.label}</span>
                    {option.detail && <small>{option.detail}</small>}
                  </span>
                  {option.value === value && <Icon name="check" size={15} />}
                </button>
              ))}
              {!matches.length && (
                <output className="picker-empty">
                  {tr("Совпадений нет", "No matches")}
                </output>
              )}
            </div>
            {error && (
              <p className="row-editor-error" role="alert">
                {error}
              </p>
            )}
          </div>,
          container,
        )}
    </>
  );
}

function presetDeadline(now: number, daysOffset: number) {
  const base = new Date(now);
  const target = new Date(
    base.getFullYear(),
    base.getMonth(),
    base.getDate() + daysOffset,
    18,
    0,
    0,
    0,
  );
  if (daysOffset === 0 && target.getTime() <= now) {
    target.setHours(23, 59, 59, 0);
  }
  return target;
}

function sameInstant(left: string | null, right: string | null) {
  if (left === right) return true;
  if (left === null || right === null) return false;
  return Date.parse(left) === Date.parse(right);
}

export function RowDeadlineEditor({
  label,
  title,
  value,
  now,
  save,
  children,
}: {
  label: string;
  title?: string | undefined;
  value: string | null;
  now: number;
  save: (dueAt: string | null) => Promise<void>;
  children: ReactNode;
}) {
  const { tr, intl } = useTr();
  const dialogId = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDialogElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [draft, setDraft] = useState(() => localInput(value));

  const {
    container,
    open,
    busy,
    error,
    setError,
    openPopover,
    closePopover,
    runSave,
  } = useRowEditorPopover(trigger, popup, { minWidth: 258, align: "end" });

  useLayoutEffect(() => {
    if (!open) return;
    popup.current
      ?.querySelector<HTMLElement>("button, input")
      ?.focus({ preventScroll: true });
  }, [open]);

  function expand() {
    setDraft(localInput(value));
    openPopover();
  }

  function submitCustom(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (inputRef.current?.validity.badInput) {
      setError(
        tr(
          "Введите дату и время полностью.",
          "Enter a complete date and time.",
        ),
      );
      return;
    }
    if (!draft) {
      void runSave(value === null, null, save);
      return;
    }
    if (value !== null && draft === localInput(value)) {
      closePopover(true);
      return;
    }
    const nextIso = instant(draft);
    void runSave(sameInstant(value, nextIso), nextIso, save);
  }

  const today = presetDeadline(now, 0);
  const tomorrow = presetDeadline(now, 1);
  const nextWeek = presetDeadline(now, 7);
  const todayTime = new Intl.DateTimeFormat(intl, {
    hour: "2-digit",
    minute: "2-digit",
  }).format(today);
  const presets = [
    ...(today.getTime() > now
      ? [
          {
            key: "today",
            label: tr("Сегодня", "Today"),
            hint: todayTime,
            iso: today.toISOString(),
          },
        ]
      : []),
    {
      key: "tomorrow",
      label: tr("Завтра", "Tomorrow"),
      hint: shortDate(tomorrow.toISOString()),
      iso: tomorrow.toISOString(),
    },
    {
      key: "next-week",
      label: tr("Через неделю", "In a week"),
      hint: shortDate(nextWeek.toISOString()),
      iso: nextWeek.toISOString(),
    },
  ];

  return (
    <>
      <button
        ref={trigger}
        type="button"
        className="row-cell-trigger"
        aria-label={label}
        title={title}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? dialogId : undefined}
        aria-busy={busy || undefined}
        disabled={busy}
        onClick={() => {
          if (open) closePopover(false);
          else expand();
        }}
      >
        {children}
      </button>
      {open &&
        container &&
        createPortal(
          <dialog
            ref={popup}
            id={dialogId}
            popover={hasPopover() ? "manual" : undefined}
            open={!hasPopover()}
            aria-label={label}
            className="picker-menu row-deadline-menu"
            aria-busy={busy || undefined}
          >
            <div className="row-deadline-presets">
              {presets.map((preset) => (
                <button
                  key={preset.key}
                  type="button"
                  className="picker-option row-deadline-preset"
                  disabled={busy}
                  onClick={() =>
                    void runSave(
                      sameInstant(value, preset.iso),
                      preset.iso,
                      save,
                    )
                  }
                >
                  <Icon name="calendar" size={14} />
                  <span>{preset.label}</span>
                  <small className="row-deadline-hint">{preset.hint}</small>
                </button>
              ))}
            </div>
            <form
              className="row-deadline-form"
              noValidate
              onSubmit={submitCustom}
            >
              <label className="row-deadline-field">
                <span>{tr("Точная дата и время", "Exact date and time")}</span>
                <input
                  ref={inputRef}
                  type="datetime-local"
                  value={draft}
                  disabled={busy}
                  onChange={(e) => {
                    setDraft(e.target.value);
                    setError("");
                  }}
                />
              </label>
              {error && (
                <p className="row-editor-error" role="alert">
                  {error}
                </p>
              )}
              <div className="row-deadline-actions">
                {value && (
                  <Button
                    variant="quiet"
                    className="row-deadline-clear"
                    disabled={busy}
                    onClick={() => void runSave(false, null, save)}
                  >
                    {tr("Убрать срок", "Clear due date")}
                  </Button>
                )}
                <Button type="submit" variant="primary" disabled={busy}>
                  {tr("Сохранить", "Save")}
                </Button>
              </div>
            </form>
          </dialog>,
          container,
        )}
    </>
  );
}
