// Catalogue portraits for the editor: Rust fetches each one (the page may load only data: images),
// at most four at a time, and each is kept for the session so a step back does not fetch it again.

import { cataloguePortrait } from "./api";

/** Runs `task`s with at most `limit` at once, in the order they were asked for. */
export function limiter(limit: number): <T>(task: () => Promise<T>) => Promise<T> {
  let running = 0;
  const waiting: (() => void)[] = [];
  const next = () => {
    running -= 1;
    waiting.shift()?.();
  };
  return async <T,>(task: () => Promise<T>): Promise<T> => {
    if (running >= limit) await new Promise<void>((go) => waiting.push(go));
    running += 1;
    try {
      return await task();
    } finally {
      next();
    }
  };
}

const run = limiter(4);
const kept = new Map<string, Promise<string>>();

/** The portrait at `path` (`portraits/blue.png`) as a data URI. A failure is not kept, so it is tried again. */
export function loadPortrait(path: string): Promise<string> {
  let p = kept.get(path);
  if (!p) {
    p = run(() => cataloguePortrait(path));
    kept.set(path, p);
    p.catch(() => kept.delete(path));
  }
  return p;
}
