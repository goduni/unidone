import type { FormatAction } from "./markdown-edit";
import { useTr } from "./i18n";
import { Icon, type IconName } from "./ui";

type ButtonDef = {
  action: FormatAction;
  ru: string;
  en: string;
  glyph?: string;
  glyphClass?: string;
  icon?: IconName;
};

const BUTTONS: readonly ButtonDef[] = [
  {
    action: "bold",
    ru: "Жирный (Ctrl/⌘+B)",
    en: "Bold (Ctrl/⌘+B)",
    glyph: "B",
    glyphClass: "md-tb-b",
  },
  {
    action: "italic",
    ru: "Курсив (Ctrl/⌘+I)",
    en: "Italic (Ctrl/⌘+I)",
    glyph: "I",
    glyphClass: "md-tb-i",
  },
  {
    action: "code",
    ru: "Код (Ctrl/⌘+E)",
    en: "Code (Ctrl/⌘+E)",
    icon: "code",
  },
  {
    action: "link",
    ru: "Ссылка (Ctrl/⌘+K)",
    en: "Link (Ctrl/⌘+K)",
    icon: "link",
  },
  { action: "ul", ru: "Список", en: "List", icon: "list" },
  { action: "checklist", ru: "Чеклист", en: "Checklist", icon: "checklist" },
  { action: "quote", ru: "Цитата", en: "Quote", icon: "quote" },
];

export function MarkdownToolbar({
  onFormat,
  preview,
  onPreviewChange,
  disabled = false,
}: {
  onFormat: (action: FormatAction) => void;
  preview?: boolean | undefined;
  onPreviewChange?: ((next: boolean) => void) | undefined;
  disabled?: boolean | undefined;
}) {
  const { tr } = useTr();
  return (
    <div className="md-toolbar">
      <div className="md-toolbar-actions">
        {BUTTONS.map((btn) => {
          const label = tr(btn.ru, btn.en);
          return (
            <button
              key={btn.action}
              type="button"
              className="md-tb-btn"
              title={label}
              aria-label={label}
              disabled={disabled || preview}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onFormat(btn.action)}
            >
              {btn.icon ? (
                <Icon name={btn.icon} size={14} />
              ) : (
                <span className={btn.glyphClass} aria-hidden="true">
                  {btn.glyph}
                </span>
              )}
            </button>
          );
        })}
      </div>
      {onPreviewChange && (
        <fieldset
          className="md-toolbar-mode"
          aria-label={tr("Режим редактора", "Editor mode")}
        >
          <button
            type="button"
            aria-pressed={!preview}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onPreviewChange(false)}
          >
            {tr("Текст", "Write")}
          </button>
          <button
            type="button"
            aria-pressed={Boolean(preview)}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onPreviewChange(true)}
          >
            {tr("Просмотр", "Preview")}
          </button>
        </fieldset>
      )}
    </div>
  );
}
