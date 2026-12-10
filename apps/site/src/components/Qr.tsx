// A QR code as an SVG (qr/qr.ts makes the matrix): dark modules on white with the standard's
// four-module quiet zone, crisp at any size. Nothing when the text is too long for one.

import { useMemo } from "react";
import { encode } from "../qr/qr";

const QUIET = 4;

export function Qr({ text, size = 176, label }: { text: string; size?: number; label: string }) {
  const path = useMemo(() => {
    const m = encode(text);
    if (!m) return undefined;
    let d = "";
    m.forEach((row, r) => row.forEach((dark, c) => dark && (d += `M${c + QUIET} ${r + QUIET}h1v1h-1z`)));
    return { d, n: m.length + QUIET * 2 };
  }, [text]);
  if (!path) return null;
  return (
    <svg role="img" aria-label={label} width={size} height={size} viewBox={`0 0 ${path.n} ${path.n}`} shapeRendering="crispEdges" style={{ background: "#fff", display: "block" }}>
      <path d={path.d} fill="#000" />
    </svg>
  );
}
