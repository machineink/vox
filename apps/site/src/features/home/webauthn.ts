// Passkeys in the browser (B3): the directory (bins/vox-directory/src/passkeys.rs) sends WebAuthn
// options as JSON with binary fields in unpadded base64url, and takes the browser's answer back the
// same way. These turn one into the other and run the two ceremonies.

import { post } from "../../api/client";

/** Unpadded base64url, as the directory writes binary fields. */
export function toB64(bytes: ArrayBuffer | ArrayBufferView): string {
  const b = bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let s = "";
  for (const x of b) s += String.fromCharCode(x);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function fromB64(s: string): Uint8Array<ArrayBuffer> {
  const std = s.replace(/-/g, "+").replace(/_/g, "/");
  const bin = atob(std + "=".repeat((4 - (std.length % 4)) % 4));
  const out = new Uint8Array(new ArrayBuffer(bin.length));
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** Can this browser make and use passkeys at all? */
export const passkeysWork = () => typeof window !== "undefined" && typeof window.PublicKeyCredential === "function";

interface Descriptor {
  type: "public-key";
  id: string;
  transports?: AuthenticatorTransport[];
}

/** The directory's creation options, ready for `navigator.credentials.create()`. */
export function creationOptions(o: { publicKey: Record<string, unknown> }): CredentialCreationOptions {
  const pk = o.publicKey as Record<string, unknown> & { challenge: string; user: { id: string; name: string; displayName: string }; excludeCredentials?: Descriptor[] };
  return {
    publicKey: {
      ...(pk as unknown as PublicKeyCredentialCreationOptions),
      challenge: fromB64(pk.challenge),
      user: { ...pk.user, id: fromB64(pk.user.id) },
      excludeCredentials: (pk.excludeCredentials ?? []).map((c) => ({ ...c, id: fromB64(c.id) })),
      // sign-in asks for no name, so the passkey must be one the device can find by itself
      authenticatorSelection: {
        ...((pk.authenticatorSelection as AuthenticatorSelectionCriteria | undefined) ?? {}),
        residentKey: "required",
        requireResidentKey: true,
      },
    },
  };
}

/** The directory's request options, ready for `navigator.credentials.get()`. */
export function requestOptions(o: { publicKey: Record<string, unknown> }): CredentialRequestOptions {
  const pk = o.publicKey as Record<string, unknown> & { challenge: string; allowCredentials?: Descriptor[] };
  return {
    publicKey: {
      ...(pk as unknown as PublicKeyCredentialRequestOptions),
      challenge: fromB64(pk.challenge),
      allowCredentials: (pk.allowCredentials ?? []).map((c) => ({ ...c, id: fromB64(c.id) })),
    },
  };
}

/** A new credential as the directory reads it. */
export function registrationJson(c: PublicKeyCredential) {
  const r = c.response as AuthenticatorAttestationResponse;
  return {
    id: c.id,
    rawId: toB64(c.rawId),
    type: c.type,
    response: {
      attestationObject: toB64(r.attestationObject),
      clientDataJSON: toB64(r.clientDataJSON),
      transports: typeof r.getTransports === "function" ? r.getTransports() : undefined,
    },
    extensions: c.getClientExtensionResults(),
  };
}

/** A signed challenge as the directory reads it. */
export function assertionJson(c: PublicKeyCredential) {
  const r = c.response as AuthenticatorAssertionResponse;
  return {
    id: c.id,
    rawId: toB64(c.rawId),
    type: c.type,
    response: {
      authenticatorData: toB64(r.authenticatorData),
      clientDataJSON: toB64(r.clientDataJSON),
      signature: toB64(r.signature),
      userHandle: r.userHandle ? toB64(r.userHandle) : null,
    },
    extensions: c.getClientExtensionResults(),
  };
}

interface Ceremony {
  ceremony: string;
  options: { publicKey: Record<string, unknown> };
}

/** Makes a passkey on this device for the signed-in account, named `name`. */
export async function addPasskey(name: string): Promise<void> {
  const start = await post<Ceremony>("/api/passkeys/register/start", { name });
  const made = await navigator.credentials.create(creationOptions(start.options));
  if (!made) throw new Error("no passkey was made");
  await post("/api/passkeys/register/finish", { ceremony: start.ceremony, credential: registrationJson(made as PublicKeyCredential) });
}

/** Signs this browser in with a passkey the device holds: no name asked. */
export async function signInWithPasskey(): Promise<void> {
  const start = await post<Ceremony>("/api/passkeys/signin/start", {});
  const got = await navigator.credentials.get(requestOptions(start.options));
  if (!got) throw new Error("no passkey was chosen");
  await post("/api/passkeys/signin/finish", { ceremony: start.ceremony, credential: assertionJson(got as PublicKeyCredential) });
}

/** What to say when the browser stops a ceremony: cancelled and timed out read the same there. */
export function passkeyMessage(err: unknown): string | undefined {
  if (err instanceof DOMException && (err.name === "NotAllowedError" || err.name === "AbortError")) return "The passkey wasn't used. Try again.";
  if (err instanceof DOMException && err.name === "InvalidStateError") return "This device already has a passkey for your account.";
  return undefined;
}
