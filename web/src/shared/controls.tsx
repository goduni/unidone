import {
  useId,
  useState,
  type ComponentPropsWithoutRef,
  type ComponentPropsWithRef,
  type ReactNode,
} from "react";
import { Dialog, Icon, type IconName } from "./ui";
import { useTr } from "./i18n";

export function McpLogo() {
  return (
    <img
      className="mcp-logo mono"
      src="/client-logos/mcp.svg"
      alt=""
      width={18}
      height={18}
    />
  );
}
export function ConnectAssistantButton({ open }: { open: () => void }) {
  const { tr } = useTr();
  return (
    <button
      type="button"
      className="connect-assistant"
      aria-haspopup="dialog"
      onClick={open}
    >
      <McpLogo /> {tr("Подключить ИИ-ассистента", "Connect AI assistant")}
    </button>
  );
}

type Choice = {
  href: string;
  label: string;
  icon?: IconName;
  current: boolean;
};
export function ViewNav({
  label,
  choices,
}: {
  label: string;
  choices: readonly Choice[];
}) {
  return (
    <nav className="view-tabs" aria-label={label}>
      {choices.map(({ href, label, icon, current }) => (
        <a key={href} href={href} aria-current={current ? "page" : undefined}>
          {icon && <Icon name={icon} size={15} />} {label}
        </a>
      ))}
    </nav>
  );
}

export function Disclosure({
  label,
  icon,
  children,
  className = "",
  ...props
}: Omit<ComponentPropsWithoutRef<"details">, "title"> & {
  label: string;
  icon: IconName;
}) {
  return (
    <details {...props} className={("disclosure " + className).trim()}>
      <summary>
        <Icon name={icon} />
        <span>{label}</span>
        <Icon name="down" size={13} />
      </summary>
      <div className="disclosure-body">{children}</div>
    </details>
  );
}

export function ResourceLink({
  href,
  icon,
  image,
  children,
  meta,
  current,
  onClick,
}: {
  href: string;
  icon: IconName;
  image?: string | null;
  children: ReactNode;
  meta?: ReactNode;
  current?: boolean;
  onClick?: () => void;
}) {
  return (
    <a
      className="resource-link"
      href={href}
      aria-current={current ? "page" : undefined}
      onClick={onClick}
    >
      {image ? (
        <img
          className="resource-symbol"
          src={image}
          alt=""
          referrerPolicy="no-referrer"
        />
      ) : (
        <span className="resource-symbol">
          <Icon name={icon} />
        </span>
      )}
      <span className="resource-copy">
        {children}
        {meta && <small>{meta}</small>}
      </span>
      <Icon name={current ? "check" : "arrow"} size={14} />
    </a>
  );
}

export function SearchField({
  label,
  ...props
}: { label: string } & Omit<ComponentPropsWithRef<"input">, "type">) {
  return (
    <label className="search-field">
      {label}
      <span>
        <Icon name="search" size={16} />
        <input {...props} type="search" />
      </span>
    </label>
  );
}

export function TaskCard({
  href,
  onDragStart,
  reference,
  title,
  badges,
  cover,
  person,
  personName,
  date,
  counts,
}: {
  href?: string;
  onDragStart?: ComponentPropsWithRef<"a">["onDragStart"];
  reference: string;
  title: string;
  badges?: ReactNode;
  cover?: ReactNode;
  person: ReactNode;
  personName: string;
  date?: ReactNode;
  counts?: ReactNode;
}) {
  const id = useId();
  const contents = (
    <>
      {cover}
      <span className="task-key" id={id + "-key"} title={reference}>
        {reference}
      </span>
      {href ? (
        <span className="card-caption">{title}</span>
      ) : (
        <h3 className="card-caption">{title}</h3>
      )}
      {badges && <span className="card-badges">{badges}</span>}
      <span className="row-date">{date}</span>
      <span className="card-meta">{counts}</span>
      <span className="row-person" title={personName}>
        {person}
        <span className="sr" id={id + "-person"}>
          {personName}
        </span>
      </span>
    </>
  );
  return href ? (
    <a
      className="task-title card-link task-card"
      href={href}
      draggable={Boolean(onDragStart)}
      onDragStart={onDragStart}
      aria-label={title}
      aria-describedby={id + "-key " + id + "-person"}
    >
      {contents}
    </a>
  ) : (
    <div className="task-card">{contents}</div>
  );
}

export function AttachmentPreview({
  name,
  src,
}: {
  name: string;
  src: string;
}) {
  const { tr } = useTr();
  const [open, show] = useState(false),
    [failed, fail] = useState(false);
  if (failed)
    return (
      <small className="preview-failure">
        {tr("Предпросмотр недоступен", "Preview unavailable")}
      </small>
    );
  return (
    <>
      <button
        type="button"
        className="attachment-preview"
        aria-label={tr("Посмотреть {name}", "View {name}", { name })}
        onClick={() => show(true)}
      >
        <img src={src} alt="" loading="lazy" onError={() => fail(true)} />
        <span>
          <Icon name="search" size={14} />
        </span>
      </button>
      {open && (
        <Dialog variant="image" title={name} close={() => show(false)}>
          <img className="attachment-original" src={src} alt={name} />
          <a href={src} download={name} className="button">
            {tr("Скачать файл", "Download file")}
          </a>
        </Dialog>
      )}
    </>
  );
}
