import {
  useLayoutEffect,
  useState,
  useId,
  useRef,
  type ComponentPropsWithRef,
  type ReactNode,
} from "react";
import { getLocale, intlLocale, useTr, type Locale } from "./i18n";

const strokes = {
  guide: "M4 4h6q2 0 2 2 0-2 2-2h6v14h-6q-2 0-2 2 0-2-2-2H4zM12 6v14",
  code: "m7 7-5 5 5 5m10-10 5 5-5 5m-4-14-2 18",
  copy: "M9 8h11v13H9zM15 8V3H4v13h5",
  home: "M3 10 12 3l9 7v10h-6v-7H9v7H3Z",
  person: "M15 7a3 3 0 1 1-6 0 3 3 0 1 1 6 0M5 20v-2a7 7 0 0 1 14 0v2",
  inbox: "M3 13 6 5h12l3 8v6H3z M3 13h5l2 3h4l2-3h5",
  clock: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 6v6l4 2",
  space: "m2 8 10-5 10 5-10 5z M4 12l8 4 8-4 M5 16l7 4 7-4",
  folder: "M3 6h6l2 3h10v10H3z",
  archive: "M3 4h18v5H3zM5 9v11h14V9M10 13h4",
  panel: "M3 4h18v16H3z M9 4v16",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0m-2 5 6 6",
  plus: "M12 4v16M4 12h16",
  down: "m6 9 6 6 6-6",
  sortUp: "M12 20V4m-6 6 6-6 6 6",
  sortDown: "M12 4v16m-6-6 6 6 6-6",
  arrow: "M4 12h15m-6-6 6 6-6 6",
  list: "M8 6h13M8 12h13M8 18h13 M3 6h1M3 12h1M3 18h1",
  board: "M3 4h18v16H3zM9 4v16M15 4v16",
  calendar: "M3 5h18v16H3zM3 10h18M7 3v4M17 3v4",
  filter: "M3 6h18M6 11h12M10 16h4",
  settings: "M3 7h7m5 0h6M3 17h12m4 0h2M10 4v6m5 4v6",
  gear: "M10 3h4l.6 2.4 1.5.9 2.4-.7 2 3.4-1.8 1.7v2.6l1.8 1.7-2 3.4-2.4-.7-1.5.9L14 21h-4l-.6-2.4-1.5-.9-2.4.7-2-3.4 1.8-1.7v-2.6L3.5 9l2-3.4 2.4.7 1.5-.9ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0",
  refresh:
    "M20 11a8 8 0 0 0-14-5L3 9m0-5v5h5m-4 4a8 8 0 0 0 14 5l3-3m0 5v-5h-5",
  moon: "M20.3 14.2A8.6 8.6 0 0 1 9.8 3.7a8.6 8.6 0 1 0 10.5 10.5Z",
  sun: "M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M19 5l-2 2M7 17l-2 2",
  more: "M4 12h1m6 0h1m6 0h1",
  close: "m6 6 12 12M18 6 6 18",
  company: "M3 21h18M5 21V7l7-4v18m0-10h7v10M8 9v1m0 3v1m7 0v1",
  clip: "m8 13 7-7a3 3 0 0 1 4 4l-9 9a5 5 0 1 1-7-7l10-10m-7 13 8-8",
  send: "M12 19V5m-6 6 6-6 6 6",
  message: "M3 4h18v13H9l-6 4z",
  check: "m5 12 5 5L20 7",
  alert: "M12 3 2 20h20ZM12 9v5m0 3v.2",
  back: "M20 12H4m6-6-6 6 6 6",
  file: "M5 3h9l5 5v13H5zM14 3v6h5",
  people:
    "M16 20v-2a5 5 0 0 0-10 0v2M14 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0m4-2a3 3 0 0 1 0 6m0 3q4 1 4 5",
  bell: "M4 16h16l-2-3V9a6 6 0 0 0-12 0v4zM10 20h4",
  key: "M14 4a5 5 0 1 1-1 9L6 20H3v-3l7-7a5 5 0 0 1 4-6Z M16 8h.01",
  trash: "M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7",
  edit: "m4 16-1 5 5-1L20 8l-4-4zM13 7l4 4",
  branch: "M5 4v12q0 3 3 3h11m-4-4 4 4-4 4",
  link: "M10 13a5 5 0 0 0 7.1 0l2.8-2.8a5 5 0 0 0-7.1-7.1L11 4.9M14 11a5 5 0 0 0-7.1 0L4.1 13.8a5 5 0 0 0 7.1 7.1L13 19.1",
  checklist: "m3 7 2 2 4-4M12 7h9M3 16h4v4H3zM12 18h9",
  grip: "M8.5 6h1M14.5 6h1M8.5 12h1M14.5 12h1M8.5 18h1M14.5 18h1",
  telegram:
    "M21.2 4.6 2.8 11.7c-.8.3-.7 1.4.1 1.6l4.6 1.4 1.7 5c.2.6 1 .8 1.5.3l2.6-2.9 4.7 3.4c.6.4 1.5.1 1.7-.7l2.5-14c.2-.9-.6-1.5-1.4-1.2ZM7.5 14.7 18.2 8.2l-7.5 7.4",
  webhook:
    "M18 16.98h-5.99c-1.1 0-1.95.94-2.48 1.9A4 4 0 0 1 2 17c.01-.7.2-1.4.57-2M6 17l3.13-5.78c.53-.97.1-2.18-.5-3.1a4 4 0 1 1 6.89-4.06M12 6l3.13 5.73C15.66 12.7 16.9 13 18 13a4 4 0 0 1 0 8",
  mail: "M4 6h16v12H4zM4 7l8 6 8-6",
  quote:
    "M10 11H6a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v6c0 2.5-1.5 4-4 4.5M20 11h-4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v6c0 2.5-1.5 4-4 4.5",
  shield: "M12 3 5 6v6c0 4.5 3 7.5 7 9 4-1.5 7-4.5 7-9V6Z",
  download: "M12 4v11m0 0-4-4m4 4 4-4M4 19h16",
  blocked: "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18M5.6 5.6l12.8 12.8",
} as const;
export type IconName = keyof typeof strokes;
export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.65"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={strokes[name]} />
    </svg>
  );
}
export type ButtonVariant = "primary" | "secondary" | "quiet" | "danger";
type ButtonProps = ComponentPropsWithRef<"button"> & {
  variant?: ButtonVariant;
};
export function Button({
  variant = "secondary",
  type = "button",
  ...props
}: ButtonProps) {
  return <button type={type} data-variant={variant} {...props} />;
}
export function IconButton({
  label,
  icon,
  size = 16,
  className = "",
  ...props
}: Omit<ButtonProps, "children" | "variant" | "aria-label"> & {
  label: string;
  icon: IconName;
  size?: number;
}) {
  return (
    <Button
      {...props}
      className={("icon-button " + className).trim()}
      title={props.title ?? label}
      aria-label={label}
      variant={icon === "trash" ? "danger" : "quiet"}
    >
      <Icon name={icon} size={size} />
    </Button>
  );
}
export function Completion({ done, total }: { done: number; total: number }) {
  const { tr } = useTr();
  return (
    <div className="board-completion">
      <span aria-hidden={total > 0 || undefined}>
        {tr("Завершено", "Completed")}{" "}
        <b>
          {done} / {total}
        </b>
      </span>
      {total > 0 && (
        <progress
          aria-label={tr("Завершено задач", "Completed tasks")}
          aria-valuetext={tr("{done} из {total}", "{done} of {total}", {
            done,
            total,
          })}
          max={total}
          value={done}
        />
      )}
    </div>
  );
}

export function StatusMark({ done, index }: { done: boolean; index: number }) {
  return (
    <i
      aria-hidden="true"
      className={"status-mark " + (done ? "done" : "stage-" + (index % 3))}
    >
      {done && <Icon name="check" size={10} />}
    </i>
  );
}
export function Feedback({
  kind,
  children,
  action,
}: {
  kind: "empty" | "loading" | "error";
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div
      className={"feedback feedback-" + kind}
      role={
        kind === "error" ? "alert" : kind === "loading" ? "status" : undefined
      }
    >
      {kind === "loading" ? (
        <span className="loading-lines" aria-hidden="true">
          <i />
          <i />
          <i />
        </span>
      ) : (
        <span className="feedback-symbol">
          <Icon name={kind === "error" ? "alert" : "inbox"} size={16} />
        </span>
      )}
      <div>
        {children}
        {action && <div className="feedback-action">{action}</div>}
      </div>
    </div>
  );
}
export function Brand() {
  return (
    <span className="brand">
      <svg aria-hidden="true" viewBox="0 0 25 25" width="25" height="25">
        <rect width="25" height="25" rx="6" fill="currentColor" />
        <path
          d="M6 8v8q0 5 5 3l7-4V8m-7 7 7-4"
          fill="none"
          stroke="var(--on-primary)"
          strokeWidth="2.3"
          strokeLinecap="round"
        />
      </svg>
      unidone
    </span>
  );
}
export function Avatar({
  name,
  src,
}: {
  name: string;
  src?: string | null | undefined;
}) {
  const [failed, setFailed] = useState<string>();
  const words = name.trim().split(/\s+/u);
  let tone = 0;
  for (const letter of name) tone = (tone * 31 + letter.charCodeAt(0)) % 4;
  const initials =
    (words[0]?.slice(0, 1) ?? "") + (words[1]?.slice(0, 1) ?? "");
  return (
    <span className={"avatar tone-" + tone} title={name}>
      {src && src !== failed ? (
        <img
          src={src}
          alt=""
          decoding="async"
          referrerPolicy="no-referrer"
          onError={() => setFailed(src)}
        />
      ) : (
        <span aria-hidden="true">{initials.toUpperCase()}</span>
      )}
      <span className="sr">{name}</span>
    </span>
  );
}
export function PersonMention({
  href,
  name,
  avatar,
  children,
}: {
  href: string;
  name: string;
  avatar: string | null;
  children: string;
}) {
  return (
    <a className="person-mention" href={href} title={name}>
      <Avatar name={name} src={avatar} />
      {children}
    </a>
  );
}
export function Dialog({
  title,
  close,
  children,
  variant = "default",
  dismissible = true,
}: {
  variant?: "default" | "editor" | "search" | "image" | "mcp";
  dismissible?: boolean;
  title: string;
  close: () => void;
  children: ReactNode;
}) {
  const { tr } = useTr();
  const ref = useRef<HTMLDialogElement>(null),
    id = useId();
  useLayoutEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    dialog?.querySelector<HTMLElement>("[data-initial-focus]")?.focus();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      data-layout={variant}
      aria-labelledby={id}
      onCancel={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (dismissible) close();
      }}
    >
      <div className="dialog-head">
        <h2 id={id}>{title}</h2>
        <IconButton
          icon="close"
          label={tr("Закрыть", "Close")}
          disabled={!dismissible}
          onClick={close}
        />
      </div>
      <div className="dialog-body">{children}</div>
    </dialog>
  );
}
const dateFormatters: Record<Locale, Intl.DateTimeFormat> = {
  ru: new Intl.DateTimeFormat(intlLocale("ru"), {
    day: "numeric",
    month: "short",
  }),
  en: new Intl.DateTimeFormat(intlLocale("en"), {
    day: "numeric",
    month: "short",
  }),
};
export const shortDate = (date: string, locale: Locale = getLocale()) =>
  dateFormatters[locale].format(new Date(date)).replace(/\.$/u, "");
