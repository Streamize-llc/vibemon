import { bugPath, mark, word } from '../art'
export const logo = `<span class="logo">${mark()}${word}</span>`
export const apple =
  '<svg class="appleMark" viewBox="0 0 24 26" fill="currentColor" aria-hidden="true"><path d="M15 5c2-1 3-3 3-5-3 .3-5 2-5 5h2zM22 9c-2-3-5-3-7-2l-3 1-3-1C4 5 1 9 1 14c0 4 3 9 5 11 2 2 4-1 6-1s4 2 6 1c2-2 4-5 5-8-5-2-5-6-1-8z"/></svg>'
export const google =
  '<svg class="ic" viewBox="0 0 18 18" aria-hidden="true">' +
  '<path fill="#4285F4" d="M17.64 9.2c0-.74-.06-1.28-.19-1.84H9v3.34h4.96c-.1.83-.64 2.08-1.84 2.92l2.84 2.2c1.7-1.57 2.68-3.88 2.68-6.62z" /><path fill="#34A853" d="M9 18c2.43 0 4.47-.8 5.96-2.18l-2.84-2.2c-.76.53-1.78.9-3.12.9-2.38 0-4.4-1.57-5.12-3.74L.97 13.04C2.45 15.98 5.48 18 9 18z" /><path fill="#FBBC05" d="M3.88 10.78A5.54 5.54 0 0 1 3.58 9c0-.62.11-1.22.29-1.78L.96 4.96A9.008 9.008 0 0 0 0 9c0 1.45.35 2.82.96 4.04l2.92-2.26z" /><path fill="#EA4335" d="M9 3.48c1.69 0 2.83.73 3.48 1.34l2.54-2.48C13.46.89 11.43 0 9 0 5.48 0 2.44 2.02.96 4.96l2.91 2.26C4.6 5.05 6.62 3.48 9 3.48z" />' +
  '</svg>'
/* Buddy's valley. Build the ridges once. Motion is on composite layers, never a canvas redraw. */
export const palette = [
  [
    '#ffd446',
    '#ffe276',
    '#fff2ac',
    '#fff9d9',
    '#ffd15d',
    '#ffb43c',
    '#e98a28',
    '#af601d',
    '#743c25',
    '#ffdd54',
    '#fff8bb',
    '#ffd15b',
    '#ff9634',
  ],
  [
    '#ff9275',
    '#ffb575',
    '#ffe2a6',
    '#fff1c4',
    '#ffb261',
    '#f78354',
    '#d75043',
    '#963946',
    '#492545',
    '#ffb373',
    '#fff2bb',
    '#ffb85b',
    '#ff705d',
  ],
  [
    '#9acafa',
    '#b1dcff',
    '#fbead2',
    '#fffcec',
    '#dbcbfa',
    '#b7a3ec',
    '#8070c6',
    '#51469c',
    '#292657',
    '#cebdfb',
    '#fffcea',
    '#ffe166',
    '#ff947a',
  ],
]
const skyProps = [
  'h0',
  'h1',
  'h2',
  'iv',
  'far',
  'med',
  'near',
  'low',
  'tree',
  'water',
  'rip',
  'grass',
  'petal',
]
export const worldStyle = (i: number) => palette[i].map((v, k) => '--' + skyProps[k] + ':' + v).join(';')
export const sprite = (
  emote = '',
) => `<svg viewBox="0 0 23 21" aria-hidden="true" class="buddySprite ${emote}">
<path fill="#231d1b" d="${bugPath}"/>
<path fill="#49322c" d="M2 16h3v1h3v1H4v-1H2zm13 1h4v-1h2v1h-2v1h-4z"/>
<g class="blink" fill="#fffef6"><path d="M5.6 7.6h5.5V13H5.6zm7 0h5.5V13h-5.5z"/><path class="look" fill="#261d1b" d="M8.1 9.4h2.1v2.15H8.1zm7 0h2.1v2.15h-2.1z"/></g>
<path class="cheeks" fill="#ff9563" d="M3.8 13H6v1.25H3.8zm14.1 0h2.2v1.25h-2.2z"/>
</svg>`
const valley = (() => {
  let seed = 3127
  const rnd = () => (seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) / 4294967296
  const int = (n: number) => Math.floor(rnd() * n)
  const rect = (x: number, y: number, w: number, h: number) => `M${x} ${y}h${w}v${h}h-${w}z`
  const path = (d: string, c: string, o = 1) =>
    `<path d="${d}" fill="${c.startsWith('#') ? c : 'var(--' + c + ')'}" opacity="${o}"/>`
  function mountain(points: number[][], col: string, shade: string, scatter: number) {
    let ridge = 'M-16 177',
      light = '',
      flecks = ''
    for (let k = 0; k < points.length - 1; k++) {
      const [a, b] = points[k],
        [c, d] = points[k + 1]
      for (let x = a; x < c; x += 2) {
        let y = Math.round(b + ((d - b) * (x - a)) / (c - a) + int(scatter))
        ridge += 'V' + y + 'h2'
        if (d < b || rnd() < 0.25) light += rect(x, y, 2, int(4) + 1)
        if (int(6) === 0) flecks += rect(x, y + int(5) + 6, 2, 1)
      }
    }
    return path(ridge + 'V177Z', col) + path(light + flecks, shade, 0.6)
  }
  const pine = (x: number, y: number, h: number, c: string) => {
    const w = Math.ceil(h * 0.21)
    let tree = rect(x, y - h, Math.max(1, Math.floor(h / 12)), h)
    for (let a = 0; a < 3; a++) {
      let dy = y - h + Math.floor(a * h * 0.235),
        n = Math.round((0.53 + 0.24 * a) * w)
      for (let j = 1; j <= n; j++)
        tree += rect(x - j, dy + Math.round((j * (0.32 * h)) / n), j * 2 + 1, Math.ceil((0.33 * h) / n) + 1)
    }
    return path(tree, c)
  }
  function trees(list: number[][], col: string) {
    return list.map(([x, y, h]) => pine(x, y, h, col)).join('')
  }
  function skyCloud(x: number, y: number, s: number, flip: number) {
    const outline = 'M0 19h5v-2h7v-2h3v-5h4V8h6V5h3V2h4V0h8v2h4v3h3v4h5v2h3v4h6v2h6v2z'
    return `<g transform="translate(${x} ${y}) scale(${flip ? -s : s} ${s})">${path(outline, 'iv') + path('M15 12h6v-2h6V6h4V3h5V1h4v2h3v4h3v4h6v3h-7v-2h-5v-2H29v3H18v2h-3z', 'iv') + path('M0 19h67v-1H48v-2h-6v-2h-9v-2h-4v2h-4v2h-5v2H0zM5 21h21v1H5zM30 21h6v1h-6z', 'h2', 0.86)}</g>`
  }
  function disk(x: number, y: number, r: number, c: string, op = 1) {
    let d = ''
    for (let i = -r; i < r; i += 2) {
      let w = Math.round(Math.sqrt(Math.max(0, r * r - (i + 1) ** 2)))
      d += rect(x - w, y + i, 2 * w, 2)
    }
    return path(d, c, op)
  }
  const sun =
    disk(100, 92, 47, 'iv', 0.12) +
    disk(100, 92, 40, 'iv', 0.25) +
    disk(100, 92, 34, 'iv', 0.34) +
    disk(100, 92, 28, 'iv', 0.94)
  const far = mountain(
    [
      [-16, 83],
      [12, 78],
      [28, 90],
      [46, 80],
      [50, 80],
      [82, 105],
      [98, 114],
      [124, 109],
      [144, 90],
      [150, 92],
      [166, 78],
      [190, 98],
      [216, 82],
    ],
    'far',
    'h2',
    2,
  )
  const mid = mountain(
    [
      [-16, 95],
      [4, 81],
      [32, 108],
      [50, 97],
      [88, 121],
      [112, 117],
      [138, 102],
      [148, 105],
      [188, 87],
      [216, 98],
    ],
    'med',
    'far',
    2,
  )
  const next = mountain(
    [
      [-16, 104],
      [16, 100],
      [32, 109],
      [46, 107],
      [78, 119],
      [122, 123],
      [156, 112],
      [162, 108],
      [170, 109],
      [216, 86],
    ],
    'near',
    'med',
    2,
  )
  let forest = '',
    shine = '',
    specks = '',
    foam = ''
  for (let x = -4; x <= 207; x += 2) {
    const y =
      x < 80 ? Math.min(124, 102 + Math.round(x * 0.28)) : Math.min(124, 103 + Math.round((200 - x) * 0.32))
    if (Math.abs(x - 100) > 24 && int(3)) forest += pine(x, y, 3 + int(10), 'near')
    forest += path(rect(x, y, 2, 126 - y), 'near')
  }
  for (let i = 0; i < 66; i++) {
    const y = 122 + int(28),
      x = 95 + int(10) + Math.round((rnd() - 0.5) * (y - 114) * 1.25)
    shine += rect(x, y, 1 + int(7), 1)
  }
  for (let i = 0; i < 88; i++) foam += rect(10 + int(180), 122 + int(39), 1 + int(9), 1)
  const lake = path(rect(-12, 121, 224, 55), 'water') + path(foam, 'med', 0.53) + path(shine, 'rip', 0.96)
  const banks =
    path(
      'M0 107h8v2h9v2h6v1h5v2h8v1h13v3h12v1h7v2h12v2H0zM200 101h-8v5h-7v2h-11v4h-12v2h-4h-6v4h-8v2h-15v2h-9v1h80z',
      'low',
    ) + path('M0 108h29v11h11v4h12v1h6v1h14v1H0zM200 111h-30v9h-9v3h-12v1h-15v1h-6v1h72z', 'low', 0.66)
  const foreground =
    trees(
      [
        [-1, 147, 54],
        [12, 143, 32],
        [24, 144, 24],
        [30, 144, 17],
        [44, 143, 14],
        [169, 141, 18],
        [178, 140, 27],
        [188, 140, 49],
        [200, 140, 30],
        [156, 144, 11],
      ],
      'low',
    ) +
    trees(
      [
        [1, 153, 36],
        [14, 149, 22],
        [22, 153, 21],
        [34, 148, 14],
        [176, 152, 19],
        [197, 151, 44],
        [204, 149, 60],
      ],
      'tree',
    ) +
    mountain(
      [
        [-16, 121],
        [16, 133],
        [32, 136],
        [74, 148],
        [110, 150],
        [144, 143],
        [172, 133],
        [202, 127],
        [216, 124],
      ],
      'tree',
      'low',
      2,
    )
  for (let i = 0; i < 215; i++) {
    let x = int(200),
      y = 149 - Math.floor(Math.abs(x - 100) * 0.2) + int(10)
    specks += rect(x, y, 1 + int(2), 1)
  }
  const grass =
    path(specks, 'grass', 0.62) +
    [
      [10, 138],
      [27, 136],
      [42, 143],
      [69, 147],
      [146, 143],
      [170, 136],
      [186, 131],
      [192, 136],
    ]
      .map(
        ([x, y], i) =>
          path(rect(x, y, 1, 7) + rect(x - 1, y + 3, 1, 1) + rect(x + 1, y + 4, 1, 1), 'grass', 0.85) +
          path(rect(x - 1, y, 3, 1) + rect(x, y - 1, 1, 3), i % 3 ? 'iv' : 'petal'),
      )
      .join('')
  const svg = (name: string, body: string) =>
    `<svg class="horizon ${name}" viewBox="0 0 200 170" preserveAspectRatio="none" aria-hidden="true"><g shape-rendering="crispEdges">${body}</g></svg>`
  return (
    svg('sunrise', sun) +
    svg(
      'cloudway',
      skyCloud(-31, 54, 1.06, 0) +
        skyCloud(214, 43, 0.72, 1) +
        skyCloud(222, 77, 1.14, 1) +
        skyCloud(30, 46, 0.32, 0) +
        skyCloud(171, 71, 0.3, 1) +
        skyCloud(-4, 82, 0.89, 0),
    ) +
    svg('ridges', far + mid) +
    svg('pines', next + forest + lake + banks) +
    svg('wild', foreground + grass)
  )
})()
function beams() {
  return [
    [22, 29, 15],
    [74, 36, 17],
    [12, 47, 9],
    [83, 55, 10],
    [34, 42, 9],
    [68, 60, 13],
    [25, 63, 9],
    [67, 25, 9],
  ]
    .map(([x, y, z], i) => `<i class="ray" style="left:${x}%;top:${y}%;--i:${i};width:${z}px"></i>`)
    .join('')
}
export const checkpoint = `<svg class="flagpole" aria-hidden="true" viewBox="0 0 42 42" shape-rendering="crispEdges"><path d="M9 3h3v36H9z" fill="#3b2731"/><path fill="#ef462d" d="M12 5h13v2h10v15H23v-2H12z"/><path fill="#fffae9" d="M15 11h3v3h3v-3h3V8h3v5h-2v3h-3v2h-4v-2h-3Z"/></svg>`
const letter = `<svg class="envelope" aria-hidden="true" viewBox="0 0 36 26"><path d="M2 2h32v22H2z" stroke="#2c2347" stroke-width="3" fill="#fffef9"/><path d="m3 5 15 11L33 5" fill="#eee9ff" stroke="#302749" stroke-width="2.5"/><path fill="#ff6963" d="M14 10h3v2h2v-2h3v5h-2v2h-4v-2h-2z"/></svg>`
export function world(scene = 0, mini = false) {
  return `<div class="world${mini ? ' compactWorld' : ''}" data-scene="${scene}" style="${worldStyle(scene)}"><div class="daylight"></div><div class="backdropMove">${valley}</div>
 <div class="glints">${beams()}</div><div class="landmark">${checkpoint + letter}</div>
 <div class="jumper"><div class="hang"><div class="spring">${sprite('rosy')}</div></div></div>
 <div class="wake"><i></i><i></i><i></i></div>
 </div>`
}

/** Inline shapes with fixed colours, free of external CSS for the PNG renderer. */
export const printValley = (scene: number) =>
  valley
    .replace(/<\/?svg\b[^>]*>/g, '')
    .replace(/var\(--([a-z0-9]+)\)/g, (_, key) => palette[scene][skyProps.indexOf(key)])
