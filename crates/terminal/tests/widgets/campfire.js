// The heavy one: a colour for nearly every dot, in every picture.
dots(({ C, t, luck }) => {
  const days = (f) => Math.max(0, Math.round(Number(f.streak?.days) || 0))
  return {
    name: ['Campfire', '모닥불'],
    ask: ['How many days in a row you made something', '며칠째 쉬지 않고 만들었나'],
    say: (f) => (days(f) ? [t(`The fire has burned for ${days(f)} days`, `${days(f)}일째 불이 꺼지지 않았어요`), t(`${days(f)} days in a row`, `${days(f)}일째 이어졌어요`)] : [t('Work today and the fire is lit', '오늘 일하면 불이 붙어요')]),
    rows: (f) => [{ a: t('Days in a row', '이어진 날'), b: String(days(f)), v: days(f) / 30 }],
    draw(p, f) {
      p.rect(0, 0, p.w, p.h, '#1d1812')
      const y = p.head(this.say(f), C.cream, t('Days with any work', '매일 한 번이라도 일한 날'), C.sub)
      const floor = Math.max(4, Math.round((p.h - y) * 0.13))
      const g = p.h - floor
      const tall = p.h > p.w * 1.25
      const cx = Math.round(p.w * (tall ? 0.42 : 0.6))
      const H = Math.min(g - y - 1, p.w) * Math.min(1, 0.45 + days(f) / 40)
      const W = Math.min(p.w * (tall ? 0.28 : 0.17), H * 0.5)
      for (let j = y; j < p.h; j++)
        for (let i = 0; i < p.w; i++) {
          const d = Math.hypot((i - cx) / 1.5, j - g) / (H * 1.25 + Math.sin(p.t * 5) * 1.5)
          if (d < 1) p.dot(i, j, d < 0.55 ? '#4a2c14' : '#33220f')
        }
      p.rect(0, g, p.w, floor, C.stone)
      for (const [c, k] of [[C.clay, 1], ['#f5a02f', 0.72], [C.yellow, 0.42]])
        for (let i = -W; i <= W; i++) {
          const u = i / W
          const a = Math.max(0, 1 - u * u) * (0.62 + 0.38 * Math.abs(Math.sin(u * 3.6 + p.t * 2.3))) * (0.86 + 0.14 * Math.sin(p.t * 9 + i * 1.3))
          const h = H * k * a * (Math.abs(u) < k + 0.15 ? 1 : 0)
          p.rect(cx + i, g - h, 1, h, c)
        }
      for (let i = 0; i < 7; i++) {
        const k = (p.t * 0.45 + luck(i * 3)) % 1
        p.dot(cx + (luck(i) - 0.5) * W * 2 + Math.sin(k * 6 + i) * 2, g - H * 0.6 - k * H * 0.6, k < 0.6 ? C.yellow : C.clay)
      }
      p.rect(cx - W - 2, g - 2, 2 * W + 5, 2, C.soil)
      const text = String(days(f))
      const z = tall ? p.fit(text, p.w * 0.6, p.h * 0.28) : p.fit(text, cx - W - p.pad - 5, (g - y) * 0.75)
      p.num(text, p.pad + 1, tall ? y + 5 : g - 5 * z - 2, z, C.yellow)
    },
  }
})
