// Draws the fifteen widgets of dots without a page or a terminal: the engine,
// then the widget's own part, as both of them load it. Whatever size, time or
// records they get, nothing may throw, run out of the picture or be unreadable.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { AT, ENGINE, IDS, KEPT, blank, broken, code, facts, load, long, older, page, standing } from '../fixtures/dots.mjs'

const wideLetter = (c) => c.codePointAt(0) >= 0x1100 && c !== '…' && c !== '’' && c !== '·'
/** Columns in a terminal. */
const cells = (text) => [...text].reduce((n, c) => n + (wideLetter(c) ? 2 : 1), 0)
/** About as wide as the letters are on a page, in dots. */
const letters = (text, o) => [...text].reduce((n, c) => n + (wideLetter(c) ? 0.9 : c === ' ' ? 0.28 : /[A-Z0-9%$+MWmw]/.test(c) ? 0.68 : /[ilI.,:|'’·]/.test(c) ? 0.3 : 0.57), 0) * (o?.head ? 5 : 3.55) * (o?.bold ? 1.04 : 1)
const TERMINAL = { name: 'terminal', ruler: cells, opts: {}, sizes: [[24, 16], [24, 24], [31, 24], [40, 24], [60, 30], [62, 46], [80, 48], [120, 60], [160, 90], [400, 200]] }
const CARD = { name: 'card', ruler: letters, opts: { line: 5, top: 7, pad: 5, edge: 3.5 }, sizes: [[24, 24], [40, 24], [60, 30], [62, 46], [80, 48], [91, 48], [186, 48], [120, 60], [160, 90], [400, 200]] }
const FULL = { name: 'full', ruler: letters, opts: { line: 5, top: 7, pad: 5, edge: 6 }, sizes: [[87, 105], [167, 112], [400, 200]] }
const PHONE = { name: 'phone', ruler: letters, opts: { line: 5, top: 7, pad: 5, edge: 6, phone: true }, sizes: [[64, 100], [72, 128], [78, 140], [78, 60]] }
const PLACES = [TERMINAL, CARD, FULL, PHONE]
const LANGS = ['en', 'ko']
const RECORDS = {
  'every field': facts,
  'an older app': older,
  nothing: () => ({}),
  blank,
  one: (lang) => long(lang, 1),
  'two hundred': long,
  broken,
  ...Object.fromEntries(['reading', 'none', 'off', 'signin', 'offline'].map((s) => [s, (lang) => standing(lang, s)])),
}
/** What each of them keeps, in every state it can be in. */
const HELD = {
  todo: (lang) => {
    const text = lang === 'ko' ? '결제 화면에서 환불 버튼이 눌리지 않는 이유를 다시 확인하고 고치기' : 'Check again why the refund button on the checkout screen does not respond'
    const list = (n, done) => ({ list: Array.from({ length: n }, (_, i) => ({ id: `x${i}`, text: `${i} ${text}`, done: done(i) })) })
    return [{}, KEPT.todo(lang), list(1, () => false), list(50, (i) => i % 3 === 0), list(50, () => true), { list: [null, 4, { id: 'a' }, { text: 'no id' }, { id: 'b', text: 'fine' }] }, { list: 'x' }]
  },
  rocket: (lang) => [{}, KEPT.rocket(lang), { date: '2026-12-31' }, { name: 'V1', date: '2026-12-31' }, { name: 'V1', date: '2027-01-01' }, { date: '2025-02-03' }, { date: '2027-02-31' }, { name: '가격 비교 서비스 관리자 화면 다시 만들기 두 번째 판', date: '2199-12-31' }, { name: 3, date: {} }],
  timer: () => [{}, KEPT.timer(), { start: AT, long: 1500 }, { start: AT - 1490, long: 1500 }, { start: AT - 1600, long: 1500 }, { start: AT - 9000, long: 1500 }, { start: AT + 500, long: 1500 }, { start: 'x', long: -4 }],
  jump: () => [{}, KEPT.jump(), { best: [15, 1234567] }, { best: 40 }, { best: [NaN, 'x', null] }],
}
const light = (n) => {
  const [r, g, b] = [n >> 16, (n >> 8) & 255, n & 255].map((x) => ((x /= 255) <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
const lights = new Map()
const lit = (n) => lights.get(n) ?? (lights.set(n, light(n)), lights.get(n))
const apart = (a, b) => (Math.max(lit(a), lit(b)) + 0.05) / (Math.min(lit(a), lit(b)) + 0.05)

/** Everything that is wrong with one picture. */
function wrong(D, p, place) {
  const all = []
  const size = (o) => (place === TERMINAL ? 2 : o.head ? 5 : 3.55)
  const boxes = p.words.map((o) => {
    const w = place.ruler(o.text, o)
    const x = o.end ? o.x - w : o.x
    const y = place === TERMINAL ? Math.round(o.y / 2) * 2 : o.y + ((o.head ? p.top : p.line) - size(o)) / 2
    return { o, x, y, w, h: size(o) }
  })
  for (const { o, x, y, w, h } of boxes) {
    if (/undefined|NaN|null|Infinity|\[object/.test(o.text)) all.push(`says "${o.text}"`)
    if (x < -0.01 || y < -0.01 || x + w > p.w + 0.3 || y + h > p.h + 0.3) all.push(`"${o.text}" is outside at ${x.toFixed(1)},${y.toFixed(1)}`)
    // Most of what is under a word has to be a ground it can be read on.
    const ink = parseInt(o.c.slice(1), 16)
    let [good, count] = [0, 0]
    for (let j = Math.max(0, Math.floor(y)); j < Math.min(p.h, y + h); j++)
      for (let i = Math.max(0, Math.floor(x)); i < Math.min(p.w, x + w); i++) {
        count++
        if (apart(ink, p.dots[j * p.w + i]) >= 4.4) good++
      }
    if (count && good / count < 0.8) all.push(`"${o.text}" can be read on ${Math.round((good / count) * 100)}% of its ground`)
  }
  for (const [i, a] of boxes.entries())
    for (const b of boxes.slice(i + 1)) if (a.x < b.x + b.w - 0.05 && b.x < a.x + a.w - 0.05 && a.y < b.y + b.h - 0.05 && b.y < a.y + a.h - 0.05) all.push(`"${a.o.text}" lies on "${b.o.text}"`)
  // A sentence is only cut when even the shortest does not fit.
  const top = p.words.find((o) => o.head)
  const says = D.low(p.t).say
  if (!top) all.push('has no sentence')
  else if (!says.includes(top.text) && says.some((s) => place.ruler(s, { head: true, bold: true }) <= p.w - 2 * p.pad)) all.push(`cuts "${top.text}"`)
  for (const a of p.taps) if (!(a.x >= 0 && a.y >= 0 && a.x + a.w <= p.w && a.y + a.h <= p.h + 0.3 && a.w > 0 && a.h > 0 && a.id)) all.push(`a place to press is outside: ${JSON.stringify(a)}`)
  if (place === PHONE) for (const a of p.taps) if (a.h * 5 < 44) all.push(`${a.id} is too low for a finger`)
  if (new Set(p.taps.map((a) => a.id)).size < p.taps.length) all.push('two places to press have one name')
  return all
}

test('every page is one the app and the terminal can load', () => {
  for (const id of IDS) {
    const html = page(id)
    assert.match(html, /^<!doctype html>\n<html><head><meta charset="utf-8"><title>[^<]+<\/title><\/head><body>\n<script>\/\*DOTS_JS\*\/<\/script>\n<script data-dots>\n/, id)
    assert.equal(html.match(/<script/g).length, 2, id)
    const D = load(id)
    for (const [lang, i] of [['en', 0], ['ko', 1]]) {
      D.feed({ lang }, {})
      for (const word of [D.name(), D.ask()]) assert.equal(/[가-힣]/.test(word), i === 1, `${id}: ${word}`)
      assert.equal(!!D.press(), D.pressable(), id)
      assert.equal(/[가-힣]/.test(D.press()), i === 1 && D.pressable(), id)
    }
    // Only a game may ask for more pictures a second.
    assert.equal(D.plays(), id === 'jump', id)
  }
})
// The example in the rules has to hold to them as well: others are made like it.
for (const id of [...IDS, 'water'])
  test(`${id} is drawn whatever it gets`, () => {
    const D = load(id)
    const found = new Map()
    const note = (what, where) => found.has(what) || found.set(what, where)
    for (const place of PLACES)
      for (const lang of LANGS)
        for (const [name, make] of Object.entries(RECORDS))
          for (const [k, kept] of (HELD[id]?.(lang) ?? [{}]).entries()) {
            // What is kept does not hang on the records.
            if (k && HELD[id] && !['every field', 'nothing'].includes(name)) continue
            // The example is kept short and trusts what the app hands over.
            if (id === 'water' && name === 'broken') continue
            const payload = make(lang)
            const before = JSON.stringify(payload)
            D.ruler(place.ruler)
            D.feed(payload, structuredClone(kept))
            for (const [w, h] of place.sizes)
              for (const [t, later, still] of w * h > 20000 ? [[3, 0, false]] : [[0, 0, true], [3, 40, false], [7.35, 4000, false], [1234.56, 90000, false]]) {
                D.clock(AT + later)
                const where = `${place.name} ${w}x${h} ${lang} ${name} ${k} t${t}`
                try {
                  const p = D.paint(w, h, { ...place.opts, t, still })
                  for (const what of wrong(D, p, place)) note(what, where)
                  const low = D.low(t)
                  assert.ok(low.say.length && low.say.every(Boolean), 'no sentence')
                  for (const s of [...low.say, ...low.rows.flatMap((r) => [r.a, r.b])]) if (/undefined|NaN|null|Infinity|\[object/.test(s)) note(`says "${s}"`, where)
                } catch (e) {
                  note(String(e.stack).split('\n').slice(0, 3).join(' '), where)
                }
              }
            const { clock, ...after } = payload
            assert.equal(JSON.stringify(after), JSON.stringify(JSON.parse(before)), `${id} changed the records`)
          }
    assert.equal(found.size, 0, [...found].slice(0, 12).map(([what, where]) => `${where}: ${what}`).join('\n') + `\n${found.size} in all`)
  })

test('the days of the timetable stand on even rows in a terminal', () => {
  const D = load('clock')
  D.ruler(cells)
  D.feed(facts(), {})
  D.clock(AT)
  for (const w of [24, 39, 60, 80, 160])
    for (let h = 16; h <= 90; h += 2) {
      const days = D.paint(w, h, { t: 3, still: true }).words.filter((x) => /^(Sun|Mon|Tue|Wed|Thu|Fri|Sat)$/.test(x.text)).map((x) => x.y)
      const steps = new Set(days.slice(1).map((y, i) => y - days[i]))
      assert.ok(days.length >= 4 && steps.size === 1 && [...steps][0] % 2 === 0, `${w}x${h}: ${days}`)
    }
})
// A phone shows what the computer sent last, for as long as that one is off.
test('records of another hour say so on a phone, and are not called today’s', () => {
  const read = ['turn', 'cost', 'tank', 'city', 'clock', 'memory', 'deploy', 'race', 'star', 'lines', 'campfire']
  for (const id of read)
    for (const [lang, told, since] of [['en', 'read 9h ago', /today|last hour/i], ['ko', '9시간 전 기록', /오늘|지난 한 시간/]])
      for (const [w, h] of PHONE.sizes.slice(0, 3)) {
        const D = load(id)
        D.ruler(letters)
        D.feed(facts(lang), {})
        const words = (later) => (D.clock(AT + later), D.paint(w, h, { ...PHONE.opts, t: 3 }).words.map((o) => o.text))
        const where = `${id} ${lang} ${w}x${h}`
        assert.ok(!words(600).some((s) => s === told || /전 기록|^read /.test(s)), where)
        const old = words(9 * 3600)
        assert.ok(old.includes(told), `${where}: ${old}`)
        assert.ok(!old.some((s) => since.test(s)), `${where}: ${old}`)
      }
})
test('a page asks a phone for nothing that iOS 15.1 does not have', () => {
  const helper = readFileSync(new URL('../../src-tauri/src/maker/helper.js', import.meta.url), 'utf8')
  for (const [name, text] of [['page.js', readFileSync(ENGINE + 'page.js', 'utf8')], ['helper.js', helper], ...IDS.map((id) => [id, page(id)])]) assert.doesNotMatch(text, /\.(?:at|findLast|findLastIndex|toSorted|toReversed)\(|\b(?:structuredClone|hasOwn|groupBy)\b|:has\(|\d[dsl]vh\b|@container|\(\?<[=!]/, name)
})

// ---- what can be pressed and typed ----------------------------------------------
/** A widget with the week's records, as a terminal of 80 by 48 dots or a page. */
const open = (id, kept = {}, lang = 'en', place = FULL) => {
  const D = load(id)
  D.ruler(place.ruler)
  D.feed(facts(lang), structuredClone(kept))
  D.clock(AT)
  const draw = (t = 3, [w, h] = [167, 112]) => D.paint(w, h, { ...place.opts, t, still: false })
  return Object.assign(D, { draw, taps: (size) => [...draw(3, size).taps] })
}
/** As it comes back from the file it is saved in. */
const saved = (D) => JSON.parse(JSON.stringify(D.kept()))
const plain = (x) => JSON.parse(JSON.stringify(x))

test('a session that is pressed is opened, and one that is not there is not', () => {
  const D = open('turn')
  const taps = D.taps()
  assert.deepEqual(taps.map((a) => a.id), facts().now.map((s) => s.open))
  assert.match(taps[0].name, /^northlight Needs your OK/)
  for (const a of taps) assert.deepEqual(plain(D.tap(a.id, 3)), { open: a.id })
  for (const id of ['', 'x', undefined, '__proto__']) assert.deepEqual(plain(D.tap(id, 3)), {})
  // The phone gets no ids, so there is nothing to press.
  const away = facts()
  for (const s of away.now) s.open = ''
  D.feed(away, {})
  assert.deepEqual(D.taps(), [])
})

test('yesterday’s tokens are not today’s, and every sum says it is a guess', () => {
  const D = load('cost')
  for (const [lang, guess, today] of [['en', /list price|^About \$/, /today/i], ['ko', /정가|^약 \$/, /오늘/]]) {
    D.feed(facts(lang), {})
    const beside = () => D.paint(160, 90, { ...CARD.opts, t: 3 }).words.some((o) => o.text.includes('$6.40'))
    D.clock(AT + 60)
    assert(beside())
    D.clock(AT + 3600)
    // The last hour of this reading is over by now.
    assert(!beside())
    const low = D.low(0)
    assert(low.say.every((s) => s.includes('$48.27') && guess.test(s)), low.say.join())
    // The same reading on a phone the next morning, and a few minutes old
    // when the day has just begun.
    const night = new Date(AT * 1000).setHours(24, 1, 0, 0) / 1000
    for (const [at, now] of [[AT, AT + 17 * 3600], [night - 300, night]]) {
      D.feed({ ...facts(lang), at }, {})
      D.clock(now)
      const { say } = D.low(0)
      assert(say.every((s) => s.includes('$48.27') && guess.test(s) && !today.test(s)), say.join())
      assert(!beside())
    }
  }
})
test('the to-do list takes, ticks and clears', () => {
  const D = open('todo')
  assert.deepEqual(D.taps(), [])
  assert.equal(D.form()[0].id, 'add')
  const first = D.put('add', '  Fix   the refund\n button ')
  assert.equal(first.kept.list[0].text, 'Fix the refund button')
  assert.deepEqual(plain(D.put('add', '   ')), {})
  assert.deepEqual(plain(D.put('other', 'x')), {})
  // The clock stands still here, so only chance tells them apart.
  for (let i = 0; i < 60; i++) D.put('add', i % 2 ? 'same text' : '가'.repeat(200))
  let { list } = saved(D)
  assert.equal(list.length, 50)
  assert.equal(new Set(list.map((x) => x.id)).size, 50)
  assert.ok(list.every((x) => typeof x.id === 'string' && x.id && [...x.text].length <= 80 && x.done === false))
  assert.match(D.form()[0].label, /50 is the most/)
  // One is ticked off, and back again.
  const [{ id }] = D.taps()
  const mine = () => saved(D).list.find((x) => x.id === id)
  D.tap(id, 3)
  assert.equal(mine().done, true)
  D.tap(id, 3)
  assert.equal(mine().done, false)
  // Every one can be reached, page after page.
  const seen = new Set()
  for (let i = 0; i < 20; i++) {
    for (const a of D.taps()) seen.add(a.id)
    assert.deepEqual(plain(D.tap('more', 3)), {}, 'turning the page keeps nothing')
  }
  for (const x of list) assert.ok(seen.has(x.id), x.id)
  // Clearing takes what is done and leaves the rest as it was.
  for (const x of list.slice(0, 48)) D.tap(x.id, 3)
  D.tap('clear', 3)
  ;({ list } = saved(D))
  assert.equal(list.length, 2)
  assert.ok(list.every((x) => !x.done))
  D.put('add', 'there is room again')
  assert.equal(saved(D).list.length, 3)
})

test('what the phone added to the list is there, and what this one kept goes on', () => {
  const [here, there] = [open('todo', KEPT.todo('en')), open('todo', KEPT.todo('en'))]
  here.put('add', 'written here')
  there.put('add', 'written on the phone')
  const all = new Map([...saved(here).list, ...saved(there).list].map((x) => [x.id, x]))
  here.feed(facts(), { list: [...all.values()] })
  assert.equal(saved(here).list.length, KEPT.todo('en').list.length + 2)
  // Unknown things in an item stay, for a newer version that knows them.
  here.feed(facts(), { list: [{ id: 'a', text: 'one', done: false, note: 'later' }], more: 1 })
  here.tap('a', 3)
  assert.deepEqual(saved(here), { list: [{ id: 'a', text: 'one', done: true, note: 'later' }], more: 1 })
})

test('the rocket takes a day however it is typed, and only a real one', () => {
  const D = open('rocket')
  assert.deepEqual([...D.form()].map((f) => [f.id, f.kind]), [['name', 'text'], ['date', 'date']])
  assert.match(D.low(0).say[0], /Pick the day/)
  const typed = { '2027-01-31': '2027-01-31', '2027.1.31': '2027-01-31', '2027. 1. 31.': '2027-01-31', 20270131: '2027-01-31', '1/31': '2027-01-31', '12-31': '2026-12-31', '12/30': '2027-12-30' }
  for (const [text, day] of Object.entries(typed)) {
    D.put('date', '')
    assert.equal(D.kept().date, '', 'an empty field takes the day away')
    D.put('date', text)
    assert.equal(D.kept().date, day, text)
  }
  for (const text of ['2027-02-31', 'tomorrow', '13/45', '1', '99999999', '1999-01-01']) {
    D.put('date', '2027-01-12')
    D.put('date', text)
    assert.equal(D.kept().date, '2027-01-12', text)
  }
  D.put('name', 'Framekit 1.0')
  assert.equal(D.low(0).say[0], '12 days until Framekit 1.0')
  D.put('date', '2027-01-01')
  assert.equal(D.low(0).say[0], '1 day until Framekit 1.0')
  D.put('date', '2026-12-31')
  assert.equal(D.low(0).say[0], 'Today is the day: Framekit 1.0')
  // Midnight, and not a day later, makes it yesterday.
  D.clock(new Date(2026, 11, 31, 23, 59, 59) / 1000)
  assert.equal(D.low(0).rows[0].b, 'D-DAY')
  D.clock(new Date(2027, 0, 1, 0, 0, 1) / 1000)
  assert.equal(D.low(0).rows[0].b, 'D+1')
  assert.deepEqual(saved(D), { name: 'Framekit 1.0', date: '2026-12-31' })
})

test('the hourglass runs from the moment it was started, wherever it is looked at', () => {
  const D = open('timer')
  assert.match(D.low(0).say[0], /Ready for 25 min/)
  const [all] = D.taps()
  assert.deepEqual([all.x, all.y, all.w, all.h], [0, 0, 167, 112])
  assert.deepEqual(plain(D.tap(all.id, 3)), { kept: { start: AT, long: 1500 } })
  // Somewhere else, with only what was kept.
  const other = open('timer', saved(D), 'ko')
  other.clock(AT + 601)
  assert.equal(other.low(0).say[0], '집중 시간이 15분 남았어요')
  assert.equal(other.low(0).rows[0].b, '14:59')
  other.clock(AT + 1500)
  assert.match(other.low(0).say[0], /25분이 끝났어요/)
  // Pressed when it is over it begins anew, and pressed while it runs it stops.
  other.tap(all.id, 3)
  assert.equal(other.kept().start, AT + 1500)
  other.tap(all.id, 3)
  assert.equal(other.kept().start, 0)
  assert.match(other.low(0).say[0], /25분 동안/)
  // Long after, nobody waits for it any more.
  other.feed(facts('ko'), { start: AT - 86400, long: 1500 })
  other.clock(AT)
  assert.match(other.low(0).say[0], /25분 동안/)
  assert.deepEqual(saved(other), { start: AT - 86400, long: 1500 }, 'looking keeps nothing')
})

/** Plays a round, jumping at the times given, with a picture every `step`. */
const play = (step, jumps, kept = {}) => {
  const D = open('jump', kept)
  D.draw(3)
  assert.equal(D.playing(), false)
  D.tap('jump', 3)
  assert.equal(D.playing(), true)
  const left = [...jumps]
  let t = 3
  while (D.playing() && t < 60) {
    t += step
    while (left.length && 3 + left[0] <= t) D.tap('jump', 3 + left.shift())
    D.draw(t)
  }
  return { D, t }
}
test('the game ends by itself, the same at any pace, and keeps the best', () => {
  // Nobody jumps, so the first cactus is the end of it.
  const [slow, quick] = [play(0.1, []), play(1 / 60, [])]
  assert.ok(slow.t < 10 && Math.abs(slow.t - quick.t) < 0.11)
  const best = (round) => Math.max(...round.D.kept().best)
  assert.equal(best(slow), best(quick))
  assert.ok(best(slow) > 0)
  assert.match(slow.D.low(slow.t).say[0], /Your best yet/)
  // A jump at the right time gets further, at either pace.
  const first = quick.t - 3 - 0.35
  const [a, b] = [play(0.1, [first]), play(1 / 60, [first])]
  assert.ok(best(a) > best(slow))
  assert.equal(best(a), best(b))
  // A worse round leaves the best alone. Two are there after one was played on
  // the phone and one here, and the better one counts (crates/buddy, merge.rs).
  const worse = play(0.1, [], { best: [15, 999] })
  assert.deepEqual(saved(worse.D), { best: [15, 999] })
  assert.equal(worse.D.low(worse.t).rows[0].b, '999 points')
  assert.match(worse.D.low(worse.t).say[0], /Ouch/)
  // The press that came too late does not begin again. The next one does.
  worse.D.tap('jump', worse.t + 0.1)
  assert.equal(worse.D.playing(), false)
  worse.D.tap('jump', worse.t + 1)
  assert.equal(worse.D.playing(), true)
  // Put away for a minute in the middle of it, it goes on where it was.
  worse.D.draw(worse.t + 1.2)
  worse.D.draw(worse.t + 61.2)
  assert.equal(worse.D.playing(), true)
})

test('what is kept is the same after it was saved, and looking changes nothing', () => {
  for (const id of Object.keys(HELD))
    for (const lang of LANGS)
      for (const kept of HELD[id](lang)) {
        if (Object.values(kept).flat().some(Number.isNaN)) continue
        const D = open(id, kept, lang)
        for (const t of [0, 5, 100]) D.draw(t)
        D.low(3)
        D.form()
        assert.deepEqual(saved(D), kept, id)
        const again = open(id, saved(D), lang)
        assert.deepEqual([...again.draw(3).dots], [...open(id, kept, lang).draw(3).dots], id)
      }
})

test('a widget has no network, no page and no way to stop the others', () => {
  for (const id of IDS) assert.doesNotMatch(code(id), /\b(?:fetch|XMLHttpRequest|WebSocket|eval|Function|import|require|globalThis|setTimeout|setInterval|localStorage|Intl|toLocale\w*|Date\.now)\b|\b(?:window|document)\.|new Date\(\)|while ?\(true|for ?\(;;/, id)
})
