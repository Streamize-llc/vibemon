// Pages people made, drawn in closed frames. A frame has no address of ours,
// no network and no way to call the app: it only gets facts and draws them.
import { native, shell } from '../bridge'
import type { Lang } from '../i18n'
import { S, $$ } from '../kit'
import { owned } from './catalog'
import { longPayload, blankPayload, payload, type Past, type Reader } from './facts'
import { inventedPayload } from './invented'
import { settleAll, wornDark } from './fit'
import { family, type ToneName } from './tones'

type Fault = { kind: string; text: string; amount: number }
type Message =
  | { type: 'tile:ready' | 'tile:loaded' }
  | { type: 'tile:pick'; text: string }
  | { type: 'tile:open'; id: string }
  | { type: 'tile:copy'; text: string }
  | { type: 'tile:keep'; kept: unknown }
  | { type: 'tile:ask'; id: string; text: string; project: string }
  | { type: 'tile:measured'; id: string; faults: Fault[] }
  | { type: 'tile:picture'; id: string; html: string; height?: number }
  | { type: 'tile:ground'; back: string }
  | { type: 'tile:worn'; dark: boolean }

const windows = () => /windows/i.test(S.R.platform)
const address = (path: string, stamp: number) =>
  `${windows() ? 'http://tile.localhost' : 'tile://localhost'}${path}?v=${stamp}`
const rgb = (hex: string) => (hex.replace('#', '').match(/../g) ?? []).map((x) => parseInt(x, 16))
const light = (c: number[]) => {
  const [r, g, b] = c.map((x) => ((x /= 255) <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
/** A theme's accent as a text colour: taken toward the ink until it can be read
 * on both of the theme's grounds. A yellow alone never can on a light one. */
export function readable(accent: string, ink: string, grounds: string[]): string {
  const [from, to] = [rgb(accent), rgb(ink)]
  if (from.length !== 3 || to.length !== 3) return ink
  for (let part = 0; part < 1; part += 0.05) {
    const c = from.map((x, i) => Math.round(x + (to[i] - x) * part))
    const clear = grounds.every((g) => {
      const [a, b] = [light(c), light(rgb(g))].sort((x, y) => y - x)
      return (a + 0.05) / (b + 0.05) >= 4.6
    })
    if (clear) return `rgb(${c.join(', ')})`
  }
  return ink
}
export const look = () => {
  const s = getComputedStyle(document.documentElement)
  const v = (k: string) => s.getPropertyValue('--' + k).trim()
  return {
    '--hot': readable(family(S.R.theme).pale.h, v('ink'), [v('soft'), v('paper')]),
    '--soft': v('soft'),
    '--paper': v('paper'),
    '--ink': v('ink'),
    '--sub': v('sub'),
    '--line': v('line'),
    '--point': v('control'),
    '--onpoint': v('onbtn'),
    '--pointink': readable(v('accent'), v('ink'), [v('soft'), v('paper')]),
  }
}
/** Pages of plain words, where a colour in between would only tint letters. */
const PLAIN = ['news', 'school']
/** One ground of the family, in the names a page knows. */
const toned = (name: ToneName) => {
  const t = family(S.R.theme)[name]
  const vars = {
    '--soft': t.g,
    '--paper': t.c,
    '--ink': t.k,
    '--sub': t.s,
    '--line': t.e,
    '--point': t.a,
    '--onpoint': t.o,
    '--pointink': readable(t.a, t.k, [t.g, t.c]),
    '--hot': t.h,
  }
  return { ...t, vars }
}
/** The colours of the box a page is in, unless it shows its own. */
const toneOf = (f: HTMLIFrameElement) => {
  const box = f.closest<HTMLElement>('.tiles > .tile')
  const name = box?.dataset.tone as ToneName | undefined
  if (!name) return null
  return { ...toned(name), plain: PLAIN.includes(box?.dataset.key ?? '') }
}
/** What each frame was last given, so a repaint does not redraw it. */
const given = new WeakMap<HTMLIFrameElement, string>()
const ready = new WeakSet<HTMLIFrameElement>()
const readings = new WeakMap<HTMLIFrameElement, () => unknown>()
const waiting = new Map<string, (faults: Fault[]) => void>()
const asked = new Map<string, (html: string, height: number) => void>()
let picked: (text: string) => void = () => {}
export const onPoint = (run: (text: string) => void) => (picked = run)
/** What a full view may ask the app for. */
let wanted: (kind: 'open' | 'copy', value: string) => void = () => {}
export const onWant = (run: (kind: 'open' | 'copy', value: string) => void) => (wanted = run)
export type Wish = { own: string; id: string; text: string; project: string }
let handed: (wish: Wish) => void = () => {}
export const onHand = (run: (wish: Wish) => void) => (handed = run)
/** The person's own plugin a frame shows, or nothing. */
const ownOf = (f: HTMLIFrameElement) =>
  f.closest<HTMLElement>('.tileFrame')?.dataset.path?.match(/^\/own\/([^/]+)\//)?.[1] ?? ''

/** A market page that is looked at before it is on a board. */
const triedOf = (f: HTMLIFrameElement) =>
  f.closest<HTMLElement>('.tileFrame')?.dataset.path?.match(/^\/sample\/([^/]+)$/)?.[1] ?? ''
/** What was typed there, until it goes along onto the board. */
const tried = new Map<string, unknown>()
export async function takeAlong(id: string): Promise<boolean> {
  const value = tried.get(id)
  const o = owned(id)
  if (value === undefined || !o || o.kept) return false
  tried.delete(id)
  try {
    await shell('pluginKeep', JSON.stringify({ id, kept: value, base: null }))
    o.kept = value
    return true
  } catch (why) {
    failed(why)
    return false
  }
}

// ---- what a page keeps --------------------------------------------------------
/** Saved by a page and not yet taken by the app. */
const unsent = new Map<string, unknown>()
/** What the page had been given when it began. The phone may add to it. */
const bases = new Map<string, unknown>()
const timers = new Map<string, number>()
const kept = (id: string) => (unsent.has(id) ? unsent.get(id) : (owned(id)?.kept ?? null))
let failed: (why: unknown) => void = () => {}
export const onKeepFail = (run: (why: unknown) => void) => (failed = run)
async function store(id: string) {
  timers.delete(id)
  const value = unsent.get(id)
  const base = bases.get(id) ?? null
  bases.set(id, value)
  let joined = false
  try {
    const more = (await shell('pluginKeep', JSON.stringify({ id, kept: value, base }))) as { kept: unknown } | null
    const o = owned(id)
    joined = !!more
    if (o) o.kept = more ? more.kept : value
  } catch (why) {
    failed(why)
  }
  if (unsent.get(id) === value) {
    unsent.delete(id)
    bases.delete(id)
    // Something from the phone came in meanwhile, and the page shows it now.
    if (joined) for (const f of showing(id)) feed(f)
  }
}
const showing = (id: string) => $$<HTMLIFrameElement>('.tileFrame iframe', document.body).filter((f) => ownOf(f) === id)
/** What a page was last given, or last said it keeps. */
const had = (f: HTMLIFrameElement, id: string): unknown => {
  const body = given.get(f)
  return body ? (JSON.parse(body) as unknown[])[2] : kept(id)
}
function keep(from: HTMLIFrameElement, id: string, value: unknown) {
  if (value === undefined || JSON.stringify(value) === JSON.stringify(kept(id))) return
  if (!unsent.has(id)) bases.set(id, had(from, id))
  unsent.set(id, value)
  // The page that saved it already shows it. The others are told.
  given.set(from, bodyOf(from))
  for (const f of showing(id)) if (f !== from) feed(f)
  clearTimeout(timers.get(id))
  timers.set(id, window.setTimeout(() => void store(id), 400))
}
/** Hands over what is still waiting, before the window goes. */
export const flushKeeps = () =>
  Promise.all(
    [...timers].map(([id, t]) => {
      clearTimeout(t)
      return store(id)
    }),
  )
/** The pieces of work a page asked for, as it may know them. */
const workOf = (id: string) => (owned(id)?.errands ?? []).map((e) => ({ id: e.id, state: e.state, text: e.text }))
/** Only a press inside the page opens or copies something. A script on its own
 * never does, not even right after the press that opened the page. */
const pressing = (f: HTMLIFrameElement) =>
  f.dataset.full === '1' &&
  f.dataset.point !== '1' &&
  document.activeElement === f &&
  navigator.userActivation?.isActive !== false

const post = (f: HTMLIFrameElement, data: object) => f.contentWindow?.postMessage(data, '*')
const bodyOf = (f: HTMLIFrameElement) => {
  const id = ownOf(f)
  const facts = [{ vars: look(), tone: toneOf(f) }, readings.get(f)?.() ?? null]
  const had = id ? kept(id) : (tried.get(triedOf(f)) ?? null)
  return JSON.stringify([...facts, had, id ? workOf(id) : [], f.dataset.point === '1'])
}
function feed(f: HTMLIFrameElement) {
  // A frame drawn out of sight is given its facts by whoever drew it.
  if (!ready.has(f) || !readings.has(f)) return
  const body = bodyOf(f)
  const old = given.get(f)
  if (old === body) return
  given.set(f, body)
  const [dress, payload, saved, work, point] = JSON.parse(body) as [object, unknown, unknown, unknown[], boolean]
  post(f, { type: 'vibemon:look', ...dress })
  post(f, { type: 'vibemon:view', full: f.dataset.full === '1' })
  // Only pointing changed: the page stays exactly as the person left it.
  if (!old || JSON.stringify([dress, payload, saved, work, !point]) !== old)
    post(f, { type: 'vibemon:data', payload, kept: saved, work })
  post(f, { type: 'vibemon:point', on: point })
}
function frame(path: string, stamp: number, name: string, full = false) {
  const f = document.createElement('iframe')
  // Someone else's plugin arrives as a picture and gets no scripts at all.
  f.setAttribute('sandbox', path.startsWith('/team/') ? '' : 'allow-scripts')
  f.setAttribute('referrerpolicy', 'no-referrer')
  f.setAttribute('title', name)
  // A card is a picture. A full view has things to press.
  if (!full) f.setAttribute('tabindex', '-1')
  if (native) f.src = address(path, stamp)
  else
    void shell('tilePage', path)
      .then((html) => (f.srcdoc = String(html)))
      .catch(() => null)
  return f
}
addEventListener('message', (e: MessageEvent<Message>) => {
  const f = $$<HTMLIFrameElement>('iframe', document.body).find((x) => x.contentWindow === e.source)
  if (!f || !e.data || typeof e.data !== 'object') return
  const d = e.data
  if (d.type === 'tile:ready' || d.type === 'tile:loaded') {
    ready.add(f)
    given.delete(f)
    feed(f)
  }
  if (d.type === 'tile:open' && pressing(f)) wanted('open', String(d.id ?? '').slice(0, 200))
  if (d.type === 'tile:copy' && pressing(f)) wanted('copy', String(d.text ?? '').slice(0, 8000))
  // Only a page of the person's own, on screen, keeps things or hands on work.
  const own = readings.has(f) && f.dataset.full === '1' ? ownOf(f) : ''
  if (own && d.type === 'tile:keep') keep(f, own, d.kept)
  const trial = !own && f.dataset.full === '1' ? triedOf(f) : ''
  if (trial && d.type === 'tile:keep' && JSON.stringify(d.kept ?? null).length < 64 * 1024) {
    tried.set(trial, d.kept)
    given.set(f, bodyOf(f))
  }
  if (own && d.type === 'tile:ask' && pressing(f)) {
    const cut = (x: unknown, n: number) => String(x ?? '').trim().slice(0, n)
    const wish = { own, id: cut(d.id, 80), text: cut(d.text, 4000), project: cut(d.project, 120) }
    if (wish.id && wish.text) handed(wish)
  }
  if (d.type === 'tile:ground' && /^rgb\(\d+, \d+, \d+\)$/.test(d.back)) stands(f, d.back)
  if (d.type === 'tile:worn' && f.dataset.full !== '1') {
    f.classList.add('worn')
    // A page that is dark by itself takes the dark ground of the family.
    if (wornDark(f, d.dark === true)) mount()
  }
  if (d.type === 'tile:pick' && f.dataset.point === '1') picked(String(d.text ?? '').slice(0, 60))
  if (d.type === 'tile:picture') {
    asked.get(String(d.id))?.(String(d.html ?? ''), Number(d.height) || 0)
    asked.delete(String(d.id))
  }
  if (d.type === 'tile:measured') {
    const done = waiting.get(String(d.id))
    waiting.delete(String(d.id))
    done?.(Array.isArray(d.faults) ? d.faults.slice(0, 6) : [])
  }
})

/** The top of the phone in the conversation takes the page's own colour. */
function stands(f: HTMLIFrameElement, back: string) {
  const phone = f.closest<HTMLElement>('.mockPhone')
  if (!phone) return
  phone.style.setProperty('--back', back)
  phone.style.setProperty('--front', light(back.match(/\d+/g)!.map(Number)) > 0.36 ? '#211e19' : '#fffdf8')
}

/** Where a page goes. `mount` puts the frame in after the screen is drawn. */
export const slot = (o: { path: string; at: number; name: string; key: string; point?: boolean; full?: boolean }) =>
  `<div class="tileFrame" data-key="${o.key}|${o.path}|${o.at}" data-path="${o.path}" data-at="${o.at}" data-name="${o.name}" data-point="${o.point ? 1 : 0}" data-full="${o.full ? 1 : 0}"></div>`
/** Facts for a slot, by the first part of its key. */
export const sources: Record<string, () => unknown> = {}
/** The market has many pages. One far below the edge of the window is drawn
 * when the person comes near it. */
const near = new IntersectionObserver(
  (rows) => {
    const seen = rows.filter((r) => r.isIntersecting)
    for (const r of seen) near.unobserve(r.target)
    if (seen.length) fill(seen.map((r) => r.target as HTMLElement))
  },
  { rootMargin: '500px 0px' },
)
/** A full view that is only looked at keeps the width of a window and is made
 * as small as the place it is in. */
const shrink = new ResizeObserver((rows) => {
  for (const { target, contentRect } of rows) (target as HTMLElement).style.setProperty('--part', String(contentRect.width / 1180))
})
export function mount() {
  settleAll()
  shrink.disconnect()
  for (const box of $$('.shrunk')) shrink.observe(box)
  const [late, now]: [HTMLElement[], HTMLElement[]] = [[], []]
  for (const box of $$('.tileFrame')) (box.closest('.shelf') && !box.querySelector('iframe') ? late : now).push(box)
  near.disconnect()
  for (const box of late) near.observe(box)
  fill(now)
}
function fill(boxes: HTMLElement[]) {
  for (const box of boxes) {
    let f = box.querySelector('iframe')
    if (!f) {
      f = frame(box.dataset.path || '', Number(box.dataset.at), box.dataset.name || '', box.dataset.full === '1')
      box.append(f)
      // One that never says so is shown as it is.
      const made = f
      setTimeout(() => made.classList.add('worn'), 1800)
    }
    f.dataset.point = box.dataset.point || '0'
    f.dataset.full = box.dataset.full || '0'
    const key = (box.dataset.key || '').split('|')[0]
    readings.set(f, sources[key] ?? (() => payload('all')))
    feed(f)
  }
}

// A board of another width has its boxes, and their colours, elsewhere.
document.addEventListener('settled', (e) => fill([...(e.target as Element).querySelectorAll<HTMLElement>('.tileFrame')]), true)

const settled = async (f: HTMLIFrameElement) => {
  const up = Date.now()
  while (!ready.has(f)) {
    if (Date.now() - up > 6000) return false
    await new Promise((r) => setTimeout(r, 60))
  }
  return true
}
/** Draws a page out of sight and returns it as markup that runs nothing. */
export async function still(path: string, at: number, width: number, facts: unknown, id = ''): Promise<string> {
  const box = document.createElement('div')
  box.className = 'proving'
  document.body.append(box)
  try {
    const f = frame(path, at, '')
    f.style.cssText = `width:${width}px;height:168px`
    box.append(f)
    if (!(await settled(f))) return ''
    post(f, { type: 'vibemon:look', vars: look() })
    post(f, { type: 'vibemon:data', payload: facts, kept: id ? kept(id) : null, work: [] })
    const turn = 'p' + Math.random().toString(36).slice(2)
    return await new Promise<string>((done) => {
      asked.set(turn, done)
      post(f, { type: 'vibemon:picture', id: turn })
      setTimeout(() => asked.delete(turn) && done(''), 4000)
    })
  } finally {
    box.remove()
  }
}

export type Proof = {
  /** What breaks on the board and in the full view on a computer. */
  here: string[]
  /** What breaks in the full view on a phone. */
  phone: string[]
  /** What does not look like the app, for a page that should. */
  look: string[]
  /** The page answered, so an empty list means that nothing breaks. */
  ran: boolean
}
const SILENT = 'no answer'
/** Asks a page something and waits for what it finds. */
const ask = (f: HTMLIFrameElement, question: object) =>
  new Promise<Fault[]>((done) => {
    const id = 'm' + Math.random().toString(36).slice(2)
    waiting.set(id, done)
    post(f, { ...question, id })
    // A window that is closed or behind others is given its turns late.
    setTimeout(() => waiting.delete(id) && done([{ kind: 'error', text: SILENT, amount: 0 }]), document.hidden ? 12_000 : 4000)
  })
/** A place out of sight to draw pages in, gone again afterwards. */
async function apart<T>(run: (box: HTMLElement) => Promise<T>): Promise<T> {
  const box = document.createElement('div')
  box.className = 'proving'
  document.body.append(box)
  try {
    return await run(box)
  } finally {
    box.remove()
  }
}
const STYLE = ['lead', 'over', 'wordy', 'round']
type Trial = {
  /** Only the full view at the size of a phone. */
  only?: 'phone'
  /** Drawn with a made-up week, so that nothing in the answer is a record. */
  invented?: boolean
  /** What such a page keeps, made up too. */
  had?: unknown
}
/** Draws a page out of sight at the widths a board uses, and at those of the
 * full view on a computer and a phone when it has one, with an ordinary week,
 * the longest names and no records at all, and returns what breaks. */
export async function check(path: string, at: number, words: Lang, full: boolean, { only, invented, had: example = null }: Trial = {}): Promise<Proof> {
  const mine = path.match(/^\/own\/([^/]+)\//)?.[1] ?? ''
  // The same fault at three widths is one line that names all three.
  type Row = { said: string; place: string; where: string; widths: number[] }
  const [here, phone, looks]: [Map<string, Row>, Map<string, Row>, string[]] = [new Map(), new Map(), []]
  const lines = (rows: Map<string, Row>) =>
    [...rows.values()].slice(0, 6).map((x) => `${x.said} (${x.place}${x.widths.join(', ')} px wide, ${x.where})`)
  const saved = invented ? example : mine ? kept(mine) : null
  const base = invented ? inventedPayload(words) : undefined
  const past: Past = path.startsWith('/sample/') || owned(mine)?.shelf ? 'long' : true
  const cases: [string, (to: Reader) => unknown, unknown][] = [
    ['an ordinary week', (to) => (invented ? inventedPayload(words, to) : payload('all', words, to, past)), saved],
    ['long names and large numbers', (to) => longPayload(words, to, past, base), saved],
    ['no records at all, nothing kept', () => blankPayload(words, base), null],
  ]
  const board: [number, Reader][] = [
    [317, 'card'],
    [280, 'card'],
    [650, 'card'],
  ]
  const big: [number, Reader][] = full ? [[520, 'full'], [1000, 'full']] : []
  const small: [number, Reader][] = full ? [[390, 'full'], [360, 'full']] : []
  const sizes = only ? small : [...board, ...big, ...small]
  return apart(async (box) => {
    // Each size in a frame of its own, side by side, so that the whole of it
    // takes as long as one.
    let why = ''
    const all = await Promise.all(
      sizes.map(async ([width, to]) => {
        const f = frame(path, at, '')
        f.style.cssText = `width:${width}px;height:${to === 'full' ? 700 : 168}px`
        box.append(f)
        if (!(await settled(f))) {
          // No records were given yet, so what the script says has none in it.
          why ||= (await ask(f, { type: 'vibemon:measure' })).find((x) => x.kind === 'error' && x.text !== SILENT)?.text ?? ''
          return null
        }
        // Drawn before it has this size, a page would be blamed for the last one.
        await ask(f, { type: 'vibemon:room', width: f.clientWidth, height: f.clientHeight })
        const found: { fault: Fault; where: string }[] = []
        for (const [i, [label, make, had]] of cases.entries()) {
          post(f, { type: 'vibemon:look', vars: look() })
          post(f, { type: 'vibemon:view', full: to === 'full' })
          post(f, { type: 'vibemon:data', payload: make(to), kept: had, work: [] })
          for (const x of await ask(f, { type: 'vibemon:measure', look: !i })) {
            // What a script says may quote a record, so it goes on whole only
            // when there are none in it.
            const text = x.kind === 'error' && !invented ? x.text.slice(0, 24) : x.text
            found.push({ fault: { ...x, text }, where: label })
          }
        }
        return { width, to, found }
      }),
    )
    if (!all.every((x) => x)) return { here: [why ? 'The page never became ready: ' + fault({ kind: 'error', text: why, amount: 0 }) : 'The page never became ready. It has to send "tile:ready".'], phone: [], look: [], ran: false }
    for (const { width, to, found } of all as NonNullable<(typeof all)[number]>[])
      for (const { fault: x, where } of found) {
        const hand = to === 'full' && width < 480
        const place = hand ? 'full view on a phone, ' : to === 'full' ? 'full view, ' : ''
        // One of a kind is enough: these are about the drawing, not a width.
        if (STYLE.includes(x.kind)) {
          const said = `${to === 'full' ? 'In the full view: ' : 'On the card: '}${fault(x)}`
          if (!looks.includes(said) && !looks.some((l) => l.slice(0, 40) === said.slice(0, 40))) looks.push(said)
          continue
        }
        const rows = hand ? phone : here
        const key = [x.kind, x.text, place].join('\n')
        const row = rows.get(key)
        if (!row) rows.set(key, { said: fault(x), place, where, widths: [width] })
        else if (!row.widths.includes(width)) row.widths.push(width)
      }
    return { here: lines(here), phone: lines(phone), look: looks, ran: true }
  })
}

// ---- photographs -----------------------------------------------------------------

type Shot = { html: string; width: number; height: number; name: string; ground: string }
/** What a photograph shows of a tall page, and how much sharper than drawn. */
const TALL = 1400
const SHARP = 1.5
/** Pages as a coding tool gets to see them: the card on the grounds a board
 * has, then the full view. Drawn with a made-up week, never with a record. */
export async function photos(path: string, at: number, words: Lang, full: boolean, had: unknown = null, dots = false): Promise<string[]> {
  const week = inventedPayload(words)
  // One in dots comes to the board in its own colours. In those of the board
  // it is only when the person says so.
  const cards: [string, number, ToneName | '', unknown][] = dots
    ? [
        ['The card', 398, '', week],
        ['in the colours of a board', 398, 'loud', week],
        ['narrow', 300, '', week],
        ['with nothing recorded', 300, '', blankPayload(words, week)],
        ['wide', 640, '', week],
      ]
    : [
        ['The card on a strong ground', 398, 'loud', week],
        ['on a dark one', 398, 'deep', week],
        ['narrow', 300, 'main', week],
        ['with nothing recorded', 300, 'soft', blankPayload(words, week)],
        ['wide', 640, 'pale', week],
      ]
  const views: [string, number, ToneName, unknown][] = full
    ? [
        ['The full view on a computer', 760, 'pale', inventedPayload(words, 'full')],
        ['on a phone', 390, 'pale', inventedPayload(words, 'full')],
      ]
    : []
  return apart(async (box) => {
    const take = async ([name, width, ground, facts]: (typeof cards)[number], big: boolean): Promise<Shot | null> => {
      const f = frame(path, at, '')
      f.style.cssText = `width:${width}px;height:${big ? 700 : 168}px`
      box.append(f)
      if (!(await settled(f))) return null
      const tone = toned(ground || 'pale')
      await ask(f, { type: 'vibemon:room', width: f.clientWidth, height: f.clientHeight })
      post(f, { type: 'vibemon:look', vars: tone.vars, tone: big || !ground ? null : { ...tone, plain: false } })
      post(f, { type: 'vibemon:view', full: big })
      post(f, { type: 'vibemon:data', payload: facts, kept: name.includes('nothing') ? null : had, work: [] })
      const turn = 'p' + Math.random().toString(36).slice(2)
      const [html, high] = await new Promise<[string, number]>((done) => {
        asked.set(turn, (page, height) => done([page, height]))
        post(f, { type: 'vibemon:picture', id: turn })
        setTimeout(() => asked.delete(turn) && done(['', 0]), document.hidden ? 12_000 : 4000)
      })
      return html ? { html, width, height: big ? Math.min(TALL, Math.max(high, 300)) : 168, name, ground: tone.g } : null
    }
    const sheets = await Promise.all([cards.map((c) => take(c, false)), views.map((v) => take(v, true))].map((x) => Promise.all(x)))
    const out: string[] = []
    for (const shots of sheets.map((all) => all.filter((x) => x !== null))) if (shots.length) out.push(await sheet(shots))
    return out
  })
}
/** Lays drawings next to each other on one sheet, each under its name. */
async function sheet(shots: Shot[]): Promise<string> {
  const [gap, line, most] = [14, 20, 1200]
  let [x, y, row, wide] = [gap, gap, 0, 0]
  const spots = shots.map((s) => {
    if (x > gap && x + s.width + gap > most) [x, y, row] = [gap, y + row + gap, 0]
    const spot = { s, x, y }
    x += s.width + gap
    row = Math.max(row, s.height + line)
    wide = Math.max(wide, x)
    return spot
  })
  const canvas = document.createElement('canvas')
  ;[canvas.width, canvas.height] = [wide * SHARP, (y + row + gap) * SHARP]
  const g = canvas.getContext('2d')!
  g.scale(SHARP, SHARP)
  g.fillStyle = '#ffffff'
  g.fillRect(0, 0, wide, y + row + gap)
  for (const { s, x: left, y: top } of spots) {
    g.fillStyle = '#4b4b4b'
    g.font = '12px -apple-system, "Segoe UI", sans-serif'
    g.fillText(s.name, left, top + 13)
    g.fillStyle = s.ground
    g.fillRect(left, top + line, s.width, s.height)
    g.drawImage(await developed(s), left, top + line, s.width, s.height)
  }
  return canvas.toDataURL('image/png')
}
/** A page without its scripts, as a picture. The browser draws it itself, the
 * same way on every system, and nothing in it can load. */
async function developed({ html, width, height }: Shot): Promise<HTMLImageElement> {
  const page = new DOMParser().parseFromString(html, 'text/html')
  // The page is not the root of a picture, and what moves has moved.
  for (const style of page.querySelectorAll('style')) style.textContent = (style.textContent ?? '').replace(/:root\b/g, 'html:first-child')
  const still = page.createElement('style')
  still.textContent = '*,*::before,*::after{animation-delay:-99s!important;animation-play-state:paused!important;transition:none!important}'
  page.head.append(still)
  const drawn = new XMLSerializer().serializeToString(page.documentElement)
  const img = new Image()
  img.src =
    'data:image/svg+xml;charset=utf-8,' +
    encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><foreignObject width="100%" height="100%">${drawn}</foreignObject></svg>`)
  await img.decode()
  // The Mac's engine says it is ready before the pictures inside are.
  await new Promise((r) => setTimeout(r, 120))
  return img
}
// Said to the tool that repairs the page, so always in English.
const fault = (f: Fault) =>
  ({
    cut: `"${f.text}" is cut off by ${f.amount} px at the top or bottom`,
    side: `"${f.text}" runs ${f.amount} px past the side`,
    hides: `the character covers "${f.text}". Keep it clear of the words when they take one line more, because letters are wider on other computers`,
    lies: `"${f.text}" lies on other words. Give each a place of its own and leave out what has no room`,
    small: `"${f.text}" is only ${f.amount} px tall; use 11 px or more`,
    contrast: `"${f.text}" is hard to read against what is behind it (${f.amount}:1)`,
    blank: 'nothing readable is shown',
    tap: `"${f.text}" is only ${f.amount} px for a finger; make what is pressed at least 44 px high and wide`,
    wide: `the page is ${f.amount} px wider than the screen and scrolls sideways`,
    error: `the script failed: ${f.text === 'Script error.' ? 'this system does not say why. Look for an element or a value that is not there' : f.text}`,
    lead: `there is no big sentence. The largest words are "${f.text}" at ${f.amount} px. Begin with one sentence in .say that has the number in it`,
    over: `"${f.text}" is a small label over the big words. Leave it out and say it inside the sentence`,
    wordy: `there are ${f.amount} letters, which is too much to read at a glance. Keep the sentence and one picture or three short rows`,
    round: `"${f.text}" is a block with round corners. Blocks here are flat and square`,
  })[f.kind] ?? `${f.kind}: ${f.text}`

/** A drawing from the person's own coding tool, as the native side names it. */
type Wanted = { token: string; id: string; at: number; version: number; lang: string; full: boolean; free: boolean; dots: boolean; kept: unknown }
/** Looks at it for the tool: what breaks and how it looks, both with a made-up
 * week. Answers whatever happens, because the tool waits. */
export async function judge(wish: string): Promise<{ id: string; at: number; fine: boolean }> {
  const { token, id, at, version, lang: said, full, free, dots, kept: had } = JSON.parse(wish) as Wanted
  const [path, words]: [string, Lang] = [`/own/${id}/${version}`, said === 'ko' ? 'ko' : 'en']
  const [proof, pictures] = await Promise.all([
    check(path, at, words, full, { invented: true, had }).catch((): Proof => ({ here: [], phone: [], look: [], ran: false })),
    photos(path, at, words, full, had, dots).catch(() => []),
  ])
  await shell('pluginProof', JSON.stringify({ token, ...proof, look: free ? [] : proof.look, pictures }))
  return { id, at, fine: proof.ran && !proof.here.length }
}
