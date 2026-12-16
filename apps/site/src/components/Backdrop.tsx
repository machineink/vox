// The night behind every page, as on the game's title menu: a dusk sky, stars, a blocky moon
// and three ranges of stepped hills. Drawn once from a fixed seed, so every page agrees.

/** a small seeded generator, so the stars and hills are the same on every load */
function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 4294967296;
  };
}

const W = 1280;
const H = 720;

function stars(): string {
  const r = rng(7);
  let d = "";
  for (let i = 0; i < 90; i++) {
    const x = Math.floor(r() * W);
    const y = Math.floor(r() * 300);
    const s = 2 + Math.floor(r() * 3);
    d += `M${x} ${y}h${s}v${s}h-${s}z`;
  }
  return d;
}

/** a range of hills as columns `step` wide, each top a multiple of `rise` above `base` */
function hills(seed: number, step: number, base: number, rise: number, span: number): string {
  const r = rng(seed);
  let level = Math.floor(span / 2);
  let d = "";
  for (let x = 0; x < W; x += step) {
    const roll = r();
    if (roll < 0.3) level = Math.max(0, level - 1);
    else if (roll > 0.7) level = Math.min(span, level + 1);
    const top = base - level * rise;
    d += `M${x} ${top}h${step}V${H}h-${step}z`;
  }
  return d;
}

const STARS = stars();
const FAR = hills(11, 40, 480, 40, 3);
const MID = hills(23, 24, 576, 24, 4);
const NEAR = hills(37, 16, 640, 16, 5);
// the moon: a blocky disc of eight-pixel rows, with a few darker seas
const MOON =
  "M644 56h32v8h-32zM628 64h64v8h-64zM620 72h80v8h-80zM612 80h96v56h-96zM620 136h80v8h-80zM628 144h64v8h-64zM644 152h32v8h-32z";
const SEAS = "M636 88h16v16h-16zM676 116h24v16h-24zM624 128h8v8h-8z";

export function Backdrop() {
  return (
    <div className="vox-void" aria-hidden="true">
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="xMidYMax slice" shapeRendering="crispEdges">
        <defs>
          <linearGradient id="vox-sky" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#070d1c" />
            <stop offset=".4" stopColor="#1b2b52" />
            <stop offset=".58" stopColor="#6b4a6e" />
            <stop offset=".72" stopColor="#e0875a" />
          </linearGradient>
        </defs>
        <rect width={W} height={H} fill="url(#vox-sky)" />
        <path d={STARS} fill="#ffffff" opacity=".55" />
        <g className="moon" transform="translate(478 30)">
          <path d={MOON} fill="#efe6cf" />
          <path d={SEAS} fill="#d6c9a8" />
        </g>
        <path d={FAR} fill="#2a2f57" />
        <path d={MID} fill="#1d2444" />
        <path d={NEAR} fill="#121831" />
      </svg>
      <div className="shade" />
    </div>
  );
}
