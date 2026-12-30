/**
 * The hardware drawn around a capture: one SVG per device, in canvas pixels.
 *
 * Every outline is a rectangle with continuous corners (the curve iOS uses for its own shapes), and
 * the black border and the metal rim are parallel strokes of that same outline, so the three stay
 * evenly spaced all the way round the corner.
 */

/** A closed path for a `w`×`h` rectangle at (`x`, `y`); `r` is one radius or [tl, tr, br, bl]. */
export function smoothRect(x, y, w, h, r) {
  const max = Math.min(w, h) / 2 / 1.52866483;
  const [tl, tr, br, bl] = (Array.isArray(r) ? r : [r, r, r, r]).map((v) => Math.min(v, max));
  const n = (v) => Math.round(v * 100) / 100;
  // One corner: `at(a, b)` is the point `a` back along the edge we arrive on and `b` in along the next.
  const corner = (at) => {
    const p = (a, b) => at(a, b).map(n).join(' ');
    return `L ${p(1.52866483, 0)} C ${p(1.08849296, 0)} ${p(0.86840694, 0)} ${p(0.63149379, 0.07491139)} `
      + `C ${p(0.37282383, 0.16905956)} ${p(0.16905956, 0.37282383)} ${p(0.07491139, 0.63149379)} `
      + `C ${p(0, 0.86840694)} ${p(0, 1.08849296)} ${p(0, 1.52866483)}`;
  };
  return `M ${n(x + 1.52866483 * tl)} ${n(y)} `
    + corner((a, b) => [x + w - a * tr, y + b * tr]) + ' '
    + corner((a, b) => [x + w - b * br, y + h - a * br]) + ' '
    + corner((a, b) => [x + a * bl, y + h - b * bl]) + ' '
    + corner((a, b) => [x + b * tl, y + a * tl]) + ' Z';
}

const METAL = {
  // Dark titanium: brighter where the light falls, on both sides alike.
  titanium: ['#a7a3b4', '#6f6b7c', '#565263', '#6f6b7c', '#a7a3b4'],
  graphite: ['#6b6878', '#494655', '#393643', '#494655', '#6b6878'],
};

/**
 * @param screen  {x, y, w, h}: where the capture sits, in canvas pixels
 * @param px      canvas pixels per point of the device's own screen
 * @param frame   the device: `radius` (points; one or four), `border` and `rim` (points), `metal`,
 *                `island`, `buttons`, `spine`
 * @param image   a data URI already sized to `screen`
 */
export function deviceSvg({ canvas, screen, px, frame, image, id = 'd', overlay = '' }) {
  const { x, y, w, h } = screen;
  const radius = (Array.isArray(frame.radius) ? frame.radius : [frame.radius, frame.radius, frame.radius, frame.radius]).map((r) => r * px);
  const outline = smoothRect(x, y, w, h, radius);
  const border = frame.border * px;
  const rim = frame.rim * px;
  const out = border + rim;
  const metal = METAL[frame.metal ?? 'titanium'];
  const stops = metal.map((c, i) => `<stop offset="${i / (metal.length - 1)}" stop-color="${c}"/>`).join('');
  const stroke = (width, color, extra = '') => `<path d="${outline}" fill="${color}" stroke="${color}" stroke-width="${width * 2}" stroke-linejoin="round" ${extra}/>`;

  const buttons = (frame.buttons ?? []).map(({ side, from, size }) => {
    const depth = 3.2 * px;
    const under = 3 * px;
    const across = side === 'left' || side === 'right';
    const bx = side === 'left' ? x - out - depth : side === 'right' ? x + w + out - under : x + from * px;
    const by = side === 'top' ? y - out - depth : side === 'bottom' ? y + h + out - under : y + from * px;
    const bw = across ? depth + under : size * px;
    const bh = across ? size * px : depth + under;
    return `<rect x="${bx}" y="${by}" width="${bw}" height="${bh}" rx="${1.6 * px}" fill="${metal[2]}"/>`
      + `<rect x="${bx}" y="${by}" width="${bw}" height="${bh}" rx="${1.6 * px}" fill="none" stroke="rgba(255,255,255,.16)" stroke-width="${0.5 * px}"/>`;
  }).join('');

  const island = frame.island
    ? `<rect x="${x + w / 2 - (frame.island.w / 2) * px}" y="${y + frame.island.y * px}" width="${frame.island.w * px}" height="${frame.island.h * px}" rx="${(frame.island.h / 2) * px}" fill="#000"/>`
    : '';

  return `<svg class="device" xmlns="http://www.w3.org/2000/svg" width="${canvas.width}" height="${canvas.height}" viewBox="0 0 ${canvas.width} ${canvas.height}">
    <defs>
      <clipPath id="${id}-screen"><path d="${outline}"/></clipPath>
      <linearGradient id="${id}-metal" x1="0" x2="1" y1="0" y2="0">${stops}</linearGradient>
    </defs>
    ${buttons}
    ${stroke(out, '#2a2833')}
    ${stroke(out - 0.7 * px, `url(#${id}-metal)`)}
    ${stroke(border + rim * 0.34, '#1d1b24')}
    ${stroke(border, '#050507')}
    <g clip-path="url(#${id}-screen)">
      <image href="${image}" x="${x}" y="${y}" width="${w}" height="${h}" preserveAspectRatio="none"/>
      ${overlay}
    </g>
    ${island}
  </svg>`;
}
