// A review video of an avatar: a turnaround, then each of its own clips played through, rendered by
// three.js in headless Chromium and joined by ffmpeg (no GPU needed).
//
//     node tools/review/render_reel.mjs pub_firefighter out.mp4 [--fps 24] [--frames dir]
import { createRequire } from 'node:module';
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../..');
const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const id = args[0], out = path.resolve(args[1] ?? `${id}-reel.mp4`);
const fps = +opt('--fps', 24);
const SHARED = 124;
const model = path.join(root, 'assets/models', `${id}.glb`);
const glb = fs.readFileSync(model);
const json = JSON.parse(glb.subarray(20, 20 + glb.readUInt32LE(12)).toString());
const anims = json.animations ?? [];
const len = a => Math.max(...a.samplers.map(s => json.accessors[s.input].max?.[0] ?? 0));
const own = anims.slice(SHARED).map(a => ({ name: a.name, len: len(a) }));
const label = (json.scenes?.[0]?.name) ?? id;
// the clips that want the camera further back or higher
const wide = { 'Ladder climb': { dist: 6.2, look: 1.2 }, 'Pole slide': { dist: 6.0, look: 1.2 }, 'Hero stance': { dist: 6.0, look: 1.1 }, 'Victory dance': { dist: 6.0, look: 1.1 },
  'Cheer': { dist: 5.6, look: 1.05 }, 'Present spin': { dist: 5.8, look: 1.15 }, 'Sound the alarm': { dist: 6.0, look: 1.2 }, 'Door breach': { dist: 6.0 } };

const shots = [];
const N = Math.round(fps * 4);
for (let i = 0; i < N; i++) shots.push({ clip: 'Idle', t: (i / fps) % 2, yaw: (i / N) * 360, dist: 4.6, look: 0.95, h: 1.0, top: label, title: 'Turnaround', sub: 'front, side, back' });
own.forEach((c, k) => {
  const w = wide[c.name] ?? {};
  const n = Math.max(2, Math.round(c.len * fps));
  const reps = c.len < 2.2 ? 2 : 1;                                   // short clips play twice
  for (let r = 0; r < reps; r++) for (let i = 0; i < n; i++) {
    shots.push({ clip: c.name, t: (i / fps), yaw: 22 + 10 * Math.sin((k + i / n) * 1.3), dist: w.dist ?? 5.2, look: w.look ?? 0.95, h: 1.0, top: label, title: c.name, sub: `clip ${k + 1} of ${own.length}` });
  }
});
console.log(`${own.length} clips, ${shots.length} frames at ${fps} fps`);

const types = { '.html': 'text/html', '.js': 'text/javascript', '.glb': 'model/gltf-binary' };
// what the page may ask for, by its address: the page, the model and three.js, listed before the server
// starts. A request only looks its address up, so no path is ever made from one.
const served = new Map([['/model.glb', model]]);
for (const f of fs.readdirSync(here)) if (f.endsWith('.html')) served.set(`/${f}`, path.join(here, f));
for (const f of fs.readdirSync(path.join(here, 'node_modules/three'), { recursive: true })) {
  if (f.endsWith('.js')) served.set(`/node_modules/three/${f.split(path.sep).join('/')}`, path.join(here, 'node_modules/three', f));
}
const srv = http.createServer((q, r) => {
  const file = served.get(q.url.split('?')[0]);
  if (!file) { r.writeHead(404); return r.end(); }
  fs.readFile(file, (e, b) => {
    if (e) { r.writeHead(404); return r.end(); }
    r.writeHead(200, { 'Content-Type': types[path.extname(file)] ?? 'application/octet-stream' });
    r.end(b);
  });
}).listen(0, '127.0.0.1');
await new Promise(ok => srv.once('listening', ok));
const dir = opt('--frames', null) ? path.resolve(opt('--frames')) : fs.mkdtempSync(path.join(os.tmpdir(), 'reel-'));
fs.mkdirSync(dir, { recursive: true });
const browser = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  await page.goto(`http://127.0.0.1:${srv.address().port}/reel.html?model=/model.glb`);
  await page.waitForFunction(() => document.title === 'ready', null, { timeout: 120000 });
  const stage = await page.$('#stage');
  for (let i = 0; i < shots.length; i++) {
    await page.evaluate(s => window.frame(s), shots[i]);
    await stage.screenshot({ path: path.join(dir, `f${String(i).padStart(5, '0')}.jpg`), type: 'jpeg', quality: 92 });
    if (i % 200 === 0) console.log(`frame ${i}/${shots.length}`);
  }
} finally {
  await browser.close();
  srv.close();
}
const r = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-framerate', String(fps), '-i', path.join(dir, 'f%05d.jpg'), '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '20', '-movflags', '+faststart', out], { stdio: 'inherit' });
if (r.status !== 0) process.exit(r.status ?? 1);
if (!opt('--frames', null)) fs.rmSync(dir, { recursive: true, force: true });
console.log(`${path.relative(root, out)}: ${(fs.statSync(out).size / 1e6).toFixed(1)} MB`);
