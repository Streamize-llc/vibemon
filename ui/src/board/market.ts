// The market and a plugin's own page.
import { I } from '../art'
import { tr } from '../i18n'
import { B, E, S, type View } from '../kit'
import type { FreshKind, OwnPlugin, Tile } from '../types'
import { makeTile } from './board'
import { icon, mascot, critter } from './art'
import { sizes } from './arrange'
import { catalog, firstScope, goals, isMine, plugin, sized, type Plugin } from './catalog'
import { ALL, inScope, projects7, read, scopeName } from './facts'
import { phoneLine } from './make'
import { freshHow, freshWord, pacePicker } from './pace'
import { phoneStop } from './share'
import { FIRST } from './shelf'
import { boardShell, gold, options, pale, pressed, switchRow, top } from './shell'
import { MINE, U, homes, onBoard, type Pick } from './state'
import { boardOf, canEditBoard, teamAt, teamOf, teams } from './team'
import { inTerminal, terminalLine } from './terminal'
import { hasFull, widget, type Shown } from './widget'

export function market(v: View) {
  const goal = U.goal
  const chips = `<div class="goals" role="group" aria-label="${tr('Purpose')}">${goals()
    .map(([k, t]) => pressed(B(t, 'bGoal:' + k), goal === k))
    .join('')}</div>`
  const all = catalog()
  const make = makeTile(tr('Say it if what you want is not here'), tr('Show only the days that failed'), 'bNew:' + MINE)
  const rows = (list: Plugin[], first = '') => `<div class="tiles shelf">${first}${list.map(card).join('')}</div>`
  const some = (name: string, list: Plugin[]) => (list.length ? `<h2 class="goalName">${name}</h2>${rows(list)}` : '')
  // Under one purpose there is one list. Together they are too many for that.
  const list =
    goal === 'all'
      ? rows(FIRST.map((id) => all.find((p) => p.id === id)!), make) +
        goals()
          .slice(1)
          .map(([k, t]) => some(t, all.filter((p) => p.goal === k && !FIRST.includes(p.id))))
          .join('')
      : rows(all.filter((p) => p.goal === goal), make)
  return boardShell(
    v,
    `<section class="page tight">${top(tr('Market'), '', '').replace('</h1>', `</h1><p>${tr('See it with your own records before you put it on a board.')}</p>`).replace(/<\/div>$/, chips + '</div>')}
 ${hint()}
 ${list}</section>`,
  )
}
/** Something in this week's records that one of the plugins shows. */
function hint() {
  const f = read.fails(ALL)
  if (f.total < 3 || homes('fails').length || S.R.board.own.some((o) => o.base === 'fails' && homes(o.id).length)) return ''
  const worst = f.rows[0]
  return `<div class="darkBar">${critter('#ffda61', 1)}<div><b>${tr('Tests in {project} failed {n} times this week', { project: E(worst.name), n: worst.n })}</b><small>${tr('“{name}” shows which day and which project.', { name: E(plugin('fails')!.name) })}</small></div>${gold(tr('See it'), 'plugin:fails')}</div>`
}
function card(p: Plugin) {
  const has = homes(p.id).length > 0
  const crew = p.team ? (teams().list[0]?.id ?? '') : ''
  return `<article class="tile" data-key="${p.id}">${widget({ p, span: 1, scope: ALL, crew, key: 'm.' + p.id }, { h: 168, fs: 13 })}
 <div class="about">${B(E(p.name), 'plugin:' + p.id, 'name')}<p>${E(p.line)}</p>${p.by ? `<b>${p.by}</b>` : ''}<div><small>${p.id === 'limit' ? tr('Whole account') : p.opens ? tr('Other people') : scopeName(ALL, p.team)} · ${p.full ? tr('has a full view') : freshWord(p.fresh)}</small>${B(has ? tr('See') : tr('Install'), has ? 'plugin:' + p.id : 'bInstall:' + p.id, has ? 'pale sm' : 'gold sm', (has ? tr('Open {name}', { name: E(p.name) }) : tr('Install {name}', { name: E(p.name) })))}</div></div></article>`
}

/** The boards a plugin may go on. */
export const places = (p: Plugin): [string, string][] => [
  ...(p.team ? [] : ([[MINE, tr('My board')]] as [string, string][])),
  ...teams()
    .list.filter((t) => !p.opens && canEditBoard(t))
    .map((t): [string, string] => [boardOf(t.id), t.name]),
]
export const boardName = (board: string) =>
  board === MINE ? tr('My board') : (teamAt(teamOf(board))?.name ?? tr('Team board'))
/** What is chosen on a plugin's page: the tile's own settings once it is on
 * a board, and until then what the person picked. */
export function chosen(p: Plugin, board: string): Pick {
  const at = U.pick && U.pick.id === p.id ? U.pick.board : board || homes(p.id)[0] || places(p)[0]?.[0] || MINE
  const t = onBoard(at, p.id)
  if (t) return { board: at, scope: t.scope, fresh: t.fresh, span: sized(t.span) }
  return U.pick && U.pick.id === p.id
    ? U.pick
    : { board: at, scope: p.fixed ? ALL : firstScope(p), fresh: p.fresh, span: p.span }
}
export const freshes = (p: Plugin): FreshKind[] =>
  p.own || p.fresh === 'month' ? ['now', 'turn', 'open', 'night', 'week', 'month'] : ['now', 'turn', 'open', 'night', 'week']
export function detail(v: View) {
  const p = plugin(v.idx)
  if (!p)
    return boardShell(
      v,
      `<section class="page">${top(tr('That plugin is gone.'))}<div>${pale(tr('Go to the market'), 'market')}</div></section>`,
    )
  const c = chosen(p, v.key)
  const on = !!onBoard(c.board, p.id)
  const where = places(p)
  const tick = (text: string) => `<li>${icon('yes', 15, 2.2)}<span>${text}</span></li>`
  const costly = p.uses && S.R.settings.engine > 0 && ['now', 'turn', 'open'].includes(c.fresh)
  const crew = teamOf(c.board) || (p.team ? (teams().list[0]?.id ?? '') : '')
  const tile = onBoard(c.board, p.id)
  const shown: Shown = { p, span: c.span, scope: inScope(c.scope).length ? c.scope : ALL, crew, key: 'd.' + p.id, tile, board: c.board }
  const scopes: [string, string, boolean][] = [
    [c.board === MINE ? tr('All sessions') : tr('Whole team'), 'bScope:' + ALL, c.scope === ALL],
    ...projects7().map((x): [string, string, boolean] => [E(x.name), 'bScope:' + x.id, c.scope === String(x.id)]),
  ]
  const put = !where.length
    ? pale(tr('Create a team first'), 'teams')
    : on
      ? `<div class="pair">${p.opens ? gold(tr('Open the page'), p.opens) : gold(tr('See it on the board'), 'bSee:' + c.board)}${pale(tr('Take it off'), `bOff:${c.board}:${p.id}`)}</div>`
      : gold(
          c.board === MINE ? tr('Install and put on my board') : tr('Put on {team}', { team: E(boardName(c.board)) }),
          'bPut:' + p.id,
        )
  return boardShell(
    v,
    `<section class="page detail">${B(icon('prev', 14, 2) + backName(), 'back', 'backLine')}
 <div class="split"><div class="stageCol">${hasFull(p) ? stage(shown) : `<div class="stage">${widget(shown, { h: 300, fs: 20 }, { big: true })}</div>`}
 <div class="terms"><div><h2>${tr('What it reads')}</h2><ul>${p.reads.map((r) => tick(r)).join('')}</ul></div>
 <div><h2>${tr('What it never gets')}</h2>${(p.never.length ? p.never : [p.uses || p.full ? tr('Code and passwords') : tr('Conversations and code'), tr('Sending anything to the internet'), tr('Running commands on this computer')]).map((x) => `<p>${x}</p>`).join('')}</div>
 <div><h2>${tr('Use of AI')}</h2><p>${p.ai}</p></div></div></div>
 <div class="sideCol"><div class="who">${mascot(p, 52, '15px')}<h1>${E(p.name)}</h1><p>${E(p.line)}</p>${p.by ? `<small>${p.by}</small>` : ''}</div>
 ${where.length ? `<div class="ask"><h2>${tr('Which board')}</h2>${options(tr('Which board'), where.map(([k, t]) => [E(t), 'bBoard:' + k, k === c.board]))}</div>` : ''}
 <div class="ask"><h2>${tr('What to read')}</h2>${p.fixed ? `<p>${p.fixed}</p>` : options(tr('What to read'), scopes)}</div>
 <div class="ask"><h2>${tr('When to read again')}</h2>${p.opens ? '' : pacePicker('bFresh', freshes(p), c.fresh)}<p>${c.fresh === p.fresh ? p.why : freshHow(c.fresh)}</p>${costly ? `<p class="warn" role="status">${tr('It uses AI each time it reads. That can be dozens of times a day.')}</p>` : ''}</div>
 <div class="ask"><h2>${tr('Size on the board')}</h2>${options(
   tr('Size on the board'),
   sizes(c.board).map(([t, n]) => [t, 'bSpan:' + n, Math.min(c.span, sizes(c.board).length) === n]),
 )}</div>
 ${inTerminal(p) ? terminalLine(p) : ''}
 ${tile ? `<div class="ask"><h2>${tr('Colours on the board')}</h2>${colours(tile, c.board)}</div>` : ''}
 ${p.own?.shelf && homes(p.id).length ? kept(p, p.own) : ''}
 ${put}
 ${p.opens ? '' : `<div class="ask edit">${pale(I('bubble') + tr('Change it by talking'), `bFix:${c.board}:${p.id}`)}${isMine(p.id) ? B(tr('Delete this plugin'), 'bDropAsk:' + p.id, 'under') : `<p>${tr('The original stays in the market.')}</p>`}</div>`}
 </div></div></section>`,
    { name: E(p.name) },
  )
}
/** In the family of the board's colours, or as the plugin was drawn. */
export const colours = (t: Tile, board: string) =>
  options(tr('Colours on the board'), [
    [tr('Match the board'), `bRaw:${board}:${t.plugin}:0`, !t.raw],
    [tr('Its own colours'), `bRaw:${board}:${t.plugin}:1`, !!t.raw],
  ])
/** One with a full view shows that, made smaller, and the card as it will be. */
const stage = (x: Shown) =>
  `<div class="stage whole"><div class="shrunk" inert>${widget({ ...x, key: x.key + '.full', full: true }, { h: 0, fs: 14 })}</div>${B('<span>' + icon('tiles', 16) + tr('Full view') + '</span>', 'full:' + x.p.id, 'openFull')}</div>
 <div class="ask asCard"><h2>${tr('On the board')}</h2><div class="stage span${x.span}">${widget(x, { h: 168, fs: 14 })}</div></div>`
/** What a page of the market does beyond its card, once it is on a board. */
function kept(p: Plugin, o: OwnPlugin) {
  const why = phoneStop(o)
  const shut = why === 'quotes' || why === 'full'
  return `<div class="ask"><h2>${tr('Phone')}</h2>${switchRow(tr('Open it on my phone'), 'bCarry', !o.stay && !shut, '', shut)}<p>${phoneLine(o)}${why === 'sync' ? ' ' + B(tr('Choose projects'), 'sync', 'link') : ''}</p></div>
 ${p.past ? `<div class="ask"><h2>${tr('Earlier days')}</h2>${switchRow(tr('Keep a short line for each day'), 'bPast', !o.brief)}<p>${o.brief ? tr('It shows days only as far back as the records are kept.') : tr('Project names, times and session titles stay on this computer for up to a year, also after the records themselves are gone.')}</p></div>` : ''}
 ${p.sends ? `<div class="ask"><h2>${tr('Work it hands over')}</h2>${switchRow(tr('Ask before it sends work to a session'), 'bTrust', !o.trusted)}</div>` : ''}`
}
const backName = () => {
  const last = S.pane.stack.at(-1)
  return last?.page === 'board' ? tr('My board') : last?.page === 'teamboard' ? tr('Team board') : last?.page === 'market' ? tr('Market') : tr('Back')
}
