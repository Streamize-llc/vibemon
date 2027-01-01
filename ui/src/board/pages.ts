// The app's own tabs in the board's frame: marketing, work records, the
// team's week and the assistant connection. Same records and commands as
// before; only the drawing is new.
import { I } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S, channels, dayOf, logoNet, machine, monthDay, opt, options as pick, range, span, weekday, when, type View } from '../kit'
import { axisNames, effectRows, peaks, character, hueOf, kindOf, personaPage, portrait, shiftBlock, sides, strengthWord } from '../persona'
import { accountLabel, accountOf, accountRow, linkHelp, net, shownNets, usage } from '../social'
import type { Now, Persona, Project } from '../types'
import {
  allEvents,
  cardData,
  factRows,
  foldedNote,
  nowElse,
  nowSource,
  nowWord,
  poster,
  proj,
  projects,
} from '../views'
import { icon } from './art'
import { mcpPage } from './assistant'
import { lastDays, left, shipped } from './facts'
import { boardShell, gold, info, pale, segment, small, switchRow, tint } from './shell'
import { onBoard, MINE } from './state'
import { finding, sentPage, week } from './week'

/** The tile that shows the same thing small, by page. */
export const smallTile: Record<string, string> = {
  sessions: 'wait',
  activity: 'hours',
  projects: 'launch',
  persona: 'type',
  weekly: 'weekly',
}
const pinned = (page: string) => {
  const id = smallTile[page]
  if (!id) return ''
  const own = S.R.board.own.find((o) => o.base === id && onBoard(MINE, o.id))?.id ?? ''
  const on = onBoard(MINE, id) ? id : own
  return pale(
    icon('tiles', 16) + (on ? tr('See it on the board') : tr('Put on the board')),
    on ? `bJust:${on}` : `bPin:${id}`,
    false,
    'md',
  )
}
const head = (v: View, name: string, tail = '') =>
  `<div class="bTop"><h1>${name}</h1><div class="bTools">${tail}${pinned(v.page)}</div></div>`
const page = (v: View, name: string, body: string, tail = '') =>
  boardShell(v, `<section class="page tab">${head(v, name, tail)}${body}</section>`)
const cols = (main: string, side: string, cl = '') =>
  `<div class="cols ${cl}"><div class="wide">${main}</div><div class="thin">${side}</div></div>`
const none = (text: string, act = '') => `<div class="infoBox none">${text}${act}</div>`
const h2 = (text: string, tail = '') => `<div class="h2"><h2>${text}</h2>${tail}</div>`
const field = (v: View, label: string) =>
  `<label class="find">${I('search')}<input data-bind="key" type="search" autocomplete="off" aria-label="${label}" placeholder="${label}" value="${E(v.key)}"></label>`
const noFolder = () =>
  none(tr('No projects chosen'), gold(tr('Choose projects'), 'pref:projects'))
const toneOf = (t: string) => ({ green: 'good', gold: 'wait', red: 'bad', blue: 'cool' })[t] ?? ''
const stateTag = (p: Project) => tint(E(p.state), toneOf(p.tone))

// ---- marketing ------------------------------------------------------------

function sns(v: View) {
  const s = S.social
  const ready = s.account.available && s.account.signedIn && s.server !== 'closed'
  const row = (ch: number) => {
    const a = accountOf(ch)
    const act =
      s.linking === net[ch]
        ? pale(tr('Stop'), 'snsLinkStop', false, 'md')
        : !ready
          ? gold(tr('Connect'), 'connect:' + ch, !s.account.available, 'md')
          : a?.state === 'linked'
            ? pale(tr('Disconnect'), 'snsUnlinkAsk:' + net[ch], false, 'md')
            : a?.state === 'unavailable'
              ? ''
              : gold(a?.state === 'needs_reconnect' ? tr('Reconnect') : tr('Connect'), 'snsLink:' + net[ch], false, 'md')
    return `<div class="lrow tall" data-net="${net[ch]}">${logoNet(ch)}<div class="grow"><b>${channels[ch]}</b><small>${accountLabel(ch)}${usage(a)}</small></div>${act}</div>`
  }
  return page(
    v,
    tr('Social accounts'),
    `<div class="wide"><div>${shownNets().map(row).join('')}</div>
 ${linkHelp() ? info(linkHelp()) : ''}
 <div class="acct">${accountRow()}</div>
 ${s.server === 'offline' ? info(tr("The server isn't connected yet. Connecting and posting work once it's up.")) : ''}
 <div class="lrow"><div class="grow"><b>${tr('Direction by account')}</b><small>${tr('Only when an account needs its own direction')}</small></div>${small(tr('See'), 'direction', tr('Open direction by account'))}</div>
 ${s.account.signedIn ? `<div class="lrow"><div class="grow"><b>${tr('Link to Tellscene')}</b><small>${tr('Use the social accounts you connected here in Tellscene too')}</small></div>${small(tr('Get a code'), 'snsClaim')}</div>` : ''}
 ${info(tr('Social sign-ins stay only with Tellscene, and Vibemon never receives them. Disconnecting also cancels scheduled posts.'))}</div>`,
  )
}
function recap(v: View) {
  if (!S.R.projects.length) return page(v, tr('Dev recap'), noFolder())
  const card = S.R.settings.card
  return page(
    v,
    tr('Dev recap'),
    cols(
      `<div class="cardStage">${poster()}</div>`,
      `${h2(tr('Card settings'))}${segment(
        tr('Period'),
        [tr('Last 90 days'), tr('Last 30 days'), tr('This week')].map((t, i) => [t, 'cardPeriod:' + i, card.period === i]),
      )}${segment(
        tr('Color'),
        [tr('Theme'), tr('Light'), tr('Dark')].map((t, i) => [t, 'cardStyle:' + i, card.style === i]),
      )}${switchRow(tr('Show work numbers'), 'flag:cardStats', card.stats, tr('Project names are never on it'))}${switchRow(
        tr('Friday recap reminder'),
        'slot:topics:2',
        S.R.settings.topics[2],
        tr('Changes along with the weekly report notification.'),
      )}${gold(tr('Save the card'), 'png', !cardData().n)}${pale(I('copy') + tr('Copy caption'), 'copy:card')}`,
    ),
  )
}

// ---- work records ----------------------------------------------------------

const nowRow = (n: Now) => {
  const [word, tone] = nowWord(n)
  return B(
    `<i class="dot ${toneOf(tone)}"></i><span class="grow"><b class="oneLine">${E(n.title || n.name)}</b><small>${E(n.name)} · ${n.tool} · ${nowSource(n)}</small></span><span class="right"><b>${word}</b><small>${n.since && n.status !== 'unknown' ? tr('for {span}', { span: span(Math.max(0, S.R.now - n.since)) }) : ''}</small></span>`,
    `liveSession:${n.project}:${n.id}`,
    'lrow',
  )
}
function now(title = true) {
  if (S.R.settings.paused)
    return none(tr('Reading is paused.'), gold(tr('Resume'), 'resume', false, 'md'))
  const rows = S.R.live.now.rows
  const waits = rows.filter((n) => n.waits && n.status !== 'done').length
  return `${title ? h2(tr('Now'), waits ? `<span>${trn(waits, '{n} thing waits for me', '{n} things wait for me')}</span>` : '') : ''}<div>${
    rows.map(nowRow).join('') || none(tr('No coding session is open in the projects you chose.'))
  }${S.R.live.now.rested ? `<small class="aside">${trn(S.R.live.now.rested, '{n} open session has rested for over a day and is folded away.', '{n} open sessions have rested for over a day and are folded away.')}</small>` : ''}${nowElse()}</div>`
}
function projectList(v: View) {
  const list = projects()
  return page(
    v,
    tr('Projects'),
    `<div class="wide">${now()}${h2(trn(list.length, '{n} project', '{n} projects'), small(tr('Manage folders'), 'pref:projects'))}
 ${
   list.length
     ? `<div class="finder">${field(v, tr('Search projects, work or branches'))}${segment(
         tr('Show'),
         [tr('All'), tr('Starred'), tr('In progress'), tr('Needs a look'), tr('Later')].map((t, i) => [t, 'filter:' + i, v.filter === i]),
       )}</div><div data-results>${foundProjects(v)}</div>`
     : noFolder()
 }</div>`,
  )
}
function foundProjects(v: View) {
  const key = v.key.trim().toLowerCase()
  return (
    projects()
      .filter(
        (x) =>
          (!key || [x.name, x.title, x.branch].join(' ').toLowerCase().includes(key)) &&
          [true, x.star, x.tone !== 'gray', x.tone === 'gray', x.later][v.filter],
      )
      .map((p) =>
        B(
          `<span class="c1"><b class="oneLine">${E(p.name)}</b><small class="oneLine">${E(p.branch)}</small></span><span class="c2">${stateTag(p)}</span><span class="c3 oneLine">${E(p.title)}</span><time>${when(p.at)}</time>${icon('go', 15, 2)}`,
          'project:' + p.id,
          'lrow table',
        ),
      )
      .join('') || none(tr('No matching projects. Try a different search or filter.'))
  )
}
function sessionList(v: View) {
  return page(
    v,
    tr('Session history'),
    `<div class="wide">${now()}${h2(tr('Earlier work'))}
 <div class="finder">${field(v, tr('Search sessions, work or branches'))}${segment(
   tr('Tool'),
   [tr('All'), 'Claude Code', 'Codex'].map((t, i) => [t, 'filter:' + i, v.filter === i]),
 )}${pick('range', [tr('All time'), tr('Today'), tr('Last 7 days')], v.range)}${opt(
   'choice',
   [[-1, tr('Any project')], ...projects().map((x) => [x.id, x.name] as [number, string])],
   v.choice,
 )}</div><div data-results>${foundSessions(v)}</div></div>`,
  )
}
function foundSessions(v: View) {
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
  return (
    (rows
      .slice(0, 200)
      .map(([p, e]) => {
        const what = left(e)
        return B(
          `<b class="c0">${e.tool}</b><span class="c3 oneLine">${E(e.title)}${what && e.body ? ' ' + tint(what, e.tests === 'failed' ? 'bad' : 'wait') : ''}</span><small class="c4 oneLine">${E(p.name)}</small><time>${when(e.at)}</time>${icon('go', 15, 2)}`,
          `evidence:${p.id}:${e.id}`,
          'lrow table',
        )
      })
      .join('') || none(tr('Nothing found. Try a different search or filter.'))) + foldedNote(folded)
  )
}
/** The lists a search box narrows, or nothing for another page. */
export const found = (v: View) =>
  v.page === 'projects' ? foundProjects(v) : v.page === 'sessions' ? foundSessions(v) : undefined

function handoff(v: View) {
  const p = proj(v.p) ?? projects()[0]
  if (!p) return page(v, tr('Handoff'), noFolder())
  const list = projects()
  const steps = shipped(p)
  const facts: [string, string][] = [
    [tr('Branch'), E(p.branch) || tr('No record')],
    [tr('This week'), trn(p.counts[0], '{n} session', '{n} sessions')],
    [tr('Work time'), span(p.worked[0])],
    [tr('Tests'), steps[1] ? tr('Passed') : tr('Not seen')],
    [tr('Deploy'), steps[4] ? tr('Seen') : tr('Not seen')],
  ]
  return page(
    v,
    tr('Handoff'),
    cols(
      `${
        list.length > 1
          ? list.length < 5
            ? segment(tr('Project'), list.map((x) => [E(x.name), 'context:' + x.id, x.id === p.id]))
            : opt('jumpProject', list.map((x) => [x.id, x.name] as [number, string]), p.id)
          : ''
      }<div class="titleLine"><b>${E(p.title || p.name)}</b>${stateTag(p)}</div>${factRows(p)
        .map(
          ([k, t, cl]) =>
            `<div class="fact ${cl === 'quote' ? 'said' : cl}">${k ? `<span>${k}</span>` : ''}<p>${E(t)}</p></div>`,
        )
        .join('')}<div class="pair">${gold(I('copy') + tr('Copy the handoff'), 'copy:context')}${pale(tr('Pick up in a new session'), 'readWork:' + p.id)}</div>`,
      `${h2(tr('Project info'))}<div>${facts
        .map(([k, t]) => `<div class="lrow short"><span>${k}</span><b>${t}</b></div>`)
        .join('')}</div>${pale(tr('See the evidence'), 'evidence:' + p.id)}${pale(tr('Saved handoffs'), 'saved')}`,
    ),
  )
}
const bars = (days: number[], h: number) => {
  const top = Math.max(1, ...days)
  return `<div class="bars" style="height:${h}px">${days
    .map(
      (n, i) =>
        `<div><span>${n ? span(n) : ''}</span><i class="${n === top ? 'top' : n ? '' : 'none'}" style="height:${Math.max(3, Math.round(((h - 82) * n) / top))}px"></i><small>${weekday(lastDays()[i])}</small></div>`,
    )
    .join('')}</div>`
}
const daily = () =>
  Array.from({ length: 7 }, (_, d) => S.R.projects.reduce((n, p) => n + p.days[d], 0))
function activity(v: View) {
  const i = v.filter
  const list = projects().filter((p) => p.worked[i] > 0)
  const worked = list.reduce((n, p) => n + p.worked[i], 0)
  const sessions = S.R.projects.reduce((n, p) => n + p.counts[i], 0)
  const cc = S.R.projects.reduce((n, p) => n + p.byTool[i][0], 0)
  const top = Math.max(1, ...list.map((p) => p.worked[i]))
  const days = daily()
  const words = [
    tr('of work by agents this week'),
    tr('of work by agents in the last 30 days'),
    tr('of work by agents in the last 90 days'),
  ]
  return page(
    v,
    tr('Activity'),
    !S.R.projects.length
      ? noFolder()
      : `<div class="wide">${segment(
          tr('Period'),
          [tr('This week'), tr('Last 30 days'), tr('Last 90 days')].map((t, j) => [t, 'filter:' + j, i === j]),
        )}<div class="bigLine"><b>${span(i ? worked : days.reduce((a, b) => a + b, 0))}</b><span>${words[i]}</span></div>
 ${i ? '' : bars(days, 190)}
 <div class="sums"><div><span>${tr('Sessions you started')}</span><b>${sessions.toLocaleString()}</b></div><div><span>Claude Code</span><b>${cc.toLocaleString()}</b></div><div><span>Codex</span><b>${(sessions - cc).toLocaleString()}</b></div></div>
 ${h2(tr('By project'))}<div>${
   list
     .sort((a, b) => b.worked[i] - a.worked[i])
     .map((p) =>
       B(
         `<span class="c1 oneLine">${E(p.name)}</span><span class="meter"><i style="width:${Math.round((100 * p.worked[i]) / top)}%"></i></span><b>${span(p.worked[i])}</b>`,
         'project:' + p.id,
         'lrow table',
       ),
     )
     .join('') || none(tr('Nothing in this period.'))
 }</div>${foldedNote(S.R.projects.reduce((n, p) => n + p.scripted[i], 0))}${info(
   tr('Only sessions a person started count. Time away is left out, and sessions that work at once add up.'),
 )}</div>`,
  )
}
const setRow = (label: string, body: string, note = '') =>
  `<div class="setLine"><b>${label}</b><div>${body}${note ? `<small>${note}</small>` : ''}</div></div>`
/** Under the type itself: whether the person stands behind it, what changes
 * once they do, and what it was read from. */
function typeRows(p: Persona) {
  const m = p.metrics
  const used = effectRows(p)
  return [
    setRow(
      tr('What you build'),
      `<div class="wkPlaces">${p.projects
        .slice(0, 6)
        .map((x) => `<span class="${x.focus ? 'on' : ''}">${E(x.name)}${x.focus ? I('star') : ''}</span>`)
        .join('')}</div>`,
      p.confirmed ? tr('A star marks what you are growing now.') : '',
    ),
    p.confirmed
      ? setRow(
          tr('Confirmed'),
          `<p>${tr('Confirmed {day}', { day: monthDay(p.confirmed) })} · ${S.R.now < p.due ? tr('Next check {day}', { day: monthDay(p.due) }) : tr('Checked again when it moves')}</p>${switchRow(
            tr('Tell me when it moves'),
            'flag:personaShift',
            !p.quiet,
            tr('Compared with your answers once a month'),
          )}`,
        )
      : setRow(tr('Not confirmed yet'), `<p>${tr('Nothing here is used until you check it and say it is you.')}</p>`),
    p.confirmed
      ? setRow(
          tr('How it is used'),
          `${
            used.map(([w, t]) => `<div class="fact"><span>${w}</span><p>${t}</p></div>`).join('') ||
            `<p>${tr('You have not said yes to anything yet, so nothing changes.')}</p>`
          }${switchRow(tr('Use my type to pick posts'), 'flag:personalize', S.R.settings.personalize, tr('Your type and scores stay out of the post.'))}`,
        )
      : '',
    p.memo
      ? setRow(
          tr('For your coding agents'),
          `<pre class="memo">${E(p.memo)}</pre>${small(I('copy') + tr('Copy'), 'copy:memo')}`,
          tr('Agents do not read this on their own. Copy it into CLAUDE.md or AGENTS.md if you want them to know.'),
        )
      : '',
    setRow(
      tr('What it was read from'),
      `<p>${tr('{sessions} sessions over {days} days · Claude Code {claude}% · Codex {codex}%', {
        sessions: m.sessions,
        days: m.days,
        claude: m.claude,
        codex: 100 - m.claude,
      })}</p><p>${tr('Busiest time')} · ${peaks()[m.peak]}</p><div class="pair">${small(tr('Read again'), 'personaStart')}${small(tr('Forget my work type'), 'personaForget')}</div>`,
      tr('All of it is worked out on this {machine}.', { machine: machine() }),
    ),
  ].join('')
}
function persona(v: View) {
  const p = S.R.persona
  if (p.state !== 'ready') {
    const o = personaPage(v)
    return page(v, tr('My work type'), `<div class="butterHost bOld typePages">${o?.body ?? ''}${o?.foot ?? ''}</div>`)
  }
  const k = kindOf(p)
  const axes = p.axes
    .map((a, i) => {
      const [l, r] = sides()[i]
      const known = a.strength !== 'unknown'
      const at = Math.min(50, a.lean)
      return `<div class="axis"><span class="${known && !a.pole ? 'on' : ''}">${l}</span><i role="img" aria-label="${E(`${axisNames()[i]}: ${known ? (a.pole ? r : l) : strengthWord(a)}`)}"><i style="left:${at}%;width:${known ? Math.abs(a.lean - 50) : 0}%"></i></i><span class="${known && a.pole ? 'on' : ''}">${r}</span></div>`
    })
    .join('')
  return page(
    v,
    tr('My work type'),
    `${shiftBlock(p)}<div class="cols type"><div class="typeBox" style="background:${hueOf(p.kind).card}">${character(p.kind, 150)}<span>${tr('My work type')}</span><b>${E(k.name)}</b><span>${E(k.line)}</span></div>
 <div class="wide">${h2(tr('How I work'))}<p class="lede">${portrait(p)}</p><div>${axes}</div><div class="pair">${gold(tr('Save the card'), 'personaCard')}${pale(p.confirmed ? tr('Change my answers') : tr('Check it'), 'personaCheck')}</div>
 </div></div>
 <div class="setSheet">${typeRows(p)}</div>`,
  )
}

// ---- the week ----------------------------------------------------------------

function weekly(v: View) {
  const live = projects().filter((x) => x.counts[0])
  const days = daily()
  const n = live.reduce((sum, x) => sum + x.counts[0], 0)
  return page(
    v,
    tr('Weekly report'),
    !live.length
      ? none(tr('Sessions from the last 7 days will be gathered here.'))
      : `<div class="wide"><div class="bigLine less"><b>${range(7)}</b><span>${trn(n, '{n} session', '{n} sessions')} · ${span(days.reduce((a, b) => a + b, 0))}</span></div>${bars(days, 150)}
 <div>${live
   .map(
     (x) =>
       `<div class="report"><div>${B(E(x.name), 'project:' + x.id, 'plainBtn')}${stateTag(x)}</div><span>${E(x.summary)}</span>${x.next || x.suggestion ? `<small>${tr('Next: {next}', { next: E(x.next || x.suggestion) })}</small>` : ''}</div>`,
   )
   .join('')}</div><div class="pair">${gold(I('copy') + tr('Copy summary'), 'copy:weekly')}${pale(tr('Dev recap'), 'card')}</div>${info(
     tr('This one is made only from my own records. Copy it and send it to the team yourself.'),
   )}</div>`,
  )
}
export const boardPages: Record<string, (v: View) => string> = {
  home: week,
  edit: week,
  ideas: week,
  finding,
  tone: finding,
  queue: sentPage,
  stats: sentPage,
  channels: sns,
  card: recap,
  projects: projectList,
  sessions: sessionList,
  context: handoff,
  activity,
  persona,
  weekly,
  mcp: mcpPage,
}
