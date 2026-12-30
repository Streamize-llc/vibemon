// Building blocks for the page below: elements, drawings made of plain
// shapes, the bug, words for numbers, and talking with the app.
const NS = 'http://www.w3.org/2000/svg'
const BUG = 'M5 0h2v1h2v3h5V2h2V0h3v3h-2v2h2v2h2v2h2v7h-2v2h-2v2h-4v-2H8v2H4v-2H2v-2H0V9h2V7h2V5h3V3H5z'
const h = (tag, props, ...kids) => {
  const n = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null) continue
    if (k === 'on') for (const [e, f] of Object.entries(v)) n.addEventListener(e, f)
    else if (k in n && k !== 'style' && k !== 'list') n[k] = v
    else n.setAttribute(k, v)
  }
  n.append(...kids.flat(9).filter((x) => x != null && x !== false && x !== ''))
  return n
}
/** A drawing: each shape is [path or list of shapes, colour, class, transform]. */
const pic = (box, shapes, more = {}) => {
  const s = document.createElementNS(NS, 'svg')
  s.setAttribute('viewBox', box)
  s.setAttribute('aria-hidden', 'true')
  for (const [k, v] of Object.entries(more)) if (v != null) s.setAttribute(k, v)
  const put = (to, list) => {
    for (const [d, fill, cl, move] of list.filter(Boolean)) {
      const g = document.createElementNS(NS, Array.isArray(d) ? 'g' : 'path')
      if (cl) g.setAttribute('class', cl)
      if (move) g.setAttribute('transform', move)
      if (Array.isArray(d)) put(g, d)
      else {
        g.setAttribute('d', d)
        g.setAttribute('fill', fill || 'none')
      }
      to.append(g)
    }
  }
  put(s, shapes)
  return s
}
const r = (x, y, w, t) => `M${x} ${y}h${w}v${t}h-${w}z`
/** The bug, 23 by 20. It sleeps with a look below nought. */
const bug = (color, look = 0, white = '#fffef5', pupil = '#211e19') => [
  [BUG, color],
  [look < 0 ? 'M6 11h5v1H6zM13 11h5v1h-5z' : 'M6 8h5v5H6zM13 8h5v5h-5z', white],
  look >= 0 && [['M8 9.5h2v2H8zM15 9.5h2v2h-2z', 'M9 9.5h2v2H9zM16 9.5h2v2h-2z', 'M6 9.5h2v2H6zM13 9.5h2v2h-2z', 'M8 8h2v2H8zM15 8h2v2h-2z'][look] || '', pupil],
]
const tint = (tool) => (/codex/i.test(tool) ? '#35568b' : /claude/i.test(tool) ? '#c8553d' : /gemini/i.test(tool) ? '#305b4c' : '#603cab')

let T = {}, data = null, kept = {}, work = [], ko = false, copied = ''
const post = (type, more) => parent.postMessage({ type, ...more }, '*')
const isFull = () => document.documentElement.classList.contains('full')
/** Keeps something for next time. With `still`, the page stays as it is. */
const keep = (next, still) => {
  kept = { ...kept, ...next }
  post('tile:keep', { kept })
  if (!still) draw()
}
const copy = (text, at = 'copy') => {
  post('tile:copy', { text })
  copied = at
  draw()
  setTimeout(() => ((copied = ''), draw()), 1800)
}
const hand = (id, text, project) => {
  post('tile:ask', { id, text, project })
}
const handed = (id) => work.filter((w) => w.id === id).pop()

const sum = (list, of = (x) => x) => list.reduce((n, x) => n + (Number(of(x)) || 0), 0)
/** Puts values into a sentence: `{n}`, `{name}`. */
const say = (text, values = {}) => String(text).replace(/\{(\w+)\}/g, (_, k) => values[k] ?? '')
const num = (n, more) => Number(n || 0).toLocaleString(ko ? 'ko-KR' : 'en-US', more)
const count = (n, one, many) => say(ko ? one : n === 1 ? one : many ?? one, { n: num(n) })
/** Minutes the way people say them. */
const long = (m) => {
  m = Math.round(m)
  const [a, b] = [Math.floor(m / 60), m % 60]
  if (ko) return [a && `${num(a)}시간`, (b || !a) && `${b}분`].filter(Boolean).join(' ')
  return [a && `${num(a)} hr`, (b || !a) && `${b} min`].filter(Boolean).join(' ')
}
const hours = (m) => (m < 60 ? long(m) : ko ? `${num(m / 60, { maximumFractionDigits: m < 600 ? 1 : 0 })}시간` : `${num(m / 60, { maximumFractionDigits: m < 600 ? 1 : 0 })} hr`)
/** How wide a text is, counted in Korean letters. */
const wide = (s) => [...s].reduce((a, c) => a + (c > '\u1100' ? 1 : 0.56), 0)
/** The start of a text that has room for so many Korean letters. */
const brief = (s, room) => {
  if (wide(s) <= room) return s
  let out = ''
  for (const c of s) { if (wide(out + c) > room - 1) break; out += c }
  return out.trimEnd() + '…'
}
const clock = (m) => `${Math.floor(m / 60)}:${String(Math.round(m) % 60).padStart(2, '0')}`

// Days are written "2026-12-27" and counted without a time zone.
const dayAt = (date) => Math.round(Date.parse(date + 'T00:00:00Z') / 864e5)
const dateAt = (day) => new Date(day * 864e5).toISOString().slice(0, 10)
const gap = (from, to = data.today) => dayAt(to) - dayAt(from)
const dateText = (date, how = { month: 'long', day: 'numeric', weekday: 'long' }) => new Date(date + 'T00:00:00Z').toLocaleDateString(ko ? 'ko-KR' : 'en-US', { ...how, timeZone: 'UTC' })
const shortDate = (date) => dateText(date, { month: ko ? 'long' : 'short', day: 'numeric' })
const isDate = (x) => /^\d{4}-\d{2}-\d{2}$/.test(x)
/** Every day with work, oldest first. The last seven are known even where the
 * days before them are not. */
const daysOf = (older) => {
  const known = new Map((older || []).map((d) => [d.date, d]))
  for (const d of data.days || [])
    if (!known.has(d.date) && d.minutes)
      known.set(d.date, {
        date: d.date, label: d.label, minutes: d.minutes, text: d.text, fails: 0,
        sessions: (data.sessions || []).filter((s) => s.date === d.date).length,
        projects: (data.projects || []).map((p) => ({ name: p.name, minutes: p.minutesByDay?.[data.days.indexOf(d)] || 0 })).filter((p) => p.minutes).map((p) => ({ ...p, text: long(p.minutes) })),
        work: once((data.sessions || []).filter((s) => s.date === d.date)).slice(0, 6),
      })
  return [...known.values()].sort((a, b) => (a.date < b.date ? -1 : 1))
}
/** One row for each piece of work, however often it was reported. */
const once = (rows) => {
  const seen = new Set()
  return rows.filter((x) => !seen.has(x.project + '|' + x.title) && seen.add(x.project + '|' + x.title))
}
/** Days worked in a row, up to today or yesterday. */
const streak = (list) => {
  const on = new Set(list.map((d) => dayAt(d.date)))
  let at = dayAt(data.today)
  if (!on.has(at)) at--
  let n = 0
  while (on.has(at)) n++, at--
  return n
}

/** A field whose words are kept as they are typed. The page is drawn again
 * only for numbers: a syllable half typed would be lost. */
const field = (at, value, change, more = {}) =>
  h(more.rows ? 'textarea' : 'input', {
    value: value ?? '', 'data-at': at, maxLength: 200, autocomplete: 'off', spellcheck: false, ...more,
    on: { input: (e) => change(e.target.value, e), change: () => draw(), ...(more.on || {}) },
  })
const digits = (x) => Number(String(x).replace(/[^\d.]/g, '')) || 0
const press = (at, text, go, more = {}, ...kids) => h('button', { type: 'button', 'data-at': at, ...more, on: { click: go } }, text, ...kids)
/** Buttons of which one is chosen. */
const pick = (at, name, rows, now, go) =>
  h('div', { className: 'pick', role: 'group', 'aria-label': name }, rows.map(([k, t]) => press(`${at}-${k}`, t, () => go(k), { 'aria-pressed': String(k === now) })))

let page = null
function draw() {
  if (!data || !page) return
  const from = document.activeElement
  const at = from?.dataset?.at
  let sel = null
  try {
    if (at && from.selectionStart != null) sel = [from.selectionStart, from.selectionEnd]
  } catch {}
  const y = scrollY
  const slid = [...document.querySelectorAll('[data-slide]')].map((x) => [x.dataset.slide, x.scrollLeft, x.scrollTop])
  const full = isFull()
  document.getElementById('app').replaceChildren(...[full ? page.full() : page.card()].flat(9).filter(Boolean))
  for (const [k, left, top] of slid) {
    const x = document.querySelector(`[data-slide="${k}"]`)
    if (x) (x.scrollLeft = left), (x.scrollTop = top)
  }
  const back = at && [...document.querySelectorAll('[data-at]')].find((x) => x.dataset.at === at)
  if (back) {
    back.focus({ preventScroll: true })
    if (sel) back.setSelectionRange?.(...sel)
  }
  if (full) scrollTo(0, y)
  page.after?.()
}
/** Starts a page: its words in two languages, its card and its full view. */
const start = (what) => {
  page = what
  addEventListener('message', (e) => {
    if (e.data?.type !== 'vibemon:data') return
    data = e.data.payload
    if (!data) return
    ko = data.lang === 'ko'
    T = what.words[ko ? 'ko' : 'en']
    document.documentElement.lang = ko ? 'ko' : 'en'
    kept = e.data.kept && typeof e.data.kept === 'object' && !Array.isArray(e.data.kept) ? e.data.kept : {}
    work = Array.isArray(e.data.work) ? e.data.work : []
    draw()
  })
  post('tile:ready')
}
