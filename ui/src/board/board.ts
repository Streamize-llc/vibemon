// The boards: mine and each team's. A tile is a plugin with a place, a scope
// and a rhythm; the frame around it is always the app's.
import { I } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S } from '../kit'
import type { Tile } from '../types'
import { mac } from '../buddy/kit'
import { grip, laid, layButton, layFoot, laying, layTools, shelfRow, standing } from './arrange'
import { drawingBug, icon, mascot, plus } from './art'
import { plugin } from './catalog'
import { ALL, keeps, scopeName } from './facts'
import { spot } from './fit'
import { boardShell, flip, gold, pale, small, top } from './shell'
import { MINE, U, tilesOn } from './state'
import { slot } from './runner'
import { theirs } from './share'
import { syncNote } from './teams'
import { boardOf, canEditBoard, canRun, hash, shares, showable, teamAt, teamOf, teams } from './team'
import { againButton, hasFull, readLine, shownTile, widget } from './widget'
import type { View } from '../kit'

/** The page a market plugin's records live on. Its button says where it goes. */
export const fullPage: Record<string, string> = {
  tell: 'home',
  post: 'home',
  wait: 'sessions',
  undone: 'sessions',
  hours: 'activity',
  launch: 'projects',
  type: 'persona',
  weekly: 'weekly',
  near: 'near',
}
const places = (): Record<string, string> => ({
  home: tr('Text posts'),
  sessions: tr('Sessions'),
  activity: tr('Activity'),
  projects: tr('Projects'),
  persona: tr('Work type'),
  weekly: tr('Report'),
  near: tr('Live coders'),
})
/** The one page that shows a plugin's own full view. */
export function fullView(v: View) {
  const tile = tilesOn(MINE).find((t) => t.plugin === v.idx)
  const p = plugin(v.idx)
  if (!p || !hasFull(p))
    return boardShell(
      v,
      `<section class="page">${top(tr('This plugin has no full view.'))}<div>${pale(tr('My board'), 'board')}</div></section>`,
    )
  const x = (tile && shownTile(MINE, tile)) ?? { p, span: 1, scope: p.own?.scope || ALL, crew: '', key: p.id }
  const fresh = tile && !keeps(tile.fresh) ? tile.fresh : 'open'
  const seen = tile && p.own && keeps(tile.fresh) ? tile : { plugin: p.id, fresh, read: 0 }
  const opened = fresh === 'open' && tile?.fresh !== 'open' ? U.fullAt : U.openedAt
  const n = p.own && !p.own.shelf ? (p.own.shown ?? p.own.cur) + 1 : 0
  // Looked at in the market first: nothing typed here stays until it is on a board.
  const end = p.own
    ? `${B(icon('out', 15, 2) + tr('Open in its own window'), 'bWindow:' + p.id, 'again')}${pale(icon('talk', 16) + tr('Change'), `bFix:${MINE}:${p.id}`, false, 'sm')}`
    : `<small>${tr('What you type here stays once it is on your board.')}</small>${gold(tr('Put on my board'), 'bKeepHere:' + p.id)}`
  const head = `${p.own ? B(icon('prev', 15, 2) + tr('My board'), 'board', 'again') : B(icon('prev', 15, 2) + tr('Market'), 'market', 'again')}<i class="cut"></i>${mascot(p, 24)}<b class="oneLine">${E(p.name)}</b>${n ? `<span class="ver">${tr('Version {n}', { n })}</span>` : ''}<small class="oneLine">${readLine(MINE, seen, opened)} · ${E(scopeName(x.scope))}</small>${againButton(MINE, p, seen, opened)}<span class="end">${end}</span>`
  return boardShell(
    v,
    `<section class="fullPage">${widget({ ...x, key: 'f.' + p.id, full: true }, { h: 0, fs: 14 })}</section>`,
    { name: E(p.name), flush: true, head },
  )
}
/** The window a plugin of the person's own has to itself. */
export function ownWindow(id: string) {
  const p = plugin(id)
  const tile = tilesOn(MINE).find((t) => t.plugin === id)
  const seen = tile ?? ({ plugin: id, fresh: 'open', read: 0 } as const)
  const bar = `<header class="ownBar" data-drag><b class="oneLine">${E(p?.name ?? '')}</b>${p ? `<div class="ownRead"><small>${readLine(MINE, seen)}</small>${againButton(MINE, p, seen)}</div>` : ''}${
    mac()
      ? ''
      : `<div class="winCtl">${B('−', 'win:min', '', tr('Minimize'))}${B('□', 'win:zoom', '', tr('Maximize'))}${B('×', 'win:close', 'closeCtl', tr('Close'))}</div>`
  }</header>`
  const o = p?.own
  const x = tile && shownTile(MINE, tile)
  const body =
    p && o && hasFull(p)
      ? widget({ ...(x ?? { p, scope: o.scope || ALL, crew: '' }), span: 2, key: 'w.' + id, full: true }, { h: 0, fs: 14 })
      : `<div class="blankResult"><b>${p ? tr('There is no big screen yet') : tr('This app is gone.')}</b></div>`
  return `<div class="boardHost ownHost" data-pane="0">${bar}<div class="boardApp"><section class="fullPage">${body}</section></div></div>`
}
export const makeTile = (sub: string, say: string, cmd: string, two = false, off = false) =>
  `<button type="button" class="mk" data-key="make" data-do="${cmd}" ${off ? 'disabled' : ''}><span class="mkArt">${drawingBug(two)}<span class="say">${say}</span></span><span class="mkFoot"><span><b>${tr('Make your own')}</b><small>${sub}</small></span><i>${plus('#ffda61')}</i></span></button>`

function tile(board: string, t: Tile, edit: boolean, at: number) {
  const other = theirs(board, t.plugin)
  const own = t.raw || !!other
  const place = `data-key="${t.plugin}" data-size="${t.span}" ${own ? 'data-raw' : ''} ${spot(board, t.plugin, at)}`
  const move = edit && laying(board)
  if (other)
    return `<article class="tile" ${place}>${move ? grip(board, t) : ''}<div class="viz page">${slot({ path: `/team/${teamOf(board)}/${t.plugin}`, at: hash(other.page ?? ''), name: E(other.name ?? ''), key: board + '.' + t.plugin })}</div>
 ${move ? layFoot(board, t) : `<div class="foot"><span class="name"><b class="oneLine">${E(other.name ?? '')}</b><small class="oneLine">${other.who ? tr('Made by {name}', { name: E(other.who) }) : tr('Made by a teammate')}</small></span>${edit ? small(tr('Take off'), `bOff:${board}:${t.plugin}`, tr('Take {name} off the board', { name: E(other.name ?? '') })) : ''}</div>`}</article>`
  const x = shownTile(board, t)
  if (!x) return ''
  const inTeam = board !== MINE
  const go = fullPage[x.p.own?.base || x.p.id]
  // A plugin that draws its own full view opens that. The others go to the
  // page their records live on, and say which.
  const more = inTeam
    ? ''
    : hasFull(x.p)
      ? small(icon('tiles', 15) + `<span>${tr('Full view')}</span>`, `full:${t.plugin}`, tr('Open {name} in full', { name: E(x.p.name) }))
      : go
        ? small(`<span>${places()[go]}</span>` + icon('go', 12, 2.2), go, tr('Go to {page}', { page: places()[go] }), 'goes')
        : ''
  return `<article class="tile ${U.just === board + '.' + t.plugin ? 'just' : ''}" ${place}>${move ? grip(board, t) : ''}${widget({ ...x, span: Math.max(2, t.span) }, { h: 0, fs: 0 })}
 ${move ? layFoot(board, t) : `<div class="foot">${B(`<b class="oneLine">${E(x.p.name)}</b><small class="oneLine">${x.p.opens ? E(x.p.line) : readLine(board, t, U.openedAt, true)}${t.scope === ALL ? '' : ' · ' + E(scopeName(x.scope, inTeam))}</small>`, `plugin:${t.plugin}:${board}`, 'name')}${x.p.opens ? '' : againButton(board, x.p, t)}${more}${edit && !x.p.opens ? small(icon('talk', 15) + `<span>${tr('Change')}</span>`, `bFix:${board}:${t.plugin}`, tr('Change {name}', { name: E(x.p.name) })) : ''}</div>`}</article>`
}
/** The boxes of a board, and behind them the one that makes a new one. */
export const grid = (board: string, make: string, edit = true) =>
  `<div class="tiles ${edit && laying(board) ? 'laying' : ''}" data-grid="${board}" ${edit ? `data-board="${board}"` : ''}>${standing(board, laid(board))
    .map(([t, at]) => tile(board, t, edit, at))
    .join('')}${make && make.replace('data-key="make"', `data-key="make" ${spot(board, 'make', 999)}`)}</div>${edit ? shelfRow(board) : ''}`

export function myBoard(v: View) {
  const tools =
    layTools(MINE) ||
    layButton(MINE) +
    pale(icon('chain', 17) + tr('Share the layout'), 'bLayout', false, 'md') +
    pale(icon('shelf', 17) + tr('Find in the market'), 'market', false, 'md')
  const make = makeTile(
    tr('Say it and it draws from your records'),
    tr('Show only the days that failed'),
    'bNew:' + MINE,
    false,
    laying(MINE),
  )
  const empty =
    !S.R.projects.length && !S.R.live.scanning
      ? `<div class="noticeBox"><div><b>${tr('No records to read yet')}</b><small>${tr('Choose the projects you work on and the tiles fill in.')}</small></div>${B(tr('Choose projects'), 'pref:projects', 'gold md')}</div>`
      : ''
  return boardShell(
    v,
    `<section class="page">${top(tr('My board'), laying(MINE) ? tr('Drag a card to where you want it.') : '', tools)}${empty}${grid(MINE, make)}</section>`,
  )
}
export function teamBoard(v: View) {
  const t = teamAt(U.team)
  if (!t)
    return boardShell(
      v,
      `<section class="page">${top(tr('Team board'))}<p class="plain">${teams().state === 'ok' ? tr('That team is gone.') : tr('Connect to see your teams.')}</p></section>`,
    )
  const n = t.members.length
  const waits = t.members.reduce((sum, m) => sum + m.waiting.length, 0)
  const board = boardOf(t.id)
  const edit = canEditBoard(t)
  const move = edit && laying(board)
  const tools =
    (move && layTools(board)) ||
    (edit ? layButton(board) : '') +
    pale(I('team') + (canRun(t) ? tr('Invite people') : tr('Members')), 'tPage:people', false, 'md') +
    pale(icon('shelf', 17) + tr('Find in the market'), 'market', false, 'md')
  return boardShell(
    v,
    `<section class="page">${top(
      tr('Team board'),
      move
        ? tr('The whole team sees the layout you leave here.')
        : trn(n, '{n} person', '{n} people') + (waits ? ' · ' + trn(waits, '{n} thing is stuck', '{n} things are stuck') : ''),
      tools,
    )}
 ${sharing(t)}
 ${grid(board, edit ? makeTile(tr('Draw what the team looks at together'), tr('Show who is stuck'), 'bNew:' + board, true, move) : '', edit)}</section>`,
  )
}
const sharing = (t: NonNullable<ReturnType<typeof teamAt>>) =>
  `<div class="sharing"><div><b>${tr('What the team sees of my records')}</b><small>${tr('Only a summary of the projects you turn on goes up. Conversations and code never do.')}</small>${syncNote()}</div><div class="flips">${
    showable()
      .map((p) => flip(E(p.name), `tShow:${t.id}:${p.id}`, shares(t, p)))
      .join('') || `<small>${tr('No projects chosen')}</small>`
  }</div></div>`
