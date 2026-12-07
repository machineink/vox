// The account: one state for the whole window. App calls useAccount once; the rail's control
// (AccountControl, at the bottom of the rail) and the Settings page's Account section both read
// that one handle and sign in or out through it, so they never show different states. The sign-in
// itself (the browser, the keychain, the vox:// link) is in Rust; this only calls the commands in
// api.ts and listens for `signed-out`.

import { Button, Group, Text } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  accountName,
  accountState,
  accountView,
  cancelSignIn,
  onSignedOut,
  signIn,
  signOut,
  type AccountState,
} from "./api";

/** The account as the window sees it, and the calls that change it. */
export interface AccountHandle {
  state: AccountState | null;
  signedIn: boolean;
  signingIn: boolean;
  start: () => Promise<void>;
  cancel: () => Promise<void>;
  leave: () => Promise<void>;
}

/** Owns the account state. Called once, in App; errors are shown through `onError`. */
export function useAccount(onError: (message: string | null) => void): AccountHandle {
  const [state, setState] = useState<AccountState | null>(null);
  const [signingIn, setSigningIn] = useState(false);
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
    return () => {
      void unlisten.then((off) => off());
    };
  }, [refresh, onError]);

  const start = useCallback(async () => {
    cancelled.current = false;
    onError(null);
    setSigningIn(true);
    try {
      setState(await signIn());
    } catch (e) {
      if (!cancelled.current) onError(String(e));
    } finally {
      setSigningIn(false);
    }
  }, [onError]);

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

  return { state, signedIn: state?.signed_in ?? false, signingIn, start, cancel, leave };
}

/** The rail's account control: Sign in, Signing in… with Cancel, or the name with Sign out. */
export function AccountControl({ account }: { account: AccountHandle }) {
  const view = accountView(account.state, account.signingIn);
  return (
    <Group gap="sm">
      {view === "signed-out" && <Button onClick={() => void account.start()}>Sign in</Button>}
      {view === "signing-in" && (
        <>
          <Text size="sm">Signing in… finish in your browser.</Text>
          <Button variant="default" onClick={() => void account.cancel()}>
            Cancel
          </Button>
        </>
      )}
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
