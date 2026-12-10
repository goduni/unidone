// A quick swipe scrolls the board. Holding a card first reserves the gesture for a move.
export function bindTouchDrag(
  board: HTMLElement,
  begin: (taskId: string) => boolean,
  hover: (column: string | null) => void,
  finish: (column: string | null) => void,
) {
  let timer: number | undefined;
  let frame: number | undefined;
  let finger: number | undefined;
  let held = false;
  let moved = false;
  let x = 0;
  let y = 0;

  function target() {
    const column = document
      .elementFromPoint(x, y)
      ?.closest<HTMLElement>("[data-column-id]");
    return column && board.contains(column)
      ? (column.dataset.columnId ?? null)
      : null;
  }
  function reset() {
    window.clearTimeout(timer);
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = undefined;
    finger = undefined;
    held = false;
    moved = false;
  }
  function cancel() {
    if (held) finish(null);
    reset();
  }
  function pan() {
    if (!held) return;
    const bounds = board.getBoundingClientRect();
    if (
      y >= bounds.top &&
      y <= bounds.bottom &&
      x >= bounds.left &&
      x <= bounds.right
    ) {
      if (x < bounds.left + 36) board.scrollLeft -= 8;
      else if (x > bounds.right - 36) board.scrollLeft += 8;
      hover(target());
    } else hover(null);
    frame = requestAnimationFrame(pan);
  }
  function start(event: TouchEvent) {
    cancel();
    if (event.touches.length !== 1 || !(event.target instanceof Element))
      return;
    const card = event.target.closest<HTMLAnchorElement>(
      ".card-link[draggable=true]",
    );
    const id = card?.closest<HTMLElement>("[data-task-id]")?.dataset.taskId;
    const point = event.touches[0];
    if (!id || !point) return;
    finger = point.identifier;
    x = point.clientX;
    y = point.clientY;
    timer = window.setTimeout(() => {
      held = begin(id);
    }, 350);
  }
  function move(event: TouchEvent) {
    const point = event.touches[0];
    if (event.touches.length !== 1 || !point || point.identifier !== finger)
      return cancel();
    if (!held) {
      if (Math.hypot(point.clientX - x, point.clientY - y) > 8) cancel();
      return;
    }
    event.preventDefault();
    if (!moved) {
      if (Math.hypot(point.clientX - x, point.clientY - y) <= 8) return;
      moved = true;
      frame = requestAnimationFrame(pan);
    }
    x = point.clientX;
    y = point.clientY;
  }
  function release(event: TouchEvent) {
    if (held) {
      event.preventDefault();
      const point = event.changedTouches[0];
      if (point) {
        x = point.clientX;
        y = point.clientY;
      }
      finish(moved ? target() : null);
    }
    reset();
  }
  function contextMenu(event: Event) {
    if (held) event.preventDefault();
  }

  board.addEventListener("touchstart", start, { passive: true });
  board.addEventListener("touchmove", move, { passive: false });
  board.addEventListener("touchend", release, { passive: false });
  board.addEventListener("touchcancel", cancel);
  board.addEventListener("contextmenu", contextMenu);
  return () => {
    cancel();
    board.removeEventListener("touchstart", start);
    board.removeEventListener("touchmove", move);
    board.removeEventListener("touchend", release);
    board.removeEventListener("touchcancel", cancel);
    board.removeEventListener("contextmenu", contextMenu);
  };
}
