// Shows plugin pages as a coding tool gets to see them, and says what the app
// finds wrong with each. For judging the design rules without the app: the
// pages come from files, the week in them is made up.
//
//   node scripts/proof.mjs <folder for the pictures> <page.html or an answer.json> …
//
// SCREENS_WEBKIT=<path of a WebKit> draws with the engine the Mac app uses.
// Build the stand-in first: cargo build --locked -p vibemon-desktop --example bridge
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { spawn } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { basename, join } from 'node:path'

const [out, ...files] = process.argv.slice(2)
mkdirSync(out, { recursive: true })
const exe = join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'examples', process.platform === 'win32' ? 'bridge.exe' : 'bridge')
const server = await createServer({ mode: 'test', logLevel: 'error', server: { host: '127.0.0.1', port: 0, strictPort: false, hmr: false } })
await server.listen()
const safari = process.env.SCREENS_WEBKIT
const browser = safari ? await webkit.launch({ executablePath: safari }) : await chromium.launch().catch(() => chromium.launch({ channel: 'chrome' }))
const app = spawn(exe, [], { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, VIBEMON_LANG: 'ko' } })
const queue = []
createInterface({ input: app.stdout }).on('line', (s) => {
  const data = JSON.parse(s)
  const [done, fail] = queue.shift()
  if (data.error) fail(new Error(data.error))
  else done(data.value)
})
const query = (o) => new Promise((done, fail) => (queue.push([done, fail]), app.stdin.write(JSON.stringify(o) + '\n')))
const pages = files.map((file, i) => {
  const text = readFileSync(file, 'utf8')
  const made = file.endsWith('.json') ? JSON.parse(text) : { html: text }
  return { id: 'proof-' + i, name: basename(file).replace(/\.\w+$/, ''), html: made.html, free: !!made.free, lang: made.lang === 'en' ? 'en' : 'ko', full: made.html.includes('full') }
})
for (const p of pages)
  await query({ op: 'act', action: { op: 'board', change: { do: 'new', id: p.id, base: 'file', name: p.name, html: p.html, free: p.free, scope: 'all', fresh: 'open', span: 1, say: '', chips: [] } } })
const page = await (await browser.newContext({ viewport: { width: 1230, height: 800 }, locale: 'ko-KR', timezoneId: 'Asia/Seoul' })).newPage()
page.on('pageerror', (e) => console.log('ERROR', e.message))
await page.exposeFunction('crewTest', query)
await page.goto(server.resolvedUrls.local[0])
await page.waitForSelector('.mainHost')
for (const p of pages) {
  const started = Date.now()
  const { proof, seen } = await page.evaluate(async ({ id, lang, full }) => {
    const { check, photos } = await import('/src/board/runner.ts')
    const [proof, seen] = await Promise.all([check(`/own/${id}/0`, 1, lang, full, { invented: true }), photos(`/own/${id}/0`, 1, lang, full)])
    return { proof, seen }
  }, p)
  seen.forEach((url, i) => writeFileSync(join(out, `${p.name}-${i ? 'full' : 'card'}.png`), Buffer.from(url.split(',')[1], 'base64')))
  console.log(p.name, `${Date.now() - started} ms`, seen.map((x) => Math.round(x.length / 1365) + ' KB').join(' '), JSON.stringify({ here: proof.here, look: proof.look, phone: proof.phone }))
}
await browser.close()
await server.close()
app.kill()
process.exit(0)
