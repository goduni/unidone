import { registerWorker } from "../shared/browser-push";
import { ErrorBoundary } from "../shared/error-boundary";
import { tr } from "../shared/i18n";
import { createRoot } from "react-dom/client";
import { App } from "./App";

document.documentElement.dataset.theme =
  localStorage.getItem("theme") ??
  (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
if ("serviceWorker" in navigator && window.isSecureContext) {
  void registerWorker().catch(() => {
    /* Push settings surface registration failures. */
  });
}
const root = document.getElementById("root");
if (!root) throw new Error("Missing application root");
const application = createRoot(root);
if (
  import.meta.env.DEV &&
  ["/design-system", "/design-system/"].includes(location.pathname)
) {
  document.title = tr("Дизайн-система · Unidone", "Design System · Unidone");
  const { DesignSystem } = await import("./design-system");
  application.render(
    <ErrorBoundary>
      <DesignSystem />
    </ErrorBoundary>,
  );
} else if (["/landing", "/landing/"].includes(location.pathname)) {
  document.title = tr(
    "Unidone · Задачи без хаоса в чатах",
    "Unidone · Tasks without chat chaos",
  );
  const { Landing } = await import("./landing");
  application.render(
    <ErrorBoundary>
      <Landing />
    </ErrorBoundary>,
  );
} else {
  application.render(
    <ErrorBoundary>
      <App />
    </ErrorBoundary>,
  );
}
