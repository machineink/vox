// Starts the launcher's page: Mantine with the Vox theme, then the App. An error while the page
// renders shows its text (ErrorBoundary) instead of leaving a blank window.

import "@mantine/core/styles.css";
import "./launcher.css";

import { MantineProvider } from "@mantine/core";
import { Component, StrictMode, type ErrorInfo, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { theme } from "./theme";

interface BoundaryState {
  error: Error | null;
}

/**
 * Catches a render error and shows its text. It sits outside the Mantine provider and uses plain
 * styles, so the message shows even when the theme or the page is what failed.
 */
class ErrorBoundary extends Component<{ children: ReactNode }, BoundaryState> {
  state: BoundaryState = { error: null };

  static getDerivedStateFromError(error: unknown): BoundaryState {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: unknown, info: ErrorInfo) {
    console.error(error, info.componentStack);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div role="alert" style={{ padding: 24, fontFamily: "monospace", whiteSpace: "pre-wrap", color: "#f2f2f2", background: "#15171e", minHeight: "100vh" }}>
        {"The launcher's page stopped with an error. Restart the launcher; if it happens again, send a report.\n\n"}
        {`${error.name}: ${error.message}`}
      </div>
    );
  }
}

const root = document.getElementById("root");
if (!root) throw new Error("the launcher page has no #root");

createRoot(root).render(
  <StrictMode>
    <ErrorBoundary>
      <MantineProvider theme={theme} forceColorScheme="dark">
        <App />
      </MantineProvider>
    </ErrorBoundary>
  </StrictMode>,
);
