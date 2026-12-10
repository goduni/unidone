import { useEffect, useSyncExternalStore } from "react";
function subscribe(change: () => void) {
  window.addEventListener("popstate", change);
  return () => window.removeEventListener("popstate", change);
}
export function navigate(path: string) {
  history.pushState(null, "", path);
  window.dispatchEvent(new PopStateEvent("popstate"));
}
export function useLocation() {
  const href = useSyncExternalStore(
    subscribe,
    () => location.pathname + location.search,
    () => "/",
  );
  useEffect(() => {
    const click = (e: MouseEvent) => {
      if (
        e.defaultPrevented ||
        e.button ||
        e.ctrlKey ||
        e.altKey ||
        e.shiftKey ||
        e.metaKey ||
        !(e.target instanceof Element)
      )
        return;
      const a = e.target.closest("a");
      if (
        !a ||
        a.origin !== location.origin ||
        a.target ||
        a.hasAttribute("download") ||
        ["/api/", "/oauth/", "/.well-known/"].some((prefix) =>
          a.pathname.startsWith(prefix),
        ) ||
        a.pathname === "/mcp" ||
        a.hash
      )
        return;
      e.preventDefault();
      navigate(a.pathname + a.search);
    };
    document.addEventListener("click", click);
    return () => document.removeEventListener("click", click);
  }, []);
  return new URL(href, "http://localhost");
}
