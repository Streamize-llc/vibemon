// Puts the boxes of a board where `boxes` says and gives each its ground.
// The page keeps its own order: a frame that moves in it would load again.
import { $$ } from '../kit'
import { owned } from './catalog'
import { pack, sizeOf, touch, type Box, type Place, type Size } from './boxes'
import { assign, homeOf } from './tones'

/** A few lines of figures or a narrow slip read well in less room. */
const SLIM = ['run', 'receipt', 'limit', 'neonclock', 'undone', 'agree', 'loop', 'worth', 'fails', 'school', 'grow', 'wrap', 'night', 'away', 'type']
/** A scene, or sentences, want more. */
const ROOMY = ['launch', 'chat', 'pet', 'tell', 'post', 'weekly', 'building', 'cockpit', 'now', 'office', 'sheet', 'stand', 'rule', 'news', 'king', 'subway', 'twait', 'tnow']
/** Pages people make were checked at this width and wider. */
const PROVED = 280
const MAKE: Box = { size: 1, want: 170, need: 150, last: true }
function boxOf(el: HTMLElement): Box {
  const id = el.dataset.key ?? ''
  if (el.matches('.mk')) return MAKE
  const size = (Number(el.dataset.size) || 1) as Size
  const o = owned(id)
  // A page someone made may be drawn for the usual height only. A large box as
  // wide as this shows it at just that height, so nothing is left under it.
  if (size > 2) return o && !o.shelf ? { size, want: 590, need: 574 } : { size, want: 470, need: 420 }
  if (size > 1) return { size, want: 640, need: 440 }
  const known = o && !o.shelf ? o.base : id
  return { size, want: SLIM.includes(known) ? 285 : ROOMY.includes(known) ? 400 : 330, need: o && !o.shelf ? PROVED : 264 }
}

const widths = new WeakMap<HTMLElement, number>()
const watch = new ResizeObserver((rows) => {
  for (const { target, contentRect } of rows) {
    const grid = target as HTMLElement
    const width = Math.round(contentRect.width)
    if (!width || widths.get(grid) === width) continue
    widths.set(grid, width)
    // After this turn, or the change of height would call right back.
    requestAnimationFrame(() => {
      if (!grid.isConnected || grid.querySelector('.lifted')) return
      settle(grid)
      grid.dispatchEvent(new Event('settled'))
    })
  }
})
export const widthOf = (grid: HTMLElement) => {
  let width = widths.get(grid)
  if (!width) {
    width = Math.round(grid.clientWidth)
    if (width) widths.set(grid, width)
    watch.observe(grid)
  }
  return width
}
/** The boxes in the order a person reads them. */
export const inOrder = (grid: Element) =>
  [...grid.children].filter((x): x is HTMLElement => x.matches('.tile, .mk')).sort((a, b) => Number(a.style.order) - Number(b.style.order))
/** Where every box would be in this order. */
export const placed = (grid: HTMLElement, order: HTMLElement[]) => pack(order.map(boxOf), widthOf(grid))

/** What the last look at a board gave each box, so that drawing the screen
 * again leaves them where they are. */
const spots = new Map<string, { area: string; zoom: string; tone: string }>()
const keyOf = (board: string, id: string) => board + '.' + id
/** The attributes of one box in the markup. */
export function spot(board: string, id: string, at: number) {
  const s = spots.get(keyOf(board, id))
  return `style="order: ${at};${s ? ` grid-area: ${s.area};${s.zoom ? ` --z: ${s.zoom};` : ''}` : ''}"${s?.tone ? ` data-tone="${s.tone}"` : ''}`
}
/** A page in a tall box is drawn as large as the box allows. */
const zoom = (p: Place, width: number) => {
  if (p.h < 3) return ''
  const box = sizeOf(p, width)
  return Math.max(1, Math.min(box.height / 168, box.width / PROVED, 2.05)).toFixed(3)
}
const dark = new Set<string>()
/** Remembers which pages stand on a dark ground of their own. True when the
 * board has to be coloured again for it. */
export function wornDark(f: Element, is: boolean) {
  const id = f.closest<HTMLElement>('.tiles > .tile')?.dataset.key
  if (!id || dark.has(id) === is) return false
  if (is) dark.add(id)
  else dark.delete(id)
  const o = owned(id)
  return !!o && !o.shelf
}
/** Lays the boxes out and, unless one is being carried, colours them. */
export function settle(grid: HTMLElement, colour = true) {
  const width = widthOf(grid)
  if (!width) return
  const board = grid.dataset.grid ?? ''
  const all = inOrder(grid)
  const places = pack(all.map(boxOf), width)
  const tiles = all.filter((x) => x.matches('.tile'))
  const homes = tiles.map((x) => {
    const id = x.dataset.key ?? ''
    const o = owned(id)
    return 'raw' in x.dataset ? '' : homeOf(id, o?.base, !!o && !o.shelf && dark.has(id))
  })
  const tones = colour ? assign(homes, tiles.map((_, i) => tiles.slice(0, i).flatMap((_, j) => (touch(places[j], places[i]) ? [j] : [])))) : []
  all.forEach((el, i) => {
    const p = places[i]
    const area = `${p.y + 1} / ${p.x + 1} / span ${p.h} / span ${p.w}`
    const z = zoom(p, width)
    if (el.style.gridArea !== area) el.style.gridArea = area
    // One in the air keeps its size, and so does the page in it.
    if (!el.matches('.lifted') && el.style.getPropertyValue('--z') !== z) z ? el.style.setProperty('--z', z) : el.style.removeProperty('--z')
    const tone = colour ? (tones[i] ?? '') : (el.dataset.tone ?? '')
    if ((el.dataset.tone ?? '') !== tone) tone ? (el.dataset.tone = tone) : delete el.dataset.tone
    spots.set(keyOf(board, el.dataset.key ?? ''), { area, zoom: z, tone })
  })
}
export const settleAll = () => {
  for (const grid of $$('.tiles[data-grid]')) settle(grid)
}
