// The facts pages of dots draw from, beside those every page has: time by hour
// and by model, days in a row, and what is read only while a page on a board
// or in a terminal asks for it. Money, lines, checks, deploys and stars come
// from the app row by row, each with its project, so a phone or a team gets
// only the rows of the projects it may see.
import { tr, trn, lang } from '../i18n'
import { S, dayOf, span, weekday } from '../kit'
import type { Project, Reach, Reading } from '../types'
import { dateOf, holds, inScope, lastDays } from './facts'

const DAY = 86400
/** `none` has nothing to show, `off` is turned off or not asked for by any
 * page, `signin` needs `gh` or `vercel` installed and signed in. */
export type State = 'ok' | 'reading' | 'none' | 'off' | 'signin' | 'offline'
export type Asked = {
  /** The seconds this was read at. */
  at: number
  /** Minutes by hour over everything in the scope, today's list last. */
  heat: number[][]
  /** This week's time by model, most first. */
  race: { model: string; name: string; minutes: number; text: string; sessions: number }[]
  streak: { days: number; today: boolean }
  money: {
    state: State
    today: number
    todayText: string
    hour: number
    hourText: string
    projects: { name: string; usd: number; text: string }[]
    models: { model: string; name: string; usd: number; text: string }[]
    /** Models without a known price. What they cost is in no number here. */
    unpriced: string[]
    /** The day the prices were read. */
    prices: string
  }
  lines: {
    state: State
    days: { date: string; label: string; today: boolean; added: number; removed: number; commits: number }[]
    added: number
    removed: number
    commits: number
    addedText: string
    removedText: string
  }
  deploys: {
    state: State
    rows: { name: string; project: string; what: 'check' | 'deploy'; state: 'ok' | 'bad' | 'run'; at: number; text: string }[]
    missing: ('github' | 'vercel')[]
  }
  stars: { state: State; rows: { repo: string; project: string; stars: number; since: string; days: number }[] }
}
const sum = (rows: number[]) => rows.reduce((a, b) => a + b, 0)
const cents = (n: number) => Math.round(n * 1e4) / 1e4

// ---- words -------------------------------------------------------------------

/** Dollars the way they are said: cents while they matter. */
export const usd = (n: number) =>
  n > 0 && n < 0.005 ? '<$0.01' : '$' + (n < 100 ? n.toFixed(2) : Math.round(n).toLocaleString('en-US'))
/** "286k tokens". What a session carries is told roughly. */
export function tokensText(n: number): string {
  if (!n) return ''
  const round = (part: number) => String(+part.toFixed(part < 10 ? 1 : 0))
  const short =
    lang() === 'ko'
      ? n < 1e4
        ? n.toLocaleString('ko')
        : `${round(n / 1e4)}만` // i18n-ok
      : n < 1000
        ? String(n)
        : n < 999_500
          ? `${round(n / 1000)}k`
          : `${round(n / 1e6)}M`
  return tr('{n} tokens', { n: short })
}
const capital = (word: string) => word.slice(0, 1).toUpperCase() + word.slice(1)
/** A model's id without the day it was made and how much it may read. */
const plain = (model: string) =>
  model
    .toLowerCase()
    .replace(/\[.*$/, '')
    .replace(/-20\d{6}$/, '')
    .trim()
/** "claude-opus-5-6-20260101[1m]" is "Opus 5.6", "gpt-6.3-astra" is
 * "GPT-6.3 Astra". One this does not know keeps the name it has. */
export function modelName(model: string): string {
  const id = plain(model)
  const gpt = id.match(/^gpt-(\d[\w.]*)((?:-[a-z]+)*)$/)
  if (gpt) return ['GPT-' + gpt[1], ...gpt[2].split('-').filter(Boolean).map(capital)].join(' ')
  const claude = id.match(/^(?:claude-)?(fable|mythos|opus|sonnet|haiku)-(\d+)(?:-(\d{1,2}))?$/)
  if (claude) return `${capital(claude[1])} ${claude[2]}${claude[3] ? '.' + claude[3] : ''}`
  const older = id.match(/^claude-(\d+)(?:-(\d{1,2}))?-(opus|sonnet|haiku)$/)
  if (older) return `${capital(older[3])} ${older[1]}${older[2] ? '.' + older[2] : ''}`
  return id.length > 40 ? id.slice(0, 39) + '…' : id
}
const wentText = (what: 'check' | 'deploy', state: 'ok' | 'bad' | 'run') =>
  what === 'check'
    ? { ok: tr('Checks passed'), bad: tr('Checks failed'), run: tr('Checks are running') }[state]
    : { ok: tr('Deployed'), bad: tr('Deploy failed'), run: tr('Deploying') }[state]

// ---- counting ------------------------------------------------------------------

const heat = (list: Project[]) => {
  const seconds = Array.from({ length: 168 }, (_, i) => sum(list.map((p) => p.heat[i] || 0)))
  return hourly(seconds)
}
/** Minutes worked in each hour of the last seven days, today last. The records
 * hold seconds by weekday, Monday first. */
export const hourly = (seconds: number[]) =>
  lastDays().map((at) => {
    const from = ((new Date((at + S.R.offset * 60) * 1000).getUTCDay() + 6) % 7) * 24
    return Array.from({ length: 24 }, (_, h) => Math.round((seconds[from + h] || 0) / 60))
  })
function race(list: Project[]): Asked['race'] {
  const by = new Map<string, { seconds: number; sessions: number }>()
  for (const s of list.flatMap((p) => p.sessions)) {
    const model = plain(s.model)
    if (s.auto || !model || !(s.week > 0)) continue
    const row = by.get(model) ?? { seconds: 0, sessions: 0 }
    row.seconds += s.week
    row.sessions++
    by.set(model, row)
  }
  return [...by]
    .sort((a, b) => b[1].seconds - a[1].seconds)
    .slice(0, 20)
    .map(([model, r]) => ({ model, name: modelName(model), minutes: Math.round(r.seconds / 60), text: span(r.seconds), sessions: r.sessions }))
}
/** Days in a row with work, up to today. A day that has only begun does not
 * end them. Older days are kept short, without the projects that had the least
 * time, so this week is counted from the projects themselves. */
function streak(scope: string): Asked['streak'] {
  const worked = new Set(S.R.past.filter((d) => d.rows.some((r) => holds(scope, r.project))).map((d) => d.day))
  const now = dayOf(S.R.now)
  for (const p of inScope(scope)) p.days.forEach((s, i) => s > 0 && worked.add(now - 6 + i))
  const today = worked.has(now)
  let days = 0
  while (worked.has(now - Number(!today) - days)) days++
  return { days, today }
}
/** What a kind of facts comes to for the rows somebody may see. */
const stands = (stand: Reading, some: boolean): State => (stand === 'ok' ? (some ? 'ok' : 'none') : stand)
const reaches = (stand: Reading, rows: { reach: Reach }[]): State =>
  stand !== 'ok' ? stand : ((['ok', 'signin', 'offline'] as const).find((r) => rows.some((x) => x.reach === r)) ?? 'none')

function money(names: Map<number, string>, most: number): Asked['money'] {
  const m = S.R.live.facts.money
  const rows = m.rows.filter((r) => names.has(r.project))
  const by = <K>(key: (r: (typeof rows)[number]) => K) => {
    const sums = new Map<K, number>()
    for (const r of rows) if (r.usd > 0) sums.set(key(r), (sums.get(key(r)) ?? 0) + r.usd)
    return [...sums].sort((a, b) => b[1] - a[1]).slice(0, most)
  }
  const [today, hour] = [cents(sum(rows.map((r) => r.usd))), cents(sum(rows.map((r) => r.hour)))]
  return {
    state: stands(m.state, rows.length > 0),
    today,
    todayText: usd(today),
    hour,
    hourText: usd(hour),
    projects: by((r) => r.project).map(([id, n]) => ({ name: names.get(id)!, usd: cents(n), text: usd(n) })),
    models: by((r) => r.model).map(([model, n]) => ({ model, name: modelName(model), usd: cents(n), text: usd(n) })),
    unpriced: [...new Set(rows.filter((r) => r.unpriced > 0).map((r) => modelName(r.model)))].slice(0, 9),
    prices: m.prices,
  }
}
function lines(names: Map<number, string>): Asked['lines'] {
  const l = S.R.live.facts.lines
  const rows = l.rows.filter((r) => names.has(r.project))
  const days = lastDays().map((at, i) => {
    const [added, removed, commits] = [0, 1, 2].map((k) => sum(rows.map((r) => r.days[i]?.[k] ?? 0)))
    return { date: dateOf(dayOf(at)), label: weekday(at), today: i === 6, added, removed, commits }
  })
  const [added, removed, commits] = [sum(days.map((d) => d.added)), sum(days.map((d) => d.removed)), sum(days.map((d) => d.commits))]
  return { state: stands(l.state, commits > 0), days, added, removed, commits, ...changed(added, removed) }
}
const changed = (added: number, removed: number) => ({
  addedText: trn(added, '{n} line', '{n} lines'),
  removedText: trn(removed, '{n} line', '{n} lines'),
})
const rank = { bad: 0, run: 1, ok: 2 }
function deploys(names: Map<number, string>, most: number): Asked['deploys'] {
  const d = S.R.live.facts.deploys
  const rows = d.rows.filter((r) => names.has(r.project))
  // Once something is shown, a service that did not answer is missing in it too.
  const lost: Reach[] = rows.some((r) => r.reach === 'ok') ? ['signin', 'offline'] : ['signin']
  const asks = (what: 'check' | 'deploy') => rows.some((r) => r.what === what && lost.includes(r.reach))
  return {
    state: reaches(d.state, rows),
    // What failed comes first, so a short list never leaves it out.
    rows: rows
      .filter((r) => r.reach === 'ok')
      .sort((a, b) => rank[a.state] - rank[b.state] || b.at - a.at)
      .slice(0, most)
      .map((r) => ({ name: r.name, project: names.get(r.project)!, what: r.what, state: r.state, at: r.at, text: wentText(r.what, r.state) })),
    missing: [...(asks('check') ? (['github'] as const) : []), ...(asks('deploy') ? (['vercel'] as const) : [])],
  }
}
function stars(names: Map<number, string>, most: number): Asked['stars'] {
  const s = S.R.live.facts.stars
  const rows = s.rows.filter((r) => names.has(r.project))
  const today = dayOf(S.R.now)
  return {
    state: reaches(s.state, rows),
    rows: rows
      .filter((r) => r.reach === 'ok')
      .sort((a, b) => b.stars - a.stars || b.since.localeCompare(a.since))
      .slice(0, most)
      .map((r) => ({
        repo: r.repo,
        project: names.get(r.project)!,
        stars: r.stars,
        since: r.since,
        days: Math.max(0, today - Date.parse(r.since) / (DAY * 1000)) || 0,
      })),
  }
}

/** All of them for one scope, with lists of at most this many rows. */
export function asked(scope: string, most: number): Asked {
  const list = inScope(scope)
  const names = new Map(list.map((p) => [p.id, p.name]))
  return {
    at: S.R.now,
    heat: heat(list),
    race: race(list),
    streak: streak(scope),
    money: money(names, most),
    lines: lines(names),
    deploys: deploys(names, most),
    stars: stars(names, most),
  }
}
/** What an open session hands to the model with each answer, or 0. */
export const carried = (session: string) => S.R.live.facts.tokens[session] ?? 0

// ---- readings that are kept, and made-up ones ----------------------------------------

/** Nothing recorded at all. */
export function askedBlank(at: number, days: { date: string; label: string; today: boolean }[], state: State = 'none'): Asked {
  return {
    at,
    heat: Array.from({ length: 7 }, () => Array<number>(24).fill(0)),
    race: [],
    streak: { days: 0, today: false },
    money: { state, today: 0, todayText: usd(0), hour: 0, hourText: usd(0), projects: [], models: [], unpriced: [], prices: '' },
    lines: {
      state,
      days: days.map((d) => ({ date: d.date, label: d.label, today: d.today, added: 0, removed: 0, commits: 0 })),
      added: 0,
      removed: 0,
      commits: 0,
      ...changed(0, 0),
    },
    deploys: { state, rows: [], missing: [] },
    stars: { state, rows: [] },
  }
}
/** Keeps the lists of a reading to this many rows. */
export function askedCut<T extends Asked>(p: T, most: number) {
  p.race = p.race.slice(0, most)
  p.money = { ...p.money, projects: p.money.projects.slice(0, most), models: p.money.models.slice(0, most) }
  p.deploys = { ...p.deploys, rows: p.deploys.rows.slice(0, most) }
  p.stars = { ...p.stars, rows: p.stars.rows.slice(0, most) }
}
/** The longest names and largest numbers, `rows` of each. */
export function askedLong(rows: number, name: (i: number) => string, days: { date: string; label: string; today: boolean }[]): Asked {
  const many = <T>(make: (i: number) => T) => Array.from({ length: rows }, (_, i) => make(i % 9))
  const model = (i: number) => ({ model: `a-model-with-a-very-long-name-${i}`, name: `A model with a very long name ${i}` })
  const cost = (i: number) => ({ usd: 12_345.67 - i * 1000, text: usd(12_345.67 - i * 1000) })
  const [added, removed] = [1_234_567, 987_654]
  return {
    at: S.R.now,
    heat: days.map((_, d) => Array.from({ length: 24 }, (_, h) => ((h + d) % 5 ? 20 + h : 60))),
    race: many((i) => ({ ...model(i), minutes: 9000 - i * 700, text: span((9000 - i * 700) * 60), sessions: 480 - i })),
    streak: { days: 365, today: true },
    money: {
      state: 'ok',
      today: 98_765.43,
      todayText: usd(98_765.43),
      hour: 4321.09,
      hourText: usd(4321.09),
      projects: many((i) => ({ name: name(i), ...cost(i) })),
      models: many((i) => ({ ...model(i), ...cost(i) })),
      unpriced: [0, 1, 2].map((i) => model(i).name),
      prices: '2026-12-31',
    },
    lines: {
      state: 'ok',
      days: days.map((d, i) => ({ date: d.date, label: d.label, today: d.today, added: 176_000 + i * 123, removed: 141_000 - i * 321, commits: 240 + i })),
      added,
      removed,
      commits: 1701,
      ...changed(added, removed),
    },
    deploys: {
      state: 'ok',
      rows: many((i) => {
        const [what, state] = [i % 2 ? ('deploy' as const) : ('check' as const), (['bad', 'run', 'ok'] as const)[i % 3]]
        return { name: `${name(1)}-${i}`, project: name(i), what, state, at: S.R.now - i * 50_000, text: wentText(what, state) }
      }),
      missing: ['github', 'vercel'],
    },
    stars: {
      state: 'ok',
      rows: many((i) => ({ repo: `${name(1)}-${i}`, project: name(i), stars: 123_456 - i * 9000, since: '2015-01-02', days: 4380 })),
    },
  }
}
/** A made-up week, for pictures that leave this app. */
export function askedInvented(days: { date: string; label: string; today: boolean }[], hours: number[][]): Asked {
  const wrote = [[210, 30, 2], [0, 0, 0], [640, 180, 4], [95, 260, 2], [420, 75, 3], [60, 12, 1], [180, 44, 3]]
  const total = (k: number) => sum(wrote.map((d) => d[k]))
  const cost = (n: number) => ({ usd: n, text: usd(n) })
  return {
    at: S.R.now,
    heat: hours,
    race: [
      { model: 'claude-opus-5-6', name: 'Opus 5.6', minutes: 470, text: span(470 * 60), sessions: 8 },
      { model: 'gpt-6.3-astra', name: 'GPT-6.3 Astra', minutes: 45, text: span(45 * 60), sessions: 2 },
      { model: 'claude-haiku-5-5', name: 'Haiku 5.5', minutes: 100, text: span(100 * 60), sessions: 2 },
    ].sort((a, b) => b.minutes - a.minutes),
    streak: { days: 9, today: true },
    money: {
      state: 'ok',
      today: 28.55,
      todayText: usd(28.55),
      hour: 3.12,
      hourText: usd(3.12),
      projects: [
        { name: 'framekit', ...cost(21.75) },
        { name: 'northlight', ...cost(6.8) },
      ],
      models: [
        { model: 'claude-opus-5-6', name: 'Opus 5.6', ...cost(21.4) },
        { model: 'gpt-6.3-astra', name: 'GPT-6.3 Astra', ...cost(6.8) },
        { model: 'claude-haiku-5-5', name: 'Haiku 5.5', ...cost(0.35) },
      ],
      unpriced: [],
      prices: '2026-12-31',
    },
    lines: {
      state: 'ok',
      days: days.map((d, i) => ({ date: d.date, label: d.label, today: d.today, added: wrote[i][0], removed: wrote[i][1], commits: wrote[i][2] })),
      added: total(0),
      removed: total(1),
      commits: total(2),
      ...changed(total(0), total(1)),
    },
    deploys: {
      state: 'ok',
      rows: (
        [
          ['northlight', 'northlight', 'check', 'bad', 5400],
          ['framekit-web', 'framekit', 'deploy', 'run', 70],
          ['framekit', 'framekit', 'check', 'ok', 1900],
        ] as const
      ).map(([name, project, what, state, ago]) => ({ name, project, what, state, at: S.R.now - ago, text: wentText(what, state) })),
      missing: [],
    },
    stars: { state: 'ok', rows: [{ repo: 'framekit', project: 'framekit', stars: 128, since: dateOf(dayOf(S.R.now) - 214), days: 214 }] },
  }
}
