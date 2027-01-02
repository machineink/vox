// The WebAssembly client (vox-client built by tools/dev/build_web.sh into public/pkg). It is loaded
// at run time, not bundled, and reports how it's getting on through three window callbacks.

declare global {
  interface Window {
    vox_status?: (text: string) => void;
    vox_ready?: () => void;
    vox_error?: (text: string) => void;
    /** the editor's events, as JSON text (see editor.ts) */
    vox_editor?: (json: string) => void;
  }
}

/** What `start` takes (client/src/lib.rs, `Start`). */
export interface StartConfig {
  canvas: string;
  url: string;
  token?: string;
  name?: string;
  model?: string;
  wear?: string[];
  /** look at the world without joining it: no sign-in, no avatar, no controls */
  watch?: boolean;
  /** start in edit mode (the world editor); the client refuses commands otherwise */
  edit?: boolean;
  base?: string;
  /** how much this device draws and keeps (vox_world::detail): `browser` or `mobile` */
  detail?: "desktop" | "browser" | "mobile";
  /** overrides of the far-field numbers, each `key=value` (vox_world::detail, `with_overrides`) */
  far?: string[];
}

interface Client {
  default: () => Promise<unknown>;
  start: (config: string) => void;
  /** the editor's command entry point (client/src/lib.rs, `editor_command`) */
  editor_command?: (json: string) => void;
  /** where the player stands, as JSON in blocks, or "" before they're in (client/src/lib.rs, `position`) */
  position?: () => string;
  /** the build's facts as JSON (client/src/lib.rs, `build_info`); no player data */
  build_info?: () => string;
}

/** What the running client says about its build, for a report's diagnostics. */
export interface BuildInfo {
  version: string;
  commit: string;
  protocol: number;
  target: string;
  profile: string;
}

// where the client is served; a variable so the bundler leaves the import alone
const CLIENT_URL = "/pkg/vox_client.js";

// the loaded client, for the editor's commands; undefined until loadClient has run
let loaded: Client | undefined;

export async function loadClient(): Promise<(config: StartConfig) => void> {
  let client: Client;
  try {
    client = (await import(/* @vite-ignore */ CLIENT_URL)) as Client;
    await client.default();
  } catch (err) {
    console.error(err);
    throw new Error("the browser client isn't installed on this server yet (tools/dev/build_web.sh builds it)");
  }
  loaded = client;
  return (config) => client.start(JSON.stringify({ base: location.origin, detail: deviceDetail(), ...config }));
}

interface Device {
  coarse: boolean;
  mobile?: boolean;
}

/**
 * The detail profile for this device: `mobile` for a phone or tablet (a touch screen as the
 * main pointer, or a browser that says it's mobile), else `browser`. Phones get a shorter draw
 * distance and smaller portal echoes. `device` is a parameter so the rule can be tested.
 */
export function deviceDetail(
  device: Device = {
    coarse: typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches,
    mobile: (navigator as Navigator & { userAgentData?: { mobile?: boolean } }).userAgentData?.mobile,
  },
): "browser" | "mobile" {
  return device.coarse || device.mobile ? "mobile" : "browser";
}

/**
 * The far-field overrides a page's address asks for: each `far` parameter holds `key=value`
 * pairs, split by commas (`?far=view_m=96,march=on`). The client checks the keys and values, and
 * logs and ignores the bad ones, so this only splits them. Lets a player or a test try a longer
 * draw distance in the browser without a new build.
 */
export function farFromSearch(search: string): string[] {
  return new URLSearchParams(search)
    .getAll("far")
    .flatMap((v) => v.split(","))
    .map((v) => v.trim())
    .filter((v) => v.includes("="));
}

/** Sends one editor command (JSON text) to the running client. Throws when no client is loaded
 *  or it predates the editor. */
export function editorCommand(json: string): void {
  const send = loaded?.editor_command;
  if (!send) throw new Error("the editor isn't running");
  send(json);
}

/** Where the player stands (blocks), for bug reports; undefined when no client is running, it
 *  predates `position`, or the player isn't in a world yet. */
export function playerPosition(get: (() => string) | undefined = loaded?.position): { x: number; y: number; z: number } | undefined {
  if (!get) return undefined;
  try {
    const text = get();
    if (!text) return undefined;
    const p = JSON.parse(text) as { x?: unknown; y?: unknown; z?: unknown };
    const ok = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
    return ok(p.x) && ok(p.y) && ok(p.z) ? { x: p.x, y: p.y, z: p.z } : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The running client's build facts, or undefined when no client runs here, it predates
 * `build_info`, or the answer is not what we expect. `get` is a parameter so the rule can be tested.
 */
export function clientBuildInfo(get: (() => string) | undefined = loaded?.build_info): BuildInfo | undefined {
  if (!get) return undefined;
  try {
    const b = JSON.parse(get()) as Partial<Record<keyof BuildInfo, unknown>>;
    const str = (v: unknown): v is string => typeof v === "string" && v.length <= 80;
    if (!str(b.version) || !str(b.commit) || !str(b.target) || !str(b.profile)) return undefined;
    if (typeof b.protocol !== "number" || !Number.isInteger(b.protocol)) return undefined;
    return { version: b.version, commit: b.commit, protocol: b.protocol, target: b.target, profile: b.profile };
  } catch {
    return undefined;
  }
}

interface Gpu {
  requestAdapter: () => Promise<unknown>;
}

/**
 * Why this browser can't run the client, or undefined when it can. The client draws with WebGPU
 * only; without a GPU to give, it would stop silently at "Starting…". `ua` and `gpu` are
 * parameters so the messages can be tested.
 */
export async function webgpuProblem(
  ua: string = navigator.userAgent,
  gpu: Gpu | undefined = (navigator as Navigator & { gpu?: Gpu }).gpu,
): Promise<string | undefined> {
  const firefox = /Firefox\//.test(ua);
  const elsewhere = "play in Chrome or Edge, or use the desktop client";
  if (!gpu) {
    return firefox
      ? `Vox draws with WebGPU, which isn't switched on in this Firefox. Turn on dom.webgpu.enabled in about:config and reload, or ${elsewhere}.`
      : `Vox draws with WebGPU, which this browser doesn't offer. Update it, or ${elsewhere}.`;
  }
  let adapter: unknown = null;
  try {
    adapter = await gpu.requestAdapter();
  } catch {
    adapter = null;
  }
  if (adapter == null) {
    return `This browser has WebGPU but couldn't get a graphics card for it (it may be blocked for this driver). Check that hardware acceleration is on, or ${elsewhere}.`;
  }
  return undefined;
}

/** Can this browser run the client well enough to show it unasked? Checked before downloading
 *  it: a browser may offer WebGPU yet have no GPU to give (the client would then stop). */
export async function canShowLive(): Promise<boolean> {
  if (typeof navigator === "undefined") return false;
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return false;
  // small screens are mostly phones: not megabytes of client before anyone asked to play
  if (matchMedia("(max-width: 767px)").matches) return false;
  const conn = (navigator as Navigator & { connection?: { saveData?: boolean } }).connection;
  if (conn?.saveData) return false;
  const gpu = (navigator as Navigator & { gpu?: Gpu }).gpu;
  if (!gpu) return false;
  try {
    return (await gpu.requestAdapter()) != null;
  } catch {
    return false;
  }
}
