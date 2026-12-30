// The first screen of making something: say it, choose how it looks, or copy
// one that is already made. No modes and no blocks to put together.
import { tr } from '../i18n'
import { B, E, S, type View } from '../kit'
import type { Controller } from '../buddy/controls'
import { aiButton, aiMenu, menuMask } from './ai'
import { icon, place as bugAt } from './art'
import { ALL, read } from './facts'
import { canMake } from './make'
import { boardShell, pressed } from './shell'
import { U } from './state'
import { workshopLine } from './workshop'

const r = (x: number, y: number, w: number, h: number, f: string) => `<path d="M${x} ${y}h${w}v${h}h-${w}z" fill="${f}"/>`
const svg = (w: number, h: number, body: string) =>
  `<svg width="100%" height="100%" viewBox="0 0 ${w} ${h}" preserveAspectRatio="xMidYMid slice" shape-rendering="crispEdges" aria-hidden="true">${body}</svg>`
const week = [20, 95, 140, 60, 180, 120, 8]

export const feels = () => [
  { name: tr('Like an old game'), say: tr('Draw it like an old game.') },
  { name: tr('Like a neon sign'), say: tr('Draw it like a neon sign.') },
  { name: tr('Like a newspaper'), say: tr('Draw it like a newspaper.') },
]
/** Sky, far town, wall, light, the busiest day, street, bug, its eyes. */
const arts = [
  ['#211f4e', '#2e2a66', '#565284', '#ffe897', '#ff7a3d', '#17163a', '#ffda61', '#fffef5', '#211e19'],
  ['#a9c23f', '#8fab35', '#2d5a2d', '#e6ee9c', '#123512', '#2d5a2d', '#123512', '#e6ee9c', '#123512'],
  ['#0d0a14', '#1b1430', '#2b1a4d', '#4df3e2', '#ff3f97', '#050308', '#ffe94d', '#0d0a14', '#4df3e2'],
  ['#f1ece0', '#ddd5c3', '#4a453c', '#f1ece0', '#b3341f', '#211e19', '#211e19', '#fffef5', '#211e19'],
]
const plainArt = () =>
  svg(
    396,
    150,
    `${r(0, 0, 396, 150, '#ffe897')}<rect x="60" y="22" width="276" height="150" rx="14" fill="#fffdf8" shape-rendering="auto"/>${r(80, 42, 92, 13, '#211e19')}${week
      .map((n, i) => r(80 + i * 34, 150 - Math.max(4, n * 0.4), 28, 90, i === 4 ? '#ffda61' : '#e6e1d4'))
      .join('')}${bugAt(286, 38, 1.35, '#211e19')}`,
  )
function ownArt(feel: number) {
  const [sky, far, wall, lit, hot, street, bug, eye, pup] = arts[feel + 1]
  const base = 132
  let s = r(0, 0, 396, 150, sky)
  for (const [x, h] of [[8, 64], [44, 86], [70, 50], [316, 70], [352, 46]]) s += r(x, base - h, 32, h, far)
  s += r(330, 20, 20, 4, lit) + r(326, 24, 28, 16, lit) + r(330, 40, 20, 4, lit)
  for (const [x, y] of [[24, 18], [60, 34], [120, 14], [298, 16], [372, 60], [240, 10]]) s += r(x, y, 3, 3, lit)
  week.forEach((n, i) => {
    const h = Math.max(10, Math.round((n * 0.46) / 4) * 4)
    const x = 68 + i * 38
    s += r(x, base - h, 30, h, i === 4 ? hot : wall)
    for (let y = base - h + 6; y < base - 8; y += 10)
      for (let k = 0; k < 3; k++) if ((i * 7 + y + k * 5) % 4) s += r(x + 5 + k * 8, y, 4, 5, i === 4 ? sky : lit)
  })
  return svg(396, 150, s + r(0, base, 396, 18, street) + bugAt(224, base - 84 - 19, 0.98, bug, eye, pup))
}

export type Sample = { id: string; name: string; mine: string; line: string; chips: string[] }
export const samples = (): Sample[] => [
  {
    id: 'first10',
    name: tr('First ten members'),
    mine: tr('My first ten members'),
    line: tr('From found to joined'),
    chips: [tr('Make the top mint'), tr('Aim for thirty people'), tr('Tell me when someone waits for three days')],
  },
  {
    id: 'cockpit',
    name: tr('Today’s cockpit'),
    mine: tr('My cockpit'),
    line: tr('To-dos and waiting sessions'),
    chips: [tr('Make the focus time 50 minutes'), tr('Paint the focus time yellow'), tr('Tell me at 9 what is left today')],
  },
  {
    id: 'building',
    name: tr('Vibe building'),
    mine: tr('My vibe building'),
    line: tr('A floor for each project'),
    chips: [tr('Add a lift between the floors'), tr('Make it rain sometimes'), tr('Put a garden on the roof')],
  },
]
const colours = ['#a93a1e', '#305b4c', '#603cab', '#35568b', '#8a5a12']
const pictures: Record<string, () => string> = {
  first10: () =>
    svg(
      262,
      104,
      r(0, 0, 262, 104, '#fffdf8') +
        r(0, 0, 262, 46, '#ffda61') +
        r(0, 38, 262, 8, '#f0bd2d') +
        r(12, 9, 74, 7, '#211e19') +
        Array.from({ length: 10 }, (_, i) => bugAt(13 + i * 24.4, 24, 0.86, i < 4 ? colours[i] : '#e3a91c')).join('') +
        [3, 2, 2, 1]
          .map((n, i) => r(12 + i * 61, 54, 54, 2, ['#cbbfa9', '#e3a91c', '#84bfa2', '#26694f'][i]) + Array.from({ length: n }, (_, k) => r(12 + i * 61, 60 + k * 15, 54, 12, '#f1ede1') + r(16 + i * 61, 64 + k * 15, 26, 3, '#8a8272')).join(''))
          .join(''),
    ),
  cockpit: () =>
    svg(
      262,
      104,
      r(0, 0, 262, 104, '#c8d2dc') +
        r(0, 0, 76, 51, '#f3f7fa') +
        r(0, 52, 76, 52, '#f3f7fa') +
        r(77, 0, 108, 63, '#f3f7fa') +
        r(77, 64, 53, 40, '#f3f7fa') +
        r(131, 64, 54, 40, '#ffe299') +
        r(186, 0, 76, 104, '#f3f7fa') +
        [r(10, 14, 5, 24, '#17212e'), r(20, 14, 12, 24, '#17212e'), r(24, 19, 4, 14, '#f3f7fa'), r(37, 20, 3, 3, '#17212e'), r(37, 29, 3, 3, '#17212e'), r(45, 14, 5, 24, '#17212e'), r(55, 14, 12, 24, '#17212e'), r(59, 19, 4, 14, '#f3f7fa')].join('') +
        r(10, 70, 54, 6, '#d3dce5') +
        r(10, 70, 34, 6, '#ff7b3d') +
        r(10, 82, 24, 11, '#ff7b3d') +
        [0, 1, 2].map((i) => r(85, 9 + i * 18, 13, 9, i ? '#17212e' : '#b33a07') + r(103, 10 + i * 18, 50, 4, '#17212e') + r(103, 16 + i * 18, 30, 3, '#8b99a8') + r(162, 9 + i * 18, 16, 10, '#17212e')).join('') +
        [16, 26, 10, 30, 20].map((h, i) => r(84 + i * 9, 98 - h, 7, h, i === 3 ? '#ff7b3d' : '#17212e')).join('') +
        r(138, 72, 38, 3, '#9a8240') +
        r(138, 80, 28, 3, '#9a8240') +
        [0, 1, 2, 3].map((i) => r(194, 10 + i * 23, 10, 10, i ? '#8b99a8' : '#0b6e58') + (i ? r(196, 12 + i * 23, 6, 6, '#f3f7fa') : '') + r(210, 13 + i * 23, 42 - i * 6, 4, '#17212e')).join(''),
    ),
  building: () =>
    svg(
      262,
      104,
      r(0, 0, 262, 104, '#211f4e') +
        [[14, 14], [52, 30], [30, 52], [238, 18], [222, 44], [248, 66]].map(([x, y]) => r(x, y, 3, 3, '#ffe897')).join('') +
        [[0, 60, 24], [28, 72, 20], [214, 64, 22], [240, 50, 22]].map(([x, y, w]) => r(x, y, w, 50, '#2e2a66')).join('') +
        r(54, 0, 154, 104, '#5b5596') +
        ['#ffda61', '#bfe6d3', '#e1d7ff']
          .map((f, i) => r(60, 2 + i * 34, 142, 30, f) + r(60, 24 + i * 34, 142, 8, '#00000022') + bugAt(74 + i * 12, 7 + i * 34, 1, ['#c8553d', '#35568b', '#305b4c'][i]) + r(98 + i * 12, 17 + i * 34, 26, 3, '#6b4326') + r(106 + i * 12, 7 + i * 34, 14, 9, '#211e39') + (i !== 1 ? bugAt(146, 7 + i * 34, 1, i ? '#603cab' : '#35568b') : r(150, 8 + i * 34, 22, 12, '#fffdf4')))
          .join(''),
    ),
}

/** Two things worth asking for, from this person's own week. */
export function quick(): { name: string; text: string }[] {
  const fails = read.fails(ALL).total > 0
  return [
    fails
      ? { name: tr('See the days tests failed'), text: tr('I want to see which days my tests failed, and where') }
      : { name: tr('See when I work the most'), text: tr('I want to see the hours when I work the most') },
    { name: tr('See what is left before launch'), text: tr('I want to see at a glance what is left before the launch') },
  ]
}

const look = (key: 'plain' | 'own', art: string, name: string, note: string) =>
  pressed(
    B(
      `<span class="pic">${art}</span><span class="foot"><span><b>${name}</b><small>${note}</small></span><i class="dot"></i></span>`,
      'bLook:' + key,
      'lookPick',
    ),
    U.look === key,
  )

export function starting(v: View) {
  const none = canMake()
    ? ''
    : `<div class="infoBox">${tr('Drawing something new needs Claude Code or Codex on this computer. Install one and sign in once.')}</div>`
  const empty = !U.text.trim()
  const chips = quick()
    .map((q, i) => B(q.name, 'bQuick:' + i, 'pale sm'))
    .join('')
  const own =
    U.look === 'own'
      ? `<div class="feels"><small>${tr('Choose a feel, or just write it above')}</small>${feels()
          .map((f, i) => pressed(B(f.name, 'bFeel:' + i), U.feel === i))
          .join('')}</div>`
      : ''
  return boardShell(
    v,
    `<section class="starting"><h1>${tr('What shall we make?')}</h1>${none}
 <div class="wishBox"><textarea rows="2" data-say aria-label="${tr('What you want to make')}" placeholder="${tr('e.g. I want to see at a glance what is left before the launch')}" maxlength="600">${E(U.text)}</textarea><div class="row">${chips}<span class="holder">${aiButton('start')}${aiMenu('start')}</span>${B(tr('Make this') + icon('up', 16, 2.3), 'bStart', 'gold needsWords', '', empty || !canMake())}</div></div>${workshopLine()}
 <div class="askRow"><h2>${tr('How should it look?')}</h2><small>${U.look ? tr('You can change it any time after it is made') : tr('It takes the Vibemon look if you skip this. You can change it later')}</small></div>
 <div class="looks">${look('plain', plainArt(), tr('Vibemon look'), tr('Fits the app as it is'))}${look('own', ownArt(U.feel), tr('My own style'), tr('Anything you say'))}</div>${own}
 <h2 class="lone">${tr('No idea yet? Copy one of these and change it')}</h2>
 <div class="samples">${samples()
   .map((s) => B(`<span class="pic">${pictures[s.id]()}</span><span class="name"><b>${s.name}</b><small>${s.line}</small></span>`, 'bCopy:' + s.id, 'samplePick'))
   .join('')}</div>${menuMask()}</section>`,
    { flush: true },
  )
}
export function choose(c: Controller, cmd: string, arg: string) {
  if (cmd === 'bLook') {
    U.look = arg === 'own' ? 'own' : 'plain'
    if (U.look === 'plain') U.feel = -1
  }
  if (cmd === 'bFeel') U.feel = U.feel === Number(arg) ? -1 : Number(arg)
  if (cmd === 'bQuick') U.text = quick()[Number(arg)]?.text ?? U.text
  c.paint(true)
}
/** What goes to the tool as the person's first words. */
export function firstWords() {
  const said = U.text.trim()
  const feel = U.look === 'own' ? feels()[U.feel]?.say : ''
  return feel ? `${/[.!?。]$/.test(said) ? said : said + '.'} ${feel}` : said
}
/** The accounts are read when the screen opens, so the list is there. */
export const greet = (c: Controller) => {
  if (!S.R.live.accounts.length || S.R.live.accounts.some((a) => a.state === 'checking')) void c.native('accounts', '')
}
