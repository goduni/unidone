import {
  useLayoutEffect,
  useRef,
  type ClipboardEvent,
  type KeyboardEvent,
  type RefObject,
} from "react";
import {
  applyMarkdownFormat,
  continueMarkdownList,
  markdownShortcutAction,
  pasteUrlAsMarkdownLink,
  type EditResult,
  type FormatAction,
  type SelectionRange,
} from "./markdown-edit";

export function useMarkdownTextarea({
  ref,
  value,
  onChange,
  disabled = false,
}: {
  ref: RefObject<HTMLTextAreaElement | null>;
  value: string;
  onChange: (next: string) => void;
  disabled?: boolean;
}) {
  const restoreRange = useRef<SelectionRange | null>(null);

  useLayoutEffect(() => {
    const range = restoreRange.current;
    if (range !== null && ref.current) {
      ref.current.setSelectionRange(range.start, range.end);
      restoreRange.current = null;
    }
  }, [ref, value]);

  function applyEdit(edit: EditResult) {
    if (disabled) return;
    ref.current?.focus();
    if (edit.text === value) {
      ref.current?.setSelectionRange(edit.start, edit.end);
    } else {
      restoreRange.current = { start: edit.start, end: edit.end };
      onChange(edit.text);
    }
  }

  function applyFormat(action: FormatAction) {
    if (disabled) return;
    const el = ref.current;
    const range: SelectionRange = el
      ? { start: el.selectionStart, end: el.selectionEnd }
      : { start: value.length, end: value.length };
    applyEdit(applyMarkdownFormat(value, range, action));
  }

  function handlePasteUrl(e: ClipboardEvent<HTMLTextAreaElement>) {
    if (disabled) return false;
    const el = e.currentTarget;
    const linked = pasteUrlAsMarkdownLink(
      value,
      { start: el.selectionStart, end: el.selectionEnd },
      e.clipboardData.getData("text/plain"),
    );
    if (!linked) return false;
    e.preventDefault();
    applyEdit(linked);
    return true;
  }

  function handleKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (disabled || e.nativeEvent.isComposing) return false;
    const shortcut = markdownShortcutAction(e);
    if (shortcut) {
      e.preventDefault();
      e.stopPropagation();
      applyFormat(shortcut);
      return true;
    }
    if (
      e.key === "Enter" &&
      !e.shiftKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey
    ) {
      const el = e.currentTarget;
      const continued = continueMarkdownList(value, {
        start: el.selectionStart,
        end: el.selectionEnd,
      });
      if (continued) {
        e.preventDefault();
        applyEdit(continued);
        return true;
      }
    }
    return false;
  }

  return { applyEdit, applyFormat, handlePasteUrl, handleKeyDown };
}
