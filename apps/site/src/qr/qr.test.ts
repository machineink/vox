import { expect, test } from "bun:test";
import { MOST_BYTES, divisor, encode, penalty, remainder, versionFor } from "./qr";

const LINK = "https://vox.directory/i/0123456789abcdef0123456789abcdef?alpha=abcde-fghij-klmno-pqrst";

test("error correction matches the standard's worked example (01234567, version 1-M)", () => {
  const data = [16, 32, 12, 86, 97, 128, 236, 17, 236, 17, 236, 17, 236, 17, 236, 17];
  expect(remainder(data, divisor(10))).toEqual([165, 36, 212, 193, 237, 54, 199, 135, 44, 85]);
});

test("the smallest version that holds the bytes, up to version 10", () => {
  expect(versionFor(14)).toBe(1);
  expect(versionFor(15)).toBe(2);
  expect(versionFor(84)).toBe(5);
  expect(versionFor(85)).toBe(6);
  expect(versionFor(MOST_BYTES)).toBe(10);
  expect(versionFor(MOST_BYTES + 1)).toBeUndefined();
  expect(encode("x".repeat(MOST_BYTES + 1))).toBeUndefined();
});

test("an invite link's code: its size, the finders and the timing line", () => {
  const m = encode(LINK)!;
  expect(m.length).toBe(41); // version 6
  for (const [r, c] of [[0, 0], [0, 34], [34, 0]] as const) {
    // a finder's outer ring is dark, the ring inside it light, its centre dark
    expect(m[r]![c]).toBe(true);
    expect(m[r + 1]![c + 1]).toBe(false);
    expect(m[r + 3]![c + 3]).toBe(true);
  }
  for (let i = 8; i < 33; i++) expect(m[6]![i]).toBe(i % 2 === 0);
  expect(m[41 - 8]![8]).toBe(true); // the dark module
});

test("the same text always gives the same code (checked against a decoder when written)", () => {
  // The modules of LINK, hashed. Every version from 1 to 10 under all eight masks was read back by
  // zxing-cpp when this encoder was written; a change here needs that check again.
  const m = encode(LINK)!;
  const text = m.map((r) => r.map((d) => (d ? "1" : "0")).join("")).join("\n");
  expect(new Bun.CryptoHasher("sha256").update(text).digest("hex")).toBe("d9f9023841d544dfe2a8ce919770587ea8575c084bb1926c2dc1b524e2af71cc");
});

test("the chosen mask is the one with the lowest penalty", () => {
  const best = penalty(encode(LINK)!);
  for (let mask = 0; mask < 8; mask++) expect(penalty(encode(LINK, mask)!)).toBeGreaterThanOrEqual(best);
});
