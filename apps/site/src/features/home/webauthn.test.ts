// The passkey helpers: base64url both ways, and the directory's options turned into what the
// browser's WebAuthn calls take.

import { describe, expect, test } from "bun:test";
import { creationOptions, fromB64, requestOptions, toB64 } from "./webauthn";

describe("base64url", () => {
  test("round trips every length, unpadded and url-safe", () => {
    for (let n = 0; n < 40; n++) {
      const b = new Uint8Array(n).map((_, i) => (i * 97 + 251) & 255);
      const s = toB64(b);
      expect(s).not.toMatch(/[+/=]/);
      expect([...fromB64(s)]).toEqual([...b]);
    }
  });

  test("reads what the directory writes", () => {
    expect([...fromB64("-_8")]).toEqual([0xfb, 0xff]);
    expect(toB64(new Uint8Array([0xfb, 0xff]))).toBe("-_8");
  });
});

describe("options", () => {
  const user = toB64(new Uint8Array(16).fill(7));
  test("creation: binary fields decoded, and the passkey must be discoverable", () => {
    const o = creationOptions({
      publicKey: {
        rp: { name: "Vox", id: "vox.directory" },
        user: { id: user, name: "Sam", displayName: "Sam" },
        challenge: toB64(new Uint8Array([1, 2, 3])),
        pubKeyCredParams: [{ type: "public-key", alg: -7 }],
        excludeCredentials: [{ type: "public-key", id: toB64(new Uint8Array([9])) }],
        authenticatorSelection: { residentKey: "discouraged", requireResidentKey: false, userVerification: "required" },
      },
    }).publicKey!;
    expect([...(o.challenge as Uint8Array)]).toEqual([1, 2, 3]);
    expect((o.user.id as Uint8Array).length).toBe(16);
    expect([...(o.excludeCredentials![0]!.id as Uint8Array)]).toEqual([9]);
    expect(o.authenticatorSelection).toEqual({ residentKey: "required", requireResidentKey: true, userVerification: "required" });
    expect(o.rp.id).toBe("vox.directory");
  });

  test("request: the challenge decoded, no credentials named", () => {
    const o = requestOptions({ publicKey: { challenge: toB64(new Uint8Array([4, 5])), userVerification: "required", rpId: "vox.directory" } }).publicKey!;
    expect([...(o.challenge as Uint8Array)]).toEqual([4, 5]);
    expect(o.allowCredentials).toEqual([]);
    expect(o.userVerification).toBe("required");
  });
});
