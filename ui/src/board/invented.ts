// A made-up week, for pictures that leave this app: a coding tool that draws a
// plugin sees these numbers and never a record. They come from one table, so
// that what the page adds up and what the app says are the same.
import { inLang, lang, tr, trn, type Lang } from '../i18n'
import { S, hhmm, monthDay, span, stamp, weekday, when } from '../kit'
import { askedInvented, tokensText } from './asked'
import { clockHour, dateOf, lastDays, times, whole, type Payload, type Reader } from './facts'

const DAY = 86400
/** Minutes of the last seven days, today last. */
const WEEK = [
  { name: 'framekit', days: [0, 60, 85, 120, 40, 0, 95] },
  { name: 'paperboat', days: [20, 0, 45, 0, 70, 35, 0] },
  { name: 'northlight', days: [0, 0, 0, 25, 0, 0, 20] },
]
/** Whose tests failed on which day, and how often. */
const FAILS = [
  [0, 0, 3, 2, 0, 0, 0],
  [0, 0, 0, 0, 4, 0, 0],
  [0, 0, 0, 0, 0, 0, 0],
]
type Work = [title: string, project: number, day: number, hour: number, minutes: number, tests: Payload['sessions'][number]['tests'], stand: number]
/** 0 edited, 1 committed, 2 pushed, 3 deployed. Newest first. */
const work = (): Work[] => [
  [tr('Shorten the render'), 0, 6, 20, 55, 'passed', 3],
  [tr('Refund button'), 2, 6, 16, 20, 'ran', 1],
  [tr('Reuse converted frames'), 0, 6, 13, 40, 'passed', 2],
  [tr('Sign in with Google'), 1, 5, 21, 35, 'none', 1],
  [tr('First screen on the phone'), 1, 4, 19, 70, 'failed', 0],
  [tr('Thumbnails for long clips'), 0, 4, 15, 40, 'none', 1],
  [tr('Export in two sizes'), 0, 3, 21, 120, 'failed', 1],
  [tr('Price page'), 2, 3, 11, 25, 'none', 2],
  [tr('Clip order got mixed up'), 0, 2, 21, 85, 'failed', 1],
  [tr('Empty state of the list'), 1, 2, 10, 45, 'passed', 2],
  [tr('Read captions aloud'), 0, 1, 20, 60, 'passed', 1],
  [tr('Set up the project'), 1, 0, 17, 20, 'none', 1],
]
/** What came of each, in a sentence. The same one on every row would look like
 * a mistake in the drawing. */
const said = (): Record<string, string> => ({
  [tr('Shorten the render')]: tr('One video went from 100 seconds to 57.'),
  [tr('Refund button')]: tr('A refund now takes one press.'),
  [tr('Reuse converted frames')]: tr('Frames are converted once and used again.'),
  [tr('Sign in with Google')]: tr('People can sign in with Google.'),
  [tr('First screen on the phone')]: tr('The first screen fits a phone.'),
  [tr('Thumbnails for long clips')]: tr('Long clips get four small pictures.'),
  [tr('Export in two sizes')]: tr('Export makes a wide and a tall video.'),
  [tr('Price page')]: tr('The price page is up.'),
  [tr('Clip order got mixed up')]: tr('Clips keep the order they were put in.'),
  [tr('Empty state of the list')]: tr('An empty list says what to do first.'),
  [tr('Read captions aloud')]: tr('Captions can be read aloud.'),
  [tr('Set up the project')]: tr('The project runs on this computer.'),
})
const add = (list: number[]) => list.reduce((a, b) => a + b, 0)
/** The three weeks before this one: minutes a day, now and then nothing. */
const BEFORE = [0, 80, 130, 45, 0, 150, 60, 30, 0, 95, 170, 0, 110, 50, 75, 0, 140, 20, 190, 65, 0]

export const inventedPayload = (words: Lang, to: Reader = 'card') => inLang(words, () => invented(to))
function invented(to: Reader): Payload {
  const full = to === 'full'
  const days = lastDays()
  const day = (i: number) => ({ date: dateOf(Math.floor((days[i] + S.R.offset * 60) / DAY)), label: weekday(days[i]), today: i === 6 })
  const midnight = days[6] - ((days[6] + S.R.offset * 60) % DAY)
  const at = (d: number, hour: number) => midnight - (6 - d) * DAY + hour * 3600
  const perDay = days.map((_, i) => add(WEEK.map((p) => p.days[i])))
  const failed = days.map((_, i) => add(FAILS.map((p) => p[i])))
  const all = work()
  const spent = (m: number) => (m ? span(m * 60) : tr('None'))
  /** A session of 85 minutes from ten goes on into the next hour. */
  const within = (w: Work, h: number) => Math.max(0, Math.min(60, w[4] - (h - w[3]) * 60)) * Number(h >= w[3])
  const hourly = (list: Work[]) => Array.from({ length: 24 }, (_, h) => add(list.map((w) => within(w, h))))
  const hourOf = (p: number) => days.map((_, d) => hourly(all.filter((w) => w[1] === p && w[2] === d)))
  const next = tr('Measure three more clips')
  const open = [
    { title: tr('Refund button'), project: 'northlight', tool: 'Codex' as const, state: 'waiting' as const, kindText: tr('Approval'), minutes: 12, tokens: 41_000 },
    { title: tr('Shorten the render'), project: 'framekit', tool: 'Claude Code' as const, state: 'working' as const, kindText: '', minutes: 6, tokens: 286_000 },
  ]
  const pastDays: Payload['pastDays'] = [
    ...BEFORE.map((m, i) => ({ at: days[0] - (BEFORE.length - i) * DAY, m, f: m > 120 ? 2 : 0, rows: [{ name: 'framekit', m }], d: -1 })),
    ...days.map((t, d) => ({ at: t, m: perDay[d], f: failed[d], rows: WEEK.map((p) => ({ name: p.name, m: p.days[d] })), d })),
  ]
    .filter((x) => x.m)
    .map((x) => ({
      date: dateOf(Math.floor((x.at + S.R.offset * 60) / DAY)),
      label: tr('{date}, {day}', { date: monthDay(x.at), day: weekday(x.at) }),
      minutes: x.m,
      text: span(x.m * 60),
      sessions: x.d < 0 ? 1 + (x.m % 3) : all.filter((w) => w[2] === x.d).length,
      fails: x.f,
      projects: x.rows.filter((r) => r.m).map((r) => ({ name: r.name, minutes: r.m, text: span(r.m * 60) })),
      work: all
        .filter((w) => w[2] === x.d)
        .map((w) => ({ title: w[0], project: WEEK[w[1]].name, tool: w[1] === 2 ? 'Codex' : 'Claude Code', minutes: w[4], text: span(w[4] * 60) })),
    }))
  const total = add(perDay)
  const mostly = add(failed)
  return {
    lang: lang(),
    today: day(6).date,
    readText: stamp(S.R.now),
    totalText: span(total * 60),
    totalMinutes: total,
    days: perDay.map((m, i) => ({ ...day(i), minutes: m, text: spent(m) })),
    projects: WEEK.map((p, i) => ({
      name: p.name,
      minutes: add(p.days),
      text: span(add(p.days) * 60),
      minutesByDay: p.days,
      minutesByHour: hourOf(i),
      sessions: all.filter((w) => w[1] === i).length,
      restText: [tr('Worked today'), tr('Worked yesterday'), tr('Worked today')][i],
      state: [tr('Deploy command ran'), tr('Committed'), tr('Committed')][i],
      title: all.find((w) => w[1] === i)![0],
      nextText: next,
    })).sort((a, b) => b.minutes - a.minutes),
    waiting: open
      .filter((o) => o.state === 'waiting')
      .map((o) => ({ title: o.title, project: o.project, tool: o.tool, kindText: o.kindText, minutes: o.minutes, text: tr('for {span}', { span: span(o.minutes * 60) }), open: full ? '0:0' : '' })),
    working: 1,
    now: open.map((o) => ({ ...o, text: span(o.minutes * 60), since: S.R.now - o.minutes * 60, tokensText: tokensText(o.tokens), open: full ? '0:0' : '' })),
    fails: {
      total: mostly,
      totalText: times(mostly),
      days: failed.map((n, i) => ({ ...day(i), count: n, text: times(n) })),
      projects: WEEK.map((p, i) => ({ name: p.name, count: add(FAILS[i]), text: times(add(FAILS[i])) })).filter((p) => p.count),
    },
    sessions: all.slice(0, full ? all.length : 9).map(([title, p, d, hour, m, tests, stand]) => ({
      title,
      project: WEEK[p].name,
      tool: p === 2 ? ('Codex' as const) : ('Claude Code' as const),
      date: day(d).date,
      at: at(d, hour),
      whenText: d === 6 ? hhmm(at(d, hour)) : when(at(d, hour)),
      minutes: m,
      text: span(m * 60),
      tests,
      committed: stand > 0,
      pushed: stand > 1,
      deployed: stand > 2,
      edits: 2 + (m % 7),
      summary: said()[title] ?? '',
      nextText: next,
      open: full ? '0:0' : '',
    })),
    hours: hourly(all).map((m, h) => ({ hour: h, minutes: m, text: clockHour(h) })),
    limits: [
      { tool: 'Claude Code' as const, left: 62, text: '62%', resetText: tr('Back at {time}', { time: clockHour(23) }), resets: at(6, 23), window: 5 },
      { tool: 'Codex' as const, left: 88, text: '88%', resetText: tr('Back on {day}', { day: weekday(S.R.now + 2 * DAY) }), resets: S.R.now + 2 * DAY, window: 168 },
    ],
    models: [
      { model: 'opus-5', tool: 'Claude Code', weeksAgo: 0, sessions: 10, tested: 6, passed: 4 },
      { model: 'opus-5', tool: 'Claude Code', weeksAgo: 1, sessions: 8, tested: 5, passed: 4 },
    ],
    repeats: [
      { file: 'render.ts', project: 'framekit', times: 5, text: times(5) },
      { file: 'login.tsx', project: 'paperboat', times: 3, text: times(3) },
    ],
    asks: [
      { words: tr('Open it in Chrome'), n: 6, s: 4 },
      { words: tr('Run the tests again'), n: 4, s: 3 },
    ].map((a) => ({ words: a.words, project: 'framekit', times: a.n, text: times(a.n), sessions: a.s, sessionsText: trn(a.s, 'in {n} session', 'in {n} sessions'), whenText: hhmm(at(6, 13)), open: full ? '0:0' : '' })),
    agreed: { count: 41, text: times(41), wrong: 9, wrongText: times(9) },
    posts: { ready: 2, titles: [tr('Shorten the render'), tr('Reuse converted frames')] },
    ...askedInvented(
      days.map((_, i) => day(i)),
      days.map((_, d) => hourly(all.filter((w) => w[2] === d))),
    ),
    pastDays: pastDays.slice(full || to === 'phone' ? 0 : -14),
    all: whole(pastDays),
    year: whole(pastDays),
  }
}
