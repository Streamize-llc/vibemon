// The colours of a board. Each of the app's palettes has five grounds of one
// family, so whatever people put on a board sits together. The app's own
// drawings take these colours as they are. A page of a plugin is moved onto
// them inside its frame, by how light each of its colours is.
export const TONES = ['loud', 'main', 'soft', 'pale', 'deep'] as const
export type ToneName = (typeof TONES)[number]
/** Ground, ink, quieter ink, two strengths of accent, empty cells, a raised
 * panel, what needs attention, ink on the accent, and the white of an eye. */
export type Tone = { g: string; k: string; s: string; a: string; b: string; e: string; c: string; h: string; o: string; i: string }

type Seeds = {
  /** Grounds from the strongest to the calmest, then the dark one. */
  g: [loud: string, main: string, soft: string, pale: string, deep: string]
  /** Ink on the strongest ground, on the light ones, and on the dark one. */
  k: [loud: string, light: string, deep: string]
  /** The accent on each of those, and its lighter side. */
  a: [loud: string, light: string, deep: string]
  b: [loud: string, light: string, deep: string]
  c: [loud: string, light: string, deep: string]
  h: string
}
const seeds: Record<string, Seeds> = {
  butter: { g: ['#ffd84f', '#ffe899', '#f8edc9', '#f6f0df', '#2c261b'], k: ['#241f16', '#241f16', '#fff7dc'], a: ['#b97b00', '#dc9700', '#ffd84f'], b: ['#e3ab1c', '#f0c645', '#b98a1f'], c: ['#fff3c4', '#fffdf6', '#3d3527'], h: '#d2451f' },
  poppy: { g: ['#ff7f61', '#ffc3ad', '#ffddd0', '#fcebe3', '#33201c'], k: ['#27110e', '#301c19', '#fff0ea'], a: ['#8f230b', '#e14825', '#ff8f73'], b: ['#d4502f', '#f58f72', '#b9543c'], c: ['#ffd9cc', '#fff9f5', '#492f2a'], h: '#b3230a' },
  cobalt: { g: ['#244de5', '#c3d3ff', '#dfe8ff', '#edf2ff', '#131b34'], k: ['#ffffff', '#151e38', '#eef2ff'], a: ['#a9beff', '#335dff', '#a9beff'], b: ['#6f8ffb', '#86a3ff', '#5b74d6'], c: ['#1c3fc4', '#fbfcff', '#232e52'], h: '#e0502a' },
  grove: { g: ['#86cfa6', '#bfe4bf', '#dcefda', '#ebf5e7', '#10291f'], k: ['#0f2a1e', '#122e22', '#eefbe9'], a: ['#0f6243', '#228458', '#9be0b3'], b: ['#3d9a70', '#7cc39c', '#4c8a68'], c: ['#d9f3e0', '#f9fdf6', '#1d3b2e'], h: '#c8451f' },
  taffy: { g: ['#ff8fbc', '#ffc0da', '#fbdce9', '#fcecf3', '#3a1628'], k: ['#380f23', '#3a1426', '#fff0f6'], a: ['#a5164f', '#dc367a', '#ff9cc4'], b: ['#d14a83', '#f27fab', '#b2517f'], c: ['#ffdcea', '#fffafc', '#53263d'], h: '#c62a2a' },
  iris: { g: ['#b9a2fa', '#dacbff', '#ebe1ff', '#f4eeff', '#241938'], k: ['#22143c', '#281d3d', '#f5efff'], a: ['#5a24c4', '#8045e8', '#c4b0ff'], b: ['#8258e0', '#ad88f5', '#7a5fc0'], c: ['#e6dcff', '#fdfbff', '#372a52'], h: '#cf3f2b' },
  stone: { g: ['#c9cccf', '#dcdfe1', '#e8eaeb', '#f1f2f2', '#1b1d1f'], k: ['#17191b', '#191b1d', '#f3f4f5'], a: ['#2c3136', '#4d545b', '#d9dde1'], b: ['#6a7178', '#949ba2', '#7d848b'], c: ['#eceeef', '#fdfdfd', '#2f3235'], h: '#c4431f' },
  volt: { g: ['#c5f051', '#3a492c', '#2b362c', '#232b26', '#0d110e'], k: ['#171d0d', '#f0f4ee', '#f0f4ee'], a: ['#4a7200', '#c7f359', '#c7f359'], b: ['#7ba31d', '#89a83e', '#6f8a35'], c: ['#e6fbb0', '#55684a', '#1e2620'], h: '#ff8a66' },
  lagoon: { g: ['#63e8d0', '#1c4a55', '#193650', '#152a44', '#081120'], k: ['#062a2c', '#edf5ff', '#edf5ff'], a: ['#04665f', '#6bf2da', '#6bf2da'], b: ['#159a8c', '#3fa79c', '#2f7f7c'], c: ['#c5fbf1', '#326274', '#152238'], h: '#ff9180' },
}

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
const hex = (c: number[]) => '#' + c.map((x) => Math.round(x).toString(16).padStart(2, '0')).join('')
const mix = (a: string, b: string, part: number) => {
  const to = rgb(b)
  return hex(rgb(a).map((x, i) => x + (to[i] - x) * part))
}
const light = (c: string) => {
  const [r, g, b] = rgb(c).map((x) => ((x /= 255) <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
/** How far apart two colours are, as the accessibility rules count it. */
export const apart = (a: string, b: string) => {
  const [x, y] = [light(a), light(b)].sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}
/** As quiet as ink may get and still be read on every one of these. */
const quieter = (ink: string, grounds: string[]) => {
  for (let part = 0.45; part > 0; part -= 0.03) {
    const c = mix(ink, grounds[0], part)
    if (grounds.every((g) => apart(c, g) >= 4.9)) return c
  }
  return ink
}
/** The colour of what waits, moved towards the ink until it can be read. */
const hot = (c: string, ink: string, ground: string) => {
  for (let part = 0; part < 1; part += 0.04) {
    const to = mix(c, ink, part)
    if (apart(to, ground) >= 4.5) return to
  }
  return ink
}
function tone(s: Seeds, name: ToneName): Tone {
  const n = TONES.indexOf(name)
  const part = name === 'loud' ? 0 : name === 'deep' ? 2 : 1
  const [g, k, a, b, c] = [s.g[n], s.k[part], s.a[part], s.b[part], s.c[part]]
  return {
    g,
    k,
    s: quieter(k, [g, c]),
    a,
    b,
    e: name === 'soft' || name === 'pale' ? mix(s.g[1], k, 0.09) : mix(g, a, name === 'deep' ? 0.2 : 0.3),
    c,
    h: hot(light(k) > light(g) ? '#ff8a5c' : light(s.h) > 0.3 ? '#c8321a' : s.h, k, g),
    o: apart(k, a) > apart(g, a) ? k : g,
    i: light(k) > light(g) ? g : c,
  }
}
const families = new Map<string, Record<ToneName, Tone>>()
export function family(palette: string): Record<ToneName, Tone> {
  const key = seeds[palette] ? palette : 'butter'
  let all = families.get(key)
  if (!all) {
    all = Object.fromEntries(TONES.map((t) => [t, tone(seeds[key], t)])) as Record<ToneName, Tone>
    families.set(key, all)
  }
  return all
}
/** The family as rules for the drawings, to stand next to the palette's own. */
export const toneVars = (palette: string) =>
  TONES.flatMap((t) => Object.entries(family(palette)[t]).map(([k, v]) => `--${t}-${k}:${v}`)).join(';')

/** The ground a plugin takes first. Dark ones stay dark, and the one that
 * waits for the person is the strongest on the board. */
const HOME: Record<string, ToneName> = {
  wait: 'loud', tell: 'loud', hours: 'soft', limit: 'deep', post: 'pale', chat: 'soft', launch: 'main', undone: 'pale',
  agree: 'main', loop: 'soft', type: 'main', weekly: 'soft', fails: 'pale', night: 'deep', overlap: 'soft', twait: 'loud', tnow: 'soft',
  run: 'main', pet: 'main', receipt: 'pale', cal: 'soft', neonclock: 'deep', news: 'pale', king: 'main', away: 'deep', grow: 'soft',
  office: 'soft', subway: 'loud', school: 'pale', sheet: 'main', gameboy: 'pale', nerf: 'deep', building: 'deep', now: 'pale',
  near: 'soft', rule: 'main', left: 'soft', stand: 'pale', bill: 'pale', cockpit: 'soft', first10: 'loud', worth: 'pale', wrap: 'loud', diary: 'main',
}
const NEXT: Record<ToneName, ToneName[]> = {
  loud: ['loud', 'main', 'soft', 'pale'],
  main: ['main', 'soft', 'pale', 'loud'],
  soft: ['soft', 'main', 'pale', 'loud'],
  pale: ['pale', 'soft', 'main', 'loud'],
  deep: ['deep', 'main', 'soft', 'pale'],
}
/** Pages the person made, spread over the three calm grounds. */
const spread = (id: string) => (['main', 'soft', 'pale'] as const)[[...id].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % 3]
export const homeOf = (id: string, base = '', dark = false): ToneName => (dark ? 'deep' : (HOME[id] ?? HOME[base] ?? spread(id)))
/** One ground for each box, so that no two that share a seam have the same.
 * `near` lists for each box the ones before it that it touches. */
export function assign(homes: (ToneName | '')[], near: number[][]): (ToneName | '')[] {
  const out: (ToneName | '')[] = []
  homes.forEach((home, i) => {
    if (!home) return void out.push('')
    const used = near[i].map((j) => out[j])
    out.push(NEXT[home].find((t) => !used.includes(t)) ?? home)
  })
  return out
}
