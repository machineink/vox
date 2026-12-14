// Release notes as the Patch notes tab shows them (PatchNotes.tsx). The notes are Markdown
// (docs/releases/<version>.md, or a GitHub release's text); this reads the small part of it they
// use (headings, paragraphs, lists, bold, code and links) into plain data, which React renders as
// text. Nothing here becomes HTML, so nothing in the notes can run in the page. Pure: no calls.

/** A run of text in one style. A link keeps only its text: the launcher opens no addresses from notes. */
export interface Span {
  text: string;
  bold?: boolean;
  code?: boolean;
}

export type Block =
  | { kind: "heading"; level: number; spans: Span[] }
  | { kind: "paragraph"; spans: Span[] }
  | { kind: "list"; items: { depth: number; spans: Span[] }[] };

/** A part of the notes under one `##` heading (the first may have none). Each is one stop for the controller. */
export interface Section {
  title: string | null;
  blocks: Block[];
}

/** A pull request link in a GitHub release's text, which reads better as its number. */
const PULL = /https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/pull\/(\d+)/g;

/** The spans of one line of Markdown. */
export function spans(line: string): Span[] {
  const out: Span[] = [];
  const text = line.replace(PULL, "#$1");
  // **bold**, `code` and [text](address), in the order they come.
  const token = /\*\*(.+?)\*\*|`([^`]+)`|\[([^\]]+)\]\([^)\s]*\)/g;
  let at = 0;
  for (const m of text.matchAll(token)) {
    const start = m.index ?? 0;
    if (start > at) out.push({ text: text.slice(at, start) });
    if (m[1] !== undefined) out.push({ text: m[1], bold: true });
    else if (m[2] !== undefined) out.push({ text: m[2], code: true });
    else if (m[3] !== undefined) out.push({ text: m[3] });
    at = start + m[0].length;
  }
  if (at < text.length) out.push({ text: text.slice(at) });
  return out;
}

/** The plain text of some spans. */
export function plain(list: Span[]): string {
  return list.map((s) => s.text).join("");
}

const HEADING = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const ITEM = /^(\s*)[-*+]\s+(.*)$/;

/** The notes' blocks, in order. A list item's indented next lines continue it. */
export function blocks(markdown: string): Block[] {
  const out: Block[] = [];
  let para: string[] = [];
  let list: { depth: number; text: string }[] = [];
  const flushPara = () => {
    if (para.length > 0) out.push({ kind: "paragraph", spans: spans(para.join(" ")) });
    para = [];
  };
  const flushList = () => {
    if (list.length > 0) out.push({ kind: "list", items: list.map((i) => ({ depth: i.depth, spans: spans(i.text) })) });
    list = [];
  };
  for (const raw of markdown.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.replace(/\s+$/, "");
    if (line.trim() === "") {
      flushPara();
      flushList();
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      flushPara();
      flushList();
      out.push({ kind: "heading", level: heading[1]!.length, spans: spans(heading[2]!) });
      continue;
    }
    const item = ITEM.exec(line);
    if (item) {
      flushPara();
      // Two spaces (or a tab) a level, as the notes indent; at most three levels are shown.
      const indent = item[1]!.replace(/\t/g, "  ").length;
      list.push({ depth: Math.min(2, Math.floor(indent / 2)), text: item[2]! });
      continue;
    }
    const last = list[list.length - 1];
    if (last && /^\s/.test(line)) {
      last.text += ` ${line.trim()}`;
      continue;
    }
    flushList();
    para.push(line.trim());
  }
  flushPara();
  flushList();
  return out;
}

/**
 * The notes in sections, one per `##` heading. A `#` title at the very top is left out: the tab
 * shows the release's name above the notes.
 */
export function sections(markdown: string): Section[] {
  const all = blocks(markdown);
  if (all[0]?.kind === "heading" && all[0].level === 1) all.shift();
  const out: Section[] = [];
  let current: Section = { title: null, blocks: [] };
  for (const block of all) {
    if (block.kind === "heading" && block.level <= 2) {
      if (current.title !== null || current.blocks.length > 0) out.push(current);
      current = { title: plain(block.spans), blocks: [] };
    } else {
      current.blocks.push(block);
    }
  }
  if (current.title !== null || current.blocks.length > 0) out.push(current);
  return out;
}

/** The line under the release's name: when it came out, and whether these are the kept notes. */
export function notesByline(published: string | null, offline: boolean, fetched: number): string {
  const parts: string[] = [];
  const day = published ? new Date(published) : null;
  if (day && !Number.isNaN(day.getTime())) parts.push(`Released ${day.toLocaleDateString(undefined, { dateStyle: "long" })}`);
  if (offline) {
    const read = new Date(fetched * 1000);
    parts.push(
      fetched > 0
        ? `GitHub can't be reached: these are the notes read on ${read.toLocaleDateString(undefined, { dateStyle: "long" })}`
        : "GitHub can't be reached: these are the notes read last",
    );
  }
  return parts.join(" · ");
}
