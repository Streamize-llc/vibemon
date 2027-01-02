// The opening scene: a product is fed to the mascot, three pieces of content
// pop out, one is looked at and thrown up to the channel. It shows with the
// hands what the content tab does, before anybody has to read about it.
import * as T from 'three'
import { tr } from '../../i18n'
import { C, INK, PAPER, clamp, damp, ease, examples, mix, paint, smooth, type, type Item, type Product } from './art'
import { Bug, Crumbs, Phone, Time, backdrop, calm, daylight, drum, panel, sheet, sound, type Panel } from './kit'
import { icons } from './icons'
import type { Face } from './face'

export type Hand = { x: number; y: number; px: number; py: number }
export type Stage = {
  scene: T.Scene
  cam: T.PerspectiveCamera
  time: Time
  face: Face
  hand: Hand
  hit: (list: T.Object3D[]) => T.Hit | undefined
  on: (plane: T.Plane, out: T.Vector3) => T.Vector3 | null
  high: () => number
  again: () => void
  done: () => void
}
type Step = 'wait' | 'feed' | 'busy' | 'chew' | 'pick' | 'throw' | 'end'
type Tile = { o: T.Group; product: Product; tag: T.Mesh; home: T.Vector3; ready: boolean; fly: (() => void) | null }
type Card = { o: Panel; it: Item; i: number; t: number; hover: number; fly: (() => void) | null }

const SKY = 0.4
const LIFT = 3.95

export function feeding({ scene, cam, time, face, hand, hit, on, high, again, done }: Stage) {
  let step: Step = 'wait'
  let tall = false
  const at = (next: Step) => {
    step = next
    face.at(next)
  }

  // ---- the set ---------------------------------------------------------------
  daylight(scene)
  scene.background = backdrop('#ffe793', '#fccd3e')
  const floor = new T.Mesh(new T.PlaneGeometry(90, 90), new T.ShadowMaterial({ color: '#8a5a00', opacity: 0.34 }))
  floor.rotation.x = -Math.PI / 2
  floor.receiveShadow = true
  scene.add(floor)
  const bug = new Bug(0.25)
  bug.position.set(0, 12, -1.6)
  const phone = new Phone(5.5)
  phone.position.set(0, -9, -2)
  const crumbs = new Crumbs(scene, 300, 0.2)
  const podium = drum(4.5, 1, '#ffeeb0')
  const foot = drum(5.3, 0.45, '#f9c934')
  podium.position.z = foot.position.z = -1.8
  scene.add(bug, phone, podium, foot)
  const rays = new T.Group()
  for (let i = 0; i < 14; i++) {
    const wedge = new T.BufferGeometry().setFromPoints([new T.Vector3(), new T.Vector3(-3.1, 26, 0), new T.Vector3(3.1, 26, 0)])
    const ray = new T.Mesh(wedge, new T.MeshBasicMaterial({ color: '#fff0ae', side: T.DoubleSide, toneMapped: false }))
    ray.rotation.z = (i / 14) * Math.PI * 2
    rays.add(ray)
  }
  rays.position.set(0, 3.4, -9)
  rays.scale.setScalar(0.001)
  scene.add(rays)

  const products = examples()
  const stands = products.map(() => {
    const o = drum(1.42, 1, PAPER)
    o.position.y = -2
    scene.add(o)
    return o
  })
  const tiles = products.map((product, i): Tile => {
    const o = new T.Group()
    const icon = icons[i]()
    icon.scale.setScalar(0.97)
    o.add(icon)
    const name = sheet(512, 150)
    name.pen.textAlign = 'center'
    name.pen.textBaseline = 'middle'
    type(name.pen, 54, 700)
    name.pen.fillStyle = INK
    name.pen.fillText(product.name, 256, 44)
    type(name.pen, 40, 500)
    name.pen.fillStyle = C.brown
    name.pen.fillText(product.about, 256, 104)
    const tag = new T.Mesh(new T.PlaneGeometry(2.3, 0.67), new T.MeshBasicMaterial({ map: name.map, transparent: true, toneMapped: false }))
    tag.position.set(0, -1.62, 1.46)
    o.add(tag)
    o.position.set(0, -6, 4)
    scene.add(o)
    return { o, product, tag, home: new T.Vector3(), ready: false, fly: null }
  })
  const settle = () =>
    tiles.forEach((tile, i) => {
      tile.home.set((i - 1) * (tall ? 2.55 : 4.1), 2.12, 4.6 + (i === 1 ? 0.9 : 0))
      stands[i].position.x = tile.home.x
      stands[i].position.z = tile.home.z
    })
  /** Where a card hangs while there is a choice. */
  const fan = (i: number) =>
    tall
      ? { x: (i - 1) * 1.85, y: 3.6 + (i === 1 ? 0.4 : 0), z: 2.6 + (i === 1 ? 0.6 : 0), r: (1 - i) * 0.13, s: 1.06 }
      : { x: (i - 1) * 4.25, y: 3.35 + (i === 1 ? 0.3 : 0), z: 2.4 + (i === 1 ? 0.4 : 0), r: (1 - i) * 0.06, s: 1.4 }

  let food: Product = products[0]
  let cards: Card[] = []
  let picked: Card | null = null
  let held: Tile | null = null
  let thrown: Card | null = null
  /** The product or card the keys are on. */
  let near = -1
  let from: { x: number; y: number; at: number } | null = null
  let hunger = 0
  let shake = 0
  let landing = -1
  const shelf = new T.Plane(new T.Vector3(0, 0, 1), 0)
  const spot = new T.Vector3()
  const mouth = () => new T.Vector3(bug.position.x, bug.position.y + 1.7 * bug.scale.x, bug.position.z + 1.2)
  const ground = (x: number, z: number) => (Math.hypot(x, z + 1.8) < 4.4 ? 1 : 0)
  const scaled = (o: T.Object3D, s: number, span: number, how = ease.back) => time.to(o.scale, { x: s, y: s, z: s }, span, how)

  // ---- what happens -----------------------------------------------------------
  async function hop(x: number, z: number, h = 1.6, span = 0.5) {
    const a = { t: 0 }
    const p = bug.position.clone()
    if (!calm) {
      bug.poke(-3.5)
      await time.wait(0.09)
      bug.poke(5)
    }
    const landed = time.to(a, { t: 1 }, span, ease.line)
    bug.fly = () =>
      void bug.position.set(mix(p.x, x, a.t), mix(p.y, ground(x, z), a.t) + 4 * h * a.t * (1 - a.t), mix(p.z, z, a.t))
    await landed
    bug.fly()
    bug.fly = null
    if (!calm) bug.poke(-6)
    sound.thud()
  }
  const aside = (x: number, z: number, size: number) => {
    void scaled(bug, size, 0.5, ease.io)
    return hop(x, z, 2.6, 0.55)
  }
  const watch = () => aside(tall ? 2.1 : 5.2, tall ? 5.4 : 5.8, tall ? 0.42 : 0.38)

  async function start() {
    const title = tr('Great at building.\nStuck on telling people?')
    face.say(title)
    await time.to(bug.position, { y: 1 }, 0.5, ease.in, 0.25)
    if (!calm) bug.poke(-9)
    shake = 0.25
    sound.thud()
    crumbs.burst({ x: 0, y: 1.2, z: 0.4 }, ['#fff2c0', '#f3c43a'], 26, 5, 3)
    settle()
    tiles.forEach((tile, i) => {
      tile.o.position.set(tile.home.x, -3, tile.home.z)
      void time.to(stands[i].position, { y: 0 }, 0.7, ease.back, 0.12 + i * 0.11)
      void time.to(tile.o.position, { y: tile.home.y }, 0.8, ease.back, 0.25 + i * 0.11).then(() => {
        tile.ready = true
        sound.pop(i)
      })
    })
    await time.wait(0.5)
    face.say(title, tr('Drag a product over and feed it. It turns into content to post.'))
    face.reach(
      tiles.map((tile) => [tr('Feed it {name}', { name: tile.product.name }), () => step === 'feed' && void eat(tile)]),
      (i) => void (near = i),
    )
    at('feed')
  }

  async function eat(tile: Tile) {
    at('busy')
    food = tile.product
    face.offer()
    face.reach()
    near = -1
    bug.open = 1.15
    sound.whoosh()
    tile.tag.visible = false
    const [p, m, a] = [tile.o.position.clone(), mouth(), { t: 0 }]
    const inside = time.to(a, { t: 1 }, 0.5, ease.io)
    tile.fly = () => {
      tile.o.position.set(mix(p.x, m.x, a.t), mix(p.y, m.y, a.t) + Math.sin(a.t * Math.PI) * 1.8, mix(p.z, m.z - 0.7, a.t))
      tile.o.rotation.set(-a.t * 1.5, a.t * 0.5, a.t * 1.2)
      tile.o.scale.setScalar(1 - a.t * 0.42)
    }
    for (const other of tiles) if (other !== tile) void time.to(other.o.position, { y: -4 }, 0.5, ease.in)
    for (const stand of stands) void time.to(stand.position, { y: -9 }, 0.7, ease.in, 0.1).then(() => (stand.visible = false))
    await inside
    tile.o.visible = false
    bug.open = 0
    bug.mouth = 0.3
    if (!calm) bug.poke(-7)
    sound.chomp()
    shake = 0.2
    crumbs.burst(mouth(), [food.color, '#fffef8', INK], 34, 4)
    bug.chewing = true
    hunger = 0
    at('chew')
    const told = [
      [tr('Yum. Reading it now'), tr('In a hurry? Tap the mascot.')],
      [tr('Picking what is\nworth posting'), tr('It looks for what changed, why you made it and how it’s used.')],
      [tr('Making the picture\nand the video too'), tr('It doesn’t stop at words.')],
    ]
    for (const [i, [title, line]] of told.entries()) {
      face.say(title, line)
      while (hunger < (i + 1) * 1.5) {
        await time.wait(0.1)
        hunger += 0.1
        if (Math.random() > 0.28) continue
        sound.chomp()
        crumbs.burst(mouth(), [food.color, '#fffef8'], 3, 2.4, 3.4, 1)
      }
    }
    bug.chewing = false
    if (!calm) bug.poke(-10)
    at('busy')
    await time.wait(0.3)
    await serve()
  }

  const choose = (line: string) => {
    face.say(tr('Three to post\nthis week'), line)
    face.reach(
      cards.map((card) => [card.it.title.replace('\n', ' '), () => step === 'pick' && void look(card)]),
      (i) => void (near = i),
    )
  }
  async function serve() {
    bug.open = 1.25
    cards = food.items.map((it, i): Card => {
      const o = panel(2.75, 3.483, 0.26, 600, 760, 0.09)
      const card = { o, it: { ...it }, i, t: i * 0.7, hover: 0, fly: null }
      paint(o.pen, card.it, 0)
      o.visible = false
      scene.add(o)
      return card
    })
    choose(tr('It brings you three like these every Monday. Open one.'))
    for (const card of cards) {
      const [f, m, a] = [fan(card.i), mouth(), { t: 0 }]
      card.o.visible = true
      if (!calm) bug.poke(6)
      sound.pop(card.i * 2)
      shake = 0.12
      crumbs.burst(m, [C.coral, PAPER, food.color, C.green, INK], 30, 5, 8, 2.2)
      card.fly = () => {
        const e = ease.out(a.t)
        card.o.position.set(mix(m.x, f.x, e), mix(m.y, f.y, e) + Math.sin(a.t * Math.PI) * 1.7, mix(m.z, f.z, e))
        card.o.rotation.set(0, (1 - e) * 7, mix(2, f.r, e))
        card.o.scale.setScalar(mix(0.1, f.s, ease.back(a.t)))
      }
      void time.to(a, { t: 1 }, 0.95, ease.line).then(() => {
        card.fly?.()
        card.fly = null
        if (step === 'busy' && card.i === 2) at('pick')
      })
      await time.wait(0.24)
    }
    bug.open = 0
    bug.happy = true
    void watch()
  }

  async function look(card: Card) {
    at('busy')
    picked = card
    near = -1
    face.reach()
    sound.whoosh()
    for (const other of cards) {
      if (other === card) continue
      void time.to(other.o.position, { x: other.o.position.x * 2.6 + (other.i - card.i) * 2, y: 1.2, z: 1 }, 0.5)
      void scaled(other.o, 0.01, 0.5, ease.out)
    }
    void aside(tall ? -2.1 : -5.1, tall ? 5 : 2.4, tall ? 0.4 : 0.72)
    void scaled(card.o, tall ? 1.45 : 1.72, 0.6)
    await time.to(card.o.position, { x: 0, y: LIFT, z: 2.6 }, 0.6)
    bug.happy = false
    at('throw')
    if (card.it.kind !== 'spread') {
      face.say(tr('Like it?\nThrow it up'), tr('Only what you throw goes to your channel.'))
      return tools()
    }
    face.say(tr('Try it yourself'), tr('It makes videos like this one too.'))
    face.offer([
      [tr('Left'), () => void side(card, 'left')],
      [tr('Right'), () => void side(card, 'right')],
    ])
  }
  async function side(card: Card, way: 'left' | 'right') {
    card.it.side = way
    card.it.at = card.t
    sound.pop(3)
    face.offer()
    await time.wait(1.25)
    if (step !== 'throw') return
    face.say(
      way === 'left' ? tr('Oops, the road ends there') : tr('You made it!'),
      tr('The kind of video people send to a friend. Throw it up to post it.'),
    )
    tools()
  }
  const tools = () =>
    face.offer([
      [tr('See the others'), () => void back()],
      [tr('Throw it to the channel'), () => void toss(0), 'main'],
    ])
  async function back() {
    if (step !== 'throw' || !picked) return
    at('busy')
    picked.it.side = undefined
    void watch()
    for (const card of cards) {
      const f = fan(card.i)
      void scaled(card.o, f.s, 0.5)
      void time.to(card.o.position, { x: f.x, y: f.y, z: f.z }, 0.5)
    }
    face.offer()
    choose(tr('Open one.'))
    await time.wait(0.5)
    picked = null
    at('pick')
  }

  async function toss(drift: number) {
    if (step !== 'throw' || !picked) return
    at('busy')
    face.offer()
    face.say('')
    const card = picked
    bug.look.y = 1
    sound.whoosh()
    void time.to(phone.position, { y: 3.8, z: 1 }, 0.8, ease.back)
    phone.rotation.set(-0.05, 0, 0)
    const [p, turn, size, a] = [card.o.position.clone(), card.o.rotation.z, card.o.scale.x, { t: 0 }]
    card.fly = () => {
      const arc = Math.sin(a.t * Math.PI)
      card.o.position.set(mix(p.x, 0.13, a.t) + arc * drift * 0.5, mix(p.y, 4.25, a.t) + arc * 4.4, mix(p.z, 1.4, a.t))
      card.o.rotation.set(-arc * 0.9, a.t * Math.PI * 2, turn * (1 - a.t))
      card.o.scale.setScalar(mix(size, 0.65, a.t))
    }
    await time.to(a, { t: 1 }, 0.95, ease.io)
    card.o.visible = false
    shake = 0.35
    sound.thud()
    phone.post = { text: card.it.post, picture: card.o.canvas }
    thrown = card
    void time.to(rays.scale, { x: 1, y: 1, z: 1 }, 0.9)
    crumbs.burst({ x: 0, y: 4.2, z: 1.8 }, [C.coral, PAPER, C.green, food.color, INK], 90, 7, 9, 2.6)
    const shown = { k: 0 }
    landing = 0
    const grow = time.to(shown, { k: 1 }, 0.8, ease.line)
    slide = () => void (landing = shown.k)
    await grow
    slide = null
    landing = 1
    sound.yes()
    bug.happy = true
    bug.look.y = 0
    at('end')
    face.say(tr('That’s this week’s\nmarketing, done'), tr('You pick and throw. The making is taken care of.'))
    face.offer([
      [tr('Once more'), again],
      [tr('Connect my channel'), done, 'main'],
    ])
    while (!calm) {
      await hop(bug.position.x, bug.position.z, 1.3, 0.48)
      await time.wait(0.5 + Math.random() * 0.7)
    }
  }
  let slide: (() => void) | null = null

  // ---- the hand ------------------------------------------------------------------
  const under = <O extends { o: T.Object3D }>(list: O[]): O | undefined => {
    let o: T.Object3D | null | undefined = hit(list.map((x) => x.o))?.object
    while (o && !list.some((x) => x.o === o)) o = o.parent
    return list.find((x) => x.o === o)
  }
  function down() {
    const here = { x: hand.px, y: hand.py, at: performance.now() }
    if (step === 'feed' && under(tiles)) {
      held = under(tiles) as Tile
      from = here
      shelf.constant = -(held.o.position.z + 0.8)
      sound.pop(1)
    } else if (step === 'chew') {
      hunger += 0.35
      if (!calm) bug.poke(-8)
      sound.chomp()
      crumbs.burst(mouth(), [food.color, '#fffef8', C.coral], 10, 4, 6)
    } else if (step === 'pick') {
      const card = under(cards)
      if (card) void look(card)
    } else if (step === 'throw' && picked && hit([picked.o])) from = here
    else if (hit([bug])) {
      if (!calm) bug.poke(-7)
      sound.pop(0)
    }
  }
  function up() {
    const began = from
    from = null
    if (!began) return
    const [dx, dy] = [hand.px - began.x, began.y - hand.py]
    if (held) {
      const tile = held
      held = null
      const m = mouth()
      const close = Math.hypot(tile.o.position.x - m.x, tile.o.position.y - m.y) < 3
      if (close || Math.hypot(dx, dy) < 8) void eat(tile)
      else bug.open = 0
    } else if (step === 'throw') {
      const speed = dy / (performance.now() - began.at + 1)
      if (dy > high() * 0.12 || (speed > 0.55 && dy > 24)) void toss(clamp(dx / 60, -3, 3))
    }
  }

  // ---- every frame ------------------------------------------------------------------
  const view = { y: 6.6, z: 21, at: 4.35 }
  function size(w: number, h: number) {
    tall = w / h < 0.95
    settle()
    for (const card of cards) {
      if (card.fly || card === picked) continue
      const f = fan(card.i)
      card.o.position.set(f.x, f.y, f.z)
      card.o.scale.setScalar(f.s)
    }
    const half = Math.tan(Math.PI / 12)
    view.z = Math.max((tall ? 8.4 : 14) / 2 / half / (w / h), (tall ? 13 : 12) / 2 / half) + 2.4
    view.at = tall ? 5 : 4.35
  }
  function tick(dt: number, t: number) {
    const sway = calm ? 0 : 1
    shake = Math.max(0, shake - dt)
    const jolt = calm ? 0 : shake * shake * 6
    cam.position.set(
      damp(cam.position.x, sway * hand.x * 1.1, 4, dt) + (Math.random() - 0.5) * jolt,
      view.y + sway * hand.y * 0.25 + (Math.random() - 0.5) * jolt,
      view.z,
    )
    cam.lookAt(0, view.at, 0)
    bug.fly?.()
    if (!calm) {
      rays.rotation.z += dt * 0.12
      bug.rotation.y = damp(bug.rotation.y, clamp(-bug.position.x * 0.09, -0.5, 0.5) + hand.x * 0.22, 5, dt)
    }
    if (step !== 'busy') {
      bug.look.x = damp(bug.look.x, clamp(hand.x * 1.6 - bug.position.x * 0.1, -1, 1), 8, dt)
      bug.look.y = damp(bug.look.y, clamp(hand.y * 1.4 + 0.1, -1, 1), 8, dt)
    }
    if (step === 'feed' && !held) bug.open = damp(bug.open, 0.22 + sway * Math.sin(t * 3) * 0.1, 5, dt)
    bug.tick(dt, t)
    crumbs.run(dt)
    slide?.()
    let pointing = !!held || !!from
    for (const [i, tile] of tiles.entries()) {
      const { o, home } = tile
      if (tile.fly) {
        tile.fly()
        continue
      }
      tile.tag.visible = tile !== held && step === 'feed'
      if (step !== 'feed') continue
      if (tile === held && on(shelf, spot)) {
        const before = o.position.x
        o.position.set(damp(before, spot.x, 16, dt), damp(o.position.y, Math.max(0.9, spot.y), 16, dt), damp(o.position.z, 5, 8, dt))
        o.rotation.z = damp(o.rotation.z, clamp((before - spot.x) * 0.5, -0.6, 0.6), 9, dt)
        const m = mouth()
        bug.open = smooth(5.4, 2.4, Math.hypot(o.position.x - m.x, o.position.y - m.y)) * 1.15
      } else if (tile.ready) {
        const over = near === i || (!held && !!hit([o]))
        pointing ||= over && near !== i
        const float = sway * Math.sin(t * 1.8 + i) * 0.07
        o.position.set(damp(o.position.x, home.x, 9, dt), damp(o.position.y, home.y + (over ? SKY : 0) + float, 9, dt), damp(o.position.z, home.z, 9, dt))
        o.rotation.z = damp(o.rotation.z, 0, 8, dt)
        o.rotation.y = damp(o.rotation.y, (over ? 0.3 : 0) + hand.x * 0.2, 7, dt)
      }
    }
    for (const card of cards) {
      const { o } = card
      if (!o.visible && thrown !== card) continue
      card.t += dt
      // With less movement a card stands still, unless the person moved it.
      paint(o.pen, card.it, calm && !card.it.side ? 2.2 : card.t)
      o.map.needsUpdate = true
      if (thrown === card) phone.draw(landing)
      if (card.fly) {
        card.fly()
        continue
      }
      const f = fan(card.i)
      if (step === 'pick') {
        const over = near === card.i || !!hit([o])
        pointing ||= over && near !== card.i
        card.hover = damp(card.hover, over ? 1 : 0, 10, dt)
        o.position.y = f.y + card.hover * 0.35 + sway * Math.sin(t * 1.5 + card.i * 1.3) * 0.06
        o.position.z = f.z + card.hover * 0.9
        o.rotation.set(0, sway * hand.x * 0.12, f.r * (1 - card.hover))
      } else if (card === picked && step === 'throw') {
        const [dx, dy] = from ? [(hand.px - from.x) / 70, (from.y - hand.py) / 70] : [0, 0]
        pointing ||= !!hit([o])
        o.position.x = damp(o.position.x, dx, 18, dt)
        o.position.y = damp(o.position.y, LIFT + dy + sway * Math.sin(t * 1.5) * 0.05, 18, dt)
        o.rotation.set(
          damp(o.rotation.x, -sway * hand.y * 0.16 - dy * 0.1, 8, dt),
          damp(o.rotation.y, sway * hand.x * 0.34, 8, dt),
          damp(o.rotation.z, -dx * 0.06, 8, dt),
        )
      }
    }
    if (phone.position.y > -8) phone.rotation.y = damp(phone.rotation.y, sway * hand.x * 0.35, 5, dt)
    return held || from ? 'grabbing' : pointing ? (step === 'pick' ? 'pointer' : 'grab') : ''
  }
  at('wait')
  return { start, size, down, up, tick }
}
