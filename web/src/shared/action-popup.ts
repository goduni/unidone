import { useCallback, useLayoutEffect, useState, type RefObject } from "react";

export function hasPopover() {
  return typeof HTMLElement.prototype.showPopover === "function";
}

export function useActionPopup(
  trigger: RefObject<HTMLButtonElement | null>,
  panel: RefObject<HTMLElement | null>,
) {
  const [open, setOpen] = useState(false);
  const close = useCallback(() => {
    setOpen(false);
    trigger.current?.focus({ preventScroll: true });
  }, [trigger]);
  useLayoutEffect(() => {
    const menu = panel.current,
      button = trigger.current;
    if (!open || !menu || !button) return;
    if (hasPopover()) menu.showPopover();
    function place() {
      if (!menu || !button) return;
      position(menu, button);
    }
    function outside(e: Event) {
      if (
        e.target instanceof Node &&
        !menu?.contains(e.target) &&
        !button?.contains(e.target)
      )
        setOpen(false);
    }
    function escape(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    }
    place();
    menu.querySelector("button")?.focus({ preventScroll: true });
    const observer = new ResizeObserver(place);
    observer.observe(menu);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside, true);
    document.addEventListener("keydown", escape, true);
    window.addEventListener("scroll", place, true);
    window.addEventListener("resize", place);
    window.visualViewport?.addEventListener("resize", place);
    return () => {
      observer.disconnect();
      if (hasPopover()) menu.hidePopover();
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside, true);
      document.removeEventListener("keydown", escape, true);
      window.removeEventListener("scroll", place, true);
      window.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("resize", place);
    };
  }, [close, open, panel, trigger]);
  return { open, close, toggle: () => setOpen((current) => !current) };
}

function position(menu: HTMLElement, button: HTMLElement) {
  const anchor = button.getBoundingClientRect(),
    viewport = window.visualViewport;
  const top = viewport?.offsetTop ?? 0,
    left = viewport?.offsetLeft ?? 0;
  const right = left + (viewport?.width ?? innerWidth),
    bottom = top + (viewport?.height ?? innerHeight);
  menu.style.top =
    (anchor.bottom + menu.offsetHeight + 8 <= bottom
      ? anchor.bottom + 4
      : Math.max(top + 4, anchor.top - menu.offsetHeight - 4)) + "px";
  menu.style.left =
    Math.max(left + 4, Math.min(right - 4, anchor.right) - menu.offsetWidth) +
    "px";
}
