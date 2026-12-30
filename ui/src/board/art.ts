// Pictures the boards share: the bug in its colours, and the "make it" card.
import { bugPath } from '../art'

export const eyes = [
  'M8 9.5h2v2H8zM15 9.5h2v2h-2z',
  'M9 9.5h2v2H9zM16 9.5h2v2h-2z',
  'M6 9.5h2v2H6zM13 9.5h2v2h-2z',
  'M8 8h2v2H8zM15 8h2v2h-2z',
]
const open = 'M6 8h5v5H6zM13 8h5v5h-5z'
const shut = 'M6 11h5v1H6zM13 11h5v1h-5z'
const face = (body: string, look: number) =>
  `<path d="${bugPath}" fill="${body}"/><path d="${look < 0 ? shut : open}" fill="#fffef5"/>${look < 0 ? '' : `<path d="${eyes[look]}" fill="#211e19"/>`}`
/** A bug of one colour. `look` below zero is asleep. */
export const critter = (body = 'currentColor', look = 0, cl = '') =>
  `<svg class="critter ${cl}" viewBox="0 0 23 20" aria-hidden="true">${face(body, look)}</svg>`
/** A plugin's round corner icon: the bug on the plugin's own ground. */
export const mascot = (p: { g: string; b: string; e: string; look: number }, size: number, round = '27%') =>
  `<svg class="plugIcon" width="${size}" height="${size}" viewBox="-6 -7.5 35 35" aria-hidden="true" style="border-radius:${round};background:${p.g}"><path d="${bugPath}" fill="${p.b}"/><path d="${open}" fill="${p.e}"/><path d="${eyes[p.look]}" fill="${p.b}"/></svg>`
/** One person, as a bug in their colour. */
export const person = (body: string, size: number) =>
  `<svg class="plugIcon person" width="${size}" height="${size}" viewBox="-6 -7.5 35 35" aria-hidden="true">${face(body, 0)}</svg>`
export const crewColors = ['#603cab', '#305b4c', '#a93a1e', '#35568b', '#8a5a12', '#7a2f55']

export const place = (x: number, y: number, z: number, body: string, eye = '#fffef5', pupil = '#211e19') =>
  `<g transform="translate(${x} ${y}) scale(${z})"><path d="${bugPath}" fill="${body}"/><path d="${open}" fill="${eye}"/><path d="M9 8h2v2H9zM16 8h2v2h-2z" fill="${pupil}"/></g>`
const bar = (i: number, h: number, fill: string, cl = '') =>
  `<path class="${cl}" d="M${162 + i * 28} ${148 - h}h20v${h}h-20z" fill="${fill}"/>`
const plan = (i: number, h: number) =>
  `<path d="M${163 + i * 28} ${149 - h}h18v${h - 1}h-18z" fill="none" stroke="#8a6a0c" stroke-width="2" stroke-dasharray="4 4"/>`
export const drawingBug = (two = false) =>
  `<svg width="314" height="168" viewBox="0 0 314 168" shape-rendering="crispEdges" aria-hidden="true"><path d="M20 60h4v4h-4zM16 64h4v4h-4zM24 64h4v4h-4zM20 68h4v4h-4zM232 40h4v4h-4zM228 44h4v4h-4zM236 44h4v4h-4zM232 48h4v4h-4z" fill="#fffdf4"/>${bar(0, 28, '#211e19')}${bar(1, 52, '#211e19')}${bar(2, 36, '#fffdf4')}${plan(3, 64)}${bar(3, 64, '#d8431f')}${plan(4, 80)}${bar(4, 80, '#211e19', 'draw')}<g class="pencil"><path d="M232 66h8v8h-8zM240 58h8v8h-8zM248 50h8v8h-8z" fill="#fffdf4"/><path d="M224 74h8v8h-8z" fill="#211e19"/><path d="M256 42h8v8h-8z" fill="#d8431f"/></g>${two ? place(78, 96, 2.6, '#603cab') : ''}${place(two ? 26 : 40, 84, 3.2, '#211e19')}</svg>`
export const plus = (fill: string, size = 16) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 11 11" shape-rendering="crispEdges" aria-hidden="true"><path d="M4 0h3v4h4v3H7v4H4V7H0V4h4z" fill="${fill}"/></svg>`

// Icons the shared set does not have, on the same 24-unit grid.
const extra = {
  shelf: 'M3 14h5l2 3h4l2-3h5M3 14l3-10h12l3 10v6H3z',
  tiles: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  chain: 'M9 15l6-6M11 6l2-2a4.5 4.5 0 016 6l-2 2M13 18l-2 2a4.5 4.5 0 01-6-6l2-2',
  socket: 'M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4',
  add: 'M12 4v16M4 12h16',
  go: 'M9 5l7 7-7 7',
  prev: 'M15 5l-7 7 7 7',
  up: 'M12 20V5M5 12l7-7 7 7',
  down: 'M5 9l7 7 7-7',
  talk: 'M12 4a8.5 7.5 0 110 15c-1.3 0-2.5-.2-3.6-.7L4 20l1.4-3.6A7 7 0 013.5 11.500A8.500 7.500 0 0112 4z',
  bell: 'M6 16V10a6 6 0 0112 0v6l2 2H4zM10 21h4',
  aim: 'M12 3v4M12 17v4M3 12h4M17 12h4M18 12a6 6 0 11-12 0 6 6 0 0112 0',
  yes: 'M5 12l5 5L20 7',
  no: 'M6 6l12 12M18 6L6 18',
  move: 'M12 3v18M3 12h18M9.5 5.5L12 3l2.5 2.5M9.5 18.5L12 21l2.5-2.5M5.5 9.5L3 12l2.5 2.5M18.5 9.5L21 12l-2.5 2.5',
  undo: 'M8 5L4 9l4 4M4 9h10a5.5 5.5 0 010 11h-4',
  out: 'M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 01-1 1H5a1 1 0 01-1-1V7a1 1 0 011-1h5',
}
export const icon = (k: keyof typeof extra, size = 16, weight = 1.75) =>
  `<svg class="i" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${weight}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${extra[k]}"/></svg>`
