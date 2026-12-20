// Builds the clickable prototype of the Character page and the Installations tab
// (src/prototype/, docs/design/wearable-outfits.md) into dist-prototype/. Not part of the launcher.
//
//   bun run prototype        then open dist-prototype/index.html in a browser

import { copyFile, mkdir, rm } from "node:fs/promises";
import path from "node:path";

const root = import.meta.dir;
const out = path.join(root, "dist-prototype");
await rm(out, { recursive: true, force: true });
const result = await Bun.build({
  entrypoints: [path.join(root, "src/prototype/index.html")],
  outdir: out,
  minify: true,
  naming: { entry: "[name].[ext]", chunk: "chunks/[name]-[hash].[ext]", asset: "static/[name]-[hash].[ext]" },
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  external: ["/fonts/*"],
});
if (!result.success) {
  for (const log of result.logs) console.error(log);
  process.exit(1);
}
await mkdir(path.join(out, "fonts"), { recursive: true });
for (const name of ["Inter-Medium.ttf", "Inter-SemiBold.ttf", "SpaceGrotesk-SemiBold.ttf", "SpaceGrotesk-Bold.ttf"]) {
  await copyFile(path.join(root, "../../assets/fonts", name), path.join(out, "fonts", name));
}
console.log("built the prototype into dist-prototype/");
