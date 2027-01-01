// The frame around every screen of the work window: sidebar, header, tabs.
import { I, avatar, bugPath, word } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S, type View } from '../kit'
import { mac } from '../buddy/kit'
import { signedIn } from '../social'
import { personaBadge } from '../persona'
import { projects, title, unread } from '../views'
import { icon, mascot } from './art'
import { plugin } from './catalog'
import { contentTabs, deciding } from './content'
import { sessionsRead } from './facts'
import { newOnes } from './people'
import { MINE, U, homes, products, tilesOn } from './state'
import { teamAt, teamColor, teamMark, teams, teamWaits } from './team'
import { choosing, productAt } from './week'
import { hasFull } from './widget'

type Group = 'content' | 'promo' | 'log' | 'team' | 'mcp'
const tabs: Record<Group, string[]> = {
  content: ['content'],
  promo: ['home', 'finding', 'queue', 'channels'],
  log: ['projects', 'sessions', 'context', 'activity', 'weekly', 'persona', 'card'],
  team: ['teamboard', 'teamweek', 'people', 'teamsetup'],
  mcp: ['mcp'],
}
/** Pages opened from another one light up the place they came from. */
const from: Record<string, string> = {
  edit: 'home',
  review: 'home',
  approval: 'home',
  ideas: 'home',
  stats: 'queue',
  tone: 'finding',
  direction: 'channels',
  cardPreview: 'card',
  project: 'projects',
  memo: 'projects',
  library: 'projects',
  work: 'projects',
  progress: 'projects',
  evidence: 'sessions',
  liveSession: 'sessions',
  saved: 'context',
  personaCheck: 'persona',
  personaCard: 'persona',
  crew: 'teams',
}
const groupOf = (page: string): Group | '' =>
  (Object.keys(tabs) as Group[]).find((g) => tabs[g].includes(from[page] ?? page)) ?? ''
export const pageTitle = (page: string): string =>
  ({
    content: tr('Content'),
    board: tr('My board'),
    market: tr('Market'),
    plugin: '',
    full: '',
    make: tr('Make your own'),
    teams: tr('Team space'),
    teamboard: tr('Team board'),
    teamweek: tr('This week’s marketing'),
    people: tr('Members'),
    teamsetup: tr('Team settings'),
    join: tr('Invite'),
    near: tr('Live coders'),
    home: tr('Text posts'),
    finding: tr('Product settings'),
    queue: tr('What went out'),
    channels: tr('Social accounts'),
    card: tr('Dev recap'),
    projects: tr('Projects'),
    sessions: tr('Session history'),
    context: tr('Handoff'),
    activity: tr('Activity'),
    persona: tr('My work type'),
    weekly: tr('Weekly report'),
    mcp: tr('MCP connection'),
    direction: tr('Direction by account'),
    library: tr('Projects'),
    saved: tr('Saved handoffs'),
    crew: tr('Team'),
    work: tr('Work record'),
    review: tr('Review before posting'),
    progress: tr('Today'),
  })[page] ??
  title(page) ??
  ''
const spaceName = (g: Group | '', page: string) =>
  g === 'promo' || g === 'content'
    ? tr('Content')
    : g === 'log'
      ? tr('Work records')
      : g === 'mcp'
        ? tr('MCP connection')
        : g === 'team'
          ? (teamAt(U.team)?.name ?? tr('Team space'))
          : ['teams', 'join', 'crew'].includes(page)
            ? tr('Team space')
            : page === 'make'
              ? tr('My board')
              : ['market', 'plugin'].includes(page)
                ? tr('Market')
                : tr('My space')

/** Marks a button as the page being looked at. */
const lit = (html: string, on: boolean) => (on ? html.replace('<button', '<button aria-current="page"') : html)
const count = (n: number | string, loud = false) => (n ? `<em class="${loud ? 'loud' : ''}">${n}</em>` : '')
export const mark = (name: string, id: string, size = 20) =>
  `<span class="teamMark" aria-hidden="true" style="--sz:${size}px;background:${teamColor(id)}">${E(teamMark(name))}</span>`

function sidebar(v: View) {
  const g = groupOf(v.page)
  const nav = (cmd: string, art: string, text: string, on: boolean, tail = '') =>
    lit(B(art + `<span>${text}</span>` + tail, cmd, 'nav'), on)
  const crews = teams().list
  const guest = teams().guest
  const inTeams = g === 'team' || ['teams', 'join', 'crew'].includes(v.page)
  const tree = U.tree
    ? `<div class="tree" role="group" aria-label="${tr('My teams')}">${crews
        .map((t) =>
          lit(
            B(
              mark(t.name, t.id) + `<span class="oneLine">${E(t.name)}</span>` + count(teamWaits(t).length, true),
              'tOpen:' + t.id,
              'nav small',
            ),
            g === 'team' && U.team === t.id,
          ),
        )
        .join('')}${B(icon('add', 14, 2) + `<span>${tr('Create a team')}</span>`, 'tForm:new', 'nav small quiet')}</div>`
    : ''
  const own = tilesOn(MINE)
  // A plugin that opens a page of the app has that page in the list above.
  const mine = own
    .map((t) => ({ t, p: plugin(t.plugin) }))
    .filter((x) => x.p && !x.p.opens)
    .map(({ p }) =>
      lit(
        B(
          mascot(p!, 21) +
            `<span class="oneLine">${E(p!.name)}</span>` +
            count(p!.kind === 'wait' ? S.R.live.now.rows.filter((r) => r.waits && r.status !== 'done').length : 0, true),
          `plugin:${p!.id}:${MINE}`,
          'nav plug',
        ),
        ['plugin', 'full'].includes(v.page) && v.idx === p!.id,
      ),
    )
    .join('')
  const drawing = S.R.live.making
  const draft = S.R.board.own.find(
    (o) => o.id === (drawing || S.R.board.open) && (o.id === drawing || (o.versions.length && !homes(o.id).length)),
  )
  const resume =
    draft
      ? B(
          `<small>${draft.id === drawing ? tr('Being drawn now') : tr('Pick up where you left off')}</small><b class="oneLine">${E(draft.name || tr('New app'))}</b>`,
          'make:' + draft.id,
          'resumeCard',
        )
      : ''
  const read = projects()
    .filter((p) => p.count)
    .slice(0, 5)
    .map((p) =>
      B(
        I('folder') +
          `<span class="oneLine">${E(p.name)}</span><small>${trn(p.count, '{n} session', '{n} sessions')}</small>`,
        'project:' + p.id,
        'nav read',
      ),
    )
    .join('')
  const syncing = signedIn() && S.R.projects.some((p) => p.sync)
  return `<aside class="bSide" data-drag><div class="traffic" aria-hidden="true"></div>
 ${B(`<svg class="bug" viewBox="0 0 23 20" aria-hidden="true"><path d="${bugPath}" fill="currentColor"/><path d="M6 8h5v5H6zM13 8h5v5h-5z" fill="#fffef5"/><path d="M8 9.5h2v2H8zM15 9.5h2v2h-2z" fill="#211e19"/></svg>${word}`, 'content', 'bLogo', tr('Vibemon home'))}
 <div class="bNav"><nav aria-label="${tr('Screens')}">
 ${nav('content', I('spark'), tr('Content'), g === 'content' || g === 'promo', count(deciding(), true))}
 ${nav('board', icon('tiles', 17), tr('My board'), v.page === 'board')}
 ${nav('sessions', I('code'), tr('Work records'), g === 'log', count(personaBadge() ? tr('New') : 0))}
 ${nav('near', icon('talk', 17), tr('Live coders'), v.page === 'near', count(newOnes(), true))}
 <div class="teamNav ${inTeams && !(U.tree && g === 'team') ? 'on' : ''}">${nav('teams', I('team'), tr('Team space'), v.page === 'teams', count(guest ? tr('Invite') : 0, true))}${B(icon('go', 14, 2), 'bTree', 'fold', U.tree ? tr('Hide my teams') : tr('Show my teams')).replace('<button', `<button aria-expanded="${U.tree}"`)}</div>
 ${tree}
 ${nav('mcp', icon('socket', 17), tr('MCP connection'), g === 'mcp')}
 <i class="rule"></i>
 ${nav('market', icon('shelf', 17), tr('Market'), v.page === 'market')}
 ${nav('make:', icon('add', 17), tr('Make your own'), v.page === 'make')}
 </nav>${resume}
 ${mine ? `<h2>${tr('My plugins')}</h2><div class="stackNav">${mine}</div>` : ''}
 ${read ? `<h2>${tr('Records it reads')}</h2><div class="stackNav">${read}</div>` : ''}</div>
 <div class="bMe">${B(avatar(29) + `<span><b>${tr('Me')}</b><small>${syncing ? tr('Only summaries leave this {machine}', { machine: mac() ? 'Mac' : 'PC' }) : tr('Kept on this {machine}', { machine: mac() ? 'Mac' : 'PC' })}</small></span>`, 'pref:account')}${B(I('gear'), 'pref:general', 'tool', tr('Settings'))}</div></aside>`
}
/** The narrow one beside an app of the person's own: more room for the app. */
function slimSide(v: View) {
  const go = (cmd: string, art: string, name: string) => B(art, cmd, 'mini', name)
  const apps = tilesOn(MINE)
    .map((t) => plugin(t.plugin))
    .filter((p) => p && (hasFull(p) || p.id === v.idx))
    .slice(0, 8)
    .map((p) => lit(go('full:' + p!.id, mascot(p!, 34), E(p!.name)), v.page === 'full' && v.idx === p!.id))
    .join('')
  return `<aside class="bSide slim" data-drag><div class="traffic" aria-hidden="true"></div>${B(`<svg class="bug" viewBox="0 0 23 20" aria-hidden="true"><path d="${bugPath}" fill="currentColor"/><path d="M6 8h5v5H6zM13 8h5v5h-5z" fill="#fffef5"/><path d="M8 9.5h2v2H8zM15 9.5h2v2h-2z" fill="#211e19"/></svg>`, 'content', 'bLogo', tr('Vibemon home'))}
 <div class="bNav"><nav aria-label="${tr('Screens')}">${go('content', I('spark'), tr('Content'))}${go('board', icon('tiles', 19), tr('My board'))}${go('sessions', I('code'), tr('Work records'))}${go('near', icon('talk', 19), tr('Live coders'))}${go('teams', I('team'), tr('Team space'))}<i class="rule"></i>${apps}${lit(go('make:', icon('add', 18, 2), tr('Make your own')), v.page === 'make')}</nav></div>
 ${B(avatar(30), 'pref:account', 'me', tr('Me'))}</aside>`
}
function header(v: View, name: string) {
  const g = groupOf(v.page)
  const set = S.R.settings
  const n = sessionsRead()
  const [tone, word] = S.R.live.error
    ? ['bad', tr('Not saved')]
    : set.paused
      ? ['off', tr('Reading is paused')]
      : S.R.live.scanning
        ? ['busy', tr('Reading your records')]
        : ['', trn(n, 'Reading {n} session', 'Reading {n} sessions')]
  const u = S.R.live.update
  const pill = u.phase === 'ready' ? B(I('download') + tr('Update ready'), 'upOffer', 'pill') : ''
  const sub = !!from[v.page] || !['', 'content', 'promo', 'log', 'team', 'mcp'].includes(g) || (!g && !main.includes(v.page))
  const space = spaceName(g, v.page)
  return `<header class="bHead" data-drag>${B(I('sidebar'), 'collapse', 'tool', tr('Toggle sidebar'))}${sub && S.pane.stack.length ? B(icon('prev', 15, 2), 'back', 'tool', tr('Back')) : ''}<span class="oneLine">${E(space)}</span>${space === name ? '' : `${icon('go', 13, 2)}<b class="oneLine">${name}</b>`}
 <span class="end">${pill}${B(`<i class="${tone}"></i>${word}`, 'sync', 'status')}${B(I('search'), 'find', 'tool', tr('Quick search') + (mac() ? ' ⌘K' : ' Ctrl K'))}${B(I('bell') + (unread().length ? '<i class="new"></i>' : ''), 'alerts', 'tool', tr('Notifications'))}${B(I('layers'), 'openPop', 'tool', mac() ? tr('Menu bar') : tr('System tray'))}</span></header>`
}
const main = ['board', 'market', 'make', 'teams', 'plugin', 'join', 'near']
function strip(v: View) {
  const g = groupOf(v.page)
  if (!g || g === 'mcp') return ''
  if (g === 'content') return contentTabs(v)
  if (g === 'promo') return productStrip(v)
  const at = from[v.page] ?? v.page
  const asks = teamAt(U.team)?.asks.length ?? 0
  return `<nav class="bTabs" aria-label="${tr('Tabs in {space}', { space: E(spaceName(g, v.page)) })}">${tabs[g]
    .map((k) =>
      lit(
        B(
          pageTitle(k) + (k === 'people' && asks ? `<small>${asks}</small>` : ''),
          g !== 'team' ? k : 'tPage:' + k,
        ),
        k === at,
      ),
    )
    .join('')}</nav>`
}
/** One tab per product, with a dot while something is left this week. */
function productStrip(v: View) {
  if (choosing()) return ''
  const at = productAt(v.p)?.id
  return `<nav class="bTabs" aria-label="${tr('My products')}">${products()
    .map((p) =>
      lit(
        B(
          `${E(p.name)}${p.week.left ? `<i class="left"></i><span class="srOnly">${tr('Something is left this week')}</span>` : ''}`,
          'home:' + p.id,
        ),
        p.id === at,
      ),
    )
    .join('')}${B(icon('add', 14, 2) + tr('Add a product'), 'postProjects')}</nav>`
}
/** `foot` stays at the bottom of the page while the rest scrolls. `head`
 * replaces the header, and the sidebar turns narrow with it. */
export function boardShell(
  v: View,
  body: string,
  o: { flush?: boolean; name?: string; foot?: string; head?: string } = {},
) {
  const ctl = mac()
    ? ''
    : `<div class="butterHost"><header class="nativeTitle" data-drag><span>Vibemon</span><div class="winCtl">${B('−', 'win:min', '', tr('Minimize'))}${B('□', 'win:zoom', '', tr('Maximize'))}${B('×', 'win:close', 'closeCtl', tr('Close'))}</div></header></div>`
  const name = o.name || pageTitle(v.page)
  return `<div class="boardHost mainHost" data-pane="0">${ctl}<div class="deviceStage"><div class="boardApp">${o.head ? slimSide(v) : sidebar(v)}<main class="bMain">${o.head ? `<header class="bHead own" data-drag>${o.head}</header>` : header(v, name) + strip(v)}<div class="bScroll ${o.flush ? 'flush' : ''}" data-key="${v.page}:${v.idx}">${body}</div>${o.foot ? `<footer class="bFoot">${o.foot}</footer>` : ''}</main></div></div></div>`
}

// ---- pieces the pages share ------------------------------------------------

export const gold = (text: string, cmd: string, off = false, cl = '') => B(text, cmd, 'gold ' + cl, '', off)
export const pale = (text: string, cmd: string, off = false, cl = '') => B(text, cmd, 'pale ' + cl, '', off)
export const small = (text: string, cmd: string, label = '', cl = '') => B(text, cmd, 'pale sm ' + cl, label)
export const pressed = (html: string, on: boolean) => html.replace('<button', `<button aria-pressed="${on}"`)
export const options = (label: string, rows: [string, string, boolean][]) =>
  `<div class="opts" role="group" aria-label="${label}">${rows.map(([t, c, on]) => pressed(B(t, c), on)).join('')}</div>`
export const segment = (label: string, rows: [string, string, boolean][]) =>
  `<div class="segs" role="group" aria-label="${label}">${rows.map(([t, c, on]) => pressed(B(t, c), on)).join('')}</div>`
export const flip = (text: string, cmd: string, on: boolean, sub = '', cl = '') =>
  B(
    `<i class="flip"></i><span>${text}${sub ? `<small>${sub}</small>` : ''}</span>`,
    cmd,
    'flipRow ' + cl,
  ).replace('<button', `<button role="switch" aria-checked="${on}"`)
export const switchRow = (text: string, cmd: string, on: boolean, sub = '', off = false) =>
  `<div class="lrow"><div class="grow"><b>${text}</b>${sub ? `<small>${sub}</small>` : ''}</div>${B('<i class="flip"></i>', cmd, 'flipOnly', text, off).replace('<button', `<button role="switch" aria-checked="${on}"`)}</div>`
export const info = (text: string) => `<p class="infoBox">${text}</p>`
export const tint = (text: string, tone: string) => `<span class="tint ${tone}">${text}</span>`
export const top = (name: string, line = '', tail = '') =>
  `<div class="bTop"><div class="bName"><h1>${name}</h1>${line ? `<span>${line}</span>` : ''}</div>${tail ? `<div class="bTools">${tail}</div>` : ''}</div>`
