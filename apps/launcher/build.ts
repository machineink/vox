// Builds the launcher's page into dist/, which the Tauri app loads (frontendDist in
// bins/vox-launcher/tauri.conf.json). Run it before `cargo build`: generate_context! reads dist/.
//
//   bun run build            once
//   bun run build --watch    again on every change

import { copyFile, mkdir, rm } from "node:fs/promises";
import { watch as watchDir } from "node:fs";
import path from "node:path";

const root = import.meta.dir;
const out = path.join(root, "dist");
const entry = path.join(root, "src/index.html");

// The fonts are the repository's (assets/fonts). src/fonts.css names them as /fonts/<file>, which
// Bun leaves alone (external), so they are copied here, with their OFL licences, into dist/fonts/.
// The Tauri page's CSP has no font-src, so the fonts are files, not data: URLs (Bun would inline
// small ones as data: URLs if it bundled them).
const fontsSource = path.join(root, "../../assets/fonts");
const fonts = [
  "BarlowSemiCondensed-SemiBold.ttf",
  "BarlowSemiCondensed-Bold.ttf",
  "BebasNeue-Regular.ttf",
  "BarlowSemiCondensed-OFL.txt",
  "BebasNeue-OFL.txt",
];

// The Vox page's hero picture is the README's yard screenshot. It is copied, not bundled, so the
// page names it as /static/hero-vox.png (the Tauri page's CSP allows images from 'self').
const heroSource = path.join(root, "../../docs/screenshots/yard.png");

async function build() {
  const started = performance.now();
  await rm(out, { recursive: true, force: true });
  const result = await Bun.build({
    entrypoints: [entry],
    outdir: out,
    minify: true,
    // three.js is loaded when the Character tab first draws (a dynamic import), not at start
    splitting: true,
    sourcemap: "linked",
    naming: { entry: "[name].[ext]", chunk: "chunks/[name]-[hash].[ext]", asset: "static/[name]-[hash].[ext]" },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    external: ["/fonts/*"],
  });
  if (!result.success) {
    for (const log of result.logs) console.error(log);
    return false;
  }
  await mkdir(path.join(out, "fonts"), { recursive: true });
  for (const name of fonts) {
    await copyFile(path.join(fontsSource, name), path.join(out, "fonts", name));
  }
  await mkdir(path.join(out, "static"), { recursive: true });
  await copyFile(heroSource, path.join(out, "static/hero-vox.png"));
  console.log(`built the launcher page into dist/ in ${Math.round(performance.now() - started)} ms`);
  return true;
}

const ok = await build();
if (process.argv.includes("--watch")) {
  let timer: Timer | undefined;
  watchDir(path.join(root, "src"), { recursive: true }, () => {
    clearTimeout(timer);
    timer = setTimeout(() => void build(), 100);
  });
  console.log("watching src/ …");
} else if (!ok) {
  process.exit(1);
}
