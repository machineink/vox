// The report the launcher just sent on its own (Settings, Reports): its id, in a line on the Play
// page, so a report sent with no window is not only in the log. It shows what was sent while this
// page was open, and the player dismisses it. The full list is in Settings.

import { Alert } from "@mantine/core";
import { useEffect, useState } from "react";
import { describeSentReport, listSentReports, onReportsChanged, type SentReport } from "./api";

export function SentNote() {
  const [note, setNote] = useState<SentReport | null>(null);
  useEffect(() => {
    const off = onReportsChanged(() => {
      listSentReports()
        .then((all) => setNote(all[0] ?? null))
        .catch(() => setNote(null));
    });
    return () => {
      void off.then((f) => f());
    };
  }, []);
  if (!note) return null;
  return (
    <Alert
      color={note.status === "sent" ? "gray" : "ember"}
      title={note.status === "sent" ? "Report sent" : "Report not sent"}
      withCloseButton
      closeButtonLabel="Dismiss"
      onClose={() => setNote(null)}
    >
      {describeSentReport(note)}
    </Alert>
  );
}
