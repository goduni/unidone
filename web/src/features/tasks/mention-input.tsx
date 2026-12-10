import {
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useTr } from "../../shared/i18n";
import { MarkdownToolbar } from "../../shared/markdown-toolbar";
import { useMarkdownTextarea } from "../../shared/use-markdown-textarea";
import { Avatar } from "../../shared/ui";
import type { ProjectData } from "./model";

export function MentionInput({
  value,
  change,
  people,
  label,
  placeholder,
  addFiles,
  focusOnMount = false,
  savedPreview,
  renderDraftPreview,
}: {
  value: string;
  change: (text: string) => void;
  people: ProjectData["people"];
  label: string;
  placeholder: string;
  addFiles: (files: File[]) => void;
  focusOnMount?: boolean;
  savedPreview?: ReactNode;
  renderDraftPreview?: ((text: string) => ReactNode) | undefined;
}) {
  const { tr } = useTr();
  const field = useRef<HTMLTextAreaElement>(null);
  const selectedOption = useRef<HTMLButtonElement>(null);
  const [selection, setSelection] = useState<number | null>(null);
  const [index, setIndex] = useState(0);
  const [previewTab, setPreviewTab] = useState(false);
  const [hadText, setHadText] = useState(Boolean(value));
  if (hadText && !value) {
    setHadText(false);
    if (previewTab) setPreviewTab(false);
  } else if (!hadText && value) {
    setHadText(true);
  }
  const listId = useId();
  const [dismissed, setDismissed] = useState(false);
  const menu = useRef<HTMLDivElement>(null);

  const md = useMarkdownTextarea({ ref: field, value, onChange: change });
  const showingDraftPreview = Boolean(previewTab && renderDraftPreview);

  const prefix =
    selection === null || dismissed || showingDraftPreview
      ? null
      : /(?:^|[^a-zA-Z0-9_.@-])@([\p{L}\p{N}_.-]*)$/u.exec(
          value.slice(0, selection),
        );
  const query = prefix?.[1]?.toLowerCase();
  const matches =
    query === undefined
      ? []
      : people
          .filter(
            (p) =>
              p.is_active &&
              (p.login.toLowerCase().includes(query) ||
                p.name.toLowerCase().includes(query)),
          )
          .slice(0, 8);
  const current = Math.min(index, matches.length - 1);
  useLayoutEffect(() => {
    const form = field.current?.form;
    if (query === undefined || !form) return;
    const bounds = form.getBoundingClientRect();
    menu.current?.toggleAttribute(
      "data-above",
      bounds.top >= Math.min(matches.length * 38 + 12, 192) ||
        bounds.top > window.innerHeight - bounds.bottom,
    );
  }, [query, matches.length]);
  useLayoutEffect(() => {
    if (current > 0)
      selectedOption.current?.scrollIntoView({ block: "nearest" });
  }, [current]);
  useLayoutEffect(() => {
    if (focusOnMount) field.current?.focus();
  }, [focusOnMount]);

  function select(login: string) {
    if (selection === null || query === undefined) return;
    const before = value.slice(0, selection - query.length - 1);
    const after = value.slice(selection).replace(/^[\p{L}\p{N}_.-]*/u, "");
    const hasSpace = /^\s/.test(after);
    const insertion = "@" + login + (hasSpace ? "" : " ");
    const next = before + insertion + after;
    const caret = before.length + insertion.length + (hasSpace ? 1 : 0);
    md.applyEdit({ text: next, start: caret, end: caret });
    setDismissed(true);
    setSelection(null);
  }

  return (
    <div
      className="mention-input"
      data-preview-active={showingDraftPreview || undefined}
    >
      <MarkdownToolbar
        onFormat={md.applyFormat}
        preview={showingDraftPreview}
        onPreviewChange={
          renderDraftPreview
            ? (next) => {
                setPreviewTab(next);
                if (next) {
                  setSelection(null);
                  setDismissed(true);
                } else {
                  queueMicrotask(() => field.current?.focus());
                }
              }
            : undefined
        }
      />
      {showingDraftPreview ? (
        <div className="md-draft-preview prose">
          {value.trim() ? (
            renderDraftPreview!(value)
          ) : (
            <span className="md-preview-empty">
              {tr("Пока пусто.", "Nothing to preview yet.")}
            </span>
          )}
        </div>
      ) : null}
      <div className="mention-field" hidden={showingDraftPreview || undefined}>
        {savedPreview && (
          <div className="saved-mention-text">{savedPreview}</div>
        )}
        <textarea
          ref={field}
          aria-label={label}
          placeholder={placeholder}
          rows={2}
          value={value}
          aria-autocomplete="list"
          aria-controls={matches.length ? listId : undefined}
          aria-activedescendant={
            matches.length ? listId + "-" + current : undefined
          }
          onBlur={() => {
            setDismissed(false);
            setSelection(null);
          }}
          onSelect={(e) => {
            const el = e.currentTarget;
            setSelection(
              el.selectionStart === el.selectionEnd ? el.selectionStart : null,
            );
            setIndex(0);
          }}
          onChange={(e) => {
            setDismissed(false);
            change(e.target.value);
            setSelection(e.target.selectionStart);
            setIndex(0);
          }}
          onPaste={(e) => {
            const files = Array.from(e.clipboardData.files);
            if (files.length) {
              addFiles(files);
              if (!e.clipboardData.getData("text/plain")) e.preventDefault();
              return;
            }
            md.handlePasteUrl(e);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Escape" && query !== undefined) {
              e.preventDefault();
              setDismissed(true);
              setSelection(null);
              return;
            }
            if (matches.length) {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                setIndex(
                  (current + (e.key === "ArrowDown" ? 1 : matches.length - 1)) %
                    matches.length,
                );
                return;
              }
              if (
                e.key === "Enter" &&
                !e.shiftKey &&
                !e.ctrlKey &&
                !e.metaKey
              ) {
                e.preventDefault();
                select(matches[current]!.login);
                return;
              }
            }
            if (md.handleKeyDown(e)) return;
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              e.currentTarget.form?.requestSubmit();
            }
          }}
        />
      </div>
      {!dismissed && query !== undefined && (
        <div className="mention-menu" ref={menu}>
          {matches.length ? (
            <div
              id={listId}
              // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- Textarea autocomplete keeps the caret while showing rich member rows.
              role="listbox"
              aria-label={tr("Участники проекта", "Project members")}
            >
              {matches.map((p, i) => (
                <button
                  type="button"
                  tabIndex={-1}
                  ref={current === i ? selectedOption : undefined}
                  key={p.user_id}
                  // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- Each member is a rich option controlled by the textarea.
                  role="option"
                  id={listId + "-" + i}
                  aria-selected={current === i}
                  onPointerDown={(e) => e.preventDefault()}
                  onClick={() => select(p.login)}
                >
                  <span aria-hidden="true">
                    <Avatar name={p.name} src={p.avatar_url} />
                  </span>
                  <span>
                    {p.name}
                    {p.is_bot && <span className="bot-badge">AI</span>}
                  </span>
                  <small>@{p.login}</small>
                </button>
              ))}
            </div>
          ) : (
            <output>{tr("Участники не найдены", "No members found")}</output>
          )}
        </div>
      )}
    </div>
  );
}
