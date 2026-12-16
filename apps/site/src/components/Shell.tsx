// What every page sits in: Mantine with the Vox theme, notifications, the night behind, the
// closed alpha's banner on top, and the way to report a problem or suggest something.

import "@mantine/core/styles.css";
import "@mantine/notifications/styles.css";
import "../styles/global.css";

import { Button, MantineProvider } from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { StrictMode, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { captureErrors, reportFromSearch } from "../report/context";
import { theme } from "../theme";
import { AlphaBanner } from "./AlphaBanner";
import { Backdrop } from "./Backdrop";
import { ReportDialog } from "./ReportDialog";

/** The night behind every page (components/Backdrop.tsx). */
export const Void = Backdrop;

export function Shell({
  children,
  void: showVoid = true,
  game = false,
}: {
  children: ReactNode;
  void?: boolean;
  /** a page that is a full-window game canvas (/play): the banner floats rather than taking a row */
  game?: boolean;
}) {
  // A link such as /?report=bug opens the form at once (the launcher's "Report this").
  const [asked] = useState(() => reportFromSearch(window.location.search));
  const [reporting, setReporting] = useState(asked !== null);
  return (
    <MantineProvider theme={theme} forceColorScheme="dark">
      <Notifications position="top-center" />
      {showVoid && <Void />}
      <AlphaBanner overlay={game} onReport={() => setReporting(true)} />
      {children}
      <Button
        className="vox-report-button"
        size="compact-sm"
        variant="default"
        onClick={() => setReporting(true)}
        aria-haspopup="dialog"
      >
        Report / Suggest
      </Button>
      <ReportDialog opened={reporting} initialKind={asked ?? undefined} onClose={() => setReporting(false)} />
    </MantineProvider>
  );
}

/** Start a page: render `page` into #root inside the shell. */
export function mount(page: ReactNode, { void: showVoid = true, game = false } = {}) {
  const root = document.getElementById("root");
  if (!root) throw new Error("no #root on this page");
  // from the start, so a report can carry what went wrong before it was opened
  captureErrors();
  createRoot(root).render(
    <StrictMode>
      <Shell void={showVoid} game={game}>
        {page}
      </Shell>
    </StrictMode>,
  );
}
