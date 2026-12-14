import { describe, expect, test } from "bun:test";
import { notesVersion, whatsNewLabel, type VersionsState } from "./api";
import { blocks, notesByline, plain, sections, spans } from "./notes";

describe("release notes", () => {
  test("spans read bold, code and links, and keep only a link's text", () => {
    expect(spans("**The station** (#231) and `--flag`, see [0.7.0](0.7.0.md).")).toEqual([
      { text: "The station", bold: true },
      { text: " (#231) and " },
      { text: "--flag", code: true },
      { text: ", see " },
      { text: "0.7.0" },
      { text: "." },
    ]);
  });

  test("a GitHub release's pull request links read as their numbers", () => {
    expect(plain(spans("* HUD: glyphs by @someone in https://github.com/machineink/vox/pull/226"))).toBe(
      "* HUD: glyphs by @someone in #226",
    );
  });

  test("blocks: headings, paragraphs joined, lists with depth and continued lines", () => {
    const md = [
      "Line one",
      "line two.",
      "",
      "## For players",
      "",
      "- **Minimap** (#227). A small map",
      "  in the corner.",
      "  - nested",
      "* star item",
      "",
      "After.",
    ].join("\n");
    expect(blocks(md)).toEqual([
      { kind: "paragraph", spans: [{ text: "Line one line two." }] },
      { kind: "heading", level: 2, spans: [{ text: "For players" }] },
      {
        kind: "list",
        items: [
          { depth: 0, spans: [{ text: "Minimap", bold: true }, { text: " (#227). A small map in the corner." }] },
          { depth: 1, spans: [{ text: "nested" }] },
          { depth: 0, spans: [{ text: "star item" }] },
        ],
      },
      { kind: "paragraph", spans: [{ text: "After." }] },
    ]);
  });

  test("sections split on ## and drop the title at the top", () => {
    const md = "# Vox 0.7.1 release notes\r\n\r\nIntro.\r\n\r\n## For players\r\n\r\n- a\r\n\r\n### Detail\r\n\r\ntext\r\n\r\n## For people running servers\r\n\r\n- b\r\n";
    const got = sections(md);
    expect(got.map((s) => s.title)).toEqual([null, "For players", "For people running servers"]);
    expect(got[0]!.blocks).toEqual([{ kind: "paragraph", spans: [{ text: "Intro." }] }]);
    // A ### heading stays inside its section.
    expect(got[1]!.blocks[1]).toEqual({ kind: "heading", level: 3, spans: [{ text: "Detail" }] });
  });

  test("a GitHub release's text with no title keeps its first heading as a section", () => {
    const got = sections("## What's Changed\n* one\n\n\n**Full Changelog**: https://github.com/machineink/vox/compare/v0.7.0...v0.7.1");
    expect(got.map((s) => s.title)).toEqual(["What's Changed"]);
    expect(got[0]!.blocks.length).toBe(2);
  });

  test("empty notes have no sections", () => {
    expect(sections("")).toEqual([]);
    expect(sections("# Only a title\n")).toEqual([]);
  });

  test("the byline says when the notes are the kept copy", () => {
    expect(notesByline(null, false, 0)).toBe("");
    expect(notesByline("2026-12-14T00:54:18Z", false, 0)).toStartWith("Released ");
    expect(notesByline(null, true, 0)).toBe("GitHub can't be reached: these are the notes read last");
    expect(notesByline("garbage", true, 1_800_000_000)).toStartWith("GitHub can't be reached: these are the notes read on ");
  });

  test("the notes follow the channel's version, and the newest under Steam", () => {
    const state = (channel: string, id: string | null): VersionsState => ({
      channel,
      version: id ? { id, protocol: 19 } : null,
      installed: [],
      current_installed: false,
      server_protocol: null,
      compatible: null,
      error: null,
      offline: false,
    });
    expect(notesVersion(null)).toBeNull();
    expect(notesVersion(state("stable", "v0.7.1"))).toBe("v0.7.1");
    expect(notesVersion(state("stable", null))).toBeNull();
    expect(notesVersion(state("steam", "v0.7.1"))).toBeNull();
    expect(whatsNewLabel(state("stable", "v0.7.1"))).toBe("What's new in v0.7.1");
    expect(whatsNewLabel(null)).toBe("What's new");
  });
});
