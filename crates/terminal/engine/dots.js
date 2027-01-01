// The one drawing surface behind every dot widget. A widget draws dots and
// words on it and never knows whether it is in a terminal, on a board of the
// desktop app or on a phone. Nothing here touches a page or a file: whoever
// shows the widget (`page.js` or the terminal) asks for one picture at a time.
const Dots = (() => {
  'use strict'
  const C = {
    yellow: '#ffd84f', amber: '#eabb35', brown: '#6b520c', deep: '#2c261b', night: '#1f2747', dusk: '#39406b', cream: '#fff7dc', sand: '#f3e2b0',
    ink: '#241f16', sub: '#bdb08d', red: '#c8321a', hot: '#ff8a5c', green: '#2f6b4f', leaf: '#5fa36f', mint: '#bfe4bf', sky: '#bfe0ea', soil: '#7a4a2a',
    clay: '#e2573a', white: '#ffffff', stone: '#4a4029', blue: '#6f8ffb',
  }
  const BUG = ['....##.....###..', '......##..##....', '......##..##....', '..############..', '..############..', '####..####..####', '####..####..####', '################', '################', '..############..', '....##....##....']
  const STEP = [...BUG.slice(0, 10), '..##........##..']
  /** Letters of the big numbers, five dots high, read row by row. */
  const G = {
    0: '111101101101111', 1: '010110010010111', 2: '111001111100111', 3: '111001111001111', 4: '101101111001001', 5: '111100111001111', 6: '111100111101111',
    7: '111001001001001', 8: '111101111101111', 9: '111101111001111', '.': '00001', '-': '000000111000000', '+': '000010111010000', ':': '01010', '%': '101001010100101',
    A: '010101111101101', D: '110101101101110', T: '111010010010010', Y: '101101010010010', K: '101101110101101', M: '1000111011101011000110001', h: '100100111101101', m: '0000011110101011010110101', d: '001001111101111', ' ': '00000',
  }
  const DOLLAR = ['..#..', '#####', '#.#..', '#####', '..#.#', '#####', '..#..']
  const cols = (k) => (k === '$' ? 5 : k === ',' ? 1 : (G[k] ?? G[' ']).length / 5)
  /** How many dots wide a number is at size 1. */
  const digits = (text) => [...String(text)].reduce((n, k) => n + cols(k) + 1, -1)

  const inks = new Map()
  /** A colour as one number. Anything that is not a colour is left out. */
  const ink = (c) => {
    let n = inks.get(c)
    if (n === undefined) {
      const hex = /^#([0-9a-f]{6}|[0-9a-f]{3})$/i.exec(String(c))?.[1]
      n = hex ? parseInt(hex.length === 3 ? [...hex].map((x) => x + x).join('') : hex, 16) : -1
      if (inks.size < 4096) inks.set(c, n)
    }
    return n
  }
  const real = (n, other = 0) => (Number.isFinite(n) ? n : other)

  let ko = false
  let wide = (text) => [...text].length
  /** The sentence in the person's language. */
  const t = (en, kr) => (ko ? kr : en)

  class Sheet {
    /** `w` and `h` in dots, `t` in seconds. `line` and `top` are how many dots
     * a row of words and the sentence take, `pad` and `edge` the margins. A
     * terminal keeps words on whole rows, so there both are two dots high.
     * `row` is a row of words that can be pressed: a finger needs more. */
    constructor(w, h, { t = 0, line = 2, top = 2, pad = 2, edge = pad, still = false, phone = false } = {}) {
      this.w = Math.max(1, Math.floor(real(w, 1)))
      this.h = Math.max(1, Math.floor(real(h, 1)))
      const cell = line === 2
      Object.assign(this, { t: real(t), line, top, pad, edge, still, phone, cell, row: phone ? Math.max(line, 9) : line, band: cell ? 2 : line + 1, sit: cell ? 0 : 0.6, words: [], taps: [] })
      this.dots = new Uint32Array(this.w * this.h).fill(ink(C.deep))
    }
    wide(text, o) {
      return real(wide(String(text), o))
    }
    dot(x, y, c) {
      const n = ink(c)
      x = Math.round(x)
      y = Math.round(y)
      if (n >= 0 && x >= 0 && y >= 0 && x < this.w && y < this.h) this.dots[y * this.w + x] = n
    }
    rect(x, y, w, h, c) {
      const n = ink(c)
      if (n < 0) return
      x = Math.round(x)
      y = Math.round(y)
      const from = Math.max(0, x)
      const to = Math.min(this.w, x + Math.round(w))
      const end = Math.min(this.h, y + Math.round(h))
      // A size that is no number compares as false and draws nothing.
      if (!(to > from)) return
      for (let j = Math.max(0, y); j < end; j++) this.dots.fill(n, j * this.w + from, j * this.w + to)
    }
    /** A picture written as rows of letters, each letter a colour of `inks`,
     * or every `#` in one colour. */
    art(rows, x, y, s, inks) {
      rows.forEach((r, j) => {
        for (let i = 0; i < r.length; i++) {
          let n = 1
          while (r[i + n] === r[i]) n++
          const c = typeof inks === 'string' ? (r[i] === '#' ? inks : null) : inks[r[i]]
          if (c) this.rect(x + i * s, y + j * s, n * s, s, c)
          i += n - 1
        }
      })
    }
    /** The slime, 16 by 11. `step` 1 is the other foot. */
    bug(x, y, s, c, step = 0) {
      this.art(step ? STEP : BUG, x, y, s, c)
    }
    num(text, x, y, s, c) {
      for (const k of String(text)) {
        const n = cols(k)
        if (k === ',') this.rect(x, y + 4 * s, s, 2 * s, c)
        else if (k === '$') this.art(DOLLAR, x, y - s, s, c)
        else [...(G[k] ?? '')].forEach((v, i) => v === '1' && this.rect(x + (i % n) * s, y + Math.floor(i / n) * s, s, s, c))
        x += (n + 1) * s
      }
    }
    /** The largest size at which this number fits into this room. */
    fit(text, w, h) {
      return Math.max(1, Math.floor(real(Math.min(w / digits(text), h / 5), 1)))
    }
    cut(text, room, o) {
      text = String(text ?? '').replace(/\s+/g, ' ')
      if (this.wide(text, o) <= room) return text
      const all = [...text]
      let [low, high] = [0, all.length]
      while (low < high) {
        const mid = Math.ceil((low + high) / 2)
        if (this.wide(all.slice(0, mid).join('') + '…', o) <= room) low = mid
        else high = mid - 1
      }
      return low ? all.slice(0, low).join('').trimEnd() + '…' : ''
    }
    /** Words. `end` puts their right side at `x`, `max` is their room. */
    say(text, x, y, c, o = {}) {
      text = this.cut(text, real(o.max ?? (o.end ? x : this.w - x)), o)
      if (text) this.words.push({ text, x: real(x), y: real(y), c: ink(c) < 0 ? C.cream : c, ...o })
    }
    mid(text, x, w, y, c, o = {}) {
      text = this.cut(text, w, o)
      this.say(text, x + Math.max(0, (w - this.wide(text, o)) / 2), y, c, { ...o, max: w + 1 })
    }
    /** The sentence on top: the longest of these that fits, and a quiet word
     * to its right where there is room. `aged` is what `old` gives: it takes
     * the place of that word, or a row of its own in a high picture. Gives
     * back where the picture begins. */
    head(all, c, right = '', rc = c, aged = '') {
      const o = { bold: true, head: true }
      const room = this.w - 2 * this.pad
      const text = all.find((s) => this.wide(s, o) <= room) ?? all[all.length - 1] ?? ''
      const left = Math.min(room, this.wide(text, o))
      const fits = (s) => left + this.wide(s) + 4 < room
      const below = aged && this.h >= (this.cell ? 40 : 56) && (right || !fits(aged))
      const beside = below ? right : aged || right
      this.say(text, this.pad, this.edge, c, { ...o, max: room })
      if (beside && fits(beside)) this.say(beside, this.w - this.pad, this.edge + (this.top - this.line) / 2, rc, { end: true })
      const y = this.edge + this.top + (this.cell ? 2 : 1)
      if (!below) return y
      this.say(aged, this.pad, y, rc, { max: room })
      return y + this.line + (this.cell ? 0 : 1)
    }
    /** Rows of a name and a fact. Gives back where the picture may begin. */
    list(rows, y, most, c, sub = c) {
      const shown = rows.slice(0, Math.max(0, real(most)))
      for (const r of shown) {
        const b = r.b ?? ''
        const high = r.tap ? this.row : this.line
        const room = this.w - 2 * this.pad - (r.mark ? this.line * 0.9 + 1 : 0)
        const x = this.w - this.pad - room
        if (r.tap) this.tap(r.tap, 0, y, this.w, high, `${r.a} ${b}`)
        y += (high - this.line) / 2
        if (r.mark) this.rect(this.pad, y + this.line / 2 - 1, 2, this.cell ? 1 : 2, r.mark)
        this.say(r.a, x, y, r.c ?? c, { bold: r.bold, max: room - Math.min(this.wide(b), room * 0.62) - 2 })
        this.say(b, this.w - this.pad, y, r.bc ?? sub, { end: true, max: room * 0.62 })
        y += (high + this.line) / 2
      }
      return y + (shown.length ? 1 : 0)
    }
    /** A place that can be pressed. In a terminal the number keys press them
     * in this order. `name` says what it is to somebody who cannot see it. */
    tap(id, x, y, w, h, name = '') {
      this.taps.push({ id: String(id), x, y, w, h, name: String(name).trim() })
    }
  }

  // ---- words ----------------------------------------------------------------
  /** A stretch of time in its largest unit. `s` in seconds. */
  const ago = (s) => {
    s = Math.max(0, Math.floor(real(s)))
    return s < 60 ? t(`${s}s`, `${s}초`) : s < 3600 ? t(`${Math.floor(s / 60)}m`, `${Math.floor(s / 60)}분`) : s < 86400 ? t(`${Math.floor(s / 3600)}h`, `${Math.floor(s / 3600)}시간`) : t(`${Math.floor(s / 86400)}d`, `${Math.floor(s / 86400)}일`)
  }
  const comma = (n) => Math.round(real(n)).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',')
  /** A large number in few letters: 12.4k, 1.2만. */
  const short = (n) => {
    n = real(n)
    if (ko) return n >= 99995000 ? `${+(n / 1e8).toFixed(1)}억` : n >= 1e4 ? `${+(n / 1e4).toFixed(n < 1e5 ? 1 : 0)}만` : comma(n)
    return n >= 999500 ? `${+(n / 1e6).toFixed(n < 1e7 ? 1 : 0)}M` : n >= 1e4 ? `${+(n / 1e3).toFixed(n < 1e5 ? 1 : 0)}k` : comma(n)
  }
  const usd = (n) => '$' + (real(n) < 100 ? real(n).toFixed(2) : comma(n))
  /** The same "chance" for the same place, so two screens show one picture. */
  const luck = (n) => {
    const x = Math.sin(n * 127.1 + 11.7) * 43758.5453
    return x - Math.floor(x)
  }
  /** The rows of a list from the records. One that is not there has none. */
  const rows = (v) => (Array.isArray(v) ? v.filter((r) => r && typeof r === 'object' && !Array.isArray(r)) : [])
  /** "read 3h ago" once the records are older than half an hour. A phone shows
   * them for as long as the computer is off, when "today" was another day. */
  const old = (f) => {
    const gone = real(f.at) > 0 ? real(f.clock) - f.at : 0
    return gone > 1800 ? t(`read ${ago(gone)} ago`, `${ago(gone)} 전 기록`) : ''
  }
  const kit = { C, BUG, t, ago, old, comma, short, usd, luck, digits, rows, num: real }

  // ---- one widget, asked by whoever shows it ----------------------------------
  let widget = null
  let facts = { now: [], waiting: [] }
  /** What is only for this moment, and `kept`, which stays. */
  const m = { kept: {} }
  const object = (v) => (v && typeof v === 'object' && !Array.isArray(v) ? v : {})
  const say = (v, some) => (Array.isArray(v) ? (ko ? v[1] : v[0]) : v) ?? some
  /** What pressing changed: the new `kept`, or a record to open. */
  const pressed = (act) => {
    const before = JSON.stringify(m.kept)
    const got = act()
    m.kept = object(m.kept)
    return { ...(JSON.stringify(m.kept) === before ? {} : { kept: m.kept }), ...(typeof got?.open === 'string' && got.open ? { open: got.open } : {}) }
  }
  const api = {
    C, Sheet, kit, digits,
    /** Takes the widget's file. */
    take(make) {
      widget = make(kit)
    },
    has: () => !!widget?.draw,
    /** How wide words are, in dots. */
    ruler(fn) {
      wide = fn
    },
    /** The app's records. `kept` left out leaves what is there. */
    feed(payload, kept) {
      facts = object(payload)
      ko = facts.lang === 'ko'
      if (kept !== undefined) m.kept = object(kept)
    },
    /** The time it is, for what goes on counting between two readings. */
    clock(seconds) {
      facts.clock = real(seconds, facts.at)
    },
    name: () => say(widget?.name, ''),
    ask: () => say(widget?.ask, ''),
    press: () => say(widget?.press, ''),
    plays: () => !!widget?.play,
    /** Somebody is in the middle of a game, so it has to move quickly. */
    playing: () => !!widget?.play && !!m.playing,
    pressable: () => !!widget?.tap,
    paint(w, h, o) {
      const p = new Sheet(w, h, o)
      widget.draw(p, facts, m)
      return p
    },
    /** The same in words and bars, for a place too low for a picture. */
    low(at) {
      return { say: (widget.say?.(facts, m, at) ?? []).map(String), rows: (widget.rows?.(facts, m, at) ?? []).map((r) => ({ a: String(r.a ?? ''), b: String(r.b ?? ''), v: Math.max(0, Math.min(1, real(r.v))), words: !!r.words })) }
    },
    tap: (id, at) => pressed(() => widget.tap?.(id, facts, m, at)),
    form: () => (widget.form?.(facts, m) ?? []).map((f) => ({ id: String(f.id), kind: f.kind === 'date' ? 'date' : 'text', label: String(f.label ?? ''), hint: String(f.hint ?? ''), value: String(f.value ?? ''), max: Math.min(200, real(f.max, 80)) })),
    put: (id, value) => pressed(() => widget.put?.(id, String(value ?? '').replace(/\s+/g, ' ').trim(), facts, m)),
    kept: () => m.kept,
  }
  return api
})()
/** A widget's file calls this once. */
const dots = (make) => Dots.take(make)
