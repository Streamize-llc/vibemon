// The small window under the menu bar mark.
import { I, inlineMark, lockup } from './art'
import { icon } from './board/art'
import { fullPage } from './board/board'
import { waiting } from './board/facts'
import { MINE, products, tilesOn } from './board/state'
import { choosing, placeNames, standing } from './board/week'
import { againButton, hasFull, readLine, shownTile, widget } from './board/widget'
import { tr, trn } from './i18n'
import {
  B,
  E,
  S,
  btn,
  byProject,
  channels,
  duo,
  empty,
  glyph,
  ic,
  line,
  machine,
  navbtn,
  tag,
  toggle,
  when,
} from './kit'
import type { View } from './kit'
import type { Project } from './types'
import {
  handOf,
  infoRows,
  checkMetric,
  postEditor,
  postFooter,
  proj,
  projects,
  updateButton,
  updateStatus,
  usable,
} from './views'

export const popTitles = (): Record<string, string> => ({
  menu: tr('My board'),
  write: tr('Edit draft'),
  status: tr('Switch project'),
  trace: tr('Evidence'),
  handover: tr('Handoff'),
  sleep: tr('Pause collecting'),
  prefs: tr('Settings'),
})
const shellFrame = (r: string, tools: string, head: string, body: string, cta: string, cls = '') =>
  `<section class="popover pop-${r} ${cls}" data-pane="1"><header class="between" data-drag>${tools}</header>${head}<div class="scroll">${body}</div>${cta ? `<div class="cta">${cta}</div>` : ''}</section>`

/** Heights of the pictures in this window, where a tile is a little wider. */
const heights: Record<string, number> = { wait: 140, limit: 122, launch: 126 }
/** The post to go out this week, or the question whether it did. */
function thisWeek(list: Project[]) {
  const asked = list.find((p) => p.week.opened)
  if (asked) {
    const at = asked.week.opened!
    const place = placeNames()[at.place] ?? ''
    return {
      id: asked.id,
      html: `<div class="popPost"><small><i></i>${E(asked.name)}</small><p>${tr('Did the post go up on {place}?', { place })}</p><div>${B(tr('Not yet'), 'wkNotYet:' + asked.id)}${B(tr('I posted it'), 'wkSent:' + asked.id, 'gold')}</div></div>`,
    }
  }
  const p = list.find((x) => !x.week.posted && !x.week.skipped && x.week.left && handOf(x))
  const i = handOf(p)
  if (!p || !i) return null
  const ch = p.drafts[1].text.trim() ? 1 : 0
  return {
    id: p.id,
    html: `<div class="popPost"><small><i></i>${tr('{name} this week', { name: E(p.name) })}</small><p class="more">${E((p.drafts[ch].text || i.title).replace(/\s+/g, ' '))}</p><div>${B(tr('Read it all'), `idea:${p.id}:${i.id}`)}${B(icon('out', 14) + tr('Open in {channel}', { channel: channels[ch] }), `wkOpen:${p.id}:${ch}`, 'gold', '', !!p.drafts[ch].problem)}</div></div>`,
  }
}
/** What waits for me, this week's post, the other products, and under them
 * the rest of my board, each one a way into the page that shows more. */
function board() {
  const waits = waiting()
  const paused = S.R.settings.paused
  const list = choosing() ? [] : products()
  const now = thisWeek(list)
  const rows = list.filter((p) => p.id !== now?.id)
  const tiles = tilesOn(MINE).map((t) => {
    const x = shownTile(MINE, t)
    const kind = x ? x.p.own?.base || x.p.id : ''
    if (!x || kind === 'tell' || (kind === 'post' && list.length) || (kind === 'wait' && !waits.length)) return ''
    const to =
      kind === 'wait'
        ? waits.length === 1
          ? 'waitFor:' + waits[0].id
          : 'waits'
        : hasFull(x.p)
          ? 'main:full:' + t.plugin
          : fullPage[kind]
            ? 'main:' + fullPage[kind]
            : `plugin:${t.plugin}:${MINE}`
    return `<article class="popTile ${kind === 'wait' ? 'first' : ''}" data-key="${t.plugin}">${widget({ ...x, span: kind === 'wait' ? 2 : 1, key: 'p.' + x.key }, { h: heights[x.p.kind] ?? (x.p.kind ? 140 : 168), fs: x.p.kind === 'wait' ? 12.5 : 12 })}<div class="foot"><b class="oneLine">${E(x.p.name)}</b><small>${x.p.opens ? E(x.p.line) : readLine(MINE, t)}</small>${x.p.opens ? '' : againButton(MINE, x.p, t)}</div>${B('', to, 'cover', tr('Open {name}', { name: E(x.p.name) }))}</article>`
  })
  const u = S.R.live.update
  const act = (p: Project) =>
    p.week.posted && !p.week.replied && !p.week.skipped && !p.week.launch ? tr('Answer') : tr('See')
  return `<section class="popover boardHost popBoard pop-menu" data-pane="1"><header data-drag>${bug}<h1>vibemon</h1><span>${paused ? tr('Paused') : ''}</span>${ic('gear', 'pop:prefs', tr('Settings'))}</header>
 <div class="scroll">${paused ? `<div class="noticeBox slim"><div><b>${tr('Collecting is paused')}</b></div>${B(tr('Resume collecting'), 'resume', 'gold sm')}</div>` : ''}${['ready', 'available'].includes(u.phase) ? `<div class="noticeBox slim"><div><b>${updateStatus()[0]}</b></div>${B(tr('See'), 'main:update', 'pale sm')}</div>` : ''}${now?.html ?? ''}${
   rows.length
     ? `<div class="popWeek">${rows
         .slice(0, 5)
         .map(
           (p) =>
             `<div>${p.week.left ? '<i></i>' : ''}<span><b class="oneLine">${E(p.name)}</b><small>${standing(p)}</small></span>${p.week.left ? B(act(p), 'main:home:' + p.id, 'pale sm', E(p.name)) : ''}</div>`,
         )
         .join('')}</div>`
     : list.length
       ? ''
       : `<div class="noticeBox"><div><b>${tr('Which products do you want to tell people about?')}</b><small>${tr('Choose them and AI writes one post a week.')}</small></div>${B(tr('Choose'), 'main:home', 'gold sm')}</div>`
 }${tiles.join('')}</div>
 <footer>${B(tr('Board'), 'main:board', 'pale')}${B(tr('Open this week'), 'main:home', 'gold')}</footer></section>`
}
const bug = `<svg width="25" height="22" viewBox="0 0 23 20" aria-hidden="true"><path d="M5 0h2v1h2v3h5V2h2V0h3v3h-2v2h2v2h2v2h2v7h-2v2h-2v2h-4v-2H8v2H4v-2H2v-2H0V9h2V7h2V5h3V3H5z" fill="currentColor"/><path d="M6 8h5v5H6zM13 8h5v5h-5z" fill="var(--paper)"/><path d="M8 9.5h2v2H8zM15 9.5h2v2h-2z" fill="currentColor"/></svg>`

export function popContent(v: View) {
  const r = v.page
  const set = S.R.settings
  const p = proj(v.p)
  const can = usable(p)
  const m = machine()
  const tools =
    `<div class="row">${ic('left', 'back', tr('Previous'))}<b>${popTitles()[r]}</b></div>` +
    `<div class="row">${ic(set.paused ? 'play' : 'pause', set.paused ? 'resume' : 'pauseMac', set.paused ? tr('Resume collecting') : tr('Stop collecting'))}${ic('gear', 'pop:prefs', tr('Settings'))}${ic('expand2', 'expandMac', tr('Open in main window'))}</div>`
  const u = S.R.live.update
  if (u.required) {
    const [title, detail] = updateStatus()
    return shellFrame(
      r,
      lockup,
      '',
      empty(
        tr('You need to update'),
        tr('This version ({version}) is no longer supported. {title}. {detail}', {
          version: E(u.current),
          title,
          detail,
        }),
      ),
      duo(btn(tr('Quit Vibemon'), 'quit', '', 'pale'), updateButton()),
    )
  }
  if (S.R.setup < S.R.done)
    return shellFrame(
      r,
      lockup,
      '',
      empty(tr("Setup isn't finished"), tr('Choose the projects to follow in the main window.')),
      btn(tr('Open main window'), 'main:home', 'mac'),
    )
  if (r === 'menu') return board()
  if (r === 'write') {
    if (!p || !can)
      return shellFrame(
        r,
        tools,
        '',
        S.R.live.picking
          ? empty(tr('Reading this week’s work'), tr('You can keep working. It takes about a minute.'))
          : empty(tr('Nothing to post this week'), E(p?.week.none || S.R.picks.error || '')),
        btn(tr('Open this week'), 'main:home' + (p ? ':' + p.id : ''), 'draft'),
        'networkPop',
      )
    return `<section class="popover networkPop pop-write" data-pane="1"><header class="between" data-drag>${tools}</header>
 <div class="scroll"><div class="between recommendNav"><b>${tr('{name} this week', { name: E(p.name) })}</b></div>${postEditor(v)}${checkMetric(p)}</div><div class="cta">${postFooter(v)}</div></section>`
  }
  let head = ''
  let body = ''
  let cta = ''
  if (r === 'prefs') {
    body =
      toggle(tr('Open at login'), '', 'flag:login', set.login) +
      toggle(tr('Idea alerts'), '', 'flag:notify', set.notify) +
      toggle(tr('Tell me when a session waits for me'), '', 'flag:waiting', set.waiting) +
      line(
        tr('Project folders'),
        trn(S.R.projects.length, '{n} selected', '{n} selected'),
        'main:folders',
        'folder',
      ) +
      line(
        tr('Session sources'),
        ['Claude Code', 'Codex'].filter((_, i) => set.sources[i]).join(' · ') || tr('None selected'),
        'main:import',
        'code',
      ) +
      line(
        set.paused ? tr('Resume collecting') : tr('Pause collecting'),
        '',
        set.paused ? 'resume' : 'pauseMac',
        set.paused ? 'play' : 'pause',
      ) +
      line(tr('Dev recap'), '', 'main:card', 'gift') +
      line(tr('Update'), updateStatus()[0], 'main:update', 'download') +
      line(tr('All settings'), '', 'main:settings', 'gear') +
      line(tr('Quit Vibemon'), '', 'quit', 'x', '')
    cta = btn(tr('Open main window'), 'main:home', 'mac', 'pale')
  } else if (r === 'sleep') {
    body =
      empty(
        set.paused ? tr('Collecting is paused') : tr('Pause collecting for now?'),
        set.paused
          ? tr('When you resume, it reads the sessions from the meantime first.')
          : tr('Summaries and drafts you already have stay on this {machine}.', { machine: m }),
      ) + line(tr('Open this week'), '', 'main:home', 'draft')
    cta = set.paused
      ? btn(tr('Resume collecting'), 'resume', 'play')
      : btn(tr('Pause collecting'), 'pauseMac', 'pause')
  } else if (r === 'status') {
    body =
      projects()
        .map((x) =>
          line(
            E(x.name),
            x.state + ' · ' + when(x.at),
            'pickProject:' + x.id,
            glyph(x, 29),
            v.p === x.id ? I('check') : I('right'),
          ),
        )
        .join('') || empty(tr('No projects chosen'), tr('Choose projects in the main window.'))
    cta = btn(tr('All projects'), 'main:projects', 'folder', 'pale')
  } else if (!p) {
    body = empty(tr('No projects chosen'), tr('Choose projects in the main window.'))
    cta = btn(tr('Choose again'), 'pop:status')
  } else {
    head =
      `<div class="seg">${[
        [tr('This week'), 'write'],
        [tr('Timeline'), 'trace'],
        [tr('Handoff'), 'handover'],
      ]
        .map(([t, k]) => B(t, 'pop:' + k, r === k ? 'sel' : ''))
        .join('')}</div>` +
      B(`${byProject(p, 22)}${I('topdown')}<small>${E(p.branch)}</small>`, 'pop:status', 'repo')
    if (r === 'trace') {
      body =
        p.events
          .slice(0, 12)
          .map(
            (e) =>
              `<details ${v.idx === e.id ? 'open' : ''}><summary>${inlineMark(e.tool)}<b>${E(e.title)}</b><time>${when(e.at)}</time></summary><div><small>${e.tool}</small><p>${E(e.body)}</p>${navbtn(tr('View session details'), `main:evidence:${p.id}:${e.id}`)}</div></details>`,
          )
          .join('') || empty(tr('Nothing recorded'), tr('No sessions have been read for this project.'))
      cta = btn(tr('View all sessions'), 'main:sessions', 'code', 'pale')
    }
    if (r === 'handover') {
      body =
        `<div class="between"><b>${E(p.title)}</b>${tag(p.state, p.tone)}</div>` +
        infoRows(p) +
        navbtn(trn(p.events.length, 'See {n} source', 'See {n} sources'), 'pop:trace')
      cta = duo(
        btn(tr('Details'), 'main:context:' + p.id, '', 'pale'),
        btn(tr('Copy summary'), 'copy:context', 'copy'),
      )
    }
  }
  return shellFrame(r, tools, head, body, cta)
}
