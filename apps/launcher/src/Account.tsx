// The account: one state for the whole window. App calls useAccount once; the rail's control
// (AccountControl, at the bottom of the rail) and the Settings page's Account section both read
// that one handle and sign in or out through it, so they never show different states. The sign-in
// itself (the browser, the keychain, the vox:// link) is in Rust; this only calls the commands in
// api.ts and listens for `signed-out`.

import { Button, Group, Image, Modal, Stack, Text } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  accountName,
  accountState,
  accountView,
  cancelSignIn,
  onPairCode,
  onSignedOut,
  qrImage,
  signIn,
  signInWithCode,
  signOut,
  type AccountState,
  type PairCode,
} from "./api";

/** The account as the window sees it, and the calls that change it. */
export interface AccountHandle {
  state: AccountState | null;
  signedIn: boolean;
  signingIn: boolean;
  /** The code to show while a code sign-in waits, else null. */
  pair: PairCode | null;
  start: () => Promise<void>;
  /** Signs in with a code allowed on a phone (Game Mode). */
  startWithCode: () => Promise<void>;
  cancel: () => Promise<void>;
  leave: () => Promise<void>;
}

/** Owns the account state. Called once, in App; errors are shown through `onError`. */
export function useAccount(onError: (message: string | null) => void): AccountHandle {
  const [state, setState] = useState<AccountState | null>(null);
  const [signingIn, setSigningIn] = useState(false);
  const [pair, setPair] = useState<PairCode | null>(null);
  // Set by Cancel, so a cancelled sign-in is not shown as an error.
  const cancelled = useRef(false);
  // Set while Sign out runs, so the player's own sign-out is not announced as a surprise.
  const leaving = useRef(false);

  const refresh = useCallback(async () => {
    try {
      setState(await accountState());
    } catch (e) {
      onError(String(e));
    }
  }, [onError]);

  useEffect(() => {
    void refresh();
    const unlisten = onSignedOut(() => {
      setState({ signed_in: false, name: null });
      if (!leaving.current) onError("You were signed out. Sign in again to play with your character.");
    });
    const unlistenPair = onPairCode(setPair);
    return () => {
      void unlisten.then((off) => off());
      void unlistenPair.then((off) => off());
    };
  }, [refresh, onError]);

  const run = useCallback(
    async (how: () => Promise<AccountState>) => {
      cancelled.current = false;
      onError(null);
      setSigningIn(true);
      try {
        setState(await how());
      } catch (e) {
        if (!cancelled.current) onError(String(e));
      } finally {
        setSigningIn(false);
        setPair(null);
      }
    },
    [onError],
  );
  const start = useCallback(() => run(signIn), [run]);
  const startWithCode = useCallback(() => run(signInWithCode), [run]);

  const cancel = useCallback(async () => {
    cancelled.current = true;
    try {
      await cancelSignIn();
    } catch (e) {
      onError(String(e));
    }
  }, [onError]);

  const leave = useCallback(async () => {
    onError(null);
    leaving.current = true;
    try {
      await signOut();
    } catch (e) {
      onError(String(e));
    } finally {
      leaving.current = false;
    }
    await refresh();
  }, [onError, refresh]);

  return { state, signedIn: state?.signed_in ?? false, signingIn, pair, start, startWithCode, cancel, leave };
}

/** The rail's account control: Sign in, Signing in… with Cancel, or the name with Sign out. */
export function AccountControl({ account }: { account: AccountHandle }) {
  const view = accountView(account.state, account.signingIn);
  return (
    <Group gap="sm">
      {view === "signed-out" && (
        <>
          <Button onClick={() => void account.start()}>Sign in</Button>
          <Button variant="default" onClick={() => void account.startWithCode()}>
            Sign in with a phone
          </Button>
        </>
      )}
      {view === "signing-in" && (
        <>
          <Text size="sm">{account.pair ? "Signing in… allow it on your phone." : "Signing in… finish in your browser."}</Text>
          <Button variant="default" onClick={() => void account.cancel()}>
            Cancel
          </Button>
        </>
      )}
      <PairDialog account={account} />
      {view === "signed-in" && account.state && (
        <>
          <Text size="sm">{accountName(account.state)}</Text>
          <Button variant="default" onClick={() => void account.leave()}>
            Sign out
          </Button>
        </>
      )}
    </Group>
  );
}

/**
 * The code sign-in's dialog: the code, and a QR code of the page that takes it. Open while a code
 * sign-in waits; Cancel ends it.
 */
export function PairDialog({ account }: { account: AccountHandle }) {
  const pair = account.signingIn ? account.pair : null;
  return (
    <Modal opened={pair !== null} onClose={() => void account.cancel()} title="Sign in with your phone" centered>
      {pair && (
        <Stack gap="md" align="center">
          <Text size="sm" ta="center">
            Scan the code with your phone's camera, or open {pair.url.replace(/\?.*$/, "")} and type this code:
          </Text>
          <Text fz={32} fw={700} ff="monospace" aria-label="Sign-in code">
            {pair.code}
          </Text>
          <Image src={qrImage(pair.qr_svg)} alt={`QR code for ${pair.url}`} w={200} h={200} />
          <Text size="xs" c="dimmed" ta="center">
            Sign in on that page and press Allow. The launcher signs in by itself a few seconds later.
          </Text>
          <Button variant="default" onClick={() => void account.cancel()}>
            Cancel
          </Button>
        </Stack>
      )}
    </Modal>
  );
}
