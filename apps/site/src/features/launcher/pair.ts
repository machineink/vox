// The code a launcher shows when it signs in from another device (/pair, the directory's
// `pairing`): 8 letters from 20, shown as ABCD-EFGH. Typed loosely, it is read here the way the
// directory reads it.

/** The letters a code is made of: the directory's `LETTERS`. */
const LETTERS = /^[BCDFGHJKLMNPQRSTVWXZ]{8}$/;

/** A typed code without spaces or dashes, upper case; undefined when it can't be one. */
export function normalCode(raw: string): string | undefined {
  const code = raw.replace(/[\s-]/g, "").toUpperCase();
  return LETTERS.test(code) ? code : undefined;
}

/** A code as the launcher shows it: two groups of four. */
export function shownCode(code: string): string {
  return code.length === 8 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
}
