// What the opening scene is built from: time, sound, soft solids, the mascot
// and the phone. Everything is made in code; there is no model or sound file.
import * as T from 'three'
import { C, PAPER, clamp, damp, ease, feed, mix, type Ease, type Pen } from './art'

/** Whether the person asked for less movement. Set when the scene opens. */
export let calm = false
export const setCalm = (on: boolean) => void (calm = on)
const any = Math.random

// ---- time --------------------------------------------------------------------

type Numbers = Record<string, number>
type Tween = {
  on: Numbers
  goal: Numbers
  from: Numbers | null
  span: number
  wait: number
  t: number
  ease: Ease
  done: () => void
  over: boolean
}
/** Movements and pauses, told by the frames. Once stopped, whatever waits for
 * one of them waits for ever, so a scene that was left does nothing more. */
export class Time {
  alive = true
  private list: Tween[] = []
  to(on: object, goal: Numbers, span = 0.6, how: Ease = ease.out, wait = 0) {
    return new Promise<void>((done) =>
      this.list.push({ on: on as Numbers, goal, from: null, span: calm ? 0.001 : span, wait: calm ? 0 : wait, t: 0, ease: how, done, over: false }),
    )
  }
  /** Lasts as long with less movement: it is time to read. */
  wait(seconds: number) {
    return new Promise<void>((done) =>
      this.list.push({ on: { v: 0 }, goal: { v: 1 }, from: null, span: seconds, wait: 0, t: 0, ease: ease.line, done, over: false }),
    )
  }
  run(dt: number) {
    for (const a of this.list) {
      if (a.over) continue
      if (a.wait > 0) {
        a.wait -= dt
        continue
      }
      if (!a.from) {
        a.from = {}
        for (const k in a.goal) a.from[k] = a.on[k]
        // The latest wish for a value wins.
        for (const b of this.list) if (b !== a && b.on === a.on && b.from) for (const k in a.goal) delete b.from[k]
      }
      a.t += dt
      const t = clamp(a.t / a.span)
      for (const k in a.from) a.on[k] = mix(a.from[k], a.goal[k], a.ease(t))
      if (t >= 1) {
        a.over = true
        a.done()
      }
    }
    this.list = this.list.filter((a) => !a.over)
  }
  stop() {
    this.alive = false
    this.list = []
  }
}

// ---- sound: off until the person turns it on -------------------------------------

let air: AudioContext | null = null
let loud = false
const swell = (g: GainNode, t: number, loudness: number, span: number) => {
  g.gain.setValueAtTime(0.0001, t)
  g.gain.exponentialRampToValueAtTime(loudness, t + 0.008)
  g.gain.exponentialRampToValueAtTime(0.0001, t + span)
}
function note(pitch: number, span: number, wave: OscillatorType, loudness: number, slide = 1, later = 0) {
  if (!loud || !air) return
  const t = air.currentTime + later
  const [o, g] = [air.createOscillator(), air.createGain()]
  o.type = wave
  o.frequency.setValueAtTime(pitch, t)
  o.frequency.exponentialRampToValueAtTime(Math.max(20, pitch * slide), t + span)
  swell(g, t, loudness, span)
  o.connect(g).connect(air.destination)
  o.start(t)
  o.stop(t + span + 0.02)
}
function rustle(span: number, pitch: number, loudness: number, slide: number) {
  if (!loud || !air) return
  const t = air.currentTime
  const [n, q, g] = [air.createBufferSource(), air.createBiquadFilter(), air.createGain()]
  const buffer = air.createBuffer(1, Math.ceil(air.sampleRate * span), air.sampleRate)
  const x = buffer.getChannelData(0)
  for (let i = 0; i < x.length; i++) x[i] = (any() * 2 - 1) * (1 - i / x.length)
  q.type = 'bandpass'
  q.Q.value = 0.8
  q.frequency.setValueAtTime(pitch, t)
  q.frequency.exponentialRampToValueAtTime(Math.max(40, pitch * slide), t + span)
  g.gain.value = loudness
  n.buffer = buffer
  n.connect(q).connect(g).connect(air.destination)
  n.start()
}
export const sound = {
  get on() {
    return loud
  },
  set(on: boolean) {
    loud = on
    if (!on) return void air?.suspend()
    air ??= new AudioContext()
    void air.resume()
  },
  end() {
    loud = false
    void air?.close()
    air = null
  },
  pop: (n = 0) => note(360 + n * 90, 0.12, 'sine', 0.16, 1.9),
  chomp() {
    rustle(0.09, 700, 0.35, 0.4)
    note(150, 0.1, 'triangle', 0.2, 0.5)
  },
  whoosh: () => rustle(0.42, 500, 0.22, 5),
  thud() {
    note(120, 0.22, 'sine', 0.4, 0.4)
    rustle(0.1, 300, 0.3, 0.5)
  },
  yes: () => [523, 659, 784, 1047].forEach((f, i) => note(f, 0.34, 'triangle', 0.1, 1, i * 0.075)),
}

// ---- solids -------------------------------------------------------------------

const QUARTER = Math.PI / 2
export const round = (w: number, h: number, r: number) => {
  const [x, y] = [-w / 2, -h / 2]
  return new T.Shape()
    .moveTo(x + r, y)
    .lineTo(x + w - r, y)
    .absarc(x + w - r, y + r, r, -QUARTER, 0)
    .lineTo(x + w, y + h - r)
    .absarc(x + w - r, y + h - r, r, 0, QUARTER)
    .lineTo(x + r, y + h)
    .absarc(x + r, y + h - r, r, QUARTER, Math.PI)
    .lineTo(x, y + r)
    .absarc(x + r, y + r, r, Math.PI, 3 * QUARTER)
}
export type Dot = [number, number]
/** An outline with its corners rounded off. */
export function poly(points: Dot[], r: number) {
  const s = new T.Shape()
  const v = points.map(([x, y]) => new T.Vector2(x, y))
  v.forEach((q, i) => {
    const toward = (o: T.Vector2) => q.clone().add(o.clone().sub(q).setLength(Math.min(r, o.distanceTo(q) / 2.1)))
    const [a, b] = [toward(v[(i + v.length - 1) % v.length]), toward(v[(i + 1) % v.length])]
    if (i) s.lineTo(a.x, a.y)
    else s.moveTo(a.x, a.y)
    s.quadraticCurveTo(q.x, q.y, b.x, b.y)
  })
  return s
}
/** Shades rounded edges smoothly and keeps the real corners sharp. */
function soften(g: T.BufferGeometry, sharp = 0.62) {
  const q = g.index ? g.toNonIndexed() : g
  const p = q.attributes.position
  const faces: [T.Vector3, number][] = []
  const [a, b, c] = [new T.Vector3(), new T.Vector3(), new T.Vector3()]
  for (let i = 0; i < p.count; i += 3) {
    a.fromBufferAttribute(p, i)
    b.fromBufferAttribute(p, i + 1).sub(a)
    c.fromBufferAttribute(p, i + 2).sub(a)
    const n = b.clone().cross(c)
    const size = n.length()
    faces.push([n.divideScalar(size || 1), size])
  }
  const place = (i: number) => [p.getX(i), p.getY(i), p.getZ(i)].map((v) => Math.round(v * 2000)).join()
  const near = new Map<string, number[]>()
  for (let i = 0; i < p.count; i++) near.set(place(i), [...(near.get(place(i)) ?? []), i])
  const out = new Float32Array(p.count * 3)
  for (let i = 0; i < p.count; i++) {
    const mine = faces[Math.floor(i / 3)][0]
    a.set(0, 0, 0)
    for (const j of near.get(place(i)) ?? []) {
      const [n, size] = faces[Math.floor(j / 3)]
      if (n.dot(mine) > sharp) a.addScaledVector(n, size)
    }
    a.normalize()
    out.set([a.x, a.y, a.z], i * 3)
  }
  return q.setAttribute('normal', new T.BufferAttribute(out, 3))
}
export const slab = (shape: T.Shape, deep: number, edge = 0.05, steps = 4) =>
  soften(
    new T.ExtrudeGeometry(shape, {
      depth: Math.max(0.001, deep - 2 * edge),
      bevelThickness: edge,
      bevelSize: edge,
      bevelOffset: -edge,
      bevelSegments: steps,
      curveSegments: 10,
    }).translate(0, 0, -(deep - 2 * edge) / 2),
  )
const brick = (w: number, h: number, d: number, r: number) =>
  slab(round(w, h, Math.min(r, w / 2.01, h / 2.01)), d, Math.min(r, d / 2.2, w / 2.2, h / 2.2))
export const clay = (color: string, more: Record<string, number | string> = {}) =>
  new T.MeshStandardMaterial({ color, roughness: 0.55, metalness: 0, ...more })
export function solid(g: T.BufferGeometry, m: T.Material, x = 0, y = 0, z = 0) {
  const o = new T.Mesh(g, m)
  o.position.set(x, y, z)
  o.castShadow = o.receiveShadow = true
  return o
}
/** A canvas that is also a texture. */
export function sheet(w: number, h: number) {
  const canvas = document.createElement('canvas')
  canvas.width = w
  canvas.height = h
  const map = new T.CanvasTexture(canvas)
  map.colorSpace = T.SRGBColorSpace
  map.anisotropy = 8
  return { canvas, map, pen: canvas.getContext('2d') as Pen }
}
export type Panel = T.Group & ReturnType<typeof sheet>
/** A thin board with a picture on its front: a card, a tile, a screen. */
export function panel(w: number, h: number, r: number, wide: number, high: number, deep = 0.08, edge = PAPER): Panel {
  const g = new T.Group()
  const s = sheet(wide, high)
  const front = new T.ShapeGeometry(round(w - 0.02, h - 0.02, r), 10)
  const { position: p, uv } = front.attributes
  for (let i = 0; i < p.count; i++) uv.setXY(i, p.getX(i) / w + 0.5, p.getY(i) / h + 0.5)
  const face = new T.Mesh(front, new T.MeshBasicMaterial({ map: s.map, toneMapped: false }))
  face.position.z = deep / 2 + 0.004
  g.add(solid(slab(round(w, h, r), deep, deep * 0.4), clay(edge)), face)
  return Object.assign(g, s)
}
/** A round stand with a soft rim. */
export function drum(r: number, h: number, color: string) {
  const b = Math.min(0.16, h / 3)
  const rim = Array.from({ length: 6 }, (_, i) => ((i + 1) / 6) * QUARTER)
  const line = [[0, 0], [r, 0], [r, h - b], ...rim.map((a) => [r - b + Math.cos(a) * b, h - b + Math.sin(a) * b]), [0, h]]
  return solid(new T.LatheGeometry(line.map(([x, y]) => new T.Vector2(x, y)), 72), clay(color, { roughness: 0.6 }))
}
/** A backdrop that is brighter where the mascot stands. */
export function backdrop(inner: string, outer: string) {
  const { pen, map } = sheet(64, 64)
  const g = pen.createRadialGradient(32, 40, 4, 32, 40, 50)
  g.addColorStop(0, inner)
  g.addColorStop(1, outer)
  pen.fillStyle = g
  pen.fillRect(0, 0, 64, 64)
  return map
}

// ---- light --------------------------------------------------------------------

/** What shines back from glossy things: a few lamps in a warm room. */
export function room(gl: T.WebGLRenderer) {
  const maker = new T.PMREMGenerator(gl)
  const s = new T.Scene()
  s.background = new T.Color('#8d8576')
  const lamp = (color: string, k: number, w: number, h: number, x: number, y: number, z: number) => {
    const m = new T.MeshBasicMaterial({ color: new T.Color(color).multiplyScalar(k), side: T.DoubleSide })
    const o = new T.Mesh(new T.PlaneGeometry(w, h), m)
    o.position.set(x, y, z)
    o.lookAt(0, 0, 0)
    s.add(o)
  }
  lamp('#fff', 9, 7, 4, -5, 7, 5)
  lamp('#fff4d8', 5, 3, 8, 8, 2, 3)
  lamp('#fff', 3, 9, 2, 0, 3, -8)
  lamp('#ffe7a0', 0.7, 20, 20, 0, -8, 0)
  lamp('#fff', 6, 9, 0.7, 0, 5.5, 6)
  const light = maker.fromScene(s, 0.03)
  maker.dispose()
  return light
}
export function daylight(scene: T.Scene) {
  const sun = new T.DirectionalLight('#fff6e2', 2.2)
  sun.position.set(-5, 12, 9)
  sun.castShadow = true
  Object.assign(sun.shadow.camera, { left: -11, right: 11, top: 11, bottom: -11, near: 0.5, far: 50 })
  sun.shadow.mapSize.set(2048, 2048)
  Object.assign(sun.shadow, { radius: 9, blurSamples: 20, bias: -0.0006, normalBias: 0.02 })
  scene.add(sun, sun.target, new T.HemisphereLight('#fff', '#e0b95a', 0.9))
}

// ---- the mascot -------------------------------------------------------------------

/** The mark of the app, from its own 23 by 20 grid, with a mouth that opens. */
export class Bug extends T.Group {
  /** How far the mouth should open, and how far it is. */
  open = 0
  mouth = 0
  look = { x: 0, y: 0 }
  happy = false
  chewing = false
  fly: (() => void) | null = null
  private body = new T.Group()
  private hinge = new T.Group()
  private ears: T.Group[]
  private eyes: { at: T.Group; ball: T.Group; joy: T.Group; pupil: T.Mesh }[]
  private squash = 0
  private speed = 0
  private blink = 2
  private shut = 0
  constructor(private u: number) {
    super()
    const skin = new T.MeshPhysicalMaterial({
      color: '#2a2725',
      roughness: 0.5,
      clearcoat: 1,
      clearcoatRoughness: 0.22,
      envMapIntensity: 1.5,
    })
    /** A flat outline of the grid as a solid with every corner rounded. */
    const cut = (outline: Dot[], deep: number) => {
      const points = outline.map(([x, y]): Dot => [(x - 11.5) * u, (20 - y) * u])
      return solid(slab(poly(points, 0.42 * u), deep * u, 0.42 * u, 5), skin)
    }
    const block = (w: number, h: number, d: number, r: number, m: T.Material, x = 0, y = 0, z = 0) => {
      const o = solid(brick(w * u, h * u, d * u, r * u), m, x * u, y * u, z * u)
      o.castShadow = false
      return o
    }
    const head = new T.Group()
    const jaw = new T.Group()
    head.add(
      cut([[0, 9], [2, 9], [2, 7], [4, 7], [4, 5], [7, 5], [7, 4], [17, 4], [17, 5], [19, 5], [19, 7], [21, 7], [21, 9], [23, 9], [23, 14], [0, 14]], 7),
      cut([[2, 7.5], [4, 7.5], [4, 5.5], [19, 5.5], [19, 7.5], [21, 7.5], [21, 14], [2, 14]], 9),
      cut([[4, 6], [19, 6], [19, 14], [4, 14]], 10.4),
    )
    jaw.add(
      cut([[0, 14], [23, 14], [23, 16], [21, 16], [21, 18], [2, 18], [2, 16], [0, 16]], 7),
      cut([[2, 14], [21, 14], [21, 18], [2, 18]], 9),
      cut([[4, 14], [19, 14], [19, 17.5], [4, 17.5]], 10.4),
      ...[4, 15].map((x) => cut([[x, 17], [x + 4, 17], [x + 4, 20], [x, 20]], 6)),
    )
    const gum = clay('#a8341f', { roughness: 0.5 })
    jaw.add(block(17.6, 0.3, 8.6, 0.1, gum, 0, 5.94), block(9, 0.9, 6.4, 0.4, clay(C.coral, { roughness: 0.4 }), 0, 5.9, 0.9))
    head.add(block(17.6, 0.3, 8.6, 0.1, gum, 0, 6.06))
    const ear = (outline: Dot[], root: number) => {
      const g = new T.Group()
      const o = cut(outline, 2.6)
      const x = (root - 11.5) * u
      g.position.set(x, 15 * u, 0)
      o.position.set(-x, -15 * u, 0)
      g.add(o)
      head.add(g)
      return g
    }
    this.ears = [
      ear([[5, 0], [7, 0], [7, 1], [9, 1], [9, 5], [7, 5], [7, 3], [5, 3]], 8),
      ear([[16, 0], [19, 0], [19, 3], [17, 3], [17, 5], [14, 5], [14, 2], [16, 2]], 15.5),
    ]
    this.eyes = [8.5, 15.5].map((x) => {
      const [at, ball, joy] = [new T.Group(), new T.Group(), new T.Group()]
      const white = clay('#fffef5', { roughness: 0.3, emissive: '#fffef5', emissiveIntensity: 0.12 })
      const pupil = block(2, 2, 0.8, 0.2, clay('#1b1814', { roughness: 0.2 }), 0, 0, 0.55)
      ball.add(block(5, 5, 1, 0.25, white), pupil)
      joy.add(block(3.06, 1.02, 0.9, 0.15, white, 0, 1.5), ...[-2, 2].map((a) => block(1.02, 2.04, 0.9, 0.15, white, a)))
      at.position.set((x - 11.5) * u, 9.5 * u, 5.3 * u)
      at.add(ball, joy)
      head.add(at)
      return { at, ball, joy, pupil }
    })
    this.hinge.position.set(0, 6 * u, -4.6 * u)
    head.position.set(0, -6 * u, 4.6 * u)
    this.hinge.add(head)
    this.body.add(jaw, this.hinge)
    this.add(this.body)
  }
  /** A push: down when negative, up when positive. */
  poke(k: number) {
    this.speed += k
  }
  tick(dt: number, t: number) {
    this.speed += (-this.squash * 190 - this.speed * 13) * dt
    this.squash = clamp(this.squash + this.speed * dt, -0.45, 0.5)
    const breath = calm ? 0 : Math.sin(t * 2.3) * 0.012
    const thin = 1 - this.squash * 0.55
    this.body.scale.set(thin, 1 + this.squash + breath, thin)
    this.mouth = damp(this.mouth, this.open, 15, dt)
    const bite = this.chewing ? (0.5 + 0.5 * Math.sin(t * (calm ? 5 : 19))) * 0.2 : 0
    this.hinge.rotation.x = -(this.mouth * 0.95 + bite)
    this.ears.forEach((ear, i) => {
      ear.rotation.z = (calm ? 0 : Math.sin(t * 2.1 + i * 1.7) * 0.05) - this.speed * (i ? -0.02 : 0.02)
      ear.rotation.x = -this.speed * 0.03
    })
    this.blink -= dt
    if (this.blink < 0) {
      this.shut = 1
      this.blink = 2 + any() * 3.4
    }
    this.shut = Math.max(0, this.shut - dt * 7)
    for (const e of this.eyes) {
      e.ball.visible = !this.happy
      e.joy.visible = this.happy
      e.ball.scale.y = Math.max(0.12, 1 - Math.sin(this.shut * Math.PI))
      e.pupil.position.x = damp(e.pupil.position.x, this.look.x * 1.15 * this.u, 12, dt)
      e.pupil.position.y = damp(e.pupil.position.y, this.look.y * 1.15 * this.u, 12, dt)
    }
  }
}

// ---- crumbs ------------------------------------------------------------------------

type At = { x: number; y: number; z: number }
const crumb = () => ({ life: 0, x: 0, y: 0, z: 0, vx: 0, vy: 0, vz: 0, turn: 0, spin: 0, size: 1 })
export class Crumbs {
  private list: ReturnType<typeof crumb>[]
  private all: T.InstancedMesh
  private next = 0
  private one = new T.Object3D()
  constructor(scene: T.Scene, n: number, private size: number) {
    this.list = Array.from({ length: n }, crumb)
    this.all = new T.InstancedMesh(brick(size, size, size, size * 0.2), clay('#fff', { roughness: 0.5 }), n)
    this.all.castShadow = true
    this.all.frustumCulled = false
    for (let i = 0; i < n; i++) this.all.setColorAt(i, new T.Color('#fff'))
    scene.add(this.all)
    this.run(0)
  }
  burst(at: At, colors: string[], n: number, speed = 5, up = 5, life = 1.7) {
    if (calm) return
    for (let k = 0; k < n; k++) {
      const i = this.next++ % this.list.length
      const [way, v] = [any() * 2 * Math.PI, speed * (0.3 + any() * 0.7)]
      Object.assign(this.list[i], {
        life: life * (0.6 + any() * 0.5),
        x: at.x,
        y: at.y,
        z: at.z,
        vx: Math.cos(way) * v,
        vz: Math.sin(way) * v,
        vy: up * (0.4 + any() * 0.8),
        turn: any() * 6,
        spin: (any() - 0.5) * 16,
        size: 0.5 + any() * 0.8,
      })
      this.all.setColorAt(i, new T.Color(colors[k % colors.length]))
    }
    if (this.all.instanceColor) this.all.instanceColor.needsUpdate = true
  }
  run(dt: number) {
    const floor = this.size / 2
    this.list.forEach((p, i) => {
      if (p.life > 0) {
        p.life -= dt
        p.vy -= 15 * dt
        p.x += p.vx * dt
        p.y += p.vy * dt
        p.z += p.vz * dt
        p.turn += p.spin * dt
        if (p.y < floor && p.vy < 0) {
          p.y = floor
          p.vy *= -0.42
          p.vx *= 0.6
          p.vz *= 0.6
          p.spin *= 0.5
        }
      }
      this.one.position.set(p.x, p.life > 0 ? p.y : -99, p.z)
      this.one.rotation.set(p.turn, p.turn * 0.7, 0)
      this.one.scale.setScalar(Math.max(0.001, p.size * clamp(p.life * 3)))
      this.one.updateMatrix()
      this.all.setMatrixAt(i, this.one.matrix)
    })
    this.all.instanceMatrix.needsUpdate = true
  }
}

// ---- the phone ----------------------------------------------------------------------

export class Phone extends T.Group {
  post: { text: string; picture: HTMLCanvasElement } | null = null
  private screen: Panel
  constructor(h: number) {
    super()
    const w = h * 0.49
    this.screen = panel(w * 0.93, h * 0.965, w * 0.115, 620, 1310, 0.05, '#000')
    this.screen.position.z = 0.16
    this.add(solid(slab(round(w, h, w * 0.15), 0.34, 0.09, 5), clay('#26231e', { roughness: 0.25, metalness: 0.4 })), this.screen)
    this.draw(1)
  }
  draw(k: number) {
    feed(this.screen.pen, this.post, k)
    this.screen.map.needsUpdate = true
  }
}
