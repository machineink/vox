// The Scripts panel's pure parts: the host API names a script may call, and the checks a source
// passes before it is sent to the world. scripts.test.ts keeps the names in step with
// data/scripting/vox.d.luau (the file the server's own test also checks against the code).

import { type Event, commandBytes, MAX_COMMAND_BYTES, MAX_SCRIPT_SOURCE } from "../../game/editor";

/** Every function declared under `vox` in data/scripting/vox.d.luau, as `group.name` (`notice`,
 *  `after` and `log` are directly under `vox`). */
export const HOST_API: readonly string[] = [
  "blocks.get",
  "blocks.count",
  "blocks.set",
  "blocks.fill",
  "players.inside",
  "players.near",
  "players.move",
  "players.send_through",
  "players.damage",
  "players.heal",
  "props.get",
  "props.find",
  "props.set_state",
  "world.tick",
  "world.time_of_day",
  "random.float",
  "random.int",
  "channel.send",
  "objective.complete",
  "objective.reset",
  "notice",
  "after",
  "verdict",
  "rules.ask",
  "rules.owed",
  "rules.settle",
  "log",
];

/** Why a script's source cannot be sent, or null when it can. The world checks the rest (its size
 *  in UTF-8, its control characters, and whether it compiles) and says so when it refuses. */
export function scriptProblem(source: string): string | null {
  if (source.trim() === "") return "The script is empty.";
  const bytes = new TextEncoder().encode(source).length;
  if (bytes > MAX_SCRIPT_SOURCE) return `A script is at most ${MAX_SCRIPT_SOURCE / 1024} KiB.`;
  // the bridge reads the command as JSON, where each new line, tab or quote takes more bytes than it did
  if (commandBytes({ type: "put_script", source }) > MAX_COMMAND_BYTES) {
    return "The new lines, tabs and quotes in the script take too much room in a message. Shorten it.";
  }
  return null;
}

/** The page's answer to a script it sent, or undefined for an event that is not one. A refusal with
 *  no ref is the client's own (its command did not parse, or was over MAX_COMMAND_BYTES), so it answers
 *  the script too; otherwise the panel would show Checking… for ever. */
export function scriptAnswer(
  e: Event,
): { kind: "done"; hash: string } | { kind: "refused"; why: string; message: string } | undefined {
  switch (e.type) {
    case "script_done":
      return { kind: "done", hash: e.hash };
    case "script_refused":
      return { kind: "refused", why: e.why, message: e.message };
    case "refused":
      return e.ref === null ? { kind: "refused", why: e.why, message: e.text } : undefined;
    default:
      return undefined;
  }
}

/** A line under a refusal. An Invalid script may not compile; the world then sends its first error
 *  line as a notice to the game view, not to this page, so the panel says where to look. */
export function refusalHint(why: string): string | undefined {
  return why === "Invalid" ? "If the script does not compile, its first error line is in the game view's notice." : undefined;
}
