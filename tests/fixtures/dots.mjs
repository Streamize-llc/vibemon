// The widgets of dots as the terminal loads them, and records to draw them
// with: made-up ones with every field, the emptiest, the longest, and what is
// left when a reader is off or could not look.
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

export const IDS = ['turn', 'cost', 'tank', 'city', 'clock', 'memory', 'todo', 'deploy', 'rocket', 'timer', 'race', 'star', 'lines', 'campfire', 'jump']
export const ENGINE = fileURLToPath(new URL('../../crates/terminal/engine/', import.meta.url))
export const page = (id) => readFileSync(new URL(`../../src-tauri/src/maker/samples/${id}.html`, import.meta.url), 'utf8')
/** The widget's own part of its page. "water" is the example in the rules. */
export const code = (id) => /<script data-dots>([\s\S]*?)<\/script>/.exec(id === 'water' ? told() : page(id))[1]
/** The example a tool gets when it makes one of its own. */
export const told = () => {
  const rules = readFileSync(new URL('../../src-tauri/src/maker/rules.md', import.meta.url), 'utf8')
  const from = rules.indexOf('<!doctype html>\n<html><head><meta charset="utf-8"><title>Water')
  return rules.slice(from, rules.indexOf('</html>', from) + 7)
}
const engine = readFileSync(ENGINE + 'dots.js', 'utf8')
const OLDEST = 'delete Array.prototype.at; delete String.prototype.at; delete Array.prototype.findLast; delete Array.prototype.findLastIndex; delete Array.prototype.toSorted; delete Array.prototype.toReversed; delete Object.hasOwn; delete Object.groupBy'
/** The engine and one widget in a world of their own, without a page, a
 * network or a clock to read: what is not handed to it is not there. Neither
 * is what the oldest phones the app runs on (iOS 15.1) do not know. */
export function load(id, source = code(id)) {
  const world = vm.createContext(Object.create(null))
  vm.runInContext(OLDEST, world)
  vm.runInContext(engine, world)
  vm.runInContext(source, world)
  return vm.runInContext('Dots', world)
}

export const AT = Math.floor(new Date(2026, 11, 31, 15, 40).getTime() / 1000)
const DAY = 86400
const two = (n) => String(n).padStart(2, '0')
const date = (s) => {
  const d = new Date(s * 1000)
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
}
const WEEK = { ko: ['일', '월', '화', '수', '목', '금', '토'], en: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'] }
const days = (lang) => Array.from({ length: 7 }, (_, i) => ({ date: date(AT - (6 - i) * DAY), label: WEEK[lang][new Date((AT - (6 - i) * DAY) * 1000).getDay()], today: i === 6 }))
const span = (lang, m) => (m < 60 ? (lang === 'ko' ? `${m}분` : `${m}m`) : lang === 'ko' ? `${Math.floor(m / 60)}시간` : `${Math.floor(m / 60)}h`)
const usd = (n) => '$' + (n < 100 ? n.toFixed(2) : Math.round(n).toString().replace(/\B(?=(\d{3})+$)/g, ','))
const HEAT = [
  '000000000012343100120000', '000000001243321002310000', '000000000000000000000000', '100000000123443210344310',
  '210000000022431001233210', '000000000134432100123440', '110000000143210000000000',
].map((d) => [...d].map((x) => [0, 9, 22, 38, 55][x]))

/** A full set of made-up records, as the app hands them to a page. */
export function facts(lang = 'en') {
  const ko = lang === 'ko'
  const week = days(lang)
  const projects = [['framekit', 1480], ['paperboat', 1120], ['northlight', 760], ['tiny-notes', 415], ['landing', 190], ['weather-kit', 45]]
  const now = [
    ['northlight', 'Codex', 'waiting', ko ? '승인' : 'Approval', 12 * 60, 96000],
    ['tiny-notes', 'Claude Code', 'done', '', 95, 41200],
    ['framekit', 'Claude Code', 'working', '', 6 * 60, 238400],
    ['paperboat', 'Claude Code', 'working', '', 72 * 60, 164000],
  ]
  return {
    lang,
    at: AT,
    today: week[6].date,
    readText: '',
    totalText: span(lang, 4010),
    totalMinutes: 4010,
    days: week.map((d, i) => ({ ...d, minutes: [420, 510, 0, 760, 690, 980, 650][i], text: '' })),
    projects: projects.map(([name, minutes]) => ({ name, minutes, text: span(lang, minutes) })),
    waiting: [],
    working: 2,
    now: now.map(([project, tool, state, kindText, gone, tokens], i) => ({ title: ko ? '환불 버튼' : 'Refund button', project, tool, state, kindText, minutes: Math.floor(gone / 60), text: span(lang, Math.floor(gone / 60)), since: AT - gone, tokens, tokensText: '', open: `${i}:7` })),
    hours: [],
    limits: [
      { tool: 'Codex', left: 88, text: '88%', resetText: '', resets: AT + 2 * DAY + 4000, window: 168 },
      { tool: 'Claude Code', left: 62, text: '62%', resetText: '', resets: AT + 9000, window: 5 },
    ],
    heat: HEAT,
    race: [['claude-opus-5-6', 'Opus 5.6', 2310], ['gpt-5.1-codex', 'GPT-5.1 Codex', 840], ['claude-sonnet-5-6', 'Sonnet 5.6', 130], ['claude-haiku-5-5', 'Haiku 5.5', 12]].map(([model, name, minutes]) => ({ model, name, minutes, text: span(lang, minutes), sessions: 3 })),
    streak: { days: 12, today: true },
    money: {
      state: 'ok', today: 48.27, todayText: '$48.27', hour: 6.4, hourText: '$6.40', prices: '2026-12-20', unpriced: [],
      projects: [['framekit', 27.4], ['paperboat', 12.9], ['northlight', 6.35], ['tiny-notes', 1.62]].map(([name, n]) => ({ name, usd: n, text: usd(n) })),
      models: [{ model: 'claude-opus-5-6', name: 'Opus 5.6', usd: 48.27, text: '$48.27' }],
    },
    lines: {
      state: 'ok', added: 17230, removed: 6120, commits: 43, addedText: '', removedText: '',
      days: week.map((d, i) => ({ ...d, added: [1200, 2900, 0, 6400, 1800, 3900, 1030][i], removed: [300, 640, 0, 1100, 2900, 1000, 180][i], commits: [4, 7, 0, 12, 6, 9, 5][i] })),
    },
    deploys: {
      state: 'ok', missing: [],
      rows: [['framekit', 'check', 'ok', 900], ['paperboat', 'check', 'bad', 4200], ['landing', 'deploy', 'ok', 30], ['northlight', 'deploy', 'run', 40]].map(([name, what, state, gone]) => ({ name, project: name, what, state, at: AT - gone, text: '' })),
    },
    stars: { state: 'ok', rows: [['framekit', 7, 40], ['tiny-notes', 2, 12], ['landing', 0, 3]].map(([repo, stars, open]) => ({ repo, project: repo, stars, since: date(AT - (open - 1) * DAY), days: open })) },
  }
}
/** As a payload was before there were any of these widgets. */
export function older(lang) {
  const f = facts(lang)
  for (const k of ['at', 'heat', 'race', 'streak', 'money', 'lines', 'deploys', 'stars']) delete f[k]
  f.now = f.now.map(({ since, tokens, tokensText, ...r }) => r)
  f.limits = f.limits.map(({ resets, window, ...r }) => ({ ...r, resetText: lang === 'ko' ? '3시간 뒤 다시 참' : 'Back in 3h' }))
  return f
}
/** Every reader in this state, with nothing read. */
export const standing = (lang, state) => ({
  ...facts(lang),
  money: { state, today: 0, todayText: '', hour: 0, hourText: '', projects: [], models: [], unpriced: [], prices: '' },
  lines: { state, days: days(lang).map((d) => ({ ...d, added: 0, removed: 0, commits: 0 })), added: 0, removed: 0, commits: 0, addedText: '0', removedText: '0' },
  deploys: { state, rows: [], missing: state === 'signin' ? ['github', 'vercel'] : [] },
  stars: { state, rows: [] },
})
/** Somebody's first day. */
export const blank = (lang) => ({
  ...standing(lang, 'none'),
  totalMinutes: 0, totalText: '', working: 0, projects: [], now: [], limits: [], race: [],
  days: days(lang).map((d) => ({ ...d, minutes: 0, text: '' })),
  heat: HEAT.map((d) => d.map(() => 0)),
  streak: { days: 0, today: false },
})
const LONG = { ko: '가격 비교 서비스 관리자 화면 다시 만들기', en: 'internal-dashboard-redesign-v2' }
/** The longest names, the largest numbers and `n` rows of each. */
export function long(lang, n = 200) {
  const many = (make) => Array.from({ length: n }, (_, i) => make(i))
  const name = (i) => (i % 2 ? LONG.en : LONG[lang])
  const f = facts(lang)
  return {
    ...f,
    projects: many((i) => ({ name: name(i), minutes: 10000 - i * 40, text: '' })),
    now: many((i) => ({ title: LONG[lang], project: name(i), tool: 'Claude Code', state: ['waiting', 'done', 'working'][i % 3], kindText: lang === 'ko' ? '질문' : 'Question', minutes: 1440 * 30, text: '', since: AT - 30 * DAY, tokens: 1999999 - i * 5000, open: `${i}:1` })),
    limits: many((i) => ({ tool: i % 2 ? 'Codex' : 'Claude Code', left: 100 - (i % 101), text: '', resetText: '', resets: AT + 29 * DAY, window: i % 3 ? 720 : 168 })),
    heat: HEAT.map((d) => d.map((v) => v * 50 + 60)),
    race: many((i) => ({ model: `m${i}`, name: i % 2 ? 'GPT-5.1 Codex Max extra high' : `Opus 5.${i}`, minutes: 20000 - i * 60, text: '', sessions: 99 })),
    streak: { days: 1234, today: false },
    money: { ...f.money, today: 1234567.891, hour: 98765.4, unpriced: many((i) => `unknown-model-with-a-long-name-${i}`), projects: many((i) => ({ name: name(i), usd: 99999.99 - i, text: '' })) },
    lines: { ...f.lines, days: days(lang).map((d, i) => ({ ...d, added: 98765432 - i * 1e6, removed: 87654321 - i * 1e7, commits: 12345 })) },
    deploys: { state: 'ok', missing: ['github', 'vercel'], rows: many((i) => ({ name: name(i), project: name(i), what: i % 2 ? 'deploy' : 'check', state: ['ok', 'bad', 'run'][i % 3], at: AT - i * 9000, text: '' })) },
    stars: { state: 'ok', rows: many((i) => ({ repo: name(i), project: name(i), stars: 1234567 - i * 999, since: '2019-01-01', days: 3000 })) },
  }
}
/** Numbers that are none, rows that are none. */
export function broken(lang) {
  const f = facts(lang)
  const bad = [NaN, -5, Infinity, undefined, null, 'x', {}, 0]
  return {
    ...f,
    at: NaN,
    projects: [null, 3, ...bad.map((minutes) => ({ name: minutes === 0 ? undefined : 'framekit', minutes }))],
    now: [null, 'x', ...bad.map((v, i) => ({ project: i ? 'framekit' : null, state: ['waiting', 'working', 'done', undefined][i % 4], since: v, minutes: v, tokens: v, open: i ? null : '' })), { state: 'working', tokens: 10 }],
    limits: [null, ...bad.map((v) => ({ tool: v, left: v, resets: v, window: v })), { left: 40 }, { tool: 'Codex', left: -20 }, { tool: 'Codex', left: 300, resets: AT - 5, window: 5 }],
    heat: [null, bad, [[], {}], undefined],
    race: [null, ...bad.map((minutes) => ({ minutes })), { minutes: 5 }],
    streak: { days: NaN },
    money: { state: 'ok', today: NaN, hour: -3, projects: [null, ...bad.map((v) => ({ usd: v }))], unpriced: [null, 3, ''] },
    lines: { state: 'ok', days: [null, ...bad.map((v) => ({ added: v, removed: v, commits: v }))] },
    deploys: { state: 'ok', rows: [null, ...bad.map((at, i) => ({ at, state: ['ok', 'bad', 'run', 'what'][i % 4] }))], missing: 'github' },
    stars: { state: 'ok', rows: [null, ...bad.map((v) => ({ stars: v, since: v, days: v }))] },
  }
}
/** What the typed and pressed ones keep, in the states they can be in. */
export const KEPT = {
  todo: (lang) => ({ list: (lang === 'ko' ? ['가격표에 연간 요금 넣기', '환불 버튼 고치기', '첫 화면 문구 다듬기', '소개 영상 줄이기'] : ['Add yearly prices to the table', 'Fix the refund button', 'Tidy the words on the first screen', 'Shorten the intro video']).map((text, i) => ({ id: 'a' + i, text, done: i === 1 })) }),
  rocket: (lang) => ({ name: lang === 'ko' ? '프레임킷 1.0' : 'Framekit 1.0', date: '2027-01-12' }),
  timer: () => ({ start: AT - 460, long: 1500 }),
  jump: () => ({ best: [23] }),
}
