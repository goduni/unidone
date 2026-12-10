import { Component, type ErrorInfo, type ReactNode } from "react";
import { tr } from "./i18n";

type Props = {
  children: ReactNode;
};

type State = {
  failed: boolean;
};

export class ErrorBoundary extends Component<Props, State> {
  override state: State = { failed: false };

  static getDerivedStateFromError(): State {
    return { failed: true };
  }

  override componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Unhandled UI error:", error, info.componentStack);
  }

  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <main
        role="alert"
        style={{
          maxWidth: "32rem",
          margin: "12vh auto",
          padding: "1.5rem",
          fontFamily: "system-ui, sans-serif",
        }}
      >
        <h1 style={{ fontSize: "1.25rem", margin: "0 0 0.75rem" }}>
          {tr("Что-то пошло не так", "Something went wrong")}
        </h1>
        <p style={{ margin: "0 0 1.25rem", opacity: 0.8 }}>
          {tr(
            "Произошла непредвиденная ошибка интерфейса. Обновите страницу, чтобы продолжить работу.",
            "An unexpected interface error occurred. Reload the page to continue.",
          )}
        </p>
        <button
          type="button"
          onClick={() => window.location.reload()}
          style={{
            padding: "0.55rem 1rem",
            borderRadius: "0.5rem",
            border: "1px solid currentColor",
            background: "transparent",
            color: "inherit",
            cursor: "pointer",
          }}
        >
          {tr("Обновить страницу", "Reload page")}
        </button>
      </main>
    );
  }
}
