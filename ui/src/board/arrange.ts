// Changing how a board is laid out: a box is carried to its place, made wider
// or larger, taken off or put back. Nothing is saved until the person is done, so
// every step can be undone exactly. Leaving the board counts as being done.
import type { Controller } from '../buddy/controls'
import { quiet } from '../buddy/motion'
import { tr } from '../i18n'
import { $, B, E, S } from '../kit'
import type { Tile } from '../types'
import { icon, mascot } from './art'
import { sizeOf, type Place } from './boxes'
import { madeByMe, owned, plugin } from './catalog'
import { inOrder, placed, settle, widthOf } from './fit'
import { theirs } from './share'
import { gold, pale, segment } from './shell'
import { MINE, U, tilesOn, type Lay, type Seat } from './state'

type Change = (c: Controller, body: Record<string, unknown>, quiet?: boolean) => Promise<boolean>

// ---- the layout being tried ---------------------------------------------------

export const laying = (board: string) => U.lay?.board === board
/** The tiles to draw: as they are, or as they are being arranged. One that
 * came to the board meanwhile follows at the end. */
export function laid(board: string): Tile[] {
  const here = tilesOn(board)
  const lay = U.lay
  if (lay?.board !== board) return here
  const tiles = lay.tiles.flatMap(([id, span]) => {
    const t = here.find((x) => x.plugin === id)
    const o = owned(id)
    if (t) return [{ ...t, span }]
    return o ? [{ plugin: id, span, scope: o.scope, fresh: o.fresh, read: 0, data: null, away: null, due: false }] : []
  })
  return [...tiles, ...here.filter((t) => !lay.off.includes(t.plugin) && !lay.tiles.some(([id]) => id === t.plugin))]
}
const seats = (board: string): Seat[] => laid(board).map((t) => [t.plugin, t.span])
const nameOf = (board: string, id: string) => theirs(board, id)?.name ?? plugin(id)?.name ?? ''

function begin(c: Controller, board: string) {
  if (laying(board)) return
  U.lay = { board, tiles: seats(board), off: [], past: [] }
  U.just = ''
  c.paint(true)
}
/** One step, which the next undo takes back. */
function step(c: Controller, tiles: Seat[], off: string[]) {
  const lay = U.lay
  if (!lay) return
  const now = seats(lay.board)
  if (JSON.stringify([now, lay.off]) === JSON.stringify([tiles, off])) return
  lay.past = [...lay.past.slice(-49), { tiles: now, off: lay.off }]
  ;[lay.tiles, lay.off] = [tiles, off]
  redrawn(c)
}
const redrawn = (c: Controller) => glide(field(), () => c.paint(true))
function undo(c: Controller) {
  const last = U.lay?.past.pop()
  if (!last || !U.lay) return
  ;[U.lay.tiles, U.lay.off] = [last.tiles, last.off]
  redrawn(c)
}
/** Saves what was arranged and shows it right away. */
export async function finish(c: Controller, change: Change, stay = true) {
  const lay = U.lay
  if (!lay) return
  if (lift) clear(lift)
  const { board } = lay
  const next = laid(board)
  const was = tilesOn(board)
  U.lay = null
  const plain = (list: Tile[]) => JSON.stringify(list.map((t) => [t.plugin, t.span]))
  const same = plain(next) === plain(was)
  if (!same) S.R.board.places[board] = next
  if (stay) c.paint(true)
  if (same) return
  const off = was.map((t) => t.plugin).filter((id) => !next.some((t) => t.plugin === id))
  if (!(await change(c, { do: 'arrange', board, tiles: next.map((t) => [t.plugin, t.span]), off }))) c.reload()
}
/** The commands of a board being arranged. */
export function layAction(c: Controller, change: Change, cmd: string, arg: string, b: string) {
  if (cmd === 'bLay') return begin(c, arg)
  const lay = U.lay
  if (!lay) return
  if (cmd === 'bLayDone') return void finish(c, change)
  if (cmd === 'bLayUndo') return undo(c)
  const now = seats(lay.board)
  if (cmd === 'bLaySpan') step(c, now.map(([id, n]) => [id, id === arg ? Number(b) : n]), lay.off)
  if (cmd === 'bLayOff') step(c, now.filter(([id]) => id !== arg), [...lay.off, arg])
  if (cmd === 'bLayAdd') {
    const t = tilesOn(lay.board).find((x) => x.plugin === arg)
    step(c, [...now, [arg, t?.span ?? owned(arg)?.span ?? 1]], lay.off.filter((id) => id !== arg))
  }
}

// ---- what it looks like ---------------------------------------------------------

/** What can be put on this board from here: what was just taken off, and on my
 * own board every app I made that is on it no more. */
function shelf(board: string) {
  const on = new Set(laid(board).map((t) => t.plugin))
  const mine = board === MINE ? madeByMe().filter((o) => o.versions.length && !plugin(o.id)?.team).map((o) => o.id) : []
  return [...new Set([...tilesOn(board).map((t) => t.plugin), ...mine])].filter((id) => !on.has(id) && nameOf(board, id))
}
export function shelfRow(board: string) {
  const ids = laying(board) ? shelf(board) : []
  return ids.length
    ? `<div class="layShelf"><h2>${tr('Apps not on this board')}</h2><div>${ids
        .map((id) => {
          const p = plugin(id)
          const name = E(nameOf(board, id))
          return B(`${p ? mascot(p, 24) : ''}<span class="oneLine">${name}</span>${icon('add', 14, 2.2)}`, 'bLayAdd:' + id, 'pale sm', tr('Put {name} on the board', { name }))
        })
        .join('')}</div></div>`
    : ''
}
/** The tools over a board: the way in, or undo and done. */
export const layTools = (board: string) =>
  laying(board)
    ? pale(icon('undo', 16, 2) + tr('Undo'), 'bLayUndo', !U.lay?.past.length, 'md') + gold(tr('Done'), 'bLayDone', false, 'md')
    : ''
export const layButton = (board: string) =>
  laid(board).length || shelf(board).length ? pale(icon('move', 17) + tr('Change the layout'), 'bLay:' + board, false, 'md') : ''
/** What a box is carried by, and what the arrow keys move it with. */
export const grip = (board: string, t: Tile) =>
  `<button type="button" class="grip" data-grip="${t.plugin}" aria-label="${tr('Move {name}. The arrow keys move it too.', { name: E(nameOf(board, t.plugin)) })}">${dots}</button>`
/** Sizes a box can have on this board. */
export const sizes = (board: string): [string, number][] =>
  [[tr('Normal'), 1], [tr('Wide'), 2], ...(board === MINE ? [[tr('Large'), 3] as [string, number]] : [])] as [string, number][]
/** The strip in a box while it can be moved. */
export function layFoot(board: string, t: Tile) {
  const name = E(nameOf(board, t.plugin))
  return `<div class="foot lay"><b class="oneLine">${name}</b>${segment(
    tr('Size of {name}', { name }),
    sizes(board).map(([label, n]) => [label, `bLaySpan:${t.plugin}:${n}`, Math.max(1, t.span) === n]),
  )}${B(icon('no', 15, 2), 'bLayOff:' + t.plugin, 'off', tr('Take {name} off the board', { name }))}</div>`
}
const dots = `<svg width="12" height="18" viewBox="0 0 12 18" fill="currentColor" aria-hidden="true">${[3, 9, 15].map((y) => `<circle cx="3" cy="${y}" r="1.6"/><circle cx="9" cy="${y}" r="1.6"/>`).join('')}</svg>`
/** Tiles in the order the page already holds them. A frame that changes its
 * place in the document loads again, so on a board that is open a card moves
 * by its number alone. */
export function standing(board: string, tiles: Tile[]): [Tile, number][] {
  const now = [...(field(board)?.children ?? [])].map((x) => (x as HTMLElement).dataset.key)
  const at = (t: Tile) => (now.indexOf(t.plugin) + 1 || 1000) as number
  return tiles.map((t, i): [Tile, number] => [t, i + 1]).sort((a, b) => at(a[0]) - at(b[0]) || a[1] - b[1])
}

// ---- where a card fits ------------------------------------------------------------

const field = (board = U.lay?.board ?? '') => $<HTMLElement>(`.tiles[data-board="${board}"]`)
const cards = (grid: Element) => inOrder(grid).filter((x) => x.matches('.tile'))
const idsIn = (grid: Element) => cards(grid).map((x) => x.dataset.key as string)
type Way = { order: string[]; place: Place }
/** Every order one box can take among the others, and where each puts it. */
function ways(grid: HTMLElement, id: string, now: string[]): Way[] {
  const all = new Map(inOrder(grid).map((x) => [x.dataset.key as string, x]))
  const after = inOrder(grid).filter((x) => !x.matches('.tile'))
  const rest = now.filter((k) => k !== id)
  return Array.from({ length: rest.length + 1 }, (_, i) => {
    const order = [...rest.slice(0, i), id, ...rest.slice(i)]
    return { order, place: placed(grid, [...order.map((k) => all.get(k) as HTMLElement), ...after])[i] }
  })
}
/** The order that brings a box nearest to a point. Of several, the one that
 * leaves the others most as they were. The answer depends on the point alone,
 * so boxes never swap back and forth under a still pointer. */
function nearest(list: Way[], width: number, from: number, x: number, y: number): string[] | null {
  let best = { order: null as string[] | null, far: Infinity, moved: Infinity }
  for (const { order, place } of list) {
    const s = sizeOf(place, width)
    const far = Math.hypot(s.left + s.width / 2 - x, s.top + s.height / 2 - y)
    const moved = Math.abs(list.findIndex((w) => w.order === order) - from)
    if (far < best.far - 1 || (far < best.far + 1 && moved < best.moved)) best = { order, far, moved }
  }
  return best.order
}
const number = (grid: HTMLElement, order: string[]) => {
  for (const x of cards(grid)) x.style.order = String(order.indexOf(x.dataset.key as string) + 1)
  settle(grid, false)
}
const SLIDE = 'cubic-bezier(.2,.8,.2,1)'
/** Boxes slide and stretch from where they were to where a change puts them. */
function glide(grid: HTMLElement | null, change: () => void, skip?: Element) {
  const was = new Map(grid ? inOrder(grid).map((x) => [x, x.getBoundingClientRect()]) : [])
  change()
  if (!grid || quiet()) return
  for (const x of inOrder(grid)) {
    const a = was.get(x)
    if (!a || x === skip) continue
    for (const m of x.getAnimations()) if (m.id === 'glide') m.cancel()
    const b = x.getBoundingClientRect()
    if (!b.width || !b.height) continue
    const [dx, dy] = [a.left - b.left, a.top - b.top]
    const [sx, sy] = [a.width / b.width, a.height / b.height]
    if (Math.abs(dx) + Math.abs(dy) < 2 && Math.abs(sx - 1) + Math.abs(sy - 1) < 0.01) continue
    x.animate(
      [
        { transformOrigin: '0 0', transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})` },
        { transformOrigin: '0 0', transform: 'none' },
      ],
      { id: 'glide', duration: 220, easing: SLIDE },
    )
  }
}

// ---- carrying a card ---------------------------------------------------------------

type Press = { id: string; board: string; pointer: number; x: number; y: number; dx: number; dy: number }
type Lift = Press & { card: HTMLElement; grid: HTMLElement; pane: HTMLElement; mark: HTMLElement; home: string[]; order: string[]; ways: Way[]; frame: number; at: number; moved: boolean; landing: boolean }
let press: Press | null = null
let lift: Lift | null = null
let later: (() => void) | null = null
let swallow = false
/** While a card is in the air the screen under it stays. Drawing it again
 * waits until the card is down. */
export function holdPaint(run: () => void) {
  if (lift) later = run
  return !!lift
}
const within = (n: number, low: number, high: number) => Math.max(low, Math.min(n, Math.max(low, high)))

function raise(c: Controller, p: Press) {
  begin(c, p.board)
  const grid = field(p.board)
  const card = grid && cards(grid).find((x) => x.dataset.key === p.id)
  const pane = grid?.closest<HTMLElement>('.bScroll')
  if (!grid || !card || !pane) return
  const mark = document.createElement('div')
  mark.className = 'tileMark'
  mark.setAttribute('aria-hidden', 'true')
  const home = idsIn(grid)
  lift = { ...p, card, grid, pane, mark, home, order: home, ways: ways(grid, p.id, home), frame: 0, at: 0, moved: true, landing: false }
  // In the air it keeps the size it was picked up with.
  const { width, height } = card.getBoundingClientRect()
  card.style.width = width + 'px'
  card.style.height = height + 'px'
  grid.append(mark)
  card.classList.add('lifted')
  document.body.classList.add('moving')
  try {
    card.setPointerCapture(p.pointer)
  } catch {
    // The press is over already. The next event says so.
  }
  tick()
}
/** Keeps the card under the pointer and the others out of its way. */
function follow(l: Lift) {
  const g = l.grid.getBoundingClientRect()
  const page = (l.grid.closest('.page') ?? l.grid).getBoundingClientRect()
  const [w, h] = [l.card.offsetWidth, l.card.offsetHeight]
  const left = within(l.x - l.dx, page.left, page.right - w) - g.left
  const top = within(l.y - l.dy, page.top, page.bottom - h) - g.top
  const width = widthOf(l.grid)
  const next = nearest(l.ways, width, l.home.indexOf(l.id), left + w / 2, top + h / 2) ?? l.order
  if (next.join() !== l.order.join()) {
    glide(l.grid, () => number(l.grid, next), l.card)
    l.order = next
  }
  const at = [l.card.offsetLeft, l.card.offsetTop]
  l.card.style.transform = `translate(${left - at[0]}px, ${top - at[1]}px)`
  const spot = l.ways.find((x) => x.order.join() === l.order.join())
  if (!spot) return
  const s = sizeOf(spot.place, width)
  l.mark.style.cssText = `left:${s.left}px;top:${s.top}px;width:${s.width}px;height:${s.height}px`
}
/** Near the top or bottom edge the board scrolls along, as fast on a screen
 * that draws 120 times a second as on one that draws 20. */
function tick(now = 0) {
  const l = lift
  if (!l || l.landing) return
  const frames = l.at && now ? Math.min((now - l.at) / (1000 / 60), 6) : 1
  l.at = now
  const box = l.pane.getBoundingClientRect()
  const over = l.y < box.top + EDGE ? l.y - box.top - EDGE : l.y > box.bottom - EDGE ? l.y - box.bottom + EDGE : 0
  const was = l.pane.scrollTop
  if (over) l.pane.scrollTop += within(over / 5, -16, 16) * frames
  if (l.moved || l.pane.scrollTop !== was) follow(l)
  l.moved = false
  l.frame = requestAnimationFrame(tick)
}
const EDGE = 60
/** Puts the card down where its mark is, or back where it came from. */
function land(c: Controller, keep: boolean) {
  const l = lift
  if (!l || l.landing) return
  if (keep) follow(l)
  else {
    glide(l.grid, () => number(l.grid, l.home), l.card)
    l.order = l.home
  }
  l.landing = true
  cancelAnimationFrame(l.frame)
  const a = l.card.getBoundingClientRect()
  l.card.style.transform = l.card.style.width = l.card.style.height = ''
  l.mark.remove()
  const b = l.card.getBoundingClientRect()
  const lay = U.lay
  if (keep && lay && l.order.join() !== l.home.join()) {
    // One that is not drawn, such as a plugin this version does not know,
    // stays next to the one it followed.
    const now = seats(lay.board)
    const mine = now.find(([id]) => id === l.id)
    const rest = now.filter(([id]) => id !== l.id)
    const next = rest.findIndex(([id]) => id === l.order[l.order.indexOf(l.id) + 1])
    if (mine) step(c, next < 0 ? [...rest, mine] : [...rest.slice(0, next), mine, ...rest.slice(next)], lay.off)
  }
  const [dx, dy] = [a.left - b.left, a.top - b.top]
  const still = quiet() || Math.abs(dx) + Math.abs(dy) < 2
  if (!still)
    l.card.animate(
      [
        { transformOrigin: '0 0', transform: `translate(${dx}px, ${dy}px) scale(${a.width / b.width}, ${a.height / b.height})` },
        { transformOrigin: '0 0', transform: 'none' },
      ],
      { duration: 170, easing: SLIDE },
    )
  window.setTimeout(() => lift === l && clear(l), still ? 0 : 170)
}
function clear(l: Lift) {
  cancelAnimationFrame(l.frame)
  l.mark.remove()
  l.card.style.transform = l.card.style.width = l.card.style.height = ''
  l.card.classList.remove('lifted')
  document.body.classList.remove('moving')
  press = lift = null
  const run = later
  later = null
  run?.()
}

/** Moves a card one place by key: to the side or row that way, or past the
 * end of a line to the next one. */
function nudge(c: Controller, id: string, dx: number, dy: number) {
  const lay = U.lay
  const grid = field()
  const card = grid && cards(grid).find((x) => x.dataset.key === id)
  if (!lay || !grid || !card || lift) return
  const now = idsIn(grid)
  const i = now.indexOf(id)
  const width = widthOf(grid)
  const all = ways(grid, id, now)
  const at = all[i].place
  const that = ({ place: p }: Way) =>
    dy ? (p.y - at.y) * dy > 0 : p.y < at.y + at.h && at.y < p.y + p.h && (p.x - at.x) * dx > 0
  const s = sizeOf(at, width)
  const [x, y] = [s.left + s.width / 2 + dx * s.width, s.top + s.height / 2 + dy * s.height]
  const order = nearest(all.filter(that), width, i, x, y) ?? all[i + (dx || dy)]?.order ?? now
  const list = seats(lay.board)
  step(c, [...list].sort((a, b) => order.indexOf(a[0]) - order.indexOf(b[0])), lay.off)
  card.scrollIntoView({ block: 'nearest' })
  c.toast(tr('{name}, place {n} of {total}', { name: nameOf(lay.board, id), n: order.indexOf(id) + 1, total: order.length }))
}
/** Keys while a board is being arranged. True means it was one of them. */
export function layKey(e: KeyboardEvent, c: Controller, change: Change): boolean {
  if (!U.lay) return false
  if (e.key === 'Escape') {
    if (lift) land(c, false)
    else void finish(c, change)
    return true
  }
  if (lift) return false
  if (e.key.toLowerCase() === 'z' && (e.metaKey || e.ctrlKey) && !e.shiftKey) {
    e.preventDefault()
    undo(c)
    return true
  }
  const id = (e.target as HTMLElement).closest?.<HTMLElement>('[data-grip]')?.dataset.grip
  const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]
  if (!id || !way) return false
  e.preventDefault()
  nudge(c, id, way[0], way[1])
  return true
}
/** A card is carried from anywhere on it while the board is being arranged,
 * and otherwise by the strip with its name, which starts arranging. */
export function bindArrange(c: Controller) {
  document.addEventListener('pointerdown', (e) => {
    if (e.button || !e.isPrimary || e.ctrlKey || lift) return
    const t = e.target as HTMLElement
    const card = t.closest<HTMLElement>('.tiles[data-board] > .tile')
    const board = card?.parentElement?.dataset.board
    if (!card || !board || (!laying(board) && !t.closest('.foot'))) return
    const box = card.getBoundingClientRect()
    press = { id: card.dataset.key as string, board, pointer: e.pointerId, x: e.clientX, y: e.clientY, dx: e.clientX - box.left, dy: e.clientY - box.top }
  })
  document.addEventListener('pointermove', (e) => {
    if (!press || e.pointerId !== press.pointer) return
    if (lift) {
      if (!lift.landing) [lift.x, lift.y, lift.moved] = [e.clientX, e.clientY, true]
    } else if (!(e.buttons & 1)) press = null
    else if (Math.hypot(e.clientX - press.x, e.clientY - press.y) > 6) raise(c, { ...press, x: e.clientX, y: e.clientY })
  })
  const over = (keep: boolean) => (e: PointerEvent) => {
    if (!press || e.pointerId !== press.pointer) return
    if (!lift) return void (press = null)
    if (keep) {
      ;[lift.x, lift.y] = [e.clientX, e.clientY]
      // The press that carried a card is not a click on what is under it.
      swallow = true
      window.setTimeout(() => (swallow = false), 50)
    }
    land(c, keep)
  }
  document.addEventListener('pointerup', over(true))
  document.addEventListener('pointercancel', over(false))
  window.addEventListener('blur', () => {
    if (lift) land(c, false)
    else press = null
  })
  window.addEventListener(
    'click',
    (e) => {
      if (!swallow) return
      swallow = false
      e.stopPropagation()
      e.preventDefault()
    },
    true,
  )
  document.addEventListener('selectstart', (e) => press && e.preventDefault())
}
export type { Lay }
