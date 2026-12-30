// What each account is for and how it speaks, with the Rust fixture bridge and
// fake signed-in accounts. No network accounts, writes or publishing.
import { mkdirSync } from 'node:fs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import assert from 'node:assert/strict'
const app = spawn('target/debug/examples/bridge', [], {
  stdio: ['pipe', 'pipe', 'inherit'],
  env: { ...process.env, VIBEMON_LANG: 'ko' },
})
const queue = []
const lines = createInterface({ input: app.stdout })
lines.on('line', (s) => {
  const r = JSON.parse(s)
  const [done, fail] = queue.shift()
  if (r.error) fail(Error(r.error))
  else done(r.value)
})
const query = (o) =>
  new Promise((done, fail) => {
    queue.push([done, fail])
    app.stdin.write(JSON.stringify(o) + '\n')
  })
const server = await createServer({
  mode: 'test',
  logLevel: 'error',
  server: { host: '127.0.0.1', port: 0, hmr: false },
})
await server.listen()
const b = process.env.WKTEST
  ? await webkit.launch({ executablePath: process.env.WEBKIT_EXECUTABLE })
  : await chromium.launch({ channel: 'chrome' })
const t = process.env.STUDIO_OUTPUT || 'artifacts/channel-studio'
mkdirSync(t, { recursive: true })
const p = await b.newPage({
  viewport: { width: 1280, height: 800 },
  reducedMotion: 'reduce',
})
p.setDefaultTimeout(3000)
const errors = []
p.on('pageerror', (e) => errors.push(e.message))
p.on('console', (m) => {
  if (m.type() === 'error') errors.push(m.text().slice(0, 130))
})
let locked = false
const studio = {}
let binding = 'a'.repeat(32)
const accountView = () => ({
  account: {
    available: true,
    signedIn: !locked,
    name: 'Studio',
    email: '',
    provider: '',
    waiting: false,
  },
  server: 'ok',
  accounts: locked
    ? []
    : [
        { channel: 'threads', state: 'linked', handle: 'maker', binding },
        {
          channel: 'x',
          state: 'linked',
          handle: 'lab',
          binding: 'b'.repeat(32),
        },
      ],
  studio: locked ? {} : studio,
  posts: [],
  linking: '',
  sending: '',
  message: '',
})
await p.exposeFunction('crewTest', async (arg) => {
  if (arg.op === 'shell') {
    if (arg.operation === 'account') return accountView()
    if (arg.operation === 'snsRefresh') return null
    if (arg.operation === 'studioSave') {
      const { scope, rev, data } = JSON.parse(arg.value)
      assert.equal(rev, studio[scope]?.rev || 0)
      return (studio[scope] = { rev: rev + 1, data })
    }
  }
  const out = await query(arg)
  if (out?.live) {
    out.live.sample = false
    out.setup = out.done
    if (process.env.STUDIO_WINDOWS) out.platform = 'windows'
  }
  return out
})
const click = async (k) =>
  p
    .locator('[data-do="' + k + '"]:visible')
    .first()
    .click()
// The start page is my board now, so each screen here is opened by its name.
const route = async (page, mark) => {
  await p.waitForSelector('.boardHost')
  await p.evaluate((c) => dispatchEvent(new CustomEvent('buddy-route', { detail: c })), page)
  await p.waitForSelector(mark)
}
/** The one account's settings reached this revision. */
const saved = async (rev) => {
  for (let i = 0; i < 30 && Object.values(studio)[0]?.rev !== rev; i++) await p.waitForTimeout(100)
  assert.deepEqual(Object.values(studio).map((s) => s.rev), [rev])
}
const shot = async (n) => {
  await p.waitForTimeout(300)
  await p.screenshot({ path: t + '/' + n + '.png' })
}
try {
  await p.goto(server.resolvedUrls.local[0])
  await p.waitForSelector('.boardHost')
  await route('direction', '.cm-settings')
  assert.equal(await p.locator('.cm-copy').count(), 0, 'no copied post is left')
  await click('cmExample:0')
  await p.locator('[name=cm-project]').first().check()
  const goal = await p.locator('.cm-settings textarea').first().inputValue()
  assert(goal.trim(), 'an example fills the purpose')
  await shot('rules')
  await p.fill('#cm-bio', '혼자 앱을 만들어 온 7년')
  await click('cmSave')
  await saved(1)
  const kept = Object.values(studio)[0].data
  assert.equal(kept.rules.goal, goal.trim(), 'the direction is saved')
  assert.equal(kept.voice.bio, '혼자 앱을 만들어 온 7년', 'the background is saved with it')
  await shot('saved')
  await p.reload()
  await route('direction', '.cm-settings')
  assert.equal(await p.locator('.cm-settings textarea').first().inputValue(), goal)
  binding = 'c'.repeat(32)
  await p.reload()
  await route('direction', '.cm-settings')
  assert.notEqual(await p.locator('.cm-settings textarea').first().inputValue(), goal, 'another account starts fresh')
  locked = true
  await p.reload()
  await p.waitForSelector('.startPC')
  assert.equal(await p.locator('.cm-settings,[data-do="step:1"]').count(), 0)
  await shot('login')
  assert.equal(await p.locator('[data-do="login:google"]').count(), 1)
  assert.equal(await p.locator('[data-do="number"]').count(), 1)
  assert.deepEqual(errors, [])
  console.log('PASS direction, voice, another account and signed out', errors)
} catch (e) {
  console.log('FAIL', e.stack.slice(0, 500), errors.slice(0, 6))
  await shot('err')
  process.exitCode = 1
} finally {
  await b.close()
  app.kill()
  await server.close()
}
