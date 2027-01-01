// What a page of dots draws from: the facts counted from the sample report and
// the rows the app reads only for pages that ask. Everything here is plain
// data, so it runs without a window.
import { test } from 'node:test'
import { strict as assert } from 'node:assert'
import { spawnSync } from 'node:child_process'
import { build } from 'esbuild'

const contents = `export { S } from './ui/src/kit.ts'
export { inLang } from './ui/src/i18n.ts'
export * from './ui/src/board/facts.ts'
export * from './ui/src/board/asked.ts'
export { inventedPayload } from './ui/src/board/invented.ts'
export { tellTeam, forTeam } from './ui/src/board/share.ts'
export { factsOf } from './ui/src/board/tiles.ts'`
const packed = await build({ stdin: { contents, resolveDir: process.cwd() }, bundle: true, write: false, format: 'cjs', platform: 'node', loader: { '.css': 'empty' }, logLevel: 'silent' })
// The screens are loaded along with it and look for a window. Nothing here
// draws, so anything they ask of one is answered with nothing.
const none = new Proxy(function () {}, { get: (_, key) => (key === Symbol.toPrimitive ? () => '' : none), apply: () => none, construct: () => none })
const names = ['document', 'window', 'ResizeObserver', 'IntersectionObserver', 'MutationObserver', 'matchMedia', 'addEventListener', 'setInterval']
const box = { exports: {} }
new Function('module', 'exports', ...names, packed.outputFiles[0].text)(box, box.exports, ...names.map(() => none))
const { S, inLang, payload, toKeep, again, blankPayload, longPayload, inventedPayload, tellTeam, forTeam, factsOf, modelName, usd, tokensText } = box.exports

const bridge = `target/debug/examples/bridge${process.platform === 'win32' ? '.exe' : ''}`
const out = spawnSync(bridge, [], { input: '{"op":"load"}\n', encoding: 'utf8', maxBuffer: 1 << 26 }).stdout
const sample = JSON.stringify(JSON.parse(out.split('\n')[0]).value)
/** The sample report, changed for one test. */
function given(change = () => {}) {
  S.R = JSON.parse(sample)
  change(S.R, S.R.live.facts)
  return S.R
}
const DAY = 86400
const NEW = ['at', 'heat', 'race', 'streak', 'money', 'lines', 'deploys', 'stars']
const fresh = (p) => Object.fromEntries(NEW.map((k) => [k, p[k]]))
const sum = (list) => list.reduce((a, b) => a + b, 0)

test('money adds up and says what has no price', () => {
  given()
  const { money } = payload('all', 'en', 'full')
  assert.equal(money.state, 'ok')
  assert.equal(money.today, 28.55)
  assert.equal(money.todayText, '$28.55')
  assert.equal(money.hourText, '$3.12')
  assert.deepEqual(money.projects.map((p) => [p.name, p.text]), [['framekit', '$21.75'], ['notes-app', '$6.80']])
  assert.deepEqual(money.models.map((m) => m.name), ['Opus 5.6', 'GPT-6.3 Astra', 'Haiku 5.5'])
  assert.deepEqual(money.unpriced, ['a-new-model'])
  assert.match(money.prices, /^\d{4}-\d\d-\d\d$/)
  assert.equal(payload('2', 'en').money.today, 6.8)
  // Just after midnight the last hour is yesterday's work.
  given((_, f) => (f.money.rows = [{ project: 1, model: 'claude-opus-5-6', usd: 0, hour: 2, unpriced: 0 }]))
  assert.deepEqual(['state', 'today', 'hour'].map((k) => payload('all', 'en').money[k]), ['ok', 0, 2])
  assert.deepEqual(payload('all', 'en').money.projects, [])
})
test('a phone, a team or one project gets only the rows it may see', () => {
  given((r, f) => {
    for (const p of r.projects) p.sync = p.id === 2
    f.deploys.rows.push({ project: 1, name: 'framekit', what: 'deploy', reach: 'signin', state: 'run', at: 0 })
    // One that was taken off the list after its rows were read.
    for (const k of ['money', 'lines', 'deploys', 'stars']) f[k].rows.push({ ...f[k].rows[0], project: 999 })
  })
  for (const to of ['phone', 'away']) {
    const p = toKeep('synced', 'en', to, false)
    assert(!JSON.stringify(fresh(p)).includes('framekit'), to)
    assert.equal(p.money.today, 6.8)
    assert.deepEqual(p.deploys.rows.map((r) => r.project), ['notes-app'])
    assert.deepEqual(p.deploys.missing, [])
    assert.equal(p.stars.state, 'none')
    assert.equal(p.lines.commits, 6)
    assert(p.now.every((n) => n.project === 'notes-app'))
  }
  assert.equal(payload('all', 'en').money.today, 28.55)
  const alone = payload('1', 'en')
  assert.deepEqual([alone.money.today, alone.lines.commits, alone.deploys.missing], [21.75, 16, ['vercel']])
  given((r) => r.projects.forEach((p) => (p.sync = false)))
  const nobody = fresh(payload('synced', 'en'))
  assert.deepEqual(['money', 'lines', 'deploys', 'stars'].map((k) => nobody[k].state), ['none', 'none', 'none', 'none'])
  assert.deepEqual([nobody.race, nobody.streak, sum(nobody.heat.flat())], [[], { days: 0, today: false }, 0])
})
test('a board I change for a team keeps what this version does not know', async () => {
  // A teammate with a newer app put it there. The service gets the whole list,
  // so one that is left out is gone for everybody.
  const tile = (plugin) => ({ plugin, span: 1, scope: 'all', fresh: 'open' })
  given((r) => (r.board.places['t-crew'] = [tile('tnow'), tile('from-next-year'), tile('cost')]))
  const before = S.social
  S.social = { ...before, teams: { list: [{ id: 'crew', edit: 'all', members: [{ id: 'me', me: true }], board: { rev: 4, tiles: [] } }] } }
  const sent = []
  await tellTeam(async (what, body) => (sent.push([what, JSON.parse(body)]), null), 't-crew')
  S.social = before
  assert.deepEqual(sent, [['team', { do: 'board', team: 'crew', rev: 4, tiles: [tile('tnow'), tile('from-next-year'), tile('cost')] }]])
})
test('no name of a file goes to a team', () => {
  given((r) => {
    for (const p of r.projects) p.loops = [{ file: 'secret-plan.ts', rounds: 5, edits: 9, at: r.now, session: 'x' }]
  })
  const page = payload('all', 'en', 'away')
  const lists = [page, factsOf('loop', 'all', 'crew'), factsOf('overlap', 'all', 'crew')]
  assert(JSON.stringify(lists.slice(0, 2)).includes('secret-plan.ts'))
  for (const facts of lists) assert(!/"file"/.test(JSON.stringify(forTeam(facts, 'crew'))))
  // My own phone may name them, and nothing else is taken from a team.
  assert.equal(forTeam(page, ''), page)
  assert.deepEqual({ ...forTeam(page, 'crew'), repeats: page.repeats }, page)
})
test('hours fall on their own day, today last', () => {
  given((r) => {
    for (const p of r.projects) p.heat = Array(168).fill(0)
    const weekday = (new Date((r.now + r.offset * 60) * 1000).getUTCDay() + 6) % 7
    r.projects[0].heat[weekday * 24 + 9] = 1800
    r.projects[1].heat[weekday * 24 + 9] = 600
    // The weekday after today's is the oldest of the seven.
    r.projects[1].heat[((weekday + 1) % 7) * 24 + 23] = 3600
  })
  const { heat, days } = payload('all', 'en')
  assert.deepEqual([heat.length, ...new Set(heat.map((d) => d.length))], [7, 24])
  assert.equal(heat[6][9], 40)
  assert.equal(heat[0][23], 60)
  assert.equal(sum(heat.flat()), 100)
  assert(days[6].today)
})
test('models race with this week’s time of sessions a person started', () => {
  given((r) => {
    const s = (model, week, auto = false) => ({ ...r.projects[0].sessions[0], model, week, auto })
    for (const p of r.projects) p.sessions = []
    r.projects[0].sessions = [s('claude-opus-5-6', 600), s('claude-haiku-5-5', 60), s('gpt-6.3-astra', 9000, true), s('', 500), s('claude-opus-5', 0)]
    r.projects[1].sessions = [s('claude-opus-5-6-20260101[1m]', 1200), s('gpt-6.3-astra', 1860)]
  })
  assert.deepEqual(
    payload('all', 'en').race.map((m) => [m.model, m.name, m.minutes, m.text, m.sessions]),
    [['gpt-6.3-astra', 'GPT-6.3 Astra', 31, '31 min', 1], ['claude-opus-5-6', 'Opus 5.6', 30, '30 min', 2], ['claude-haiku-5-5', 'Haiku 5.5', 1, '1 min', 1]],
  )
  assert.equal(payload('1', 'en').race.length, 2)
})
test('days in a row count to today, or to yesterday before today’s first work', () => {
  const run = (days, scope = 'all', week = []) => {
    given((r) => {
      for (const p of r.projects) p.days = p.id === 1 && week.length ? week : Array(7).fill(0)
      const today = Math.floor((r.now + r.offset * 60) / DAY)
      r.past = days.map(([ago, project]) => ({ day: today - ago, rows: [{ project, name: 'x', seconds: 60, sessions: 1, fails: 0, work: [] }] })).reverse()
    })
    const { days: n, today } = payload(scope, 'en').streak
    return [n, today]
  }
  assert.deepEqual(run([[0, 1], [1, 2], [2, 1], [4, 1]]), [3, true])
  assert.deepEqual(run([[1, 1], [2, 1], [3, 1]]), [3, false])
  assert.deepEqual(run([[2, 1], [3, 1]]), [0, false])
  assert.deepEqual(run([[0, 1], [1, 2], [2, 1]], '1'), [1, true])
  assert.deepEqual(run([]), [0, false])
  // On a day with many projects the smallest are not in the older days.
  assert.deepEqual(run([[0, 2], [1, 2], [7, 1], [8, 1]], '1', [9, 9, 9, 9, 9, 9, 0]), [8, false])
  assert.deepEqual(run([[0, 2], [1, 2], [2, 2]], '2', [9, 9, 9, 9, 9, 9, 9]), [3, true])
})
test('every state is told apart', () => {
  const states = (change) => {
    given((_, f) => change(f))
    const p = payload('all', 'en')
    return [p.money.state, p.lines.state, p.deploys.state, p.stars.state]
  }
  const all = (state) => (f) => ['money', 'lines', 'deploys', 'stars'].forEach((k) => (f[k] = { ...f[k], state, rows: [] }))
  assert.deepEqual(states(all('off')), ['off', 'off', 'off', 'off'])
  assert.deepEqual(states(all('reading')), ['reading', 'reading', 'reading', 'reading'])
  assert.deepEqual(states(all('ok')), ['none', 'none', 'none', 'none'])
  const reached = (...reach) => (f) => {
    f.deploys.rows = reach.map((r, i) => ({ project: 1, name: 'x', what: i % 2 ? 'deploy' : 'check', reach: r, state: 'ok', at: 5 }))
    f.stars.rows = reach.map((r) => ({ project: 1, repo: 'x', reach: r, stars: 3, since: '2026-01-02' }))
  }
  assert.deepEqual(states(reached('signin', 'offline')).slice(2), ['signin', 'signin'])
  assert.deepEqual(payload('all', 'en').deploys.missing, ['github'])
  // Nothing is all green while one of the two did not answer.
  given((_, f) => reached('ok', 'offline')(f))
  assert.deepEqual([payload('all', 'en').deploys.state, payload('all', 'en').deploys.missing], ['ok', ['vercel']])
  assert.deepEqual(states(reached('offline', 'none')).slice(2), ['offline', 'offline'])
  assert.deepEqual(states(reached('none')).slice(2), ['none', 'none'])
  // One service that answers is worth showing next to one that does not.
  assert.deepEqual(states(reached('ok', 'signin')).slice(2), ['ok', 'ok'])
  assert.deepEqual([payload('all', 'en').deploys.rows.length, payload('all', 'en').deploys.missing], [1, ['vercel']])
})
test('what failed comes first and a card gets few rows', () => {
  given((_, f) => {
    f.deploys.rows = Array.from({ length: 30 }, (_, i) => ({ project: 1, name: 'n' + i, what: 'check', reach: 'ok', state: i === 3 ? 'bad' : i === 9 ? 'run' : 'ok', at: 1000 + i }))
  })
  const { rows } = payload('all', 'en').deploys
  assert.equal(rows.length, 9)
  assert.deepEqual(rows.slice(0, 3).map((r) => [r.name, r.text]), [['n3', 'Checks failed'], ['n9', 'Checks are running'], ['n29', 'Checks passed']])
})
test('open sessions say since when and how much they carry', () => {
  const r = given()
  const { now, limits } = payload('all', 'en', 'full')
  assert.deepEqual(now.map((n) => n.tokensText), ['286k tokens', '153k tokens', '41k tokens'])
  assert.deepEqual(now.map((n) => n.tokens), [286_000, 153_000, 41_000])
  assert(now.every((n) => n.since > r.now - 7200 && n.since < r.now))
  assert.deepEqual(limits.map((l) => [l.window, l.resets > r.now]), [[5, true], [168, true]])
  given((_, f) => (f.tokens = {}))
  assert.deepEqual(payload('all', 'en').now.map((n) => [n.tokens, n.tokensText])[0], [0, ''])
})
test('words are plain in both languages', () => {
  assert.deepEqual([0, 0.001, 0.004999, 0.005, 3.1, 99.994, 1234.5, 98765].map(usd), ['$0.00', '<$0.01', '<$0.01', '$0.01', '$3.10', '$99.99', '$1,235', '$98,765'])
  const said = (l) => [0, 900, 1520, 152_400, 999_700, 1_200_000].map((n) => inLang(l, () => tokensText(n)))
  assert.deepEqual(said('en'), ['', '900 tokens', '1.5k tokens', '152k tokens', '1M tokens', '1.2M tokens'])
  assert.deepEqual(said('ko'), ['', '토큰 900', '토큰 1,520', '토큰 15만', '토큰 100만', '토큰 120만'])
  const known = { 'claude-opus-5-6': 'Opus 5.6', 'claude-sonnet-5-6[1m]': 'Sonnet 5.6', 'claude-haiku-4-5-20251001': 'Haiku 4.5', 'claude-3-5-sonnet-20241022': 'Sonnet 3.5', 'claude-opus-5': 'Opus 5', 'claude-fable-5-2': 'Fable 5.2', 'opus-5': 'Opus 5', 'gpt-6.3-astra': 'GPT-6.3 Astra', 'gpt-5.1-codex-max': 'GPT-5.1 Codex Max', 'o4-mini': 'o4-mini', 'my-own-model': 'my-own-model' }
  assert.deepEqual(Object.keys(known).map(modelName), Object.values(known))
  assert(modelName('x'.repeat(300)).length <= 40)
  given()
  const ko = payload('all', 'ko')
  assert.deepEqual([ko.lines.addedText, ko.deploys.rows[0].text], ['2,244줄', '검사 실패'])
})
test('a reading kept before these facts were known says they were not read', () => {
  given()
  const old = JSON.parse(JSON.stringify(toKeep('all', 'en', 'full', false)))
  for (const k of NEW) delete old[k]
  for (const n of old.now) for (const k of ['since', 'tokens', 'tokensText']) delete n[k]
  for (const l of old.limits) for (const k of ['resets', 'window']) delete l[k]
  for (const to of ['card', 'full', 'phone', 'away']) {
    const p = again(old, 'all', 'en', to, false)
    assert.deepEqual(['money', 'lines', 'deploys', 'stars'].map((k) => p[k].state), ['off', 'off', 'off', 'off'], to)
    assert.equal(p.at, 0)
    assert.equal(p.heat.length, 7)
    assert.deepEqual(p.lines.days.map((d) => d.date), p.days.map((d) => d.date))
    assert.deepEqual([p.now[0].since, p.now[0].tokensText, p.limits[0].resets], [0, '', 0])
    assert.equal(p.now.length, old.now.length)
  }
  // From before the open sessions were told at all.
  delete old.now
  assert.deepEqual(again(old, 'all', 'en', 'card', false).now, [])
  // One of today is handed on as it is.
  const kept = JSON.parse(JSON.stringify(toKeep('all', 'en', 'full', false)))
  assert.deepEqual(fresh(again(kept, 'all', 'en', 'full', false)), fresh(kept))
})
test('a kept reading stays small', () => {
  given((r, f) => {
    const p = r.projects[0]
    r.projects = Array.from({ length: 200 }, (_, i) => ({ ...p, id: i + 1, name: 'a project with quite a long name ' + i, events: p.events.slice(0, 2), sessions: p.sessions.slice(0, 1).map((s) => ({ ...s, model: 'claude-opus-with-a-long-name-' + i, week: 60 + i })) }))
    const rows = (make) => r.projects.map((x) => make(x.id))
    f.money.rows = rows((project) => ({ project, model: 'claude-opus-with-a-long-name-' + project, usd: project, hour: 1, unpriced: 1 }))
    f.deploys.rows = rows((project) => ({ project, name: 'a-website-with-quite-a-long-name-' + project, what: 'deploy', reach: 'ok', state: 'ok', at: project }))
    f.stars.rows = rows((project) => ({ project, repo: 'a-repository-with-quite-a-long-name-' + project, reach: 'ok', stars: project, since: '2026-01-02' }))
  })
  const kept = toKeep('all', 'en', 'full', false)
  assert(new TextEncoder().encode(JSON.stringify(kept)).length <= 120 * 1024)
  assert(kept.stars.rows.length > 9 && kept.money.models.length > 9)
  // What a list leaves out is still in the sum.
  assert.equal(kept.money.today, 20100)
  const card = again(kept, 'all', 'en', 'card', false)
  assert.deepEqual([card.race, card.money.projects, card.money.models, card.deploys.rows, card.stars.rows].map((l) => l.length), [9, 9, 9, 9, 9])
})
test('made-up, empty and overlong readings have the same shape', () => {
  given()
  // Every field of a real one, down into the first row of a list.
  const shape = (v) => (Array.isArray(v) ? (v.length ? [shape(v[0])] : []) : v && typeof v === 'object' ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, shape(v[k])])) : typeof v)
  const same = (a, b, at = '') => {
    if (Array.isArray(a) && Array.isArray(b)) return a.length && b.length ? same(a[0], b[0], at + '[]') : undefined
    if (a && b && typeof a === 'object' && typeof b === 'object') {
      assert.deepEqual(Object.keys(a), Object.keys(b), at)
      return Object.keys(a).forEach((k) => same(a[k], b[k], at + '.' + k))
    }
    assert.equal(a, b, at)
  }
  const real = payload('all', 'en', 'full')
  for (const to of ['card', 'full', 'phone', 'away'])
    for (const [name, p] of [['invented', inventedPayload('en', to)], ['long', longPayload('en', to)], ['blank', blankPayload('en')]]) {
      same(shape(fresh(real)), shape(fresh(p)), name)
      same(shape(real.now), shape(p.now), name + '.now')
      same(shape(real.limits), shape(p.limits), name + '.limits')
      assert(p.heat.length === 7 && p.heat.every((d) => d.length === 24 && d.every((m) => m >= 0 && m <= 60)), name)
      assert(!/NaN|undefined/.test(JSON.stringify(p)), name)
    }
  // A page is told apart from one that has nothing to say.
  const week = inventedPayload('en', 'full')
  assert.equal(sum(week.money.projects.map((p) => p.usd)).toFixed(2), week.money.today.toFixed(2))
  assert.equal(sum(week.money.models.map((p) => p.usd)).toFixed(2), week.money.today.toFixed(2))
  assert.equal(sum(week.race.map((m) => m.minutes)), week.totalMinutes)
  assert.equal(sum(week.lines.days.map((d) => d.added)), week.lines.added)
  assert.equal(blankPayload('en').money.state, 'none')
})
