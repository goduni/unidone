import {
  Fragment,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { Avatar, Icon, type IconName } from "./ui";
import "./picker.css";
import { hasPopover } from "./action-popup";
import { useTr } from "./i18n";
import { createPortal } from "react-dom";

export type Choice = {
  value: string;
  label: string;
  detail?: string;
  group?: string;
  groupId?: string;
  leading?: ReactNode;
};
export function personChoice(
  person: {
    name: string;
    login: string;
    avatar_url: string | null;
    is_bot?: boolean;
  },
  value: string,
): Choice {
  return {
    value,
    label: person.name,
    detail: person.is_bot ? "@" + person.login + " · AI" : "@" + person.login,
    leading: <Avatar name={person.name} src={person.avatar_url} />,
  };
}
type Props = {
  label: string;
  options: Choice[];
  name?: string;
  value?: string | undefined;
  defaultValue?: string | undefined;
  onChange?: (value: string) => void;
  disabled?: boolean;
  required?: boolean | undefined;
  hideLabel?: boolean;
  showGroupInValue?: boolean | undefined;
  searchable?: boolean | undefined;
  onSearch?: (query: string) => void;
  loading?: boolean;
  invalid?: boolean;
  describedBy?: string | undefined;
  action?:
    | {
        label: string;
        icon?: IconName;
        onClick: () => void;
      }
    | undefined;
};

function position(menu: HTMLElement, anchor: HTMLElement) {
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
  const menuWidth = Math.min(Math.max(rect.width, 232), width - 2 * edge);
  menu.style.width = menuWidth + "px";
  const optionsEl = menu.querySelector<HTMLElement>(".picker-options");
  const footerEl = menu.querySelector<HTMLElement>(".picker-footer");
  const contentHeight = optionsEl
    ? optionsEl.scrollHeight + (footerEl?.offsetHeight ?? 0) + 2
    : menu.scrollHeight + 2;
  const up = below < Math.min(contentHeight, 288) && above > below;
  menu.style.maxHeight = Math.min(288, up ? above : below) + "px";
  menu.style.left =
    Math.max(
      left + edge,
      Math.min(rect.left, left + width - edge - menuWidth),
    ) + "px";
  menu.style.top =
    (up ? rect.top - gap - menu.offsetHeight : rect.bottom + gap) + "px";
}

export function Picker({
  label,
  options,
  name,
  value,
  defaultValue,
  onChange,
  disabled,
  required,
  hideLabel,
  showGroupInValue = true,
  searchable = options.length > 7,
  onSearch,
  loading,
  invalid,
  describedBy,
  action,
}: Props) {
  const { tr, intl } = useTr();
  const id = useId(),
    listId = id + "-list";
  const [local, setLocal] = useState(defaultValue);
  const selected =
    options.find((o) => o.value === (value ?? local)) ?? options[0];
  const [container, setContainer] = useState<Element | null>(null),
    [query, setQuery] = useState(""),
    [active, setActive] = useState<string>(),
    [actionFocused, setActionFocused] = useState(false);
  const root = useRef<HTMLSpanElement>(null),
    field = useRef<HTMLInputElement>(null),
    menu = useRef<HTMLSpanElement>(null),
    actionButton = useRef<HTMLButtonElement>(null);
  const open = container !== null;
  const setOpen = useCallback((value: boolean) => {
    if (!value) setActionFocused(false);
    setContainer(
      value ? (field.current?.closest("dialog[open]") ?? document.body) : null,
    );
  }, []);
  const needle = query.trim().toLocaleLowerCase(intl);
  const matches =
    !onSearch && needle
      ? options.filter((o) =>
          [o.label, o.detail, o.group].some((s) =>
            s?.toLocaleLowerCase(intl).includes(needle),
          ),
        )
      : options;
  const index = Math.max(
    0,
    matches.findIndex((o) => o.value === active),
  );
  const current = matches[index];
  const caption =
    selected &&
    [showGroupInValue && selected.group, selected.label, selected.detail]
      .filter(Boolean)
      .join(" · ");
  function expand() {
    onSearch?.("");
    setQuery("");
    setActive(selected?.value);
    setOpen(true);
  }
  function choose(o: Choice) {
    setLocal(o.value);
    setOpen(false);
    setQuery("");
    if (o.value !== selected?.value) onChange?.(o.value);
  }
  useEffect(() => {
    const form = field.current?.form;
    function reset() {
      setLocal(defaultValue);
      setOpen(false);
      setQuery("");
    }
    form?.addEventListener("reset", reset);
    return () => form?.removeEventListener("reset", reset);
  }, [defaultValue, setOpen]);
  useLayoutEffect(() => {
    const popup = menu.current,
      anchor = field.current;
    if (!open || !popup || !anchor) return;
    if (hasPopover()) popup.showPopover();
    function place() {
      if (popup && anchor) position(popup, anchor);
    }
    function onScroll(e: Event) {
      if (e.target instanceof Node && popup?.contains(e.target)) return;
      place();
    }
    function outside(e: PointerEvent) {
      if (
        e.target instanceof Node &&
        !root.current?.contains(e.target) &&
        !popup?.contains(e.target)
      )
        setOpen(false);
    }
    place();
    document.addEventListener("pointerdown", outside, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", place);
    window.visualViewport?.addEventListener("resize", place);
    window.visualViewport?.addEventListener("scroll", place);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("scroll", place);
    };
  }, [open, setOpen]);
  useLayoutEffect(() => {
    if (!open || !menu.current || !field.current) return;
    position(menu.current, field.current);
    document
      .getElementById(listId + "-" + index)
      ?.scrollIntoView({ block: "nearest" });
  }, [open, index, listId, query, options.length]);
  function handleBlur(relatedTarget: EventTarget | null) {
    if (
      relatedTarget instanceof Node &&
      (root.current?.contains(relatedTarget) ||
        menu.current?.contains(relatedTarget))
    )
      return;
    setOpen(false);
  }
  function keys(e: KeyboardEvent<HTMLInputElement>) {
    if (e.nativeEvent.isComposing || e.metaKey || e.ctrlKey) return;
    if (e.key === "Tab" && !e.shiftKey && open && action) {
      e.preventDefault();
      actionButton.current?.focus({ preventScroll: true });
      return;
    }
    if (e.key === "Escape" && open) {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
      return;
    }
    if (e.key === "Enter" || (!searchable && e.key === " ")) {
      e.preventDefault();
      if (!open) expand();
      else if (current) choose(current);
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) {
        expand();
        return;
      }
      if (
        e.key === "ArrowDown" &&
        action &&
        (matches.length === 0 || index === matches.length - 1)
      ) {
        actionButton.current?.focus({ preventScroll: true });
        return;
      }
      setActive(
        matches[
          Math.max(
            0,
            Math.min(
              matches.length - 1,
              index + (e.key === "ArrowDown" ? 1 : -1),
            ),
          )
        ]?.value,
      );
    } else if (!searchable && (e.key === "Home" || e.key === "End")) {
      e.preventDefault();
      if (!open) expand();
      setActive((e.key === "Home" ? options[0] : options.at(-1))?.value);
    } else if (!searchable && e.key.length === 1 && !e.altKey) {
      const match = options.find((o) =>
        o.label
          .toLocaleLowerCase(intl)
          .startsWith(e.key.toLocaleLowerCase(intl)),
      );
      if (match) {
        e.preventDefault();
        if (!open) expand();
        setActive(match.value);
      }
    }
  }
  return (
    <span className="picker" ref={root}>
      {!hideLabel && <label htmlFor={id}>{label}</label>}
      <span className="picker-control" data-open={open || undefined}>
        {(selected?.leading || (open && searchable)) && (
          <span className="picker-leading" aria-hidden="true">
            {open && searchable ? (
              <Icon name="search" size={15} />
            ) : (
              selected?.leading
            )}
          </span>
        )}
        <input
          ref={field}
          id={id}
          type="text"
          role="combobox"
          aria-label={label}
          aria-expanded={open}
          aria-autocomplete={searchable ? "list" : "none"}
          aria-controls={open ? listId : undefined}
          aria-activedescendant={
            open && current && !actionFocused ? listId + "-" + index : undefined
          }
          aria-invalid={invalid || undefined}
          aria-describedby={describedBy}
          aria-required={required}
          value={open && searchable ? query : (caption ?? "")}
          title={caption}
          placeholder={
            open && searchable
              ? tr("Найти…", "Search…")
              : tr("Нет вариантов", "No options")
          }
          readOnly={!searchable}
          disabled={disabled}
          autoComplete="off"
          spellCheck={false}
          onClick={() => {
            if (!open) expand();
            else if (!searchable) setOpen(false);
          }}
          onFocus={(e) => {
            if (searchable) e.target.select();
          }}
          onPaste={(e) => {
            if (searchable && !open) e.currentTarget.select();
          }}
          onChange={(e) => {
            const edit = e.nativeEvent;
            // The collapsed field displays the committed caption. Its first edit starts a new search.
            const next =
              !open && edit instanceof InputEvent
                ? edit.inputType.startsWith("delete")
                  ? ""
                  : (edit.data ?? e.target.value)
                : e.target.value;
            setQuery(next);
            onSearch?.(next);
            setActive(undefined);
            setOpen(true);
          }}
          onBlur={(e) => handleBlur(e.relatedTarget)}
          onKeyDown={keys}
        />
        <Icon name="down" size={14} />
      </span>
      {name && (
        <select
          hidden
          aria-hidden="true"
          tabIndex={-1}
          name={name}
          required={required}
          disabled={disabled}
          onInvalid={(e) => {
            e.preventDefault();
            field.current?.focus();
            expand();
          }}
        >
          <option value={selected?.value ?? ""}>{caption}</option>
        </select>
      )}
      {open &&
        createPortal(
          <span
            ref={menu}
            popover={hasPopover() ? "manual" : undefined}
            className="picker-menu"
          >
            <span
              className="picker-options"
              tabIndex={-1}
              // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- Rich options include member pictures and column markers; the input owns keyboard focus.
              role="listbox"
              id={listId}
              aria-label={label}
              onMouseDown={(e) => e.preventDefault()}
            >
              {matches.map((o, i) => (
                <Fragment key={o.value}>
                  {o.group &&
                    (o.groupId ?? o.group) !==
                      (matches[i - 1]?.groupId ?? matches[i - 1]?.group) && (
                      <span className="picker-group" aria-hidden="true">
                        {o.group}
                      </span>
                    )}
                  <button
                    type="button"
                    tabIndex={-1}
                    className="picker-option"
                    // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- This option supports images and a second line of text.
                    role="option"
                    id={listId + "-" + i}
                    aria-selected={o.value === selected?.value}
                    aria-label={[o.group, o.label, o.detail]
                      .filter(Boolean)
                      .join(" · ")}
                    data-active={(!actionFocused && i === index) || undefined}
                    onClick={() => choose(o)}
                  >
                    {o.leading && (
                      <span aria-hidden="true" className="picker-symbol">
                        {o.leading}
                      </span>
                    )}
                    <span className="picker-copy">
                      <span>{o.label}</span>
                      {o.detail && <small>{o.detail}</small>}
                    </span>
                    {o.value === selected?.value && (
                      <Icon name="check" size={15} />
                    )}
                  </button>
                </Fragment>
              ))}
              {loading && (
                <output className="picker-empty">
                  {tr("Поиск…", "Searching…")}
                </output>
              )}
              {!loading && !matches.length && (
                <output className="picker-empty">
                  {options.length
                    ? tr("Совпадений нет", "No matches")
                    : tr("Нет вариантов", "No options")}
                </output>
              )}
            </span>
            {action && (
              <span className="picker-footer">
                <button
                  ref={actionButton}
                  type="button"
                  className="picker-action"
                  onMouseDown={(e) => e.preventDefault()}
                  onFocus={() => setActionFocused(true)}
                  onBlur={(e) => {
                    setActionFocused(false);
                    handleBlur(e.relatedTarget);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") {
                      e.preventDefault();
                      e.stopPropagation();
                      setOpen(false);
                      field.current?.focus({ preventScroll: true });
                    } else if (
                      e.key === "ArrowUp" ||
                      (e.key === "Tab" && e.shiftKey)
                    ) {
                      e.preventDefault();
                      field.current?.focus({ preventScroll: true });
                    } else if (e.key === "Tab") {
                      field.current?.focus({ preventScroll: true });
                      setOpen(false);
                    }
                  }}
                  onClick={() => {
                    field.current?.focus({ preventScroll: true });
                    setOpen(false);
                    setQuery("");
                    action.onClick();
                  }}
                >
                  {action.icon && (
                    <span aria-hidden="true" className="picker-symbol">
                      <Icon name={action.icon} size={15} />
                    </span>
                  )}
                  <span>{action.label}</span>
                </button>
              </span>
            )}
          </span>,
          container,
        )}
    </span>
  );
}
