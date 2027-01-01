// What a tile shows, counted from the records on this computer. Everything
// here is plain data, so a tile can keep an old reading until it is due again.
import { inLang, lang, tr, trn, type Lang } from '../i18n'
import { S, dayOf, dotted, hhmm, monthDay, span, stamp, weekday, when } from '../kit'
import { kindOf } from '../persona'
import type { Day, Event, Fresh, Gauge, Loop, Now, Overlap, OwnPlugin, Project, Repeat, Tests, Tile } from '../types'
import { openIdeas, projects } from '../views'
import { asked, askedBlank, askedCut, askedLong, carried, hourly, tokensText } from './asked'
import { everyone, nameOf, near } from './people'
import { products } from './state'
import { choosing, standing } from './week'

export const ALL = 'all'
const DAY = 86400
const WEEK = 7 * DAY

/** Every project whose sync is on: what a picture for my phone may show. */
export const SYNCED = 'synced'
/** Whether a project belongs to a scope: all of them, the synced ones, the
 * ones a team sees ("t-" and its id), or one. */
export function holds(scope: string, id: number): boolean {
  if (scope === ALL) return true
  if (scope === SYNCED) return !!S.R.projects.find((p) => p.id === id)?.sync
  if (scope.startsWith('t-')) {
    const mine = S.social.teams?.list.find((t) => t.id === scope.slice(2))?.mine ?? []
    const p = S.R.projects.find((x) => x.id === id)
    return !!p && mine.includes(p.identity || String(p.id))
  }
  return String(id) === scope
}
export const inScope = (scope: string) => projects().filter((p) => holds(scope, p.id))
/** Scopes that hold more than one project. */
export const many = (scope: string) => scope === ALL || scope === SYNCED || scope.startsWith('t-')
export const scopeName = (scope: string, team = false) =>
  scope.startsWith('t-')
    ? tr('Projects I show')
    : many(scope)
      ? team
        ? tr('Whole team')
        : tr('All sessions')
      : (projects().find((p) => String(p.id) === scope)?.name ?? tr('All sessions'))
/** The scope a reading may use for someone else, or nothing when the tile
 * reads a project they are not allowed to see. */
export const allowed = (scope: string, to: string) => (many(scope) ? to : holds(to, Number(scope)) ? scope : '')
/** The projects behind a scope, to tell a reading that is still theirs from
 * one with a project that was switched off since. */
export const idsOf = (scope: string) =>
  scope
    ? inScope(scope)
        .map((p) => p.id)
        .sort((a, b) => a - b)
        .join()
    : ''
const sum = (rows: number[]) => rows.reduce((a, b) => a + b, 0)
const recent = (p: Project) => p.events.filter((e) => S.R.now - e.at < WEEK)
export const eventsIn = (scope: string, most = WEEK) =>
  inScope(scope)
    .flatMap((p) => p.events.filter((e) => S.R.now - e.at < most).map((e) => ({ p, e })))
    .sort((a, b) => b.e.at - a.e.at)
export const sessionsRead = () => sum(S.R.projects.map((p) => p.count))
/** The last seven days, today last. */
export const lastDays = () => Array.from({ length: 7 }, (_, i) => S.R.now - (6 - i) * DAY)

// ---- one reading per plugin ------------------------------------------------

export type Wait = { title: string; name: string; tool: string; kind: Now['status']; since: number; id: string }
export type Facts = {
  wait: { rows: Wait[]; working: number }
  limit: { rows: Gauge[] }
  hours: { total: number; rows: { id: number; name: string; seconds: number; days: number[] }[]; one: string }
  launch: { name: string; id: number; steps: boolean[]; next: string }
  undone: { rows: { id: number; event: string; title: string; name: string; left: string }[] }
  agree: { n: number; wrong: number }
  chat: { rows: { name: string; tool: string; text: string }[]; written: boolean }
  loop: { name: string; rows: (Loop & { name: string })[] }
  type: { ready: boolean; name: string; line: string; kind: number }
  tell: { left: number; posted: number; chosen: boolean; rows: { id: number; name: string; left: boolean; state: string }[] }
  post: { id: number; name: string; title: string; text: string; why: string; on?: boolean }
  weekly: { rows: { tag: 'done' | 'going' | 'next'; name: string; text: string }[] }
  fails: { total: number; days: number[]; at: number; rows: { name: string; n: number }[]; one: string }
  night: { heat: number[]; hour: number; day: number; seconds: number }
  overlap: { rows: (Overlap & { name: string })[] }
  near: { open: boolean; asked: boolean; now: number; faces: { id: string; now: boolean }[]; hello: string; more: number; wrote: string }
}
export type Kind = keyof Facts

export const waiting = (scope = ALL): Now[] =>
  S.R.settings.paused
    ? []
    : S.R.live.now.rows.filter(
        (r) =>
          r.waits &&
          r.status !== 'done' &&
          (!r.auto || S.R.settings.scripted) &&
          holds(scope, r.project),
      )
export const working = (scope = ALL): Now[] =>
  S.R.settings.paused
    ? []
    : S.R.live.now.rows.filter(
        (r) => ['working', 'background'].includes(r.status) && holds(scope, r.project),
      )

/** The five things that stand between work and people using it, as far as
 * the record shows them: made, tested, committed, pushed, deployed. A step
 * counts only when it came after the newest edit. */
export function shipped(p: Project): boolean[] {
  const rows = [...p.events].sort((a, b) => b.at - a.at)
  const edit = rows.find((e) => e.edits > 0)
  const since = (test: (e: Event) => boolean) => rows.some((e) => e.at >= (edit?.at ?? 0) && test(e))
  const deployed = since((e) => e.deployed)
  const pushed = since((e) => e.pushed)
  return [
    rows.length > 0,
    since((e) => e.tests === 'passed'),
    since((e) => e.committed) || pushed,
    pushed,
    deployed,
  ]
}
/** What is left on work an agent called finished. Empty when nothing is. */
export function left(e: Event): string {
  if (e.tests === 'failed') return tr('Tests failed')
  if (!e.edits) return ''
  if (e.tests === 'none') return tr('No test run')
  if (!e.committed && !e.pushed) return tr('Not committed')
  return ''
}
const undone = (scope: string) => {
  const seen = new Set<string>()
  return eventsIn(scope)
    .filter(({ e }) => !!e.body && !seen.has(e.session) && !!seen.add(e.session) && !!left(e))
    .map(({ p, e }) => ({ id: p.id, event: e.id, title: e.title, name: p.name, left: left(e) }))
}
const short = (text: string, most: number) => {
  const line = text.replace(/\s+/g, ' ').trim()
  const cut = line.match(/^.{12,}?[.!?。](?=\s|$)/)?.[0] ?? line
  return cut.length > most ? cut.slice(0, most - 1).trimEnd() + '…' : cut
}

export const read: { [K in Kind]: (scope: string) => Facts[K] } = {
  wait: (scope) => ({
    rows: waiting(scope)
      .sort((a, b) => a.since - b.since)
      .map((r) => ({
        title: r.title || r.name,
        name: r.name,
        tool: r.tool,
        kind: r.status,
        since: r.since,
        id: r.id,
      })),
    working: working(scope).length,
  }),
  limit: () => {
    const rows: Gauge[] = []
    for (const g of S.R.live.limits) {
      const kept = rows.find((x) => x.tool === g.tool)
      if (!kept) rows.push({ ...g })
      else if (g.left < kept.left) Object.assign(kept, g)
    }
    return { rows }
  },
  hours: (scope) => {
    const rows = inScope(scope)
      .map((p) => ({ id: p.id, name: p.name, seconds: sum(p.days), days: p.days }))
      .filter((r) => !many(scope) || r.seconds > 0)
      .sort((a, b) => b.seconds - a.seconds)
    return { total: sum(rows.map((r) => r.seconds)), rows, one: many(scope) ? '' : (rows[0]?.name ?? '') }
  },
  launch: (scope) => {
    const list = inScope(scope).filter((p) => p.events.length)
    const p = list.find((x) => shipped(x).includes(false)) ?? list[0]
    return p
      ? { name: p.name, id: p.id, steps: shipped(p), next: p.next || p.suggestion }
      : { name: '', id: 0, steps: [false, false, false, false, false], next: '' }
  },
  undone: (scope) => ({ rows: undone(scope).slice(0, 9) }),
  agree: (scope) => {
    const rows = inScope(scope)
    return { n: sum(rows.map((p) => p.agreed[0])), wrong: sum(rows.map((p) => p.agreed[1])) }
  },
  chat: (scope) => {
    const today = eventsIn(scope).filter(({ e }) => !!e.body)
    const seen = new Set<number>()
    const rows = today.filter(({ p }) => !seen.has(p.id) && !!seen.add(p.id))
    const list = (rows.length > 1 ? rows : today).slice(0, 3)
    return {
      rows: list.map(({ p, e }) => ({ name: p.name, tool: e.tool, text: short(e.body, 60) })),
      written: false,
    }
  },
  loop: (scope) => {
    const rows = inScope(scope)
      .flatMap((p) => p.loops.map((l) => ({ ...l, name: p.name })))
      .sort((a, b) => b.rounds - a.rounds || b.at - a.at)
    return { name: rows[0]?.name ?? '', rows: rows.slice(0, 5) }
  },
  type: () => {
    const p = S.R.persona
    const k = p.state === 'ready' ? kindOf(p) : null
    return { ready: !!k, name: k?.name ?? '', line: k?.line ?? '', kind: k ? p.kind : -1 }
  },
  tell: (scope) => {
    // Products are read as they are, so a team or a phone sees only its own.
    const list = choosing() ? [] : products().filter((p) => holds(scope, p.id))
    const rows = list
      .map((p) => ({ id: p.id, name: p.name, left: p.week.left, state: standing(p) }))
      .sort((a, b) => Number(b.left) - Number(a.left) || a.id - b.id)
    return { left: rows.filter((r) => r.left).length, posted: list.filter((p) => p.week.posted).length, chosen: rows.length > 0, rows }
  },
  post: (scope) => {
    const p =
      openIdeas().find(([x]) => holds(scope, x.id))
    return p
      ? {
          id: p[0].id,
          name: p[0].name,
          title: p[1].title || tr('Untitled'),
          text: p[1].texts[1].trim() || p[1].texts[0].trim(),
          why: p[1].label,
        }
      : { id: 0, name: '', title: '', text: '', why: '', on: S.R.picks.on }
  },
  weekly: (scope) => {
    const list = inScope(scope).filter((p) => p.counts[0])
    const done = list.flatMap((p) =>
      recent(p)
        .filter((e) => e.committed || e.pushed || e.deployed || e.tests === 'passed')
        .slice(0, 1)
        .map((e) => ({ tag: 'done' as const, name: p.name, text: e.title })),
    )
    const going = list
      .filter((p) => !done.some((d) => d.name === p.name && d.text === p.title))
      .map((p) => ({ tag: 'going' as const, name: p.name, text: p.title }))
    const next = list
      .filter((p) => p.next || p.suggestion)
      .map((p) => ({ tag: 'next' as const, name: p.name, text: p.next || p.suggestion }))
    return { rows: [...done.slice(0, 1), ...going.slice(0, 1), ...next.slice(0, 1)] }
  },
  fails: (scope) => {
    const list = inScope(scope)
    const days = Array.from({ length: 7 }, (_, i) => sum(list.map((p) => p.fails[i] || 0)))
    return {
      total: sum(days),
      days,
      at: S.R.now,
      rows: list
        .map((p) => ({ name: p.name, n: sum(p.fails) }))
        .filter((r) => r.n)
        .sort((a, b) => b.n - a.n)
        .slice(0, 9),
      one: many(scope) ? '' : (list[0]?.name ?? ''),
    }
  },
  night: (scope) => {
    const heat = Array.from({ length: 168 }, (_, i) => sum(inScope(scope).map((p) => p.heat[i] || 0)))
    const seconds = Math.max(...heat)
    const at = heat.indexOf(seconds)
    return { heat, hour: at % 24, day: Math.floor(at / 24), seconds }
  },
  overlap: (scope) => ({
    rows: S.R.overlaps
      .filter((o) => holds(scope, o.project))
      .map((o) => ({ ...o, name: projects().find((p) => p.id === o.project)?.name ?? '' })),
  }),
  // The one card about other people. It takes nothing from the records.
  near: () => {
    const n = near()
    const all = everyone()
    const wrote = n.talks.find((t) => t.unread > 0)
    return {
      open: n.state === 'ok' || all.length > 0,
      asked: !!n.me.shown,
      now: all.filter((w) => w.now).length,
      faces: [...all].sort((a, b) => +b.now - +a.now).slice(0, 7).map((w) => ({ id: w.id, now: w.now })),
      hello: n.greetings[0] ? nameOf(n.greetings[0]) : '',
      more: Math.max(0, n.greetings.length - 1),
      wrote: wrote ? nameOf(wrote) : '',
    }
  },
}

// ---- words -----------------------------------------------------------------

export const times = (n: number) => trn(n, '{n} time', '{n} times')
export const clockHour = (h: number) =>
  lang() === 'ko'
    ? `${h < 6 ? '새벽' : h < 12 ? '아침' : h < 18 ? '오후' : h < 21 ? '저녁' : '밤'} ${h % 12 || 12}시` // i18n-ok
    : `${h % 12 || 12} ${h < 12 ? 'AM' : 'PM'}`
export const waitFor = (since: number) =>
  since ? tr('for {span}', { span: span(Math.max(0, S.R.now - since)) }) : ''
export const kindWord = (kind: Now['status']) =>
  kind === 'approval' ? tr('Approval') : kind === 'question' ? tr('Question') : tr('Reply')
export function refill(g: Gauge): string {
  const gap = g.resets - S.R.now
  if (!g.resets) return ''
  if (gap <= 0) return tr('Full again')
  if (gap < DAY) return tr('Back in {span}', { span: span(gap < 3600 ? gap : Math.round(gap / 3600) * 3600) })
  return gap < WEEK
    ? tr('Back on {day}', { day: longDay(g.resets) })
    : tr('Back on {day}', { day: dotted(g.resets) })
}
/** "08:30" the way it is said. */
export const clock = (time: string) => {
  const [h, m] = time.split(':').map(Number)
  if (isNaN(h)) return ''
  if (!m) return clockHour(h)
  return lang() === 'ko'
    ? `${clockHour(h)} ${m}분` // i18n-ok
    : `${h % 12 || 12}:${String(m).padStart(2, '0')} ${h < 12 ? 'AM' : 'PM'}`
}
/** The days of the week, Sunday first. */
export const longDays = () =>
  lang() === 'ko'
    ? [...'일월화수목금토'].map((d) => d + '요일') // i18n-ok
    : ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']
export const longDay = (at: number) => longDays()[new Date((at + S.R.offset * 60) * 1000).getUTCDay()]
export const testWord = (t: Tests) =>
  t === 'passed'
    ? tr('Tests passed')
    : t === 'failed'
      ? tr('Tests failed')
      : t === 'ran'
        ? tr('Tests ran')
        : tr('No test run')
const rest = (p: Project) => {
  const gap = dayOf(S.R.now) - dayOf(p.at)
  return gap <= 0
    ? tr('Worked today')
    : gap === 1
      ? tr('Worked yesterday')
      : trn(gap, 'Quiet for {n} day', 'Quiet for {n} days')
}

// ---- what a page in a closed frame gets --------------------------------------

const minutes = (seconds: number) => Math.round(seconds / 60)
/** The language a page was written in, for the words it is given. */
export const spoken = (v?: OwnPlugin['versions'][number]): Lang =>
  !v?.lang ? lang() : v.lang === 'ko' ? 'ko' : 'en'
const states = () => [
  tr('Deploy command ran'),
  tr('Pushed, not deployed'),
  tr('Committed'),
  tr('Tests passed'),
  tr('Tests failed'),
  tr('Tests ran, no result'),
  tr('Editing'),
  tr('Reviewing'),
  tr('Needs a look'),
]
/** What the person asked for again and again. Their own words are for them
 * alone, so a phone or a team gets none. */
const repeated = (scope: string): Repeat[] =>
  scope === ALL ? S.R.asks : many(scope) ? [] : (inScope(scope)[0]?.asks ?? [])
/** The message every plugin page draws from. Its shape is written down in
 * `src-tauri/src/maker.rs`, which shows it to the tool that makes pages. */
export function payload(scope: string, words: Lang = lang(), to: Reader = 'card', past: Past = false): Payload {
  const known = states()
  return inLang(words, () => withDays(reading(scope, known, to), scope, to, past))
}
export type Payload = ReturnType<typeof reading>
/** A reading to keep: as much as its largest reader shows, in the space there
 * is for it. Days before that one are not part of it. */
export function toKeep(scope: string, words: Lang, to: 'full' | 'phone' | 'away', past: Past): Payload {
  const p = payload(scope, words, to, past)
  const kept = { ...p, pastDays: p.pastDays.filter((d) => d.date === p.today) }
  for (let most = MOST; most > ROWS && weight(kept) > ROOM; most = Math.floor(most * 0.7)) cut(kept, most)
  return kept
}
/** A kept reading for one of its readers, with the days before it. */
export const again = (kept: Payload, scope: string, words: Lang, to: Reader, past: Past): Payload =>
  inLang(words, () => {
    const p = filled(kept)
    if (to !== 'full') {
      cut(p, rowsOf(to))
      p.waiting = p.waiting.map((r) => ({ ...r, open: '' }))
      p.now = p.now.map((r) => ({ ...r, open: '' }))
      p.sessions = p.sessions.map((r) => ({ ...r, open: '' }))
      p.asks = p.asks.map((r) => ({ ...r, open: '' }))
    }
    return withDays(p, scope, to, past)
  })
/** A reading that was kept before some of these facts were known: they are
 * told as not read, never as nothing. */
const filled = (kept: Payload): Payload => ({
  ...askedBlank(0, kept.days, 'off'),
  ...kept,
  now: (kept.now ?? []).map((r) => ({ ...r, since: r.since ?? 0, tokens: r.tokens ?? 0, tokensText: r.tokensText ?? '' })),
  limits: kept.limits.map((r) => ({ ...r, resets: r.resets ?? 0, window: r.window ?? 0 })),
})
const ROOM = 120 * 1024
const weight = (v: unknown) => new TextEncoder().encode(JSON.stringify(v)).length
function cut(p: Payload, most: number) {
  p.projects = p.projects.slice(0, most)
  p.waiting = p.waiting.slice(0, most)
  p.now = p.now.slice(0, most)
  askedCut(p, most)
  p.sessions = p.sessions.slice(0, most)
  p.asks = p.asks.slice(0, most)
  p.posts = { ...p.posts, titles: p.posts.titles.slice(0, most) }
}
/** Who reads it: a card on this computer, its full view, a picture that
 * leaves for my phone or a team, or the full view on my phone. */
export type Reader = 'card' | 'full' | 'away' | 'phone'
/** Rows in one list of a card, of a full view, and of one on a phone. */
const ROWS = 9
const MOST = 200
const CARRIED = 60
const rowsOf = (to: Reader) => (to === 'full' ? MOST : to === 'phone' ? CARRIED : ROWS)
/** Whether a page shows earlier days. The market's own compare two months,
 * also on a card, where the older days come without their work. */
export type Past = boolean | 'long'
/** Days before this one, the work told for a day, and for how many days. */
const daysFor = (to: Reader, past: Past): [number, number, number] =>
  to === 'full' ? [365, 12, 365] : to === 'phone' ? [past === 'long' ? 62 : 60, 6, 62] : [past === 'long' ? 62 : 14, 6, 14]
export const dateOf = (day: number) => new Date(day * DAY * 1000).toISOString().slice(0, 10)
const noon = (day: number) => day * DAY - S.R.offset * 60 + DAY / 2
type PastDay = {
  date: string
  label: string
  minutes: number
  text: string
  sessions: number
  fails: number
  projects: { name: string; minutes: number; text: string }[]
  work: { title: string; project: string; tool: string; minutes: number; text: string }[]
}
function pastDay(d: Day, scope: string, most: number): PastDay | null {
  const rows = d.rows.filter((r) => holds(scope, r.project))
  if (!rows.length) return null
  const seconds = sum(rows.map((r) => r.seconds))
  return {
    date: dateOf(d.day),
    label: tr('{date}, {day}', { date: monthDay(noon(d.day)), day: weekday(noon(d.day)) }),
    minutes: minutes(seconds),
    text: span(seconds),
    sessions: sum(rows.map((r) => r.sessions)),
    fails: sum(rows.map((r) => r.fails)),
    projects: rows.map((r) => ({ name: r.name, minutes: minutes(r.seconds), text: span(r.seconds) })),
    work: rows
      .flatMap((r) => r.work.map((w) => ({ title: w.title, project: r.name, tool: w.tool, seconds: w.seconds })))
      .sort((a, b) => b.seconds - a.seconds)
      .slice(0, most)
      .map(({ seconds: s, ...w }) => ({ ...w, minutes: minutes(s), text: span(s) })),
  }
}
/** Puts the days before a reading next to it. Its own day stays as it was
 * read, so a card does not count on after its hour. */
function withDays(p: Payload, scope: string, to: Reader, past: Past): Payload {
  if (!past) return { ...p, pastDays: [], all: NONE, year: NONE }
  const [far, work, told] = daysFor(to, past)
  const known = S.R.past.filter((d) => dateOf(d.day) <= p.today && !(dateOf(d.day) === p.today && p.pastDays.length))
  const today = Date.parse(p.today) / (DAY * 1000)
  const days = known
    .slice(-far)
    .map((d) => pastDay(d, scope, d.day > today - told ? work : 0))
    .filter((d) => d !== null)
  const pastDays = [...days, ...p.pastDays.map((d) => ({ ...d, work: d.work.slice(0, work) }))]
  // A phone gets fewer days rather than nothing when they are full ones.
  if (to === 'phone') while (pastDays.length > 7 && weight(pastDays) > ROOM) pastDays.splice(0, 7)
  const every: Told[] = [
    ...known.map((d) => {
      const rows = d.rows.filter((r) => holds(scope, r.project))
      return { date: dateOf(d.day), minutes: minutes(sum(rows.map((r) => r.seconds))), sessions: sum(rows.map((r) => r.sessions)), fails: sum(rows.map((r) => r.fails)), projects: rows.map((r) => ({ name: r.name, minutes: minutes(r.seconds) })) }
    }),
    ...p.pastDays,
  ].filter((d) => d.projects.length)
  return { ...p, pastDays, all: whole(every), year: whole(every.filter((d) => d.date.startsWith(p.today.slice(0, 4)))) }
}
type Told = Pick<PastDay, 'date' | 'minutes' | 'sessions' | 'fails'> & { projects: { name: string; minutes: number }[] }
/** What a stretch of days comes to, for the readers that are given fewer days
 * than there are. */
type Whole = {
  since: string
  days: number
  minutes: number
  text: string
  sessions: number
  fails: number
  streak: number
  best: { date: string; minutes: number; text: string } | null
  projects: { name: string; minutes: number; text: string }[]
}
const NONE: Whole = { since: '', days: 0, minutes: 0, text: '', sessions: 0, fails: 0, streak: 0, best: null, projects: [] }
export function whole(days: Told[]): Whole {
  if (!days.length) return { ...NONE, text: span(0) }
  const by = new Map<string, number>()
  for (const p of days.flatMap((d) => d.projects)) by.set(p.name, (by.get(p.name) ?? 0) + p.minutes)
  const at = days.map((d) => Date.parse(d.date) / (DAY * 1000))
  let [run, streak] = [0, 0]
  at.forEach((d, i) => {
    run = i && d === at[i - 1] + 1 ? run + 1 : 1
    streak = Math.max(streak, run)
  })
  const top = days.reduce((a, d) => (d.minutes > a.minutes ? d : a))
  const all = sum(days.map((d) => d.minutes))
  return {
    since: days[0].date,
    days: days.length,
    minutes: all,
    text: span(all * 60),
    sessions: sum(days.map((d) => d.sessions)),
    fails: sum(days.map((d) => d.fails)),
    streak,
    best: { date: top.date, minutes: top.minutes, text: span(top.minutes * 60) },
    projects: [...by].sort((a, b) => b[1] - a[1]).slice(0, 12).map(([name, m]) => ({ name, minutes: m, text: span(m * 60) })),
  }
}
/** The address of a session's newest record, for a full view to open. */
const opens = (project: number, session: string) => {
  const e = projects().find((p) => p.id === project)?.events.find((x) => x.session === session)
  return e ? `${project}:${e.id}` : ''
}
/** The record an address from a page points at. A page can send anything, so
 * only one that is really there is opened. */
export function opened(id: string): [number, string] | null {
  const at = id.indexOf(':')
  const p = projects().find((x) => String(x.id) === id.slice(0, at))
  const e = p?.events.find((x) => x.id === id.slice(at + 1))
  return p && e ? [p.id, e.id] : null
}
function reading(scope: string, known: string[], to: Reader) {
  const full = to === 'full'
  const leaves = to === 'away' || to === 'phone'
  const most = rowsOf(to)
  const said = states()
  const list = inScope(scope)
  const days = lastDays()
  const date = (at: number) => dateOf(dayOf(at))
  const day = (i: number) => ({ date: date(days[i]), label: weekday(days[i]), today: i === 6 })
  const perDay = days.map((_, i) => sum(list.map((p) => p.days[i] || 0)))
  const fails = read.fails(scope)
  const agree = read.agree(scope)
  const night = read.night(scope).heat
  const posts = openIdeas().filter(([p]) => holds(scope, p.id))
  return {
    lang: lang() as string,
    today: date(S.R.now),
    readText: stamp(S.R.now),
    totalText: span(sum(perDay)),
    totalMinutes: minutes(sum(perDay)),
    days: perDay.map((s, i) => ({ ...day(i), minutes: minutes(s), text: s ? span(s) : tr('None') })),
    projects: list
      .map((p) => ({
        name: p.name,
        minutes: minutes(sum(p.days)),
        text: span(sum(p.days)),
        minutesByDay: p.days.map(minutes),
        minutesByHour: hourly(p.heat),
        sessions: p.counts[0],
        restText: rest(p),
        state: said[known.indexOf(p.state)] ?? p.state,
        title: p.title,
        nextText: p.next || p.suggestion,
      }))
      .sort((a, b) => b.minutes - a.minutes)
      .slice(0, most),
    waiting: read.wait(scope).rows.slice(0, most).map((r) => ({
      title: r.title,
      project: r.name,
      tool: r.tool,
      kindText: kindWord(r.kind),
      minutes: r.since ? minutes(Math.max(0, S.R.now - r.since)) : 0,
      text: waitFor(r.since),
      open: full ? live(r.id) : '',
    })),
    working: working(scope).length,
    now: openNow(scope)
      .slice(0, most)
      .map((r) => ({
        title: r.title || r.name,
        project: r.name,
        tool: r.tool,
        state: standNow(r),
        kindText: r.waits ? kindWord(r.status) : '',
        minutes: r.since ? minutes(Math.max(0, S.R.now - r.since)) : 0,
        text: r.since ? span(Math.max(0, S.R.now - r.since)) : '',
        since: r.since,
        tokens: carried(r.session),
        tokensText: tokensText(carried(r.session)),
        open: full ? live(r.id) : '',
      })),
    fails: {
      total: fails.total,
      totalText: times(fails.total),
      days: fails.days.map((n, i) => ({ ...day(i), count: n, text: times(n) })),
      projects: fails.rows.map((r) => ({ name: r.name, count: r.n, text: times(r.n) })),
    },
    sessions: eventsIn(scope)
      .slice(0, most)
      .map(({ p, e }) => {
        const worked = p.sessions.find((s) => s.id === e.session)?.worked ?? 0
        return {
          title: e.title,
          project: p.name,
          tool: e.tool,
          date: date(e.at),
          at: e.at,
          whenText: when(e.at),
          minutes: minutes(worked),
          text: span(worked),
          tests: e.tests,
          committed: e.committed,
          pushed: e.pushed,
          deployed: e.deployed,
          edits: e.edits,
          // What the tool wrote stays on this computer.
          summary: leaves ? '' : e.body,
          nextText: leaves ? '' : e.next || e.suggestion,
          open: full ? `${p.id}:${e.id}` : '',
        }
      }),
    hours: Array.from({ length: 24 }, (_, h) => ({
      hour: h,
      minutes: minutes(sum(Array.from({ length: 7 }, (_, d) => night[d * 24 + h] || 0))),
      text: clockHour(h),
    })),
    limits: read.limit(ALL).rows.map((g) => ({
      tool: g.tool,
      left: g.left,
      text: g.left + '%',
      resetText: refill(g),
      resets: g.resets,
      window: g.window,
    })),
    models: byModel(list),
    repeats: read.loop(scope).rows.map((l) => ({
      file: l.file,
      project: l.name,
      times: l.rounds,
      text: times(l.rounds),
    })),
    asks: (leaves ? [] : repeated(scope)).slice(0, most).map((a) => ({
      words: a.text,
      project: projects().find((p) => p.id === a.project)?.name ?? '',
      times: a.times,
      text: times(a.times),
      sessions: a.sessions,
      sessionsText: inSessions(a.sessions),
      whenText: when(a.at),
      open: full ? opens(a.project, a.session) : '',
    })),
    agreed: {
      count: agree.n,
      text: times(agree.n),
      wrong: agree.wrong,
      wrongText: times(agree.wrong),
    },
    posts: { ready: posts.length, titles: posts.slice(0, most).map(([, i]) => i.title || tr('Untitled')) },
    ...asked(scope, most),
    pastDays: [] as PastDay[],
    all: NONE,
    year: NONE,
  }
}

/** Open sessions, those that need the person first. */
const openNow = (scope: string): Now[] =>
  S.R.settings.paused
    ? []
    : S.R.live.now.rows
        .filter((r) => r.status !== 'unknown' && (!r.auto || S.R.settings.scripted) && holds(scope, r.project))
        .sort((a, b) => ranks.indexOf(standNow(a)) - ranks.indexOf(standNow(b)) || a.since - b.since)
type Stand = 'waiting' | 'working' | 'done'
const ranks: Stand[] = ['waiting', 'working', 'done']
const standNow = (r: Now): Stand => (r.status === 'done' ? 'done' : ['working', 'background'].includes(r.status) ? 'working' : 'waiting')
/** How the tests of each model's sessions ended, week by week for a month. */
function byModel(list: Project[]) {
  const rows = new Map<string, { model: string; tool: string; weeksAgo: number; sessions: number; tested: number; passed: number }>()
  for (const s of list.flatMap((p) => p.sessions)) {
    const weeksAgo = Math.floor((S.R.now - s.ended) / WEEK)
    if (s.auto || !s.edits || weeksAgo < 0 || weeksAgo > 3) continue
    const key = `${s.tool}|${s.model}|${weeksAgo}`
    const row = rows.get(key) ?? { model: s.model, tool: s.tool, weeksAgo, sessions: 0, tested: 0, passed: 0 }
    row.sessions++
    if (s.tests === 'passed' || s.tests === 'failed') row.tested++
    if (s.tests === 'passed') row.passed++
    rows.set(key, row)
  }
  return [...rows.values()].sort((a, b) => a.weeksAgo - b.weeksAgo || b.sessions - a.sessions).slice(0, 40)
}

const live = (id: string) => {
  const n = S.R.live.now.rows.find((r) => r.id === id)
  return n ? opens(n.project, n.session) : ''
}
const inSessions = (n: number) => trn(n, 'in {n} session', 'in {n} sessions')

/** The same shape with nothing in it, for the check before a page is shown. */
/** `from` stands in for the records, for a drawing whose answer leaves the app. */
export const blankPayload = (words: Lang = lang(), from?: Payload) => inLang(words, () => blank(from ?? payload(ALL)))
function blank(p: Payload): Payload {
  const none = tr('None')
  return {
    ...p,
    totalText: span(0),
    totalMinutes: 0,
    days: p.days.map((d) => ({ ...d, minutes: 0, text: none })),
    projects: [],
    waiting: [],
    working: 0,
    now: [],
    fails: { total: 0, totalText: times(0), days: p.fails.days.map((d) => ({ ...d, count: 0, text: times(0) })), projects: [] },
    sessions: [],
    hours: p.hours.map((h) => ({ ...h, minutes: 0 })),
    limits: [],
    models: [],
    repeats: [],
    asks: [],
    agreed: { count: 0, text: times(0), wrong: 0, wrongText: times(0) },
    posts: { ready: 0, titles: [] },
    ...askedBlank(p.at, p.days),
    pastDays: [],
    all: { ...NONE, text: span(0) },
    year: { ...NONE, text: span(0) },
  }
}
/** The longest names and largest numbers a page has to hold. */
export const longPayload = (words: Lang = lang(), to: Reader = 'card', past: Past = true, from?: Payload) =>
  inLang(words, () => long(to, past, from ?? payload(ALL)))
function long(to: Reader, past: Past, p: Payload): Payload {
  // A full view gets enough rows to need its scrolling.
  const nine = <T>(make: (i: number) => T) => Array.from({ length: to === 'full' ? 40 : ROWS }, (_, i) => make(i % ROWS))
  const open = to === 'full' ? '0:0' : ''
  const title = tr('Check again why the refund button on the checkout screen does not respond')
  const name = (i: number) => (i % 2 ? 'internal-dashboard-redesign-v2' : tr('Price comparison service admin'))
  const file = 'internal-dashboard-redesign-v2/checkout/refund-button.test.tsx'
  const big = 7 * 24 * 3600 - 60
  const far = to === 'full' ? 90 : past === 'long' ? 62 : 14
  const told = to === 'full' ? 90 : 14
  return {
    ...p,
    totalText: span(big),
    totalMinutes: minutes(big),
    days: p.days.map((d, i) => ({ ...d, minutes: 600 + i * 137, text: span((600 + i * 137) * 60) })),
    projects: nine((i) => ({
      name: name(i),
      minutes: 1440 - i * 90,
      text: span((1440 - i * 90) * 60),
      minutesByDay: [600, 30, 55, 120, 40, 0, 95 + i],
      minutesByHour: p.days.map((_, d) => Array.from({ length: 24 }, (_, h) => ((h + d + i) % 5 ? 0 : 45))),
      sessions: 48 - i,
      restText: trn(12, 'Quiet for {n} day', 'Quiet for {n} days'),
      state: tr('Tests failed'),
      title,
      nextText: title,
    })),
    waiting: nine((i) => ({
      title,
      project: name(i),
      tool: 'Claude Code',
      kindText: tr('Question'),
      minutes: 1445 - i * 60,
      text: tr('for {span}', { span: span((1445 - i * 60) * 60) }),
      open,
    })),
    working: 12,
    now: nine((i) => ({
      title,
      project: name(i),
      tool: 'Claude Code' as const,
      state: ranks[i % 3],
      kindText: i % 3 ? '' : tr('Question'),
      minutes: 1445 - i * 60,
      text: span((1445 - i * 60) * 60),
      since: S.R.now - (1445 - i * 60) * 60,
      tokens: 987_000 - i * 90_000,
      tokensText: tokensText(987_000 - i * 90_000),
      open,
    })),
    fails: {
      total: 184,
      totalText: times(184),
      days: p.fails.days.map((d, i) => ({ ...d, count: [12, 38, 7, 51, 44, 9, 23][i], text: times([12, 38, 7, 51, 44, 9, 23][i]) })),
      projects: nine((i) => ({ name: name(i), count: 40 - i * 4, text: times(40 - i * 4) })),
    },
    sessions: nine((i) => ({
      title,
      project: name(i),
      tool: 'Claude Code' as const,
      date: p.today,
      at: S.R.now - i * 3600,
      whenText: hhmm(S.R.now),
      minutes: 1440,
      text: span(1445 * 60),
      tests: 'failed' as const,
      committed: true,
      pushed: true,
      deployed: true,
      edits: 128,
      summary: `${title}. ${title}.`,
      nextText: title,
      open,
    })),
    hours: p.hours.map((h) => ({ ...h, minutes: (h.hour * 37) % 300 })),
    limits: (['Claude Code', 'Codex'] as const).map((tool, i) => ({
      tool,
      left: i ? 0 : 100,
      text: i ? '0%' : '100%',
      resetText: tr('Back on {day}', { day: longDay(S.R.now) }),
      resets: S.R.now + 6 * DAY,
      window: 168,
    })),
    models: Array.from({ length: 12 }, (_, i) => ({
      model: 'claude-opus-with-a-long-name-' + (i % 3),
      tool: i % 3 ? 'Claude Code' : 'Codex',
      weeksAgo: Math.floor(i / 3),
      sessions: 240 - i,
      tested: 180 - i,
      passed: 120 - i * 7,
    })),
    repeats: nine((i) => ({ file, project: name(i), times: 24 - i, text: times(24 - i) })),
    asks: nine((i) => ({
      words: title,
      project: name(i),
      times: 48 - i,
      text: times(48 - i),
      sessions: 21 - i,
      sessionsText: inSessions(21 - i),
      whenText: when(S.R.now - 6 * DAY),
      open,
    })),
    agreed: { count: 1284, text: times(1284), wrong: 312, wrongText: times(312) },
    posts: { ready: 9, titles: nine(() => title) },
    ...askedLong(to === 'full' ? 40 : ROWS, name, p.days),
    pastDays: Array.from({ length: far }, (_, i) => {
      const at = S.R.now - (far - 1 - i) * DAY
      const m = 90 + ((i * 337) % 1300)
      return {
        date: dateOf(dayOf(at)),
        label: tr('{date}, {day}', { date: monthDay(at), day: weekday(at) }),
        minutes: m,
        text: span(m * 60),
        sessions: 48,
        fails: 51,
        projects: Array.from({ length: 12 }, (_, n) => ({ name: name(n), minutes: m, text: span(m * 60) })),
        work: Array.from({ length: far - i > told ? 0 : to === 'full' ? 12 : 6 }, (_, n) => ({ title, project: name(n), tool: 'Claude Code', minutes: m, text: span(m * 60) })),
      }
    }),
    all: longest(365),
    year: longest(361),
  }
}
const longest = (days: number): Whole => ({
  since: dateOf(dayOf(S.R.now) - days),
  days,
  minutes: 401_500,
  text: span(401_500 * 60),
  sessions: 17_520,
  fails: 18_615,
  streak: days,
  best: { date: dateOf(dayOf(S.R.now) - 20), minutes: 1389, text: span(1389 * 60) },
  projects: Array.from({ length: 12 }, (_, i) => ({ name: i % 2 ? 'internal-dashboard-redesign-v2' : tr('Price comparison service admin'), minutes: 40_000 - i * 3000, text: span((40_000 - i * 3000) * 60) })),
})

// ---- when a tile reads again -------------------------------------------------

/** Whether a tile shows a reading that was taken at its hour. */
export const keeps = (fresh: Fresh) => /^(night|week|month)/.test(fresh)
/** The newest finished turn. Tiles that follow turns read again when it moves. */
export const lastTurn = () => Math.max(0, ...S.R.projects.map((p) => p.events[0]?.at ?? 0))
/** When a tile last read the records. `again` is when the person asked. */
export const readAt = (t: Pick<Tile, 'fresh' | 'read'>, openedAt: number, again = 0): number =>
  keeps(t.fresh)
    ? t.read
    : // One that follows the records is as new as the last look at them.
      Math.max(t.fresh === 'turn' ? lastTurn() : t.fresh === 'open' ? openedAt : S.R.settings.scanned, again)
/** That in words. A narrow card leaves out what the button beside it says,
 * which in English is the word "updated". */
export function readWord(at: number, short = false): string {
  const gap = S.R.now - at
  if (!at || gap < 60) return short ? tr('Just now') : tr('Updated just now')
  if (dayOf(S.R.now) - dayOf(at) === 1) {
    const time = hhmm(at)
    return short ? tr('Yesterday {time}', { time }) : tr('Updated yesterday, {time}', { time })
  }
  const text = gap < 3600 ? tr('{span} ago', { span: span(gap) }) : when(at)
  return short ? tr('{when}', { when: text }) : tr('Updated {when}', { when: text })
}
/** The projects worth offering as a scope: worked on lately, a few of them. */
export const projects7 = () => projects().filter((p) => p.count > 0).slice(0, 6)
