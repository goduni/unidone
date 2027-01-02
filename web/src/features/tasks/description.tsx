import { useEffect, useRef, useState } from "react";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { MarkdownToolbar } from "../../shared/markdown-toolbar";
import { useMarkdownTextarea } from "../../shared/use-markdown-textarea";
import { Button, Feedback, IconButton } from "../../shared/ui";
import { TaskRichText, type RichTextContext } from "./rich-text";
import { useCheckboxToggle } from "./use-checkbox-toggle";
import { clipboardFiles, markPasteHandled } from "./files";

export function TaskDescription({
  value,
  writable,
  context,
  save,
  onAttachFiles,
}: {
  value: string | null;
  writable: boolean;
  context: RichTextContext;
  save: (next: string | null) => Promise<void>;
  onAttachFiles?: ((files: File[]) => void) | undefined;
}) {
  const { tr } = useTr();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [previewTab, setPreviewTab] = useState(false);
  const [busy, setBusy] = useState(false);
  const [saveError, setSaveError] = useState("");
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const checkbox = useCheckboxToggle(value ?? "", (next) => save(next));
  const md = useMarkdownTextarea({
    ref: fieldRef,
    value: draft,
    onChange: (next) => {
      setDraft(next);
      setSaveError("");
    },
    disabled: busy,
  });

  useEffect(() => {
    if (editing && !previewTab && fieldRef.current) {
      fieldRef.current.focus();
      const len = fieldRef.current.value.length;
      fieldRef.current.setSelectionRange(len, len);
    }
  }, [editing, previewTab]);

  function openEditor() {
    setDraft(checkbox.text);
    setPreviewTab(false);
    setSaveError("");
    setEditing(true);
  }

  function cancelEdit() {
    if (busy) return;
    setEditing(false);
    setPreviewTab(false);
    setSaveError("");
  }

  async function commitEdit() {
    if (busy) return;
    if (draft === checkbox.text) {
      setEditing(false);
      setPreviewTab(false);
      return;
    }
    setBusy(true);
    setSaveError("");
    try {
      await save(draft.trim() ? draft : null);
      setEditing(false);
      setPreviewTab(false);
    } catch (cause) {
      setSaveError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  if (!writable) {
    return (
      <div className="prose">
        {checkbox.text ? (
          <TaskRichText text={checkbox.text} context={context} />
        ) : (
          tr("Описание отсутствует.", "No description.")
        )}
      </div>
    );
  }

  if (editing) {
    return (
      // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Form handles Escape and Ctrl/Cmd+Enter across both text and preview tabs.
      <form
        className="prose description-editor"
        onSubmit={(e) => {
          e.preventDefault();
          void commitEdit();
        }}
        onPaste={(e) => {
          if (
            onAttachFiles &&
            !e.defaultPrevented &&
            !e.clipboardData.getData("text/plain")
          ) {
            const files = clipboardFiles(e.clipboardData);
            if (files.length) {
              e.preventDefault();
              markPasteHandled(e.nativeEvent);
              onAttachFiles(files);
            }
          }
        }}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === "Escape") {
            e.preventDefault();
            cancelEdit();
          } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            void commitEdit();
          }
        }}
      >
        <MarkdownToolbar
          onFormat={md.applyFormat}
          preview={previewTab}
          onPreviewChange={setPreviewTab}
          disabled={busy}
        />
        {previewTab ? (
          <div className="md-draft-preview">
            {draft.trim() ? (
              <TaskRichText text={draft} context={context} />
            ) : (
              <span className="md-preview-empty">
                {tr("Описание пусто.", "Description is empty.")}
              </span>
            )}
          </div>
        ) : (
          <textarea
            ref={fieldRef}
            aria-label={tr("Описание", "Description")}
            placeholder={tr(
              "Добавить описание… (поддерживается Markdown)",
              "Add a description… (Markdown supported)",
            )}
            rows={4}
            readOnly={busy}
            value={draft}
            onChange={(e) => {
              setDraft(e.target.value);
              setSaveError("");
            }}
            onPaste={(e) => {
              md.handlePasteUrl(e);
            }}
            onKeyDown={(e) => {
              md.handleKeyDown(e);
            }}
          />
        )}
        <div className="description-editor-actions">
          <Button
            type="submit"
            variant="primary"
            disabled={busy}
            aria-busy={busy}
          >
            {tr("Сохранить", "Save")}
          </Button>
          <Button variant="quiet" disabled={busy} onClick={cancelEdit}>
            {tr("Отменить", "Cancel")}
          </Button>
          <small className="description-hint">
            {tr("Ctrl/⌘+Enter — сохранить", "Ctrl/⌘+Enter to save")}
          </small>
        </div>
        {saveError && <Feedback kind="error">{saveError}</Feedback>}
      </form>
    );
  }

  if (!checkbox.text.trim()) {
    return (
      <div className="prose">
        <button
          type="button"
          className="description-placeholder"
          onClick={openEditor}
        >
          {tr("Добавить описание…", "Add a description…")}
        </button>
      </div>
    );
  }

  return (
    <div className="prose description-view">
      <TaskRichText
        text={checkbox.text}
        context={context}
        onToggleCheckbox={checkbox.toggle}
      />
      <IconButton
        icon="edit"
        size={15}
        className="description-edit"
        label={tr("Изменить описание", "Edit description")}
        onClick={openEditor}
      />
      {checkbox.error && <Feedback kind="error">{checkbox.error}</Feedback>}
    </div>
  );
}
