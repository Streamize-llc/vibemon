/**
 * What a channel is for, as it is stored. The phone keeps the same shape, so
 * fields it still uses stay here even where this app no longer reads them.
 * Keep this module free of I/O.
 */
export const angles = ['decision', 'experiment', 'release'] as const
export type Angle = (typeof angles)[number]
export type Rules = {
  goal: string
  audience: string
  angle: Angle
  prefer: string
  condition: string
  exclude: string
  privateTerms: string
  projects: string[]
}
export type Voice = { bio: string; style: 'plain' | 'short' | 'friendly' }
export type Memory = {
  rules: Rules
  previous?: Rules
  voice: Voice
  feedback: Record<string, 'skip' | 'posted' | 'boost' | 'ban'>
  edits: Record<string, { text: string; cover: boolean; proof?: string; topic?: string; project?: string }>
}
export function fresh(): Memory {
  return {
    rules: {
      goal: '',
      audience: '',
      angle: 'decision',
      prefer: '',
      condition: '',
      exclude: '',
      privateTerms: '',
      projects: [],
    },
    voice: { bio: '', style: 'plain' },
    feedback: {},
    edits: {},
  }
}
// i18n-ok-start: input vocabulary, not UI copy.
/** The kind of story a direction written in plain words asks for first. */
export function infer(goal: string): Angle | undefined {
  const part = goal
    .split(/[,.!?\n。]/)
    .filter((s) => !/빼|제외|다루지|올리지|금지|말아|avoid|exclude|never/i.test(s))
    .join(' ')
  const hits: [Angle, RegExp][] = [
    ['decision', /창업|고민|의사결정|선택|이유|판단|실패|방향 전환|founder|decision|reason|lesson/i],
    ['experiment', /비교|두 번|실험|측정|대조|같은 조건|benchmark|measur|compar|experiment/i],
    ['release', /공식|출시|고객|기능|공개|사용법|release|launch|customer/i],
  ]
  return hits
    .map(([angle, r]) => ({ angle, i: part.search(r) }))
    .filter((t) => t.i >= 0)
    .sort((a, b) => a.i - b.i)[0]?.angle
}
// i18n-ok-end
export function revise(m: Memory, r: Rules): Memory {
  return { ...m, previous: m.rules, rules: r }
}
