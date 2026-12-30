// Every screen of the work window. Each function reads the latest report and
// returns markup. Nothing here changes state.
import {
  I,
  bug,
  bugPath,
  coverClouds,
  inlineMark,
  jumpInner,
  landscape,
  lockup,
  logoInner,
  paletteName,
  palettes,
  scenery,
} from './art'
import { postUnits } from './buddy/postUnits'
import { avatar } from './art'
import { tr, trn } from './i18n'
import {
  B,
  E,
  S,
  area,
  block,
  btn,
  byProject,
  catLinks,
  channels,
  dayOf,
  duo,
  empty,
  glyph,
  group,
  heading,
  ic,
  line,
  logoNet,
  machine,
  mini,
  monthDay,
  note,
  opt,
  languageNames,
  options,
  range,
  searchBox,
  seg,
  signal,
  softButton,
  span,
  stamp,
  strip,
  styles,
  tag,
  toggle,
  weekday,
  when,
  xChannel,
} from './kit'
import type { View } from './kit'
import { character, personaAlert, personaPage, personaStep, personaTitles, typeCard } from './persona'
import { accountOf, accountRow, accountSub, linked, signedIn, socialPage } from './social'
import type { Event, Idea, Now, Project, Tests } from './types'

const pageTitles = (): Record<string, string> => ({
  home: tr('This week'),
  edit: tr('Edit draft'),
  finding: tr('Post settings'),
  queue: tr('What went out'),
  channels: tr('Social accounts'),
  approval: tr('Review before posting'),
  card: tr('Dev recap'),
  cardPreview: tr('Share card'),
  projects: tr('Projects'),
  project: tr('Project details'),
  memo: tr('Private note'),
  sessions: tr('Sessions'),
  evidence: tr('Session details'),
  liveSession: tr('Continue this session'),
  context: tr('Handoff'),
  activity: tr('Activity'),
  weekly: tr('Weekly report'),
  mcp: tr('MCP connection'),
  sync: tr('Sync and devices'),
  privacy: tr('Manage data'),
  settings: tr('Settings'),
  notify: tr('Notification settings'),
  appearance: tr('Colors'),
  plan: tr('Plan'),
  alerts: tr('Notifications'),
  search: tr('Search'),
  update: tr('Update'),
  ...personaTitles(),
})
/** Each page's title, looked up when it is drawn so it follows the language. */
/** A page's title in the current language, or undefined for no such page. */
export const title = (page: string): string | undefined => pageTitles()[page]

export const projects = () => [...S.R.projects].sort((a, b) => b.at - a.at || a.id - b.id)
export const proj = (id: number) => S.R.projects.find((p) => p.id === id)
/** The idea on a project's editor. */
export const handOf = (p?: Project): Idea | undefined => p?.ideas.find((i) => i.id === p.idea)
export const usable = (p?: Project) => !!handOf(p)
/** Ideas the app was already told about, so it is told once. */
const shown = new Set<string>()
/** Records that this window showed an idea; true when the app should hear it. */
export const showIdea = (p?: Project) => {
  const i = handOf(p)
  return !!i && !i.seen && !shown.has(i.id) && !!shown.add(i.id)
}
const whyLine = (p: Project) => {
  const i = handOf(p)
  return i?.why ? `<p class="pitchLine">${I('spark')}<b>${E(i.label)}</b><span>${E(i.why)}</span></p>` : ''
}
/** A project the person said they are growing now, once they confirmed it. */
const focused = (p: Project) =>
  S.R.settings.personalize && S.R.persona.confirmed > 0 && S.R.persona.focus.includes(p.id)
/** Ideas not put off and not posted yet: the projects being grown now first,
 * then the newest. */
export const openIdeas = () =>
  projects()
    .flatMap((p) => p.ideas.filter((i) => !i.later && !i.posted).map((i) => [p, i] as [Project, Idea]))
    .sort((a, b) => +focused(b[0]) - +focused(a[0]) || b[1].made - a[1].made)
/** The projects those ideas belong to. */
export const stories = () => [...new Set(openIdeas().map(([p]) => p))]
export const allEvents = () =>
  projects()
    .flatMap((p) => p.events.map((e) => [p, e] as [Project, Event]))
    .sort((a, b) => b[1].at - a[1].at)
const total = (i: number) => S.R.projects.reduce((sum, p) => sum + p.counts[i], 0)
/** The one workspace there is for now. */
export const workspace = () => tr('My space')

const stat = (p: Project) => tag(p.state, p.tone)
const pState = (p: Project) => signal(p.state, p.tone === 'gray' ? '' : p.tone)
const noFolder = () =>
  empty(
    tr('No projects chosen'),
    tr('Choose a project to look at first.'),
    btn(tr('Choose projects'), 'folders'),
  )
const introRow = (p: Project) => `<div class="between projectIntro">${byProject(p, 35)}${stat(p)}</div>`
/** A summary in the app's three voices: what the agent said (quoted, not
 * checked), what the record itself shows, and what the record does not
 * hold. A suggestion is labelled separately from a recorded plan. */
export const factRows = (p: Project): [string, string, string][] => [
  [tr('The agent reported'), p.summary, p.found[0] ? 'quote' : ''],
  [tr('Seen in the record'), p.observed, ''],
  // This line names itself ("Not in the record: …"), so it has no heading.
  ...(p.unknown ? [['', p.unknown, 'dim'] as [string, string, string]] : []),
  ...(p.suggestion
    ? [[tr('Vibemon suggests'), p.suggestion, 'suggestedStep'] as [string, string, string]]
    : []),
  ...(p.next ? [[tr("Next, from the tool's note"), p.next, ''] as [string, string, string]] : []),
]
export const infoRows = (p: Project) =>
  `<div class="facts">${factRows(p)
    .map(([k, t, cl]) => `${k ? `<b>${k}</b>` : ''}<p class="${cl}">${E(t)}</p>`)
    .join('')}</div>`
const facts = (p: Project) =>
  `<div class="summary">${factRows(p)
    .map(([k, t, cl]) => `${k ? `<h4>${k}</h4>` : ''}<p class="${cl}">${E(t)}</p>`)
    .join('')}</div>`
/** The same summary as plain lines, for copying. */
const factText = (p: Project) =>
  factRows(p)
    .map(([k, t]) => (k ? `${k}: ${t}` : t))
    .join('\n')

// ---- what is open now ----------------------------------------------------

/** How an open session's state reads, and its colour. */
export const nowWord = (n: Now): [string, string] =>
  n.status === 'approval'
    ? [tr('Needs your approval'), 'gold']
    : n.status === 'question'
      ? [tr('Asked you a question'), 'gold']
      : n.status === 'waiting'
        ? [tr('Stopped until you look'), 'gold']
        : n.status === 'done'
          ? n.waits
            ? [tr('Finished, not visited yet'), 'blue']
            : [tr('Turn finished'), '']
          : n.status === 'working'
            ? [tr('Working'), 'green']
            : n.status === 'background'
              ? [tr('Running in the background'), 'green']
              : [tr('State unknown'), '']
/** Where the state came from, in the app's three words. */
export const nowSource = (n: Now) =>
  n.status === 'unknown'
    ? tr('Unknown')
    : n.source === 'direct'
      ? tr('Seen directly')
      : tr('Read from the record')
const nowRows = () => S.R.live.now.rows
const nowLine = (n: Now) => {
  const [word, tone] = nowWord(n)
  const since =
    n.since && n.status !== 'unknown'
      ? ' · ' + tr('for {span}', { span: span(Math.max(0, S.R.now - n.since)) })
      : ''
  return B(
    // The title gets the whole first line; the state leads the second, so a
    // long state word never squeezes the title in a narrow column.
    `<span class="source">${inlineMark(n.tool)}</span><span class="grow"><strong>${E(n.title || n.name)}</strong><span class="nowMeta">${signal(word, tone)}<small>${E(n.name)}${since}${n.auto ? ' · ' + tr('Automated run') : ''} · ${nowSource(n)}</small></span></span>`,
    `liveSession:${n.project}:${n.id}`,
    'line nowRow',
  )
}
/** Sessions in folders that were not chosen: how many, and nothing else. */
export const nowElse = () => {
  const [waits, works] = S.R.live.now.elsewhere
  const list = [
    waits ? trn(waits, '{n} session waiting', '{n} sessions waiting') : '',
    works ? trn(works, '{n} session working', '{n} sessions working') : '',
  ]
    .filter(Boolean)
    .join(', ')
  return list
    ? `<small class="nowElse">${tr('In folders you did not choose: {list}. Nothing else about them is read.', { list })}</small>`
    : ''
}
const nowLegend = () =>
  `<small class="nowLegend">${tr('Seen directly: the tool says so about an open session. Read from the record: the last rows of a session file. Unknown: neither says.')}</small>`
/** Every open session, for the work window. */
const nowSection = () => {
  if (S.R.settings.paused) return ''
  const rows = nowRows()
  const waits = rows.filter((n) => n.waits && n.status !== 'done').length
  return block(
    tr('Now'),
    (rows.length
      ? rows.map((n) => nowLine(n)).join('')
      : `<small>${tr('No coding session is open in the projects you chose.')}</small>`) +
      (S.R.live.now.rested
        ? `<small class="nowElse">${trn(S.R.live.now.rested, '{n} open session has rested for over a day and is folded away.', '{n} open sessions have rested for over a day and are folded away.')}</small>`
        : '') +
      nowElse() +
      nowLegend(),
    waits ? tag(tr('{n} waiting for you', { n: waits }), 'gold') : '',
  )
}

// ---- what a session did ---------------------------------------------------

export const testWord = (t: Tests) =>
  t === 'passed'
    ? tr('Tests passed')
    : t === 'failed'
      ? tr('Tests failed')
      : t === 'ran'
        ? tr('Tests ran, result not recorded')
        : ''
/** What the record shows a turn did, and where its session ran. */
const marks = (p: Project, e: Event): [string, string][] => {
  const s = p.sessions.find((x) => x.id === e.session)
  return [
    [testWord(e.tests), e.tests === 'passed' ? 'green' : e.tests === 'failed' ? 'gold' : ''],
    [e.committed ? tr('Committed') : '', ''],
    [e.pushed ? tr('Pushed') : '', ''],
    [e.deployed ? tr('Deploy command ran') : '', 'blue'],
    [s?.packed ? tr('Compressed record') : '', ''],
    [
      s?.scope === 'above'
        ? tr('Started above the project')
        : s?.scope === 'mixed'
          ? tr('Several projects')
          : s?.scope === 'outside'
            ? tr('Outside any project')
            : '',
      '',
    ],
  ].filter(([t]) => t) as [string, string][]
}
const markTags = (p: Project, e: Event) =>
  marks(p, e)
    .map(([t, cl]) => tag(t, cl))
    .join('')
/** Runs a script started are kept out of the lists and the numbers. */
export const foldedNote = (n: number) =>
  n
    ? `<small class="folded">${I('info')}${trn(n, '{n} automated run is folded away and not counted.', '{n} automated runs are folded away and not counted.')}</small>`
    : ''
export const sessionRows = (rows: [Project, Event][]) =>
  rows
    .map(([p, e]) =>
      line(
        E(e.title),
        [E(p.name), e.tool, ...marks(p, e).map(([t]) => t)].join(' · '),
        `evidence:${p.id}:${e.id}`,
        `<span class="source">${inlineMark(e.tool)}</span>`,
        `<time>${when(e.at)}</time>`,
        'session',
      ),
    )
    .join('')
const sessionTable = (rows: [Project, Event][]) =>
  `<div class="sessionTable">${rows
    .map(([p, e]) =>
      B(
        `<span>${inlineMark(e.tool)}${e.tool}</span><strong>${E(e.title)}${markTags(p, e)}</strong><small>${E(p.name)}</small><time>${when(e.at)}</time>${I('right')}`,
        `evidence:${p.id}:${e.id}`,
        'sr',
      ),
    )
    .join('')}</div>`
/** Seven bars of time the tools worked, one per day. */
const graphDays = (data: number[]) =>
  `<div class="chart">${data
    .map(
      (n, i) =>
        `<div><b>${n ? span(n) : '–'}</b><i style="height:${Math.max(3, (n * 80) / Math.max(1, ...data))}px"></i><small>${weekday(S.R.now - (6 - i) * 86400)}</small></div>`,
    )
    .join('')}</div>`
export const threadText = (p: Project) => `${p.name} · v${p.ver}\n${p.title}\n${factText(p)}`
export const weeklyText = () =>
  `${workspace()} · ${range(7)}\n\n` +
  projects()
    .filter((p) => p.counts[0])
    .map((p) => `${p.name} · ${p.state}\n${factText(p)}`)
    .join('\n\n')

export function alerts(): [string, string, string, string, string][] {
  const t = S.R.settings.topics
  const items: [string, string, string, string, string][] = []
  if (t[1])
    for (const [p, i] of openIdeas().filter(([, i]) => !i.seen))
      items.push([
        'o' + i.id,
        tr('Something to post'),
        `${E(p.name)} · ${E(i.title)}`,
        `idea:${p.id}:${i.id}:edit`,
        mini('draft', 'sun'),
      ])
  if (t[2] && total(0))
    items.push([
      'w' + Math.floor((dayOf(S.R.now) + 4) / 7),
      tr('Your weekly report is ready'),
      `${workspace()} · ${range(7)}`,
      'weekly',
      mini('chart'),
    ])
  const moved = personaAlert()
  if (moved) items.push(moved)
  return items
}
export const unread = () => alerts().filter((a) => !S.R.settings.seen.includes(a[0]))

// ---- post composer -------------------------------------------------------

const wrap = (text: string, width: number, rows: number) => {
  const out: string[] = []
  let row = ''
  for (const word of text.split(/\s+/)) {
    if ([...(row + ' ' + word)].length > width && row) {
      out.push(row)
      row = word
    } else row = row ? row + ' ' + word : word
  }
  if (row) out.push(row)
  const kept = out
    .slice(0, rows)
    .map((r) => ([...r].length > width ? [...r].slice(0, width - 1).join('') + '…' : r))
  if (out.length > rows) kept[rows - 1] = kept[rows - 1].replace(/…?$/, '…')
  return kept
}
function coverInner(p: Project) {
  const back = ['#ffda59', '#bce6d1', '#d5c4fa'][p.id % 3]
  const ink = '#211e19'
  const metric = p.comparison && p.story.metric
  if (metric) {
    const value = `${metric.before} → ${metric.after}`
    // Keep the full scope of the measurement on the exported PNG.
    const canvas = document.createElement('canvas').getContext('2d')!
    const font = 'Inter,Arial,Apple SD Gothic Neo,Noto Sans CJK KR,sans-serif'
    canvas.font = `750 53px ${font}`
    const size = Math.min(53, Math.floor((53 * 385) / canvas.measureText(value).width))
    const parts: string[] = []
    let line = ''
    canvas.font = `550 18px ${font}`
    const fits = (s: string) => canvas.measureText(s).width <= 532
    for (const word of metric.quote.split(/\s+/u)) {
      if (line && !fits(line + ' ' + word)) {
        parts.push(line)
        line = ''
      }
      if (line) line += ' '
      for (const char of word) {
        if (!fits(line + char)) {
          parts.push(line)
          line = ''
        }
        line += char
      }
    }
    if (line) parts.push(line)
    return `<rect width="600" height="252" fill="${back}"/>
      <g color="${ink}" transform="translate(430 9) scale(.52)">${scenery()}</g>
      <g transform="translate(26 20) scale(.32)">${logoInner}</g>
      <g fill="${ink}" font-family="Inter,Arial,Apple SD Gothic Neo,Noto Sans CJK KR,sans-serif">
      <text x="25" y="${parts.length <= 2 ? 131 : 110}" font-size="${size}" font-weight="750">${E(value)}</text>
      ${parts.map((row, i) => `<text x="27" y="${(parts.length <= 2 ? 175 : 146) + i * 21}" font-size="18" font-weight="550">${E(row)}</text>`).join('')}</g>`
  }
  const rows = wrap(p.story.title || p.name, 9, 2)
  return `<rect width="600" height="252" fill="${back}"/>
 <g color="${ink}" transform="translate(278 74) scale(1.075)">${scenery()}</g>
 <g opacity=".85">${coverClouds}</g>
 <g transform="translate(26 23) scale(.32)">${logoInner}</g>
 <g fill="${ink}" font-family="Inter,Arial,Apple SD Gothic Neo,Noto Sans CJK KR,sans-serif">
 <text x="26" y="100" font-size="19" font-weight="550" letter-spacing="-.6">${E(p.name)}</text>
 ${rows.map((r, i) => `<text x="25" y="${rows.length === 1 ? 160 : 142 + i * 38}" font-size="${rows.length === 1 ? 38 : 30}" font-weight="700" letter-spacing="-1.4">${E(r)}</text>`).join('')}</g>`
}
/** What the title picture says, for people who cannot see it. */
export const coverAlt = (p: Project) =>
  [p.name, (p.comparison && p.story.metric?.quote) || p.story.title].filter(Boolean).join(' · ')
export const coverSVG = (p: Project) =>
  `<svg xmlns="http://www.w3.org/2000/svg" class="coverSvg" width="1200" height="504" viewBox="0 0 600 252" role="img" aria-label="${E(coverAlt(p))}">${coverInner(p).replaceAll('currentColor', '#211E19')}</svg>`
const networkTabs = (ch: number) =>
  `<div class="netSwitch">${[1, 0]
    .map((i) =>
      B(
        logoNet(i) + (i ? 'Threads' : '<span class="srOnly">X</span>'),
        'networkTab:' + i,
        i === ch ? 'picked' : '',
        channels[i],
      ).replace('<button', `<button aria-pressed="${i === ch}"`),
    )
    .join('')}</div>`
const postAccount = (ch: number, choose = true) =>
  `<div class="between postIdentity"><div class="postWho"><strong>${linked(ch) && accountOf(ch)?.handle ? '@' + E(accountOf(ch)?.handle) : tr('You')}</strong><small>${linked(ch) ? tr('{channel} connected', { channel: channels[ch] }) : tr('Not connected')}</small></div>${choose ? networkTabs(ch) : `<span class="row">${ch ? logoNet(ch) + ' Threads' : xChannel}</span>`}</div>`
/** X's length ring: how much of the limit the draft uses. */
const ringLength = 2 * Math.PI * 8
export const ringState = (size: number, limit: number) => ({
  offset: (ringLength * (1 - Math.min(1, size / limit))).toFixed(2),
  tone: size > limit ? 'over' : limit - size <= 20 ? 'near' : '',
})
export const lengthRing = (size: number, limit: number) => {
  const r = ringState(size, limit)
  return `<svg class="netRing ${r.tone}" data-ring viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8"/><circle class="fill" cx="10" cy="10" r="8" stroke-dasharray="${ringLength.toFixed(2)}" stroke-dashoffset="${r.offset}" transform="rotate(-90 10 10)"/></svg>`
}
const postMedia = (p: Project, media: boolean, active = true) =>
  media
    ? `<div class="postMedia">${coverSVG(p)}${B('', 'viewMedia:' + p.id, 'openMedia mediaHit', tr('View larger image'))}${active ? ic('x', 'toggleMedia', tr('Remove image'), 'removeMedia') : ''}</div>`
    : ''
export function postEditor(v: View) {
  const p = proj(v.p) as Project
  const d = p.drafts[v.ch]
  const size = postUnits(d.text, v.ch)
  // The draft is shown the way the network shows its own composer, in dark
  // mode: X on black with blue tools and a length ring, Threads on its grey
  // card with the thread line under the picture.
  const net = v.ch ? 'threads' : 'x'
  return `${whyLine(p)}<div class="composeBox social net-${net}"><div class="postEditor miniEditor"><div class="postRail" aria-hidden="true">${avatar(30)}<i></i></div><div class="postMain">${postAccount(v.ch)}<textarea aria-label="${tr('Post text')}" class="postInput" data-bind="draft" data-source="${E(p.story.source)}" data-rev="${d.rev}" maxlength="1500" rows="6" placeholder="${tr('What do you want to share today?')}">${E(d.text)}</textarea>
 ${postMedia(p, d.media)}
 <div class="postActions">${ic('photo', 'toggleMedia', d.media ? tr('Detach image') : tr('Attach work image'), d.media ? 'withImage' : '')}${d.undo ? ic('undo', 'restoreDraft', tr('Restore previous text')) : ''}
 ${rewriteButton(p, true)}<div class="postCount">${v.ch ? '' : lengthRing(size, d.limit)}<small data-count class="${d.problem ? 'danger' : ''}">${size} / ${d.limit}</small>${ic('copy', 'copy:draft', tr('Copy post'))}</div></div>
 <small class="inputWarning" data-warning>${d.problem || ''}</small></div></div></div>`
}
/** Names of the three ways to write, with what this computer has. */
export const engineLabels = () => [
  tr('None'),
  S.R.live.writers?.[0] ? 'Claude Code' : tr('{name} · not installed', { name: 'Claude Code' }),
  S.R.live.writers?.[1] ? 'Codex' : tr('{name} · not installed', { name: 'Codex' }),
]
export const rewriteButton = (p: Project, small: boolean) => {
  const engine = S.R.settings.engine
  const id = p.id
  // An empty page has nothing to rewrite.
  if (!engine || p.drafts.every((d) => !d.text.trim())) return ''
  const name = engine === 1 ? 'Claude Code' : 'Codex'
  const busy = S.R.live.writing === id
  const other = (!!S.R.live.writing && !busy) || S.R.live.picking
  return B(
    I('spark') +
      (busy
        ? tr('{name} is writing…', { name })
        : small
          ? tr('Rewrite')
          : tr('Rewrite with {name}', { name })),
    'aiWrite',
    'toneSwitch aiWrite' + (busy ? ' busy' : ''),
    '',
    busy || other,
  )
}
export function postFooter(v: View) {
  const blocked = !!(proj(v.p) as Project).drafts[v.ch].problem
  return `<div class="postFooter">${B(I('expand2') + tr('Expand'), 'expandMac', 'btn schedulePost') + B(I('share') + tr('Open in {channel}', { channel: channels[v.ch] }), 'intent', 'btn primaryPost', '', blocked)}</div>`
}
/** The records an idea rests on, as they were passed to the AI. */
export const storyFacts = (p: Project) => {
  const i = handOf(p)
  if (!i?.basis.length) return note(tr('You wrote this one yourself, so no record stands behind it.'))
  return `<div class="facts"><b>${E(i.label)}</b>${i.why ? `<p>${E(i.why)}</p>` : ''}${i.basis
    .map((b) => `<b>${E(b.asked)}</b><small>${b.tool} · ${when(b.at)}</small><p class="quote">${E(b.said)}</p>`)
    .join('')}</div>`
}
export const checkMetric = (p: Project) => {
  const m = p.story.metric
  if (!m) return ''
  return `<div class="compareSource"><div><b>${tr('The agent reported')}</b><p>${E(m.quote)}</p></div>${B(p.comparison ? tr('Use title card') : tr('Confirm & use on card'), `compare:${p.story.source}:${m.id}`, 'btn pale')}</div>`
}
const postLinks = () =>
  catLinks(tr('Content'), [
    [tr('This week'), 'home', 'draft'],
    [tr('What went out'), 'queue', 'calendar'],
    [tr('Post settings'), 'finding', 'edit'],
    [tr('Social accounts'), 'channels', 'link'],
  ])
const deskLinks = () =>
  catLinks(tr('More'), [
    [tr('Projects'), 'projects', 'folder'],
    [tr('Activity'), 'activity', 'chart'],
    [tr('Weekly report'), 'weekly', 'draft'],
    [tr('Dev recap'), 'card', 'gift'],
    [tr('Team space'), 'teams', 'team'],
  ])
const headerFor = (v: View, r = '') =>
  `<div class="between sectionTitle"><h1>${title(v.page)}</h1><div class="row">${r}</div></div>`

// ---- retrospective card --------------------------------------------------

export function cardData() {
  const i = [2, 1, 0][S.R.settings.card.period]
  const live = S.R.projects.filter((p) => p.counts[i] > 0)
  const worked = live.reduce((sum, p) => sum + p.worked[i], 0)
  return {
    n: total(i),
    ct: live.length,
    title: [tr('The last 90 days of'), tr('The last 30 days of'), tr('This week in my')][
      S.R.settings.card.period
    ],
    big: [tr('experiments.'), tr('dev rhythm.'), tr('dev log.')][S.R.settings.card.period],
    label: ['90 DAYS', '30 DAYS', 'THIS WEEK'][S.R.settings.card.period],
    date: range([90, 30, 7][S.R.settings.card.period]),
    worked:
      worked >= 3600
        ? tr('{h} h', { h: Math.round(worked / 3600) })
        : tr('{m} min', { m: Math.max(1, Math.round(worked / 60)) }),
  }
}
export function poster() {
  const card = S.R.settings.card
  const c = palettes[S.R.theme].colors
  const info = cardData()
  const bg = [c.card, c.logoPlate, '#171716'][card.style]
  const fg = [c.cardink, c.logo, c.logoPlate][card.style]
  // A bare count beside its label. The Korean catalog adds the counter word.
  const stats = [
    [tr('Projects'), tr('{items}', { items: info.ct })],
    [tr('Total sessions'), tr('{times}', { times: info.n.toLocaleString() })],
    [tr('Agent work time'), info.worked],
  ]
  const dark = card.style === 2 || (!card.style && ['cobalt', 'grove', 'lagoon'].includes(S.R.theme))
  const text = (x: number, y: number, t: string, size: number, w = 600, anchor = 'start') =>
    `<text x="${x}" y="${y}" font-size="${size}" font-weight="${w}" text-anchor="${anchor}">${t}</text>`
  return `<svg class="poster" xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350" fill="${fg}" font-family="Arial,Apple SD Gothic Neo,Noto Sans CJK KR,sans-serif"><rect width="1080" height="1350" fill="${bg}"/><g transform="translate(68 60)">${dark ? `<rect x="-10" y="-10" rx="13" width="356" height="80" fill="${c.logoPlate}"/>` : ''}${logoInner}</g>${text(1012, 109, info.label, 38, 600, 'end')}<rect x="68" y="168" width="944" height="3"/>${text(64, 304, info.title, 72)}${text(58, 454, info.big, 142, 740)}
 <g transform="translate(172 542) scale(6.6)">${dark ? `<path d="${bugPath}" transform="rotate(-12 85 36) translate(53 7) scale(2.8)" fill="none" stroke="${fg}" stroke-width="1.4"/>` : ''}${jumpInner.replace('fill="#211E19" d="M2 65', 'fill="' + fg + '" d="M2 65')}</g><rect x="68" y="1075" width="944" height="3"/>${card.stats ? stats.map(([k, t], j) => text(68 + j * 322, 1147, k, 33, 500) + text(68 + j * 322, 1220, t, 64, 700)).join('') : text(68, 1210, 'Built with Vibemon', 52)}${text(68, 1300, info.date, 32, 500)}</svg>`
}
export const cardText = () => {
  const info = cardData()
  return (
    [
      tr('My dev story from the last 90 days, recorded with Vibemon.'),
      tr('My dev story from the last 30 days, recorded with Vibemon.'),
      tr('My dev story from this week, recorded with Vibemon.'),
    ][S.R.settings.card.period] +
    (S.R.settings.card.stats
      ? ' ' + tr('Projects: {projects}, sessions: {sessions}.', { projects: info.ct, sessions: info.n })
      : '')
  )
}

// ---- side panels ---------------------------------------------------------

function contextSide(p?: Project) {
  if (!p) return noFolder()
  return (
    heading(tr('Work context'), tag('v' + p.ver)) +
    line(
      E(p.name),
      E(p.branch || tr('No branch recorded')) + ' · ' + when(p.at),
      'project:' + p.id,
      glyph(p, 30),
    ) +
    infoRows(p) +
    btn(tr('View handoff'), 'context:' + p.id, 'branch', 'pale') +
    block(tr('Recent evidence'), sessionRows(p.events.slice(0, 3).map((e) => [p, e])))
  )
}
const settingsRows = () =>
  catLinks(tr('This {machine}', { machine: machine() }), [
    [tr('Collection scope'), 'import', 'sliders'],
    [tr('Project folders'), 'folders', 'folder'],
    [tr('Notifications'), 'notify', 'bell'],
    [tr('Color theme'), 'appearance', 'palette', paletteName(palettes[S.R.theme])],
  ]) +
  catLinks(tr('Connections and data'), [
    [tr('Sync and devices'), 'sync', 'cloud'],
    [tr('Manage data'), 'privacy', 'shield'],
    [tr('Vibemon account'), 'channels', 'person', accountSub()],
    [tr('Social accounts'), 'channels', 'link'],
    [tr('Post settings'), 'finding', 'edit'],
    [tr('MCP connection'), 'mcp', 'link'],
  ]) +
  catLinks(tr('Account'), [
    [tr('Team space'), 'teams', 'team'],
    [tr('Plan'), 'plan', 'card'],
  ])
const about = () =>
  `<div class="about">${lockup}<p>${tr('Vibemon {build} for {machine}', { build: E(S.R.build), machine: machine() })}</p><small>${tr('Reads only the session history of projects you choose, and never sends it out.')}</small></div>` +
  catLinks(tr('Explore'), [
    [tr('Replay setup'), 'restart', 'play'],
    [tr('Open menu bar window'), 'openPop', 'mac'],
  ])

// ---- pages ---------------------------------------------------------------

type Page = { body: string; foot?: string; action?: string; right?: string }

function tableResults(v: View) {
  const key = v.key.trim().toLowerCase()
  const ps = projects().filter(
    (x) =>
      (!key || [x.name, x.title, x.branch].join(' ').toLowerCase().includes(key)) &&
      [true, x.star, x.tone !== 'gray', x.tone === 'gray', x.later][v.filter],
  )
  return ps.length
    ? `<div class="pTable">${ps
        .map((p) =>
          B(
            `<div>${byProject(p, 25)}<small class="branchName">${E(p.branch)}</small></div>${pState(p)}<span class="pdesc">${E(p.title)}</span><time>${when(p.at)}</time>${I('right')}`,
            'project:' + p.id,
            'pr',
          ),
        )
        .join('')}</div>`
    : empty(
        tr('No matching projects'),
        tr('Try a different search or filter.'),
        btn(tr('Show all'), 'projects'),
      )
}
function filteredSessions(v: View) {
  const key = v.key.trim().toLowerCase()
  const today = dayOf(S.R.now)
  const rows = allEvents().filter(
    ([p, e]) =>
      (!v.filter || e.tool === ['', 'Claude Code', 'Codex'][v.filter]) &&
      (v.choice < 0 || v.choice === p.id) &&
      (!v.range || today - dayOf(e.at) < [0, 1, 7][v.range]) &&
      [e.tool, e.title, e.body, p.name, p.branch].join(' ').toLowerCase().includes(key),
  )
  const folded = projects()
    .filter((p) => v.choice < 0 || v.choice === p.id)
    .reduce((n, p) => n + p.scriptedCount, 0)
  return block(
    tr('Session history <em>{n}</em>', { n: rows.length }),
    (rows.length
      ? sessionTable(rows)
      : empty(
          tr('Nothing found'),
          tr('Try a different search or filter.'),
          btn(tr('Clear filters'), 'sessions', '', 'pale'),
        )) + foldedNote(folded),
  )
}
function lookup(v: View) {
  const key = v.key.toLowerCase().trim()
  const ps = projects().filter((p) =>
    [p.name, p.summary, p.next, p.title].join(' ').toLowerCase().includes(key),
  )
  const ss = allEvents().filter(([p, e]) =>
    [e.tool, e.title, e.body, p.name].join(' ').toLowerCase().includes(key),
  )
  return (
    (ps.length
      ? block(
          tr('Matching projects'),
          ps
            .map((p) =>
              line(
                E(p.name),
                E(p.title),
                'project:' + p.id,
                glyph(p, 36),
                `<span class="end">${stat(p)}<small>${when(p.at)}</small></span>`,
              ),
            )
            .join(''),
        )
      : '') + (ss.length ? block(tr('Matching sessions'), sessionRows(ss.slice(0, 30))) : '') ||
    empty(tr('No results'), tr('Try another project name or task.'))
  )
}
export const results = (v: View) =>
  v.page === 'projects' ? tableResults(v) : v.page === 'sessions' ? filteredSessions(v) : lookup(v)

function statsContent(v: View) {
  const i = v.filter
  const ps = projects()
  const sum = total(i)
  const cc = ps.reduce((n, p) => n + p.byTool[i][0], 0)
  const worked = ps.reduce((n, p) => n + p.worked[i], 0)
  const folded = ps.reduce((n, p) => n + p.scripted[i], 0)
  const data = Array.from({ length: 7 }, (_, d) => ps.reduce((n, p) => n + p.days[d], 0))
  return (
    seg([tr('This week'), tr('Last 30 days'), tr('Last 90 days')], 'filter', i) +
    `<div class="statline"><div><small>${tr('Sessions you started')}</small><h1>${tr('{items}', { items: sum.toLocaleString() })}</h1></div><div><small>${tr('Time the agents worked')}</small><h2>${span(worked)}</h2></div><div><small>${inlineMark('Claude Code')} Claude Code</small><h2>${cc.toLocaleString()}</h2></div><div><small>${inlineMark('Codex')} Codex</small><h2>${(sum - cc).toLocaleString()}</h2></div></div>` +
    (i === 0 ? `<small>${tr('Time the agents worked, by day')}</small>` + graphDays(data) : '') +
    foldedNote(folded) +
    block(
      tr('Activity by project'),
      ps
        .map((p) =>
          line(
            E(p.name),
            span(p.worked[i]),
            'project:' + p.id,
            glyph(p, 24),
            `<span class="track"><i style="width:${sum ? Math.round((100 * p.counts[i]) / sum) : 0}%"></i></span><b style="width:55px;text-align:right">${tr('{items}', { items: p.counts[i] })}</b>`,
          ),
        )
        .join('') || noFolder(),
    ) +
    note(
      tr(
        'A session counts once, when a person started it. Work time adds up how long each turn took, as the tools recorded it, and leaves out the time you were away. Sessions that work at the same time add up, so a day can show more than 24 hours. Records older than the retention period are left out.',
      ),
      'info',
    )
  )
}
export function correction(v: View, p: Project) {
  const rows = p.corrections[v.idx] || []
  return block(
    tr('Corrections <em>{n}</em>', { n: rows.length }),
    rows
      .map(
        (x) =>
          `<div class="entry"><small>${tr('{when} · added by you', { when: stamp(x.at) })}</small><p>${E(x.body)}</p></div>`,
      )
      .join('') +
      (v.correcting
        ? area(
            tr('Personal note'),
            'commentary',
            v.commentary || '',
            tr('Write what you confirmed or what needs correcting.'),
            2,
            220,
          ) + duo(btn(tr('Cancel'), 'correct', '', 'pale'), btn(tr('Add note'), 'addCorrection'))
        : line(
            tr('Add a correction'),
            tr('The record stays as it was read. Only your note is added.'),
            'correct',
            'edit',
          )),
  )
}
export const toolKeys = ['list_projects', 'get_progress', 'get_handoff', 'get_context']
export const diagnostic = () => ({
  client: 'Vibemon',
  build: S.R.build,
  platform: S.R.platform,
  collector: S.R.settings.paused ? 'paused' : 'ready',
  protected: S.R.live.protected,
  historyFolders: S.R.live.claude + S.R.live.codex,
  projects: S.R.projects.length,
  sessions: S.R.projects.reduce((n, p) => n + p.count, 0),
})
const inputColors = () =>
  `<div class="colorGrid">${Object.entries(palettes)
    .map(([id, p]) =>
      B(
        `<i style="background:${p.colors.frame}"><i style="background:${p.colors.control}"></i></i><span>${p.name}</span>${S.R.theme === id ? I('check') : ''}`,
        'theme:' + id,
        S.R.theme === id ? 'chosen' : '',
        paletteName(p),
      ),
    )
    .join('')}</div>`
export const colorDialog = () =>
  `<div class="between"><h2>${tr('Colors')}</h2>${ic('x', 'close', tr('Close'))}</div>${inputColors()}`

function page(v: View): Page {
  const r = v.page
  const set = S.R.settings
  const ps = projects()
  const p = proj(v.p)
  const m = machine()
  const own = socialPage(v, p) || personaPage(v)
  if (own) return own
  switch (r) {
    case 'projects':
      return {
        body:
          nowSection() +
          searchBox(v, tr('Search projects, work or branches')) +
          seg(
            [
              tr('All {n}', { n: ps.length }),
              tr('Starred'),
              tr('In progress'),
              tr('Needs a look'),
              tr('Later'),
            ],
            'filter',
            v.filter,
            'underline',
          ) +
          `<div data-results>${ps.length ? tableResults(v) : noFolder()}</div>` +
          block(tr('Recent sessions'), sessionTable(allEvents().slice(0, 4))),
        action: softButton(tr('Manage folders'), 'folders', 'folder'),
        right: ps.length ? contextSide(ps[0]) : about(),
      }
    case 'sessions':
      return {
        action: opt(
          'choice',
          [[-1, tr('Any project')], ...ps.map((x) => [x.id, x.name] as [number, string])],
          v.choice,
        ),
        body:
          nowSection() +
          searchBox(v, tr('Search sessions, work or branches')) +
          '<div class="sessionFilters">' +
          seg([tr('All tools'), 'Claude Code', 'Codex'], 'filter', v.filter) +
          options('range', [tr('All time'), tr('Today'), tr('Last 7 days')], v.range) +
          '</div><div data-results>' +
          filteredSessions(v) +
          '</div>',
        right: ps.length ? contextSide(proj(v.choice) || ps[0]) : deskLinks(),
      }
    case 'activity':
      return {
        body: statsContent(v),
        right:
          heading(tr("This week's report")) +
          line(tr('Weekly report'), tr('Summary by project'), 'weekly', 'brief') +
          line(tr('Dev recap'), tr('Make a shareable image'), 'card', 'gift') +
          note(tr('Recap cards never include project names or details.'), 'lock') +
          block(
            tr('What counts'),
            strip(tr('Summaries kept'), [tr('7 days'), tr('30 days'), tr('90 days')][set.retention]) +
              line(tr('Manage data'), '', 'privacy', 'shield'),
          ),
      }
    case 'weekly': {
      const live = ps.filter((x) => x.counts[0])
      const days = Array.from({ length: 7 }, (_, d) => ps.reduce((n, x) => n + x.days[d], 0))
      return {
        body: live.length
          ? `<div class="between"><span class="work">${workspace()}</span><small>${range(7)}</small></div><h1 class="xl">${trn(total(0), '{n} session', '{n} sessions')}</h1><small>${tr('Time the agents worked, by day')}</small>${graphDays(days)}` +
            block(
              tr('Progress by project'),
              live
                .map((x) =>
                  B(
                    `<div class="between">${byProject(x)}${stat(x)}</div><p class="${x.found[0] ? 'quote' : ''}">${E(x.summary)}</p><small>${E(x.observed)}${x.next ? ' · ' + tr('Next: {next}', { next: E(x.next) }) : ''}</small>`,
                    'project:' + x.id,
                    'report',
                  ),
                )
                .join(''),
            ) +
            note(
              tr('Made from the last 7 days of the projects you chose on this {machine}.', {
                machine: m,
              }),
              'shield',
            )
          : empty(tr('Nothing this week'), tr('Sessions from the last 7 days will be gathered here.')),
        foot: live.length
          ? duo(btn(tr('Copy summary'), 'copy:weekly', 'copy', 'pale'), btn(tr('Recap card'), 'card', 'gift'))
          : '',
      }
    }
    case 'settings':
      return {
        body:
          block(
            tr('General'),
            strip(tr('Language'), options('language', languageNames(), set.language)) +
              `<small class="hint">${tr('Follows your system until you choose one.')}</small>` +
              toggle(tr('Open at login'), '', 'flag:login', set.login) +
              toggle(tr('Notify me about suggestions'), '', 'flag:notify', set.notify) +
              toggle(
                tr('Tell me when a session waits for me'),
                tr('Once, after it has waited a minute for an approval or an answer.'),
                'flag:waiting',
                set.waiting,
              ) +
              toggle(
                tr('Count automated runs'),
                tr('Runs a script started are listed but not counted unless this is on.'),
                'flag:scripted',
                set.scripted,
              ) +
              toggle(
                tr('Quiet hours'),
                tr('No notifications from 10 p.m. to 9 a.m.'),
                'flag:quiet',
                set.quiet,
              ) +
              strip(tr('AI that writes'), options('engine', engineLabels(), set.engine)) +
              `<small class="hint">${tr(
                'It writes with the account signed in on this {machine}. It gets your requests and their results with details hidden, never files or raw sessions.',
                { machine: machine() },
              )}</small>`,
          ) +
          line(tr('Update'), updateStatus()[0], 'update', 'download') +
          line(tr('Show diagnostics'), `Vibemon ${E(S.R.build)}`, 'diag', 'pulse') +
          (S.diag
            ? `<div class="codebox"><pre>${E(JSON.stringify(diagnostic(), null, 2))}</pre></div>` +
              line(
                tr('Export diagnostics file'),
                tr("Session content and paths aren't included."),
                'diagnose',
                'download',
              )
            : '') +
          settingsRows(),
        right: about(),
      }
    case 'card':
    case 'cardPreview': {
      if (!ps.length) return { body: noFolder() }
      const card = set.card
      return {
        body: `<div class="posterBg"><div class="art">${poster()}</div></div>`,
        right:
          heading(tr('Card settings')) +
          (r === 'card'
            ? seg([tr('Last 90 days'), tr('Last 30 days'), tr('This week')], 'cardPeriod', card.period) +
              seg([tr('Theme'), tr('Light'), tr('Dark')], 'cardStyle', card.style) +
              toggle(
                tr('Work stats'),
                tr('Session count for chosen projects'),
                'flag:cardStats',
                card.stats,
              ) +
              toggle(
                tr('Account name'),
                tr('You can add it after connecting an account.'),
                'flag:cardHandle',
                false,
                true,
              ) +
              toggle(
                tr('Friday recap reminder'),
                tr('Changes along with the weekly report notification.'),
                'slot:topics:2',
                set.topics[2],
              ) +
              `<div class="cardfoot">${btn(tr('Review before sharing'), 'cardPreview', 'share')}</div>`
            : note(
                tr('No project names, code or paths are included. Post the saved image yourself.'),
                'shield',
              ) +
              line(tr('Copy caption for sharing'), '', 'copy:card', 'copy') +
              `<div class="cardfoot">${duo(btn(tr('Copy caption'), 'copy:card', 'copy', 'pale'), btn(tr('Save PNG'), 'png', 'download'))}</div>`),
      }
    }
    case 'sync': {
      // Sync needs the Vibemon account. Without it (or in a build that has no
      // server) the switches still say which projects may go, and nothing does.
      const account = S.social.account
      const syncing = ps.filter((x) => x.sync).length
      const lead = !account.available
        ? note(
            tr("This build can't sign in, so nothing is synced. Everything stays on this {machine}.", {
              machine: m,
            }),
            'lock',
          )
        : !signedIn()
          ? note(
              tr('Sign in to your Vibemon account to sync. Until then, everything stays on this {machine}.', {
                machine: m,
              }),
              'lock',
            ) + group(accountRow())
          : note(
              syncing
                ? tr(
                    'Projects you turn on below go to your phone as a masked summary, with the sessions open in them now, this week’s post and a picture of your board counted from them. Everything else stays on this {machine}.',
                    { machine: m },
                  )
                : tr('Turn on a project below to see it on your phone. Until then, nothing is sent.'),
              'shield',
            )
      return {
        body:
          lead +
          group(
            line(
              tr('This {machine}', { machine: m }),
              'Claude Code · Codex',
              'sessions',
              'mac',
              tag(
                set.paused
                  ? tr('Paused')
                  : set.scanned
                    ? tr('Read {when}', { when: when(set.scanned) })
                    : tr('Not read yet'),
                set.paused ? 'gold' : 'green',
              ),
            ),
          ) +
          block(
            tr('Projects to sync'),
            ps
              .map((x) =>
                toggle(
                  E(x.name),
                  x.sync
                    ? tr('Summary, open sessions and this week’s post go to your phone')
                    : tr('This {machine} only', { machine: m }),
                  `mark:${x.id}:sync`,
                  x.sync,
                  !account.available,
                ),
              )
              .join('') || noFolder(),
          ) +
          block(
            tr('Reading status'),
            strip(
              tr('History folders'),
              tr('Claude Code {claude} · Codex {codex}', {
                claude: S.R.live.claude,
                codex: S.R.live.codex,
              }),
            ) +
              strip(tr('Last read'), stamp(set.scanned)) +
              line(S.R.live.scanning ? tr('Reading…') : tr('Read again now'), '', 'scan', 'refresh') +
              toggle(
                tr('Pause collecting'),
                tr("While it's on, new sessions aren't read."),
                'flag:paused',
                set.paused,
              ),
          ) +
          line(tr('MCP connection'), '', 'mcp', 'link') +
          line(tr('Manage data'), '', 'privacy', 'shield'),
      }
    }
    case 'privacy':
      return {
        body:
          note(
            tr(
              'Raw sessions and code are never stored. Only summaries with details hidden are kept, encrypted, on this {machine}.',
              { machine: m },
            ),
            'lock',
          ) +
          block(
            tr('Data on this {machine}', { machine: m }),
            strip(
              tr('Keep summaries for'),
              options('retention', [tr('7 days'), tr('30 days'), tr('90 days')], set.retention),
            ) +
              strip(tr('Storage'), S.R.live.protected ? tr('Encrypted') : tr('Not saving')) +
              line(
                tr('Folders to read'),
                trn(ps.length, '{n} selected', '{n} selected'),
                'folders',
                'folder',
              ) +
              line(
                tr('Export summaries'),
                tr('JSON file · no paths or raw text'),
                'exportLocal',
                'download',
              ) +
              note(tr('Raw sessions and personal paths are never exported.'), 'shield'),
          ) +
          line(tr('MCP connection'), '', 'mcp', 'link') +
          line(tr('Devices and sync'), '', 'sync', 'shield') +
          B(tr('Erase Vibemon data on this {machine}', { machine: m }), 'erase', 'danger linkbtn'),
      }
    case 'notify':
      return {
        body:
          [tr('Handoffs to you'), tr('Drafts to review'), tr('Weekly report'), tr('Scheduled post results')]
            .map((t, i) =>
              toggle(
                t,
                [
                  tr('Available once the team server is ready.'),
                  tr("Lets you know when there's something worth posting."),
                  tr('Once, on Friday afternoon.'),
                  tr('Available after you connect an account.'),
                ][i],
                'slot:topics:' + i,
                [1, 2].includes(i) && set.topics[i],
                ![1, 2].includes(i),
              ),
            )
            .join('') +
          toggle(
            tr('Work type changes'),
            tr('At most once a month, after you confirm your type.'),
            'flag:personaShift',
            !S.R.persona.quiet,
          ) +
          note(
            tr(
              'Notifications show only the project name and a fixed reason, never post text or session content.',
            ),
          ),
        foot: btn(tr('View notifications'), 'alerts'),
      }
    case 'update':
      return updatePage()
    case 'appearance':
      return { body: inputColors() + note(tr('Applies to both windows right away.')) }
    case 'plan':
      return {
        body:
          ['Community', 'Pro', 'Team']
            .map((t, i) =>
              group(
                `<div class="pad"><div class="between"><h2>${t}</h2>${tag(i ? tr('Coming soon') : tr('Current'), i ? '' : 'gold')}</div><p>${
                  [
                    tr('Session reading on your {machine}, handoff summaries, draft copying', {
                      machine: m,
                    }),
                    tr('Device sync, mobile approval, weekly reports, remote MCP'),
                    tr('Project permissions, assignee handoffs, team reports and activity history'),
                  ][i]
                }</p></div>`,
              ),
            )
            .join('') + note(tr("Pro and Team aren't for sale yet, and payments aren't open.")),
      }
    case 'alerts': {
      const al = alerts()
      return {
        body:
          `<div class="between">${tag(tr('Unread {n}', { n: unread().length }))}${B(tr('Mark all read'), 'markall', 'textbtn')}</div>` +
          (al
            .map(([id, t, s, , i]) =>
              line(t, s, 'read:' + id, i, set.seen.includes(id) ? I('right') : '<i class="new"></i>'),
            )
            .join('') ||
            empty(
              tr('No new notifications'),
              tr('Choose what you get in notification settings.'),
              btn(tr('Notification settings'), 'notify'),
            )),
        action: ic('gear', 'notify', tr('Notification settings')),
      }
    }
    case 'search':
      return {
        body: searchBox(v, tr('Search projects and sessions')) + `<div data-results>${lookup(v)}</div>`,
      }
  }
  if (!p) return { body: noFolder(), right: deskLinks() }
  const info =
    heading(tr('Project info')) +
    strip(tr('Branch'), E(p.branch || tr('No record'))) +
    strip(tr('Shared with'), tr('This {machine} only', { machine: m })) +
    strip(tr('This week'), trn(p.counts[0], '{n} session', '{n} sessions')) +
    strip(tr('Folder'), E(p.path)) +
    block(tr('Related handoffs'), `<small>${tr('No related handoffs.')}</small>`) +
    catLinks(tr('Shortcuts'), [
      [tr('Evidence'), 'evidence:' + p.id, 'code'],
      [tr('Sessions'), 'sessions', 'clock'],
      usable(p) && [tr('Polish draft'), 'edit:' + p.id, 'draft'],
    ])
  if (r === 'project')
    return {
      body:
        introRow(p) +
        `<h1 class="spaceTitle">${E(p.title)}</h1><small>${I('branch')} ${E(p.branch || tr('No branch recorded'))} · v${p.ver} · ${when(p.at)}</small>` +
        seg([tr('Overview'), tr('Session log'), tr('Handoff')], 'filter', v.filter, 'underline') +
        (v.filter === 0
          ? facts(p) +
            line(
              tr('Private note'),
              E(p.note) || tr('Stays only on this {machine}.', { machine: m }),
              'memo:' + p.id,
              'note',
            ) +
            line(tr('Activity'), tr("This week's sessions by project"), 'activity', 'chart') +
            ''
          : v.filter === 1
            ? sessionRows(p.events.map((e) => [p, e])) +
              foldedNote(p.scriptedCount) +
              note(
                tr(
                  'Raw text and paths are never stored. Only summaries with details hidden are on this {machine}.',
                  { machine: m },
                ),
                'lock',
              )
            : line(tr('Latest handoff'), 'v' + p.ver + ' · ' + when(p.at), 'context:' + p.id, 'hand') +
              `<small>${tr('No handoffs sent.')}</small>`),
      foot: duo(
        btn(tr('Handoff'), 'context:' + p.id, 'hand', 'pale'),
        usable(p)
          ? btn(tr('View draft'), 'edit:' + p.id, 'draft')
          : btn(tr('View evidence'), 'evidence:' + p.id, 'code'),
      ),
      action: ic('star', `mark:${p.id}:star`, tr('Starred'), p.star ? 'star' : ''),
      right: info,
    }
  if (r === 'memo')
    return {
      body:
        introRow(p) +
        area(tr('A note only you see'), 'text', v.text ?? p.note, tr('Things to check next time'), 6) +
        note(
          tr(
            'This note never goes into handoffs, suggestions or assistant answers. It is encrypted and saved only on this {machine}.',
            { machine: m },
          ),
          'lock',
        ),
      foot: btn(tr('Save'), 'saveMemo'),
      right: info,
    }
  if (r === 'context')
    return {
      body:
        introRow(p) +
        `<small>${E(p.branch || tr('No branch recorded'))} · v${p.ver} · ${when(p.at)}</small>` +
        facts(p) +
        line(tr('Evidence'), trn(p.events.length, '{n} record', '{n} records'), 'evidence:' + p.id, 'code') +
        note(
          tr("This summary keeps the session history's own words. Copy it and pass it on yourself."),
          'shield',
        ),
      foot: duo(
        btn(tr('Copy'), 'copy:context', 'copy', 'pale'),
        btn(tr('View sessions'), 'sessions', 'code'),
      ),
      action: opt(
        'jumpProject',
        ps.map((x) => [x.id, x.name] as [number, string]),
        p.id,
      ),
      right: info,
    }
  if (r === 'liveSession') {
    const n = nowRows().find((row) => row.id === v.idx && row.project === p.id)
    if (!n || S.R.settings.paused)
      return {
        body: empty(
          tr('Session no longer open'),
          tr('Refresh the session list to see what is still running.'),
        ),
        foot: btn(tr('Sessions'), 'sessions'),
      }
    const history = p.events.filter((e) => e.session === n.session && e.tool === n.tool)
    const [word, tint] = nowWord(n)
    const branch = p.sessions.find((s) => s.id === n.session)?.branch
    return {
      body:
        `<div class="between">${byProject(p)}${tag(word, tint)}</div><h2 class="spaceTitle">${E(n.title || n.name)}</h2><div class="sourceLine">${inlineMark(n.tool)}${n.tool} · ${nowSource(n)}${branch ? ' · ' + E(branch) : ''}</div>` +
        (history.length
          ? block(
              tr('Last recorded request'),
              `<b>${E(history[0].title)}</b><p class="quote">${E(history[0].body)}</p><small>${stamp(history[0].at)}</small>`,
            ) +
            `<div class="resumeStep"><div><b>${history[0].next ? tr("Next, from the tool's note") : tr('Vibemon suggests')}</b><p>${E(history[0].next || history[0].suggestion)}</p></div>${n.canResume ? B(I('copy') + tr('Copy context'), 'copySession:' + n.id, 'btn pale') : ''}</div>` +
            block(tr('This session only'), sessionRows(history.map((e) => [p, e])))
          : note(tr('No matching excerpt yet. Look for the title above in the original tool.'))) +
        note(
          tr(
            'Answer approvals and questions in the original window. A resume command only goes to the clipboard.',
          ),
        ),
      foot: duo(
        btn(tr('Sessions'), 'sessions', 'code', 'pale'),
        n.canResume
          ? btn(tr('Copy resume command'), 'resumeText:' + n.id, 'copy')
          : btn(tr('Copy context'), 'copySession:' + n.id, 'copy'),
      ),
    }
  }
  if (r === 'evidence') {
    const e = v.idx
      ? p.events.find((x) => x.id === v.idx)
      : p.events.find((x) => x.id === p.source) || p.events[0]
    if (!e)
      return {
        body: introRow(p) + empty(tr('Nothing recorded'), tr('No sessions have been read for this project.')),
        right: info,
      }
    const flag = (on: boolean, yes: string) => (on ? yes : tr('No record'))
    return {
      body:
        `<div class="between">${byProject(p)}${tag('v' + p.ver)}</div><h2 class="spaceTitle">${E(e.title)}</h2><div class="sourceLine">${inlineMark(e.tool)}${e.tool} · ${stamp(e.at)}</div><p>${E(e.id === p.story.source ? p.story.confirmed : e.body)}</p>` +
        block(
          tr('Local excerpt, details hidden'),
          `<div class="codebox"><small>${I('lock')} ${tr('Shown only on this {machine} · {tool}', { machine: m, tool: e.tool })}</small><pre>${E(
            tr(
              'Asked   {asked}\nEdits   {edits}\nTests   {tested}\nCommit  {committed}\nPush    {pushed}\nDeploy  {deployed}',
              {
                asked: e.asked,
                edits: e.edits ? trn(e.edits, '{n} time', '{n} times') : tr('No record'),
                tested: testWord(e.tests) || tr('No record'),
                committed: flag(e.committed, tr('Recorded')),
                pushed: flag(e.pushed, tr('Recorded')),
                deployed: flag(e.deployed, tr('Command ran')),
              },
            ),
          )}</pre></div>`,
        ) +
        note(
          tr(
            'A mark appears only when the command itself is in the record and did not fail. A push is not a deploy.',
          ),
        ) +
        (handOf(p)?.basis.some((b) => b.event === e.id)
          ? note(tr('The post on the editor rests on this'), 'check')
          : btn(tr('Write a post from this'), `writeFrom:${p.id}:${e.id}`, 'draft', 'pale')) +
        block(tr('More from this project'), sessionTable(p.events.map((x) => [p, x]))) +
        correction({ ...v, idx: e.id }, p),
      foot: btn(tr('Project overview'), 'project:' + p.id),
      right: info,
    }
  }
  return { body: noFolder() }
}
const groupOf = (r: string) =>
  ['channels', 'approval'].includes(r)
    ? 'post'
    : ['settings', 'notify', 'appearance', 'plan', 'sync', 'privacy', 'update'].includes(r)
      ? 'more'
      : ''

export function workspaceView(v: View) {
  const r = v.page
  const o = page(v)
  const right =
    o.right ??
    (groupOf(r) === 'post'
      ? postLinks() + block(tr('Latest published'), `<small>${tr('Nothing posted yet.')}</small>`)
      : groupOf(r) === 'more'
        ? settingsRows()
        : deskLinks())
  return `<div class="canvas page-${r}"><div class="mainCol"><div class="scroll">${headerFor(v, o.action || '')}${o.body}</div>${o.foot ? `<div class="cta">${o.foot}</div>` : ''}</div><aside class="inspector">${right}</aside></div>`
}

// ---- first run and folder sheet ------------------------------------------

export const feature = (p: Project, cmd: string) =>
  B(
    `${landscape}<div class="featureCopy"><div class="row">${byProject(p, 23)}<i class="pipe"></i><span>${E(p.branch || tr('No branch recorded'))}</span></div><b class="bigtitle">${E(p.title)}</b><div class="row proof">${I('ok')}${p.state} · ${when(p.at)}</div></div>`,
    cmd,
    'feature',
  )
export function setupContent(v: View) {
  const set = S.R.settings
  const done = S.R.setup >= S.R.done
  const step = done ? S.sheet : S.R.setup
  const m = machine()
  const picked = S.R.found.filter((f) => f.on).length
  const q = projects().find((p) => p.count > 0)
  let content = ''
  let cta = ''
  let title = [
    tr('Get ready to pick up your work'),
    tr('Which projects should we look at?'),
    tr("Let's bring in your session history"),
    tr('Found your first work'),
    personaStep().title,
    tr('Choose where to post'),
    tr('Start with your usual tone'),
  ][step]
  const next = (s = tr('Continue'), off = false) =>
    done ? btn(tr('Done'), 'dismiss') : btn(s, 'step:' + (step + 1), '', '', off)
  if (step === 0) {
    content =
      `<div class="welcome">${lockup}${landscape}</div><p>${tr('Gathers what you do in Claude Code and Codex into handoffs and post drafts.')}</p>` +
      note(
        tr(
          'Start on this {machine} with no account. Only the session history of projects you choose is read, and it stays here unless you turn on something that sends it.',
          { machine: m },
        ),
        'lock',
      )
    cta = next(tr('Choose projects'))
  }
  if (step === 1) {
    content =
      `<p>${tr('Only Claude Code and Codex history from the projects you choose is read.')}</p>` +
      (S.R.found
        .map((f, i) =>
          B(
            `<span class="glyph g${i % 5}" style="--sz:29px">${I('folder')}</span><div class="grow"><strong>${E(f.name)}</strong><small>${E(f.path)}${f.sessions ? ' · ' + trn(f.sessions, '{n} session · {when}', '{n} sessions · {when}', { when: when(f.last) }) : ''}</small></div><i class="tick ${f.on ? 'on' : ''}">${f.on ? I('check') : ''}</i>`,
            `pick:${f.id}:${f.on ? 0 : 1}`,
            'line',
          ).replace('<button', `<button role="checkbox" aria-checked="${f.on}"`),
        )
        .join('') ||
        (S.R.live.scanning
          ? `<p>${tr('Looking for session history…')}</p>`
          : note(
              tr(
                "Couldn't find folders with recent history. Add a folder where you used Claude Code or Codex.",
              ),
              'folder',
            ))) +
      line(tr('Add another folder'), '', 'addFolder', 'plus') +
      note(tr('Unchecking a project erases its summaries and stops reading it.'), 'folder')
    cta = next(trn(picked, 'Continue with {n} folder', 'Continue with {n} folders'), !picked)
  }
  if (step === 2) {
    content =
      block(
        tr('Where sessions come from'),
        ['Claude Code', 'Codex', 'Git']
          .map((s, i) =>
            toggle(
              s,
              [tr('Requests and work reports'), tr('Command output and checks'), tr('Not supported yet')][i],
              'slot:sources:' + i,
              i < 2 && set.sources[i],
              i === 2,
            ),
          )
          .join(''),
      ) +
      block(tr('How far back'), seg([tr('7 days'), tr('30 days'), tr('90 days')], 'lookback', set.period)) +
      note(tr('Tokens and personal paths are hidden, and raw text is never stored.'), 'shield')
    cta = next(tr('Load history'), !set.sources.slice(0, 2).some(Boolean))
  }
  if (step === 3) {
    if (S.R.live.scanning && !q) {
      title = tr('Reading your history')
      content = `<div class="empty">${bug()}<b>${tr('One moment')}</b><p>${tr('Reading session files in the folders you chose.')}</p></div>`
      cta = btn(tr('Continue'), 'step:4', '', '', true)
    } else if (q) {
      content =
        feature(q, 'inspect') +
        infoRows(q) +
        line(
          trn(q.events.length, 'View {n} source', 'View {n} sources'),
          when(q.at) + (q.branch ? ' · ' + E(q.branch) : ''),
          'inspect',
          'code',
        ) +
        (v.show ? sessionRows(q.events.slice(0, 6).map((e) => [q, e])) : '')
      cta = duo(btn(tr('Start now'), 'finish', '', 'pale'), next())
    } else {
      title = tr('No history in the chosen folders')
      content = note(tr('Try a longer period or other folders.'), 'folder')
      cta = btn(tr('Choose folders again'), 'step:1')
    }
  }
  if (step === 4) {
    const p = S.R.persona
    if (!p.asked) {
      content = personaStep().content
      cta = duo(btn(tr('Later'), 'step:5', '', 'pale'), btn(tr('Start'), 'personaStart:next', 'spark'))
    } else {
      title = p.state === 'ready' ? tr('Your work type') : tr('Finding your work type')
      content =
        p.state === 'ready'
          ? typeCard(p) +
            `<p>${tr('Check it in My work type when you have a moment. Nothing is used until you do.')}</p>`
          : `<div class="typeOffer">${character(-2, 120)}<div><b>${E(p.code || '?·?·?·?')}</b><small>${tr('Started. The result waits in My work type.')}</small></div></div>`
      cta = next()
    }
  }
  if (step === 5) {
    content =
      `<p>${tr('Connecting accounts is optional. You can copy a draft, or post it yourself with “Open in Threads”.')}</p>` +
      channels.map((x, i) => toggle(x, tr('Not connected yet'), 'channel:' + i, false, true)).join('') +
      note(
        tr('Connect Threads and X later in Settings, under Social accounts, after you sign in to Vibemon.'),
        'eye',
      )
    cta = duo(btn(tr('Skip'), 'finish', '', 'pale'), next())
  }
  if (step === 6) {
    content =
      seg([xChannel, I('threads') + ' Threads'], 'net', v.ch) +
      area(tr('Sample posts'), 'voice', set.voice, tr('Paste something you wrote.'), 3) +
      seg(styles(), 'style', set.style) +
      `<small>${tr('For now, only the style you choose is used. Samples are encrypted and kept on this {machine}.', { machine: m })}</small>`
    cta = done ? btn(tr('Done'), 'dismiss') : btn(tr('Start in the menu bar'), 'finish')
  }
  return `<section class="setupPane" data-pane="1" role="dialog" aria-label="${title}"><header class="between">${done || step === 0 ? '<span></span>' : ic('left', 'step:' + (step - 1), tr('Previous'))}<small>${done ? '' : step + 1 + ' / ' + S.R.done}</small>${ic('x', 'dismiss', tr('Close'))}</header><div class="scroll"><h1>${title}</h1>${content}</div><div class="cta">${cta}</div></section>`
}
export { monthDay }

// ---- the app's own update -------------------------------------------------

const busyUpdate = () => ['checking', 'downloading', 'installing'].includes(S.R.live.update.phase)
/// A headline and a detail line for where the update stands. Both are markup.
export function updateStatus(): [string, string] {
  const u = S.R.live.update
  const v = E(u.version)
  const at = u.checked ? tr('Last checked {at}', { at: stamp(u.checked) }) : tr('Not checked yet.')
  switch (u.phase) {
    case 'off':
      return [
        tr("This build doesn't check for updates"),
        tr('Development builds you make yourself have no update channel.'),
      ]
    case 'checking':
      return [tr('Checking for updates'), at]
    case 'latest':
      return [tr("You're up to date"), at]
    case 'available':
      return [
        tr('Version {version} is available', { version: v }),
        tr('It restarts to switch as soon as it downloads.'),
      ]
    case 'downloading':
      return [
        tr('Downloading {version} · {progress}%', { version: v, progress: u.progress }),
        tr('You can keep working while it downloads.'),
      ]
    case 'ready':
      return [
        tr('Version {version} is downloaded', { version: v }),
        tr('It switches when you restart or quit Vibemon.'),
      ]
    case 'installing':
      return [tr('Installing the update'), tr('Vibemon will reopen in a moment.')]
    case 'failed':
      return [tr("Couldn't update"), E(u.error) || tr('Try again shortly.')]
    default:
      return [u.checked ? tr('No update right now') : tr('Not checked yet'), at]
  }
}
/// The one button that moves the update forward, if any.
export function updateButton(small = false) {
  const u = S.R.live.update
  if (u.phase === 'off') return ''
  if (u.version && ['available', 'ready', 'failed', 'downloading'].includes(u.phase))
    return btn(
      u.phase === 'ready'
        ? tr('Restart now')
        : u.phase === 'downloading'
          ? tr('Downloading')
          : tr('Download and restart'),
      'updateInstall',
      u.phase === 'ready' ? 'refresh' : 'download',
      small ? 'pale' : '',
      busyUpdate(),
    )
  return btn(tr('Check now'), 'updateCheck', 'refresh', 'pale', busyUpdate())
}
const releaseNotes = (text: string) =>
  text
    .split('\n')
    .map((l) => l.trim().replace(/^[-*]\s+/, '· '))
    .filter(Boolean)
    .slice(0, 14)
    .map((l) => `<p>${E(l)}</p>`)
    .join('')
function updatePage() {
  const u = S.R.live.update
  const m = machine()
  const [title, detail] = updateStatus()
  return {
    body:
      group(
        `<div class="pad"><div class="between"><h2>${title}</h2>${tag(tr('Current {version}', { version: E(u.current) }), u.required ? 'gold' : '')}</div><p>${detail}</p></div>`,
      ) +
      (u.required
        ? note(
            tr('This version is no longer supported. Update to {minimum} or later to keep using it.', {
              minimum: E(u.minimum),
            }),
            'info',
          )
        : '') +
      (u.version && u.notes
        ? block(tr("What's new in {version}", { version: E(u.version) }), releaseNotes(u.notes))
        : '') +
      block(
        tr('Options'),
        toggle(
          tr('Check and download automatically'),
          tr('Checks about every 6 hours. A downloaded update switches in when you restart or quit.'),
          'flag:autoUpdate',
          S.R.settings.autoUpdate,
          !u.channel,
        ),
      ) +
      note(
        tr(
          'Checking for updates downloads one version list from a fixed address. Nothing about this {machine} or its history is sent.',
          { machine: m },
        ),
        'shield',
      ) +
      note(
        tr(
          'Downloaded files are installed only after their signature and version are checked. New versions roll out over a few days. Check now gets one right away.',
        ),
        'lock',
      ),
    foot: updateButton() || undefined,
  }
}
/// Covers the work window while this version must update.
export function updateSheet() {
  const u = S.R.live.update
  const [title, detail] = updateStatus()
  const content =
    `<p>${tr('The version you have, {version}, is no longer supported. Update to keep using it.', { version: E(u.current) })}</p>` +
    strip(tr('Your version'), E(u.current)) +
    strip(tr('Required version'), tr('{version} or later', { version: E(u.minimum) })) +
    (u.version ? strip(tr('New version'), E(u.version)) : '') +
    note(`${title}. ${detail}`, u.phase === 'failed' ? 'info' : 'download') +
    (u.phase === 'failed'
      ? note(
          tr("If it still doesn't work, quit Vibemon and install the new version from the download page."),
          'info',
        )
      : '') +
    note(
      tr('Summaries, drafts and settings saved on this {machine} stay as they are.', {
        machine: machine(),
      }),
      'lock',
    )
  return `<div class="mask setup"></div><section class="setupPane updateSheet" data-pane="1" role="alertdialog" aria-modal="true" aria-label="${tr('You need to update')}"><header class="between"><span></span><small>${tr('Update')}</small><span></span></header><div class="scroll"><h1>${tr('You need to update')}</h1>${content}</div><div class="cta">${duo(btn(tr('Quit Vibemon'), 'quit', '', 'pale'), updateButton())}</div></section>`
}
