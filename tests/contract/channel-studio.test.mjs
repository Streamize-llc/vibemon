import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import ts from 'typescript'
const js = ts.transpileModule(
  readFileSync(new URL('../../ui/src/buddy/channelEngine.ts', import.meta.url), 'utf8'),
  { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 } },
).outputText
const { fresh, revise, infer } = await import(
  'data:text/javascript;base64,' + Buffer.from(js).toString('base64')
)
test('a direction keeps the shape the app stores and the phone reads', () => {
  const m = fresh()
  assert.deepEqual(Object.keys(m).sort(), ['edits', 'feedback', 'rules', 'voice'])
  assert.deepEqual(m.rules.projects, [])
  assert.notEqual(fresh().rules, m.rules)
})
test('a change can be taken back once and leaves the voice alone', () => {
  const m = { ...fresh(), voice: { bio: '혼자 만드는 사람', style: 'plain' } }
  const next = revise(m, { ...m.rules, goal: '만들면서 배운 것' })
  assert.equal(next.rules.goal, '만들면서 배운 것')
  assert.equal(next.previous.goal, '')
  assert.deepEqual(next.voice, m.voice)
  assert.equal(revise(next, next.previous).rules.goal, '')
  assert.equal(m.rules.goal, '')
})
test('the kind of story follows what is asked for, not what is ruled out', () => {
  assert.equal(infer('비교 실험을 이야기해 줘. 출시는 올리지 마.'), 'experiment')
  assert.equal(infer('창업자의 결정과 고민이 중요해.'), 'decision')
  assert.equal(infer('Introduce features customers can already use.'), 'release')
  assert.equal(infer('아무 이야기나'), undefined)
})
