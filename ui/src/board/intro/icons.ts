// The icons of the three invented products, carved and not painted. Two wide
// and two high. The phone app shows the same three (`first/icons.js` there).
import * as T from 'three'
import { clay, poly, round, slab, solid } from './kit'

const gloss = (color: string, more: Record<string, string | number | boolean> = {}) =>
  new T.MeshPhysicalMaterial({ color, roughness: 0.42, clearcoat: 0.55, clearcoatRoughness: 0.32, envMapIntensity: 0.7, ...more })
const white = (color = '#ffffff') => gloss(color, { emissive: color, emissiveIntensity: 0.26 })
/** The outline of an app icon: its corners run on without a seam. */
const squircle = (r: number, n = 4.6, points = 120) =>
  Array.from({ length: points }, (_, i) => {
    const a = (i / points) * Math.PI * 2
    const [c, s] = [Math.cos(a), Math.sin(a)]
    return new T.Vector2(Math.sign(c) * Math.abs(c) ** (2 / n) * r, Math.sign(s) * Math.abs(s) ** (2 / n) * r)
  })
/** Lays a flat part on what is below it. */
function put(g: T.Group, shape: T.Shape, deep: number, edge: number, m: T.Material, z: number, x = 0, y = 0) {
  g.add(solid(slab(shape, deep, edge, 5), m, x, y, z + deep / 2))
}
function ball(g: T.Group, r: number, m: T.Material, x: number, y: number, z: number, wide = 1, high = 1, deep = 1) {
  const o = solid(new T.SphereGeometry(r, 40, 28), m, x, y, z)
  o.scale.set(wide, high, deep)
  g.add(o)
  return o
}

/** The body: darker towards the bottom. */
const FRONT = 0.26
function base(top: string, low: string) {
  const g = new T.Group()
  const body = slab(new T.Shape(squircle(1)), FRONT * 2, 0.1, 7)
  const p = body.attributes.position
  const [a, b, c] = [new T.Color(top), new T.Color(low), new T.Color()]
  const colors = new Float32Array(p.count * 3)
  for (let i = 0; i < p.count; i++) {
    c.copy(b).lerp(a, Math.min(1, Math.max(0, p.getY(i) / 2 + 0.5)))
    colors.set([c.r, c.g, c.b], i * 3)
  }
  body.setAttribute('color', new T.BufferAttribute(colors, 3))
  g.add(solid(body, gloss('#fff', { vertexColors: true })))
  return g
}

/** A video editor: a clapperboard with a play button. */
function film() {
  const g = base('#5a8dff', '#1f4fe0')
  const wide = 1.16
  const bar = (lean: number) => {
    const b = new T.Group()
    put(b, round(wide, 0.23, 0.06), 0.2, 0.05, gloss('#1b2547'), 0)
    for (let i = 0; i < 4; i++) {
      const x = -wide / 2 + (wide / 4) * (i + 0.3)
      const t = 0.07 * lean
      put(b, poly([[x - t, -0.072], [x - t + 0.13, -0.072], [x + t + 0.13, 0.072], [x + t, 0.072]], 0.012), 0.04, 0.012, white(), 0.19)
    }
    return b
  }
  const slate = new T.Group()
  const arm = new T.Group()
  const [low, top] = [bar(-1), bar(1)]
  put(slate, round(wide, 0.74, 0.12), 0.2, 0.06, white(), 0, 0, -0.27)
  const play = gloss('#ffb81c', { emissive: '#ff9d00', emissiveIntensity: 0.2 })
  put(slate, poly([[-0.17, 0.23], [0.25, 0], [-0.17, -0.23]], 0.07), 0.1, 0.04, play, 0.17, 0, -0.29)
  low.position.y = 0.14
  top.position.set(wide / 2, 0.115, 0)
  arm.position.set(-wide / 2, 0.255, 0)
  arm.rotation.z = 0.26
  arm.add(top)
  slate.add(low, arm)
  slate.position.set(0, -0.06, FRONT - 0.03)
  g.add(slate)
  return g
}
/** A running game: a ball on a hill. */
function run() {
  const g = base('#35d3b4', '#0b8f83')
  const hill = (x: number) => -0.44 + Math.sin(x * 1.9 + 0.5) * 0.13
  // What of the icon lies under the hill, then back along the top of the hill.
  const under = squircle(0.9)
    .filter((q) => q.y < hill(q.x) - 0.02)
    .sort((p, q) => p.x - q.x)
  const crest: T.Vector2[] = []
  for (let x = under[under.length - 1].x; x >= under[0].x; x -= 0.06) crest.push(new T.Vector2(x, hill(x)))
  put(g, new T.Shape([...under, ...crest]), 0.16, 0.045, gloss('#ffd23f'), FRONT - 0.03)
  for (const [x, y, w] of [[-0.6, 0.38, 0.34], [-0.66, 0.1, 0.24], [-0.56, -0.16, 0.2]])
    put(g, round(w, 0.095, 0.047), 0.1, 0.045, white(), FRONT - 0.02, x + (0.34 - w) / 2, y)
  const ink = gloss('#3a2320')
  ball(g, 0.15, ink, -0.13, -0.36, FRONT + 0.3, 1.35, 0.78).rotation.z = -0.5
  ball(g, 0.15, ink, 0.42, -0.34, FRONT + 0.3, 1.35, 0.78).rotation.z = 0.25
  ball(g, 0.47, gloss('#ff4f3d', { clearcoat: 1, clearcoatRoughness: 0.15 }), 0.14, 0.1, FRONT + 0.27)
  for (const [x, back] of [[0.17, 0], [0.43, 0.07]]) {
    ball(g, 0.125, white(), x, 0.2, FRONT + 0.67 - back, 0.86, 1.12, 0.5)
    ball(g, 0.062, ink, x + 0.045, 0.19, FRONT + 0.735 - back, 0.9, 1.15, 0.5)
  }
  return g
}
/** Notes: a folded page and a pencil. */
function notes() {
  const g = base('#ffa45e', '#f0532d')
  const page = new T.Group()
  const [w, h, fold] = [0.5, 0.64, 0.3]
  put(page, poly([[-w, h], [w - fold, h], [w, h - fold], [w, -h], [-w, -h]], 0.1), 0.14, 0.045, white('#fff8ea'), 0)
  put(page, poly([[w - fold, h - 0.01], [w - 0.01, h - fold], [w - fold, h - fold]], 0.05), 0.07, 0.025, gloss('#ffcfa6'), 0.12)
  const rows: [number, number, string][] = [[0.27, 0.42, '#f0673c'], [0.02, 0.68, '#f3c3a5'], [-0.2, 0.68, '#f3c3a5'], [-0.42, 0.36, '#f3c3a5']]
  for (const [y, long, color] of rows) put(page, round(long, 0.095, 0.047), 0.05, 0.02, clay(color), 0.12, -0.36 + long / 2, y)
  page.position.set(-0.08, 0.03, FRONT - 0.03)
  page.rotation.z = 0.1
  const pen = new T.Group()
  /** One piece of the pencil: `a` wide at the top, `b` at the bottom. */
  const part = (a: number, top: number, b: number, low: number, color: string, r: number, deep = 0.2, edge = 0.06) =>
    put(pen, poly([[-a, top], [a, top], [b, low], [-b, low]], r), deep, edge, gloss(color), (0.2 - deep) / 2)
  part(0.12, 0.42, 0.12, -0.3, '#2f6bf0', 0.02)
  part(0.12, 0.66, 0.12, 0.5, '#ff8f9c', 0.08)
  part(0.12, 0.52, 0.12, 0.4, '#f2f4f8', 0.01)
  part(0.12, -0.28, 0.03, -0.56, '#ffe0b0', 0.02, 0.18, 0.02)
  part(0.05, -0.5, 0.012, -0.64, '#2a2320', 0.01, 0.1, 0.01)
  pen.position.set(0.42, -0.2, FRONT + 0.17)
  pen.rotation.z = -0.62
  g.add(page, pen)
  return g
}
/** In the order of the products in `art.ts`. */
export const icons = [film, run, notes]
