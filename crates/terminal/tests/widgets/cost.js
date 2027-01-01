// Names from the records under a picture, and every state of a reading.
dots(({ C, t, usd, luck, digits }) => {
  const money = (f) => (f.money?.state === 'ok' ? f.money : null)
  const most = (f) => (Array.isArray(f.money?.projects) ? f.money.projects : []).filter((x) => x && Number(x.usd) > 0).slice(0, 6)
  return {
    name: ['Cost', '비용'],
    ask: ['What today’s tokens would cost', '오늘 쓴 토큰을 돈으로 치면'],
    say: (f) => (money(f) ? [t(`Today’s tokens would cost ${usd(f.money.today)} at list price`, `오늘 쓴 토큰은 정가로 ${usd(f.money.today)}예요`), t(`${usd(f.money.today)} today`, `오늘 정가로 ${usd(f.money.today)}`)] : [t('No tokens to count yet', '아직 셀 토큰이 없어요')]),
    rows: (f) => (money(f) ? most(f).map((x) => ({ a: x.name, b: usd(x.usd), v: x.usd / most(f)[0].usd })) : []),
    draw(p, f) {
      p.rect(0, 0, p.w, p.h, C.green)
      const y = p.head(this.say(f), C.cream, money(f) ? t(`last hour ${usd(f.money.hour)}`, `지난 한 시간 ${usd(f.money.hour)}`) : '', C.mint)
      const g = p.h - p.band
      p.rect(0, g, p.w, p.band, C.deep)
      const all = most(f)
      if (!money(f) || !all.length) return p.bug(p.pad, g - 11, 1, C.cream)
      const text = usd(f.money.today)
      const s = p.fit(text, p.w * 0.42, g - y - 4)
      p.num(text, p.pad, y + Math.max(s, (g - y - 5 * s) / 2), s, C.yellow)
      const x0 = p.pad + digits(text) * s + 5
      const n = Math.max(1, Math.min(all.length, Math.floor((p.w - p.pad - x0) / 9)))
      const step = (p.w - p.pad - x0) / n
      all.slice(0, n).forEach((x, i) => {
        const high = Math.max(1, Math.round((x.usd / all[0].usd) * Math.floor((g - y - 2) / 2)))
        for (let k = 0; k < high; k++) p.rect(x0 + i * step + 1 + Math.round(luck(i * 31 + k)), g - 2 * (k + 1), Math.min(step - 3, 13), 2, k % 2 ? C.amber : C.yellow)
        p.mid(x.name, x0 + i * step, step - 1, g + p.sit, C.sub)
        const fall = (p.t * 0.7 + luck(i) * 3) % 3
        if (fall < 1) p.rect(x0 + i * step + 2, y + fall * (g - 2 * high - y - 2), 4, 2, C.yellow)
      })
    },
  }
})
