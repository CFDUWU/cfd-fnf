const SVGNS = 'xmlns="http://www.w3.org/2000/svg"';

function starPts(cx, cy, ro, ri) {
  return Array.from({ length: 10 }, (_, k) => {
    const a = -Math.PI / 2 + k * Math.PI / 5, r = k % 2 ? ri : ro;
    return `${(cx + r * Math.cos(a)).toFixed(1)},${(cy + r * Math.sin(a)).toFixed(1)}`;
  }).join(' ');
}

function caseSprite(kind, uid = 'c') {
  const skin = kind === 'skin';
  const P = skin ? { a: '#d36bff', b: '#5a1fc2', d: '#240a58', g: '#ff8fe3' } : { a: '#46d6ff', b: '#1a5fd6', d: '#0a2563', g: '#8af3ff' };
  const id = n => `${uid}-${kind}-${n}`;
  const emblem = skin
    ? `<polygon points="${starPts(80, 101, 14, 6)}" fill="${P.g}" stroke="#fff" stroke-opacity=".6" stroke-width="1"/>`
    : `<g fill="${P.g}"><ellipse cx="75" cy="109" rx="6" ry="4.6" transform="rotate(-18 75 109)"/><rect x="79.2" y="90" width="3" height="19" rx="1.2"/><path d="M82 90c7 1 10 5 9 12-2-4-5-6-9-6z"/></g>`;
  const rays = [[80, 14, 80, 30], [48, 22, 56, 36], [112, 22, 104, 36], [26, 44, 40, 52], [134, 44, 120, 52]]
    .map(([a, b, c, d]) => `<line x1="${a}" y1="${b}" x2="${c}" y2="${d}"/>`).join('');
  const spark = (x, y, s) => `<path d="M${x} ${y - s}L${x + s * .3} ${y - s * .3}L${x + s} ${y}L${x + s * .3} ${y + s * .3}L${x} ${y + s}L${x - s * .3} ${y + s * .3}L${x - s} ${y}L${x - s * .3} ${y - s * .3}Z" fill="${P.g}"/>`;
  return `<svg viewBox="0 0 160 150" ${SVGNS} aria-hidden="true">
  <defs>
    <linearGradient id="${id('body')}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${P.a}"/><stop offset="1" stop-color="${P.b}"/></linearGradient>
    <linearGradient id="${id('lid')}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".35" stop-color="${P.a}"/><stop offset="1" stop-color="${P.b}"/></linearGradient>
    <linearGradient id="${id('metal')}" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#8e9aa8"/><stop offset=".45" stop-color="#f1f5f9"/><stop offset="1" stop-color="#7d8896"/></linearGradient>
    <radialGradient id="${id('glow')}"><stop offset="0" stop-color="${P.g}" stop-opacity=".85"/><stop offset="1" stop-color="${P.g}" stop-opacity="0"/></radialGradient>
  </defs>
  <ellipse cx="80" cy="138" rx="60" ry="7" fill="#000" opacity=".3"/>
  <circle class="cs-glow" cx="80" cy="82" r="64" fill="url(#${id('glow')})"/>
  <g class="cs-rays" stroke="${P.g}" stroke-width="3.5" stroke-linecap="round">${rays}</g>
  <g class="cs-body">
    <rect x="24" y="68" width="112" height="64" rx="9" fill="url(#${id('body')})" stroke="${P.d}" stroke-width="3"/>
    <rect x="25.5" y="118" width="109" height="12.5" rx="6" fill="${P.d}" opacity=".5"/>
    <rect x="40" y="68" width="14" height="64" fill="url(#${id('metal')})" stroke="${P.d}" stroke-width="2"/>
    <rect x="106" y="68" width="14" height="64" fill="url(#${id('metal')})" stroke="${P.d}" stroke-width="2"/>
    ${[[47, 79], [47, 122], [113, 79], [113, 122]].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="2.6" fill="#dfe6ee" stroke="${P.d}" stroke-width="1"/>`).join('')}
    <circle cx="80" cy="101" r="21" fill="${P.d}" stroke="url(#${id('metal')})" stroke-width="4"/>
    ${emblem}
  </g>
  <g class="cs-lid">
    <path d="M17 64C17 49 26 42 38 42H122C134 42 143 49 143 64V70Q143 75 138 75H22Q17 75 17 70Z" fill="url(#${id('lid')})" stroke="${P.d}" stroke-width="3"/>
    <rect x="40" y="42" width="14" height="33" fill="url(#${id('metal')})" stroke="${P.d}" stroke-width="2"/>
    <rect x="106" y="42" width="14" height="33" fill="url(#${id('metal')})" stroke="${P.d}" stroke-width="2"/>
    <rect x="30" y="47" width="100" height="4" rx="2" fill="#fff" opacity=".3"/>
    <rect x="68" y="66" width="24" height="16" rx="4" fill="url(#${id('metal')})" stroke="${P.d}" stroke-width="2"/>
    <circle cx="80" cy="72.5" r="2.6" fill="${P.d}"/><rect x="79" y="73" width="2" height="5" rx="1" fill="${P.d}"/>
  </g>
  <g class="cs-spark">${spark(26, 34, 7)}${spark(136, 30, 9)}${spark(118, 12, 5)}${spark(44, 14, 4)}</g>
</svg>`;
}

function itemIcon(kind) {
  if (kind === 'skin') {
    return `<svg viewBox="0 0 24 24" ${SVGNS} aria-hidden="true"><path d="M7 5.5C7 3.6 9 2 12 2s5 1.6 5 3.5V7H7z" fill="currentColor"/><rect x="5.5" y="6.4" width="13" height="2" rx="1" fill="currentColor"/><circle cx="12" cy="12" r="3.6" fill="currentColor"/><path d="M4.5 22c0-4.6 3.4-7.4 7.5-7.4s7.5 2.8 7.5 7.4z" fill="currentColor"/></svg>`;
  }
  return `<svg viewBox="0 0 24 24" ${SVGNS} aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="currentColor"/><circle cx="12" cy="12" r="7.4" fill="none" stroke="#000" stroke-opacity=".28" stroke-width=".8"/><circle cx="12" cy="12" r="5" fill="none" stroke="#000" stroke-opacity=".22" stroke-width=".8"/><circle cx="12" cy="12" r="3.3" fill="#fff" fill-opacity=".85"/><circle cx="12" cy="12" r="1" fill="#000" fill-opacity=".6"/><path d="M5 8.5A8 8 0 0 1 9 5" stroke="#fff" stroke-opacity=".5" stroke-width="1.4" stroke-linecap="round" fill="none"/></svg>`;
}
