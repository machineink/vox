import { Title } from "@mantine/core";

/** The block the menus put beside the name: one voxel, lit from the top left. */
export function Cube({ size }: { size: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true" shapeRendering="crispEdges" style={{ flex: "none" }}>
      <path d="M0 4h8v8H0z" fill="#ffb547" />
      <path d="M8 4h8v8H8z" fill="#d98a1f" />
      <path d="M4 0h8v4H4z" fill="#ffd28a" />
      <path d="M4 12h8v4H4z" fill="#a8640c" />
    </svg>
  );
}

/** VOX beside its block. `small` links home and sits in the corner of the inner pages. */
export function Wordmark({ small = false }: { small?: boolean }) {
  if (small) {
    return (
      <Title order={2} className="vox-wordmark" fz={26}>
        <a href="/" aria-label="Vox, home">
          <Cube size={22} />
          VOX
        </a>
      </Title>
    );
  }
  return (
    <Title order={1} className="vox-wordmark" fz={{ base: 64, sm: 104 }}>
      <Cube size={56} />
      VOX
    </Title>
  );
}
