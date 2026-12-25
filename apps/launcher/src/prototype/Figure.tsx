// A flat front (or back) view of a block character in what it wears, for the prototype only. The
// parts are sized by body shape (the design doc's survey, in 5 cm voxels), and an outfit's colours
// and details are placed by region and by fraction of the part, so one outfit fits every shape:
// the same idea the real build does with voxel parts fitted per shape.

import type { ReactElement } from "react";
import type { Being, Outfit, Shape, Worn } from "./data";
import { byId } from "./data";

interface Dims {
  torsoW: number;
  torsoH: number;
  armW: number;
  legW: number;
  hip: number;
  headW: number;
  headH: number;
}

const DIMS: Record<Shape, Dims> = {
  standard: { torsoW: 10, torsoH: 11, armW: 3, legW: 4, hip: 3, headW: 14, headH: 12 },
  wide: { torsoW: 12, torsoH: 11, armW: 3, legW: 4, hip: 3, headW: 15, headH: 12 },
  peanut: { torsoW: 12, torsoH: 12, armW: 2, legW: 2, hip: 3, headW: 13, headH: 12 },
};

const THIGH = 5;
const SHIN = 6;
const UPPER = 6;
const LOWER = 5;

type R = [x: number, y: number, w: number, h: number];

function shade(hex: string, by: number): string {
  const n = parseInt(hex.slice(1), 16);
  const c = (s: number) => Math.max(0, Math.min(255, Math.round(((n >> s) & 255) * (1 + by))));
  return `rgb(${c(16)},${c(8)},${c(0)})`;
}

interface Props {
  being: Being;
  worn: Worn;
  size?: number;
  back?: boolean;
  /** show only the body and this one thing (a thumbnail of the item on you) */
  only?: string;
  /** a tool from the bag held in the right hand (the inventory's hand place) */
  tool?: string;
}

export function Figure({ being, worn, size = 320, back = false, only, tool }: Props) {
  const d = DIMS[being.shape];
  const pick = (s: keyof Worn) => (only ? (byId(only)?.slot === s ? only : undefined) : worn[s]);
  const outfit: Outfit | undefined = byId(pick("body"))?.outfit;
  const hat = byId(pick("hat"));
  const face = byId(pick("face"));
  const neck = byId(pick("neck"));
  const backItem = byId(pick("back"));
  const hand = byId(pick("hand"));

  // y up from the ground; flipped once at the end
  const legY = 0;
  const torsoY = THIGH + SHIN;
  const headY = torsoY + d.torsoH;
  const tx = -d.torsoW / 2;
  const armX = d.torsoW / 2;
  const shoulder = headY - 1;
  const parts: ReactElement[] = [];
  let k = 0;
  const rect = ([x, y, w, h]: R, fill: string, extra: Record<string, unknown> = {}) =>
    parts.push(<rect key={k++} x={x} y={-(y + h)} width={w} height={h} fill={fill} {...extra} />);
  // a part with a darker bottom edge, so blocks read as blocks
  const block = (r: R, fill: string) => {
    rect(r, fill);
    rect([r[0], r[1], r[2], Math.min(0.6, r[3])], shade(fill.startsWith("#") ? fill : "#888888", -0.22));
  };
  const skin = being.skin;
  const cloth = (base: string, c?: string) => c ?? base;

  // the back item behind the body (front view)
  if (!back && backItem?.look === "cape") rect([tx - 1.5, torsoY - 5, d.torsoW + 3, d.torsoH + 4], backItem.colour ?? "#c8302a");
  if (!back && backItem?.look === "pack") rect([tx + 1, torsoY + 2, d.torsoW - 2, d.torsoH - 2], shade(backItem.colour ?? "#999999", -0.25));

  // legs: thigh then shin, trousers and shoes over them
  for (const side of [-1, 1]) {
    const x = side * d.hip - d.legW / 2;
    block([x, legY, d.legW, SHIN], cloth(skin, outfit?.shin));
    block([x, legY + SHIN, d.legW, THIGH], cloth(skin, outfit?.thigh));
    if (outfit?.shoes) block([x - 0.25, legY, d.legW + 0.5, 1.5], outfit.shoes);
    for (const det of outfit?.details ?? []) {
      if (det[0] !== "legs") continue;
      rect([x + det[1] * d.legW, legY + det[2] * (SHIN + THIGH), (det[3] - det[1]) * d.legW, (det[4] - det[2]) * (SHIN + THIGH)], det[5]);
    }
  }
  // arms
  for (const side of [-1, 1]) {
    const x = side > 0 ? armX : -armX - d.armW;
    block([x, shoulder - UPPER - LOWER, d.armW, LOWER], cloth(skin, outfit?.lower));
    block([x, shoulder - UPPER, d.armW, UPPER], cloth(skin, outfit?.upper));
    rect([x, shoulder - UPPER - LOWER - 1, d.armW, 1.2], cloth(being.accent, outfit?.gloves));
  }
  // the torso, then a skirt over the hips
  block([tx, torsoY, d.torsoW, d.torsoH], cloth(skin, outfit?.torso));
  if (!outfit && being.species !== "human" && !back) rect([tx + 2.5, torsoY + 3, d.torsoW - 5, d.torsoH - 4], being.accent); // chest
  for (const det of outfit?.details ?? []) {
    if (det[0] !== "torso") continue;
    const x0 = back ? 1 - det[3] : det[1];
    rect([tx + x0 * d.torsoW, torsoY + det[2] * d.torsoH, (det[3] - det[1]) * d.torsoW, (det[4] - det[2]) * d.torsoH], det[5]);
  }
  if (outfit?.skirt) {
    const [c, flare] = outfit.skirt;
    rect([tx - flare, torsoY - 3, d.torsoW + 2 * flare, 3.5], c);
    rect([tx - flare, torsoY - 3, d.torsoW + 2 * flare, 0.6], shade(c, -0.2));
  }
  if (back && backItem?.look === "cape") {
    rect([tx - 1, torsoY - 5, d.torsoW + 2, d.torsoH + 4], backItem.colour ?? "#c8302a");
    if (backItem.colour2) rect([tx - 1, headY - 1.5, d.torsoW + 2, 1.5], backItem.colour2);
  }
  if (back && backItem?.look === "pack") block([tx + 1.5, torsoY + 2, d.torsoW - 3, d.torsoH - 3], backItem.colour ?? "#999999");

  // the neck piece
  if (neck) {
    if (neck.look === "kerchief") {
      rect([tx + 1, headY - 1.5, d.torsoW - 2, 1.5], neck.colour!);
      if (!back) rect([-1.5, headY - 4, 3, 2.5], neck.colour!);
    } else if (neck.look === "bell") {
      rect([tx + 1, headY - 1.2, d.torsoW - 2, 1.2], neck.colour!);
      if (!back) rect([-1, headY - 3.2, 2, 2], neck.colour2!);
    } else {
      rect([tx, headY - 2, d.torsoW, 2], neck.colour!);
      for (let i = 0; i < d.torsoW; i += 2) rect([tx + i, headY - 2, 1, 2], neck.colour2!);
      if (!back) rect([tx + 1.5, headY - 7, 2, 5], neck.colour!);
    }
  }

  // the head
  const hx = -d.headW / 2;
  const sp = being.species;
  // ears behind or beside the head
  if (sp === "cat") {
    for (const s of [-1, 1]) {
      const ex = s > 0 ? d.headW / 2 - 4.5 : hx + 1.5;
      rect([ex, headY + d.headH, 3, 2], skin);
      rect([ex + 0.75, headY + d.headH + 2, 1.5, 1], skin);
      if (!back) rect([ex + 1, headY + d.headH, 1, 1.6], "#eea0aa");
    }
  } else if (sp === "dog") {
    for (const s of [-1, 1]) rect([s > 0 ? d.headW / 2 - 0.5 : hx - 2.5, headY + 3, 3, d.headH - 4], shade(skin, -0.25));
  } else if (sp === "donkey") {
    for (const s of [-1, 1]) rect([s > 0 ? 2 : -4, headY + d.headH, 2, 5], skin);
  } else if (sp === "capybara" || sp === "rhino") {
    for (const s of [-1, 1]) rect([s > 0 ? d.headW / 2 - 3 : hx + 1, headY + d.headH, 2, 1.5], shade(skin, -0.2));
  }
  block([hx, headY, d.headW, d.headH], skin);
  if (sp === "human") {
    rect([hx, headY + d.headH - 2.5, d.headW, 2.5], being.accent); // hair
    rect([hx, headY + 3, 1, d.headH - 4], being.accent);
    rect([hx + d.headW - 1, headY + 3, 1, d.headH - 4], being.accent);
    if (back) rect([hx, headY + 1, d.headW, d.headH - 1], being.accent);
  }
  if (sp === "peanut") for (const [x, y] of [[-4, 3], [3, 8], [-1, 9], [4, 2]]) rect([x!, headY + y!, 1, 1], being.accent);
  if (!back) {
    // the face
    const ey = headY + d.headH * 0.55;
    if (sp !== "human" && sp !== "peanut") rect([-3.5, headY + 1, 7, 4], being.accent); // muzzle
    rect([-4.5, ey, 2, 2.2], "#1c1a22");
    rect([2.5, ey, 2, 2.2], "#1c1a22");
    rect([-4, ey + 1.4, 0.8, 0.8], "#ffffff");
    rect([3, ey + 1.4, 0.8, 0.8], "#ffffff");
    if (sp === "cat") {
      rect([-1, headY + 3.5, 2, 1], "#e98a98");
      rect([hx - 2, headY + 3, 3, 0.4], "#f4f4f4");
      rect([d.headW / 2 - 1, headY + 3, 3, 0.4], "#f4f4f4");
    } else if (sp === "dog" || sp === "capybara" || sp === "donkey") rect([-1.5, headY + 3.5, 3, 1.5], "#26222a");
    else if (sp === "rhino") rect([-1, headY + 5, 2, 4], "#d8d4cc");
    rect([-2, headY + 1.6, 4, 0.7], "#4a2a2a"); // mouth
  }
  // the face piece
  if (face && !back) {
    const ey = headY + d.headH * 0.55;
    if (face.look === "shades") rect([-5.5, ey - 0.3, 11, 2.8], face.colour!);
    else if (face.look === "glasses") {
      for (const x of [-5.5, 1.5]) {
        rect([x, ey - 0.5, 4, 3.2], face.colour!);
        rect([x + 0.6, ey + 0.1, 2.8, 2], "#cfe6ff", { opacity: 0.6 });
      }
      rect([-1.5, ey + 1.3, 3, 0.6], face.colour!);
    } else if (face.look === "patch") {
      rect([1.8, ey - 0.6, 3.4, 3.4], face.colour!);
      rect([hx, ey + 2.4, d.headW, 0.5], face.colour!);
    }
  }
  // the hat, sized by the head
  if (hat) {
    const top = headY + d.headH;
    const w = d.headW;
    const c = hat.colour!;
    const c2 = hat.colour2 ?? shade(c, -0.25);
    switch (hat.look) {
      case "toque":
        rect([hx + 1, top - 1, w - 2, 2], c);
        rect([hx, top + 1, w, 5], c);
        rect([hx, top + 1, w, 0.6], shade(c, -0.12));
        break;
      case "cone":
        rect([hx, top - 1, w, 2], c2);
        for (let i = 0; i < 6; i++) rect([hx + 1.2 * i + 0.5, top + 1 + 1.4 * i, w - 2.4 * i - 1, 1.5], c);
        rect([-1, top + 9, 2, 2], c2);
        break;
      case "bubble":
        parts.push(<rect key={k++} x={hx - 2} y={-(headY + d.headH + 2.5)} width={w + 4} height={d.headH + 4} rx={4} fill={c} opacity={0.35} stroke="#e8f4ff" strokeWidth={0.4} />);
        break;
      case "band":
        rect([hx, top - 2.5, w, 2.5], c);
        if (!back) for (const x of [-4, 0, 4]) rect([x, top - 1.8, 1, 1], "#f4f4f4");
        break;
      case "helm":
        rect([hx - 0.5, top - 3, w + 1, 4], c);
        rect([hx - 0.5, top - 5, 1.5, 3], c);
        rect([hx + w - 1, top - 5, 1.5, 3], c);
        rect([-1, top + 1, 2, 3], c2);
        break;
      case "cap":
        rect([hx, top - 1, w, 3], c);
        if (!back) rect([hx + 2, top - 1.5, w - 4, 1], shade(c, -0.2));
        break;
      case "beanie":
        rect([hx, top - 2, w, 4], c);
        rect([hx, top - 2, w, 1.2], shade(c, -0.2));
        break;
      case "crown":
        rect([hx + 1.5, top - 0.5, w - 3, 2], c);
        for (let x = hx + 1.5; x < hx + w - 2; x += 2.75) rect([x, top + 1.5, 1.2, 1.5], c);
        if (!back) rect([-0.75, top, 1.5, 1.2], "#d0303a");
        break;
      case "wide":
        rect([hx - 3, top - 0.5, w + 6, 1.2], c);
        rect([hx + 2, top + 0.7, w - 4, 3], c);
        rect([hx + 2, top + 0.7, w - 4, 0.8], c2);
        break;
    }
  }
  // the held thing in the right hand (on the viewer's left from the front)
  if (hand) {
    const side = back ? 1 : -1;
    const x = side > 0 ? armX + d.armW / 2 : -armX - d.armW / 2;
    const y = shoulder - UPPER - LOWER - 1;
    if (hand.look === "cup") {
      rect([x - 1.5, y - 3, 3, 3.5], hand.colour!);
      rect([x - 1.5, y - 0.2, 3, 0.8], "#6a4a3a");
    } else if (hand.look === "can") rect([x - 1.5, y - 2.5, 3, 2.5], hand.colour!);
    else {
      rect([x - 0.4, y - 5, 0.8, 7], hand.colour!);
      if (hand.id === "candy_cane") for (let i = 0; i < 3; i++) rect([x - 0.4, y - 4 + 2 * i, 0.8, 0.8], "#ffffff");
    }
  }

  // a tool from the bag: a handle and a head
  if (tool) {
    const side = back ? 1 : -1;
    const x = side > 0 ? armX + d.armW / 2 : -armX - d.armW / 2;
    const y = shoulder - UPPER - LOWER - 1;
    if (tool === "lantern") {
      rect([x - 0.3, y - 1.5, 0.6, 2], "#3a3a40");
      rect([x - 1.5, y - 5, 3, 3.5], "#3a3a40");
      rect([x - 1, y - 4.5, 2, 2.5], "#ffd27a");
    } else if (tool === "fishing_rod") {
      rect([x - 0.3, y - 2, 0.6, 14], "#8a5a32");
      rect([x - 0.1, y - 6, 0.2, 18], "#d8d8d8", { opacity: 0.7 });
    } else {
      rect([x - 0.4, y - 6, 0.8, 9], "#8a5a32");
      const head = tool === "pickaxe" ? [x - 3, y + 2, 6, 1.2] : [x - 2.4, y + 0.5, 2.4, 2.6];
      rect(head as R, "#a8aeb8");
    }
  }

  return (
    <svg
      viewBox="-15 -44 30 46"
      width={size}
      height={(size * 46) / 30}
      shapeRendering="crispEdges"
      role="img"
      aria-label={`${being.name}${outfit ? `, wearing ${byId(pick("body"))?.name}` : ""}`}
      style={{ display: "block" }}
    >
      <ellipse cx={0} cy={0.2} rx={10} ry={1.2} fill="rgba(0,0,0,0.35)" />
      {parts}
    </svg>
  );
}
