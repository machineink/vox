// Signing in or up: with Steam or Discord when the directory offers them, a passkey (sign-in
// only: one is added once signed in), or a name and password. When the directory is on another host (ADR 0009), one button that goes there.

import { Alert, Button, Divider, PasswordInput, SegmentedControl, Stack, TextInput } from "@mantine/core";
import { useForm } from "@mantine/form";
import { useState } from "react";
import { messageOf, post } from "../../api/client";
import type { Site } from "../../api/types";
import { startSignIn, throughFor } from "../oauth/through";
import { passkeyMessage, passkeysWork, signInWithPasskey } from "./webauthn";

export const SITES: Record<string, string> = { steam: "Steam", discord: "Discord" };

// what /auth/<site> sends back when it goes wrong
const FAILED: Record<string, string> = {
  steam: "Steam didn't confirm who you are. Try again.",
  discord: "Discord didn't confirm who you are. Try again.",
  cancelled: "Sign-in was cancelled.",
  expired: "That sign-in took too long or started in another tab. Try again.",
  busy: "Too many tries. Wait a few minutes, then try again.",
  alpha: "Creating an account needs an alpha code. Enter one and try again.",
  no: "You can't make an account here.",
  linked: "That account is linked to another Vox account already, so it can't be added to this one.",
  birth: "Enter your birth month, then try again.",
};

/** Back from a site that didn't let you in: what to say (and tidy the address bar). */
export function siteError(): string | undefined {
  const why = new URLSearchParams(location.search).get("error");
  if (!why) return undefined;
  history.replaceState(null, "", "/");
  return (Object.hasOwn(FAILED, why) ? FAILED[why] : undefined) ?? "That didn't work. Try again.";
}

/** The alpha code an invite link carries (/?alpha=...), or "" when there is none or it is odd. */
export function alphaFrom(search: string): string {
  const v = new URLSearchParams(search).get("alpha") ?? "";
  return /^[A-Za-z2-7 -]{20,32}$/.test(v) ? v : "";
}

export function SignIn({ offered, through, alphaGate, ageGate, onDone }: { offered: Site[]; through?: unknown; alphaGate?: boolean; ageGate?: boolean; onDone: () => void }) {
  const elsewhere = throughFor(through, location.origin);
  if (elsewhere) return <SignInThrough go={() => startSignIn(elsewhere, location.pathname + location.search)} />;
  return <SignInHere offered={offered} alphaGate={alphaGate} ageGate={ageGate} onDone={onDone} />;
}

/** Sign in on the directory's own host, then come back here (through.ts). */
function SignInThrough({ go }: { go: () => Promise<string | undefined> }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  async function click() {
    setBusy(true);
    setError(undefined);
    const to = await go().catch(() => undefined);
    if (to) {
      location.assign(to);
      return;
    }
    setBusy(false);
    setError("This browser won't keep the sign-in for this tab. Allow site data, then try again.");
  }
  return (
    <Stack gap="md">
      <Button size="md" fullWidth loading={busy} onClick={() => void click()}>
        Sign in to Vox
      </Button>
      {error && (
        <Alert color="ember" role="alert">
          {error}
        </Alert>
      )}
    </Stack>
  );
}

function SignInHere({ offered, alphaGate, ageGate, onDone }: { offered: Site[]; alphaGate?: boolean; ageGate?: boolean; onDone: () => void }) {
  const [mode, setMode] = useState<"in" | "up">("in");
  const [error, setError] = useState<string>();
  const [fromSite] = useState(siteError);
  const [busy, setBusy] = useState(false);
  // an invite link may carry a code (/?alpha=...), which fills the field
  const [alpha, setAlpha] = useState(() => alphaFrom(location.search));
  // the age gate's neutral question: a birth month (YYYY-MM), nothing else about age is said
  const [birth, setBirth] = useState("");
  const form = useForm({
    initialValues: { name: "", password: "" },
    validate: {
      name: (v) => (mode === "up" && !/^[\w .-]{3,20}$/.test(v.trim()) ? "3 to 20 letters, digits, spaces, _ - or ." : null),
      password: (v) => (mode === "up" && v.length < 8 ? "At least 8 characters." : null),
    },
  });
  const sites = offered.filter((s) => SITES[s]);
  const passkey = offered.includes("passkey") && passkeysWork();

  async function viaPasskey() {
    setBusy(true);
    setError(undefined);
    try {
      await signInWithPasskey();
      onDone();
    } catch (err) {
      setError(passkeyMessage(err) ?? messageOf(err));
    } finally {
      setBusy(false);
    }
  }

  // Steam and Discord leave the page and come back: the directory keeps a checked code for ten
  // minutes in a cookie that only their return reads
  async function viaSite(e: React.MouseEvent<HTMLAnchorElement>, site: string) {
    if (!(alphaGate && alpha.trim()) && !ageGate) return;
    e.preventDefault();
    setError(undefined);
    if (ageGate && !/^\d{4}-\d{2}$/.test(birth)) {
      setError("Enter your birth month first (it's asked when an account is made).");
      return;
    }
    try {
      if (alphaGate && alpha.trim()) await post("/api/alpha/hold", { code: alpha.trim() });
      if (ageGate && birth) await post("/api/age/hold", { birth_month: birth });
      location.assign(`/auth/${site}`);
    } catch (err) {
      setError(messageOf(err));
    }
  }

  async function submit(v: { name: string; password: string }) {
    if (mode === "up" && ageGate && !/^\d{4}-\d{2}$/.test(birth)) {
      setError("Enter your birth month first.");
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      await post(mode === "in" ? "/api/signin" : "/api/signup", {
        name: v.name.trim(),
        password: v.password,
        ...(mode === "up" && alphaGate && alpha.trim() ? { alpha: alpha.trim() } : {}),
        ...(mode === "up" && ageGate && birth ? { birth_month: birth } : {}),
      });
      onDone();
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Stack gap="md">
      {fromSite && (
        <Alert color="ember" role="alert">
          {fromSite}
        </Alert>
      )}
      {ageGate && (
        <TextInput
          label="Birth month"
          description="Asked when making a new account."
          type="month"
          placeholder="YYYY-MM"
          value={birth}
          onChange={(e) => setBirth(e.currentTarget.value)}
          autoComplete="bday-month"
        />
      )}
      {alphaGate && (
        <TextInput
          label="Alpha code"
          description="Making a new account needs one. Signing in to an account you have doesn't."
          value={alpha}
          onChange={(e) => setAlpha(e.currentTarget.value)}
          maxLength={32}
          autoComplete="off"
        />
      )}
      {(sites.length > 0 || passkey) && (
        <>
          <Stack gap="xs">
            {passkey && (
              <Button variant="default" size="md" fullWidth loading={busy} onClick={() => void viaPasskey()}>
                Sign in with a passkey
              </Button>
            )}
            {sites.map((s) => (
              <Button key={s} component="a" href={`/auth/${s}`} onClick={(e: React.MouseEvent<HTMLAnchorElement>) => void viaSite(e, s)} variant="default" size="md" fullWidth>
                Sign in with {SITES[s]}
              </Button>
            ))}
          </Stack>
          <Divider label="or with a name and password" labelPosition="center" />
        </>
      )}
      <SegmentedControl
        fullWidth
        value={mode}
        onChange={(m) => {
          setMode(m as "in" | "up");
          setError(undefined);
          form.clearErrors();
        }}
        data={[
          { value: "in", label: "Sign in" },
          { value: "up", label: "New account" },
        ]}
      />
      <form onSubmit={form.onSubmit(submit)} noValidate>
        <Stack gap="sm">
          <TextInput
            label="Name"
            autoComplete="username"
            maxLength={20}
            required
            description={mode === "up" ? "It's what others see over your head." : undefined}
            autoFocus={!sites.length && !passkey}
            {...form.getInputProps("name")}
          />
          <PasswordInput
            label="Password"
            autoComplete={mode === "in" ? "current-password" : "new-password"}
            maxLength={128}
            required
            {...form.getInputProps("password")}
          />
          <Button type="submit" size="md" loading={busy}>
            {mode === "in" ? "Sign in" : "Make my account"}
          </Button>
          {error && (
            <Alert color="ember" role="alert">
              {error}
            </Alert>
          )}
        </Stack>
      </form>
    </Stack>
  );
}
