/** A QR code's squares as the engine works them out. */
export type Qr = { size: number; modules: string };

/** One path with the four-square margin scanners expect, always dark on white whatever the
 *  window's theme: a scanner reads contrast, not style. */
export function QrImage({ qr: { size, modules }, label, describedBy }: { qr: Qr; label: string; describedBy?: string }) {
  const margin = 4;
  let path = "";
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++)
      if (modules[y * size + x] === "1") path += `M${x + margin} ${y + margin}h1v1h-1z`;
  const side = size + margin * 2;
  return (
    <svg className="pairing-qr" viewBox={`0 0 ${side} ${side}`} role="img" aria-label={label} aria-describedby={describedBy} shapeRendering="crispEdges">
      <rect width={side} height={side} fill="#fff" />
      <path d={path} fill="#000" />
    </svg>
  );
}
