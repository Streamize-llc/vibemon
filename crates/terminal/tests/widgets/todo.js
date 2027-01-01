// Words that can be pressed, and lines to type in.
dots(({ C, t }) => {
  const items = (m) => (Array.isArray(m.kept.items) ? m.kept.items : [])
  const left = (m) => items(m).filter((x) => !x.done).length
  const turn = (x) => (x.done = !x.done)
  return {
    name: ['To do', '할 일'],
    ask: ['What to do next', '다음에 무엇을 하면 되나'],
    press: ['Press one to tick it', '누르면 끝낸 것으로 바뀌어요'],
    say: (f, m) => (items(m).length ? [left(m) ? t(`${left(m)} left to do`, `할 일이 ${left(m)}개 남았어요`) : t('All done', '다 끝냈어요')] : [t('Nothing to do yet', '아직 할 일이 없어요')]),
    rows: (f, m) => items(m).map((x) => ({ a: x.text, b: x.done ? t('done', '끝') : '', v: x.done ? 1 : 0, words: true })),
    draw(p, f, m) {
      const all = items(m)
      p.rect(0, 0, p.w, p.h, C.mint)
      const y = p.head(this.say(f, m), C.ink, m.kept.due ?? '', C.green)
      p.list(all.map((x) => ({ a: x.text, c: x.done ? C.leaf : C.ink, mark: x.done ? C.leaf : C.red, tap: x.id })), y, Math.floor((p.h - y - 13) / p.line), C.ink)
      p.bug(p.pad + (Math.floor(p.t * 2) % 4), p.h - 12, 1, C.ink, Math.floor(p.t * 4) % 2)
    },
    tap(id, f, m) {
      const x = items(m).find((x) => x.id === id)
      if (x) turn(x)
    },
    form: (f, m) => [
      { id: 'add', kind: 'text', label: t('Add something', '할 일 더하기'), hint: t('one thing', '한 가지'), value: '', max: 20 },
      { id: 'due', kind: 'date', label: t('Until', '언제까지'), hint: '2027-01-12', value: m.kept.due ?? '' },
    ],
    put(id, value, f, m) {
      if (id === 'due') m.kept.due = value
      else if (value) m.kept.items = [...items(m), { id: 'i' + (items(m).length + 1), text: value, done: false }]
    },
  }
})
