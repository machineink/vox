// Report a problem or suggest something (an idea, a new avatar, a new prop), from any page. No
// GitHub account needed: the directory files it as an issue on the project's GitHub
// (POST /api/report, bins/vox-directory/src/reports.rs). The reporter sees everything that will
// be sent before sending it.

import {
  Alert,
  Anchor,
  Button,
  Checkbox,
  Code,
  Collapse,
  Group,
  Modal,
  SegmentedControl,
  Stack,
  Text,
  TextInput,
  Textarea,
  UnstyledButton,
} from "@mantine/core";
import { useEffect, useState } from "react";
import { sentence } from "../api/client";
import type { Me } from "../api/types";
import { KINDS, collectContext, kindInfo, supportFromSearch, type ReportContext, type ReportKind } from "../report/context";
import { diagnosticsText } from "../report/diagnostics";

/** Where people can still go when the form can't send (the servers are down, say). */
export const ISSUES_URL = "https://github.com/machineink/vox/issues/new";

// the directory's limits (bins/vox-directory/src/reports.rs: TITLE_MAX, DESCRIPTION_MAX, FIELD_MAX, TOTAL_MAX)
const TITLE_MAX = 120;
const TEXT_MAX = 4000;
const FIELD_MAX = 2000;
const TOTAL_MAX = 8000;

interface Sent {
  number?: number;
  url?: string;
}

// Plain fetches, not api(): api() leaves for the offline page when the servers are down, which
// would throw away what the reporter typed. Here an outage is shown in the dialog instead.
async function who(): Promise<Me | undefined> {
  try {
    const r = await fetch("/api/me", { credentials: "same-origin" });
    return r.ok ? ((await r.json()) as Me) : undefined;
  } catch {
    return undefined;
  }
}

class SendError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

async function send(body: unknown): Promise<Sent> {
  const r = await fetch("/api/report", {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const data = (await r.json().catch(() => ({}))) as Sent & { error?: string };
  if (!r.ok) throw new SendError(data.error ?? `the directory answered ${r.status}`, r.status);
  return data;
}

export function ReportDialog({
  opened,
  onClose,
  initialKind = "bug",
}: {
  opened: boolean;
  onClose: () => void;
  initialKind?: ReportKind;
}) {
  const [kind, setKind] = useState<ReportKind>(initialKind);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [fields, setFields] = useState<Record<string, string>>({});
  const [includeName, setIncludeName] = useState(true);
  // a field people don't see: bots fill it in, and the directory drops what they send
  const [website, setWebsite] = useState("");
  const [support] = useState(() => supportFromSearch(window.location.search));
  const [context, setContext] = useState<ReportContext>();
  const [me, setMe] = useState<Me>();
  const [showContext, setShowContext] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string>();
  const [sent, setSent] = useState<Sent>();
  // the browser's diagnostics, attached only when ticked; `diag` is the exact text that is sent
  const [attach, setAttach] = useState(false);
  const [diag, setDiag] = useState<string>();
  const [diagBusy, setDiagBusy] = useState(false);

  // what the page looks like as the dialog opens is what goes with the report
  useEffect(() => {
    if (!opened) return;
    setContext(collectContext());
    setSent(undefined);
    setError(undefined);
    setAttach(false);
    setDiag(undefined);
    void who().then(setMe);
  }, [opened]);

  // collected when the box is ticked, so the preview shows what is sent (not what it was a moment ago)
  useEffect(() => {
    if (!opened || !attach) return;
    let live = true;
    setDiagBusy(true);
    void diagnosticsText().then((t) => {
      if (live) setDiag(t);
    });
    return () => {
      live = false;
      setDiagBusy(false);
    };
  }, [opened, attach]);

  const info = kindInfo(kind);
  // the diagnostics after the reporter's own words, fenced; the directory fences the whole text again
  const attachment = attach && diag ? attachmentText(diag) : "";
  const fullDescription = description.trim() + attachment;
  const fieldsLength = info.prompts.reduce((n, p) => n + (fields[p.key]?.trim().length ?? 0), 0);
  // the directory refuses a report over its limits (description, and title, fields and description in all)
  const over = Math.max(fullDescription.length - TEXT_MAX, title.trim().length + fullDescription.length + fieldsLength - TOTAL_MAX);
  const reset = () => {
    setTitle("");
    setDescription("");
    setFields({});
    setWebsite("");
  };

  const submit = async () => {
    if (!context || (attachment && over > 0)) return;
    setSending(true);
    setError(undefined);
    try {
      const extra: Record<string, string> = {};
      for (const p of info.prompts) {
        const v = fields[p.key]?.trim();
        if (v) extra[p.key] = v;
      }
      const r = await send({
        kind,
        title: title.trim(),
        description: fullDescription,
        fields: extra,
        include_name: includeName,
        context,
        website,
        // a bundle the game or the launcher sent (the form opened with ?support=): its id only
        support: support ?? "",
      });
      if (r.number === undefined) {
        // the directory took it for a bot's (its hidden field was filled, by autofill perhaps)
        setWebsite("");
        setError("That looked automatic, so it wasn't sent. Please try again.");
        return;
      }
      setSent(r);
      reset();
    } catch (err) {
      if (err instanceof SendError && err.status === 503) {
        setError("Reports can't be sent from here right now. You can still tell us on GitHub (below).");
      } else if (err instanceof SendError) {
        setError(sentence(err.message));
      } else {
        setError("Couldn't reach vox.fail. You can still tell us on GitHub (below).");
      }
    } finally {
      setSending(false);
    }
  };

  const signedIn = !!me?.name;
  const tooShort = title.trim().length < 4 || description.trim().length < 4;

  return (
    <Modal opened={opened} onClose={onClose} title="Report a problem or suggest something" size="lg" zIndex={400}>
      {sent ? (
        <Stack>
          <Text>
            Thank you! It's issue{" "}
            <Anchor href={sent.url} target="_blank" rel="noopener noreferrer">
              #{sent.number ?? "?"}
            </Anchor>{" "}
            on the project's GitHub, where you can follow it.
          </Text>
          <Group justify="flex-end">
            <Button variant="default" onClick={() => setSent(undefined)}>
              Send another
            </Button>
            <Button onClick={onClose}>Close</Button>
          </Group>
        </Stack>
      ) : (
        <Stack
          component="form"
          gap="sm"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          <SegmentedControl
            fullWidth
            value={kind}
            onChange={(v) => setKind(v as ReportKind)}
            data={KINDS.map((k) => ({ value: k.value, label: k.label }))}
          />
          <TextInput
            label="In a few words"
            required
            maxLength={TITLE_MAX}
            value={title}
            onChange={(e) => setTitle(e.currentTarget.value)}
            data-autofocus
          />
          {info.prompts.map((p) => (
            <Textarea
              key={`${kind}-${p.key}`}
              label={p.label}
              placeholder={p.placeholder}
              autosize
              minRows={p.key === "steps" ? 3 : 1}
              maxRows={8}
              maxLength={FIELD_MAX}
              value={fields[p.key] ?? ""}
              onChange={(e) => {
                const v = e.currentTarget.value;
                setFields((f) => ({ ...f, [p.key]: v }));
              }}
            />
          ))}
          <Textarea
            label={info.describe}
            required
            autosize
            minRows={3}
            maxRows={10}
            maxLength={TEXT_MAX}
            value={description}
            onChange={(e) => setDescription(e.currentTarget.value)}
          />
          <input
            type="text"
            name="vox_hp_field"
            tabIndex={-1}
            autoComplete="off"
            aria-hidden="true"
            value={website}
            onChange={(e) => setWebsite(e.currentTarget.value)}
            style={{ position: "absolute", left: -10000, width: 1, height: 1, opacity: 0 }}
          />
          <Checkbox
            checked={includeName}
            onChange={(e) => setIncludeName(e.currentTarget.checked)}
            disabled={!signedIn}
            label={signedIn ? `Include my name (${me?.name}) and character` : "Include my name (sign in to add it)"}
          />
          <Checkbox
            checked={attach}
            onChange={(e) => {
              setAttach(e.currentTarget.checked);
              setDiag(undefined);
            }}
            label="Attach diagnostics (your browser and graphics card, and the page's recent console lines)"
          />
          {attach && (
            <Stack gap={4}>
              <Text fz="xs" c="moon.5">
                This is exactly what is added to your description. Addresses, secrets and home folders are removed
                from it, and we try to remove names and accounts too. A console line can still hold something we do
                not recognise, so read it before you send.
              </Text>
              <Code block fz="xs" style={{ maxHeight: 220, overflow: "auto" }}>
                {diagBusy || !diag ? "Collecting…" : attachment.trimStart()}
              </Code>
              {over > 0 && (
                <Text fz="xs" c="ember.4">
                  To attach diagnostics, shorten what you wrote by {over} characters.
                </Text>
              )}
            </Stack>
          )}
          <Text fz="xs" c="moon.5">
            It becomes a public issue on GitHub. Don't put passwords or anything private in it.{" "}
            <UnstyledButton fz="xs" c="amber.5" fw={700} onClick={() => setShowContext((s) => !s)} aria-expanded={showContext}>
              {showContext ? "Hide" : "Show"} what else is sent
            </UnstyledButton>
          </Text>
          <Collapse expanded={showContext}>
            <Code block fz="xs" style={{ maxHeight: 220, overflow: "auto" }}>
              {contextLines(context, signedIn && includeName ? me : undefined).join("\n")}
            </Code>
          </Collapse>
          {error && (
            <Alert color="ember" role="alert">
              {error}{" "}
              <Anchor href={ISSUES_URL} target="_blank" rel="noopener noreferrer" fz="sm">
                Open an issue on GitHub
              </Anchor>
            </Alert>
          )}
          <Group justify="flex-end">
            <Button variant="default" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" loading={sending} disabled={tooShort || !context || diagBusy || (attach && (!diag || over > 0))}>
              Send
            </Button>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}

/** The diagnostics as the report's description carries them: after the reporter's words, fenced. */
export const attachmentText = (diag: string) => `\n\nDiagnostics (from the reporter's browser):\n\`\`\`text\n${diag}\n\`\`\``;

/** A position as people read it: x, y, z in blocks, one decimal. */
export const positionText = (p: { x: number; y: number; z: number }) =>
  `${p.x.toFixed(1)}, ${p.y.toFixed(1)}, ${p.z.toFixed(1)} (blocks)`;

/** The context as the reporter is shown it. */
export function contextLines(c: ReportContext | undefined, who: Me | undefined): string[] {
  if (!c) return [];
  const lines = [`Page: ${c.page}`, `Browser: ${c.browser}`, `Screen: ${c.screen}`, `Time: ${c.time}`];
  if (c.build) lines.push(`Build: ${c.build}`);
  if (c.world) lines.push(`World: ${c.world}`);
  if (c.position) lines.push(`Position: ${positionText(c.position)}`);
  if (who?.name) lines.push(`Reported by: ${who.name}${who.character ? ", with their character" : ""}`);
  lines.push(c.errors.length ? `Recent errors (${c.errors.length}):` : "Recent errors: none");
  for (const e of c.errors) lines.push(`  ${e}`);
  return lines;
}
