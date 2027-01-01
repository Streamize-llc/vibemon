// Between the engine and Rust. What goes over is one array of dots and a few
// short texts, whatever the widget did with them: every size is bounded here
// and every value is checked again in Rust.
;((width) => {
  'use strict'
  const { parse, stringify } = JSON
  const text = (v, most = 400) => String(v ?? '').slice(0, most).toWellFormed()
  const some = (v, most) => (Array.isArray(v) ? v.slice(0, most) : [])
  const n = (v) => (typeof v === 'number' && Number.isFinite(v) ? v : 0)
  Dots.ruler((v) => width(text(v, 4000)))
  // Half of a letter can't be written down in Rust.
  const whole = (json) => json.replace(/\\\\|\\ud[89a-f][0-9a-f]{2}/g, (found) => (found === '\\\\' ? found : '\\ufffd'))
  const act = (got) => stringify({ kept: got.kept && whole(stringify(got.kept)), open: got.open && text(got.open) })
  return {
    ready: () => Dots.has(),
    feed: (payload, kept) => Dots.feed(parse(payload), kept == null ? undefined : parse(kept)),
    about: () => stringify({ name: text(Dots.name()), ask: text(Dots.ask()), press: text(Dots.press()), presses: Dots.pressable() }),
    paint(w, h, t, clock, still) {
      Dots.clock(clock)
      const p = Dots.paint(w, h, { t, still })
      const words = some(p.words, 2000).map((o) => [text(o.text), n(o.x), n(o.y), text(o.c, 9), !!o.bold, !!o.end])
      const taps = some(p.taps, 400).map((o) => [text(o.id), n(o.x), n(o.y), n(o.w), n(o.h)])
      return [p.dots, stringify({ words, taps, plays: Dots.playing() })]
    },
    low(t, clock) {
      Dots.clock(clock)
      const low = Dots.low(t)
      return stringify({ say: some(low.say, 8).map((s) => text(s)), rows: some(low.rows, 200).map((r) => ({ a: text(r.a), b: text(r.b), v: n(r.v), words: !!r.words })) })
    },
    tap(id, t, clock) {
      Dots.clock(clock)
      return act(Dots.tap(id, t))
    },
    form: () => stringify(some(Dots.form(), 12).map((f) => ({ id: text(f.id), date: f.kind === 'date', label: text(f.label), hint: text(f.hint), value: text(f.value), max: n(f.max) }))),
    put: (id, value) => act(Dots.put(id, value)),
  }
})
