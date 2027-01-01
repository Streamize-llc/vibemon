// A game: one place to press, and it moves all the time.
dots(({ C, t, luck }) => {
  const AIR = 1.06
  return {
    name: ['Jump', '점프'],
    ask: ['A round while the AI works', 'AI가 일하는 동안 한 판'],
    press: ['Press to jump', '누르면 뛰어넘어요'],
    play: true,
    say: (f, m) => (m.from ? [t('Going well', '잘하고 있어요')] : [t('A round while you wait', '기다리는 동안 한 판 해요')]),
    rows: () => [{ a: t('Press Space to jump', '스페이스를 누르면 뛰어요'), b: '', v: 0 }],
    tap(id, f, m, at) {
      if (!m.from) Object.assign(m, { from: at, playing: true })
      m.up = at
    },
    draw(p, f, m) {
      const far = (p.t - (m.from ?? 0)) * 27
      const g = Math.round(p.h * 0.83)
      p.rect(0, 0, p.w, p.h, C.sky)
      p.head(this.say(f, m), C.ink, String(Math.floor(far / 10)), C.ink)
      p.rect(0, g, p.w, p.h - g, C.soil)
      p.rect(0, g, p.w, 2, C.leaf)
      for (let i = Math.floor(far / 52); i * 52 < far + p.w; i++) p.rect(60 + i * 52 + luck(i) * 18 - far, g - 5, 3, 6, C.green)
      const u = m.up === undefined ? 0 : (p.t - m.up) / AIR
      p.bug(9, g - 11 - (u > 0 && u < 1 ? 72 * u * (1 - u) : 0), 1, C.ink, Math.floor(p.t * 9) % 2)
      p.tap('jump', 0, 0, p.w, p.h)
    },
  }
})
