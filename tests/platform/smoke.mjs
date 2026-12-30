import { spawnSync } from 'node:child_process'
import { resolve, join } from 'node:path'
import { tmpdir } from 'node:os'
import { readFileSync, statSync, rmSync, mkdtempSync } from 'node:fs'
import { createHash, randomBytes } from 'node:crypto'
import assert from 'node:assert/strict'
const win = process.platform === 'win32'
const bin = resolve(
  process.argv[2] || 'target/release/bundle/macos/VibeMon.app/Contents/MacOS/vibemon-desktop',
)
const folder = resolve(bin, '..')
const relay = join(folder, win ? 'vibemon-relay.exe' : 'vibemon-relay')
const reader = join(folder, ...(win ? [] : ['..', 'Resources']), 'readers', 'claude', 'reader.mjs')
const sha = (file) => createHash('sha256').update(readFileSync(file)).digest('hex')
assert(statSync(bin).size > 100000)
assert(statSync(relay).size > 10000)
assert.equal(sha(reader), sha('readers/claude/reader.mjs'))
const nonce = randomBytes(16).toString('hex')
const resultPath = join(tmpdir(), 'crew-render-' + nonce + '.json')
const data = mkdtempSync(join(tmpdir(), 'crew-browser-'))
const smoke = spawnSync(bin, ['--smoke'], {
  env: { ...process.env, CREW_SMOKE_NONCE: nonce, WEBVIEW2_USER_DATA_FOLDER: data },
  encoding: 'utf8',
  timeout: 60000,
  stdio: ['ignore', 'pipe', 'pipe'],
})
let report
try {
  if (smoke.status !== 0) {
    const row = smoke.stdout?.match(/CREW_SMOKE (\{.*\})/)
    if (row) console.error('RENDER_FAILURE', row[1])
  }
  assert.equal(smoke.status, 0, 'An isolated native smoke test must report success before timeout')
  report = JSON.parse(readFileSync(resultPath, 'utf8'))
  assert.equal(report.platform, win ? 'windows' : 'macos')
  assert.equal(report.app, JSON.parse(readFileSync('package.json', 'utf8')).version)
  // It ends as Cmd+Q ends it, and must still save (and install an update).
  if (!win) assert.match(smoke.stdout, /CREW_SAVED/, 'Quitting from the Mac menu must save first')
  if (!win) assert.deepEqual(report, JSON.parse(smoke.stdout.match(/CREW_SMOKE (\{.*\})/)[1]))
  // The real webview drew the invented projects, both drafts and a card image,
  // with the tray item and both windows present and no stored data or history.
  const r = report.render
  assert.equal(r.entryScreens, 5, 'The native sign-in page and four setup screens must fit')
  assert.equal(report.visible, true)
  assert(r.ok && r.rendered && !r.overflow && r.width >= 900 && r.height >= 600)
  assert(r.frames > 200, 'A plugin page must be drawn inside its closed frame')
  assert(r.projects === 3 && r.drafts === 2 && r.palettes === 9 && r.png > 20000)
  assert(report.photographs > 4000, 'A drawing from a coding tool must be photographed')
  assert(report.passed && report.tray && report.windows && report.isolated && report.projects === 3)
  console.log('CREW_SMOKE', JSON.stringify(report))
} finally {
  rmSync(resultPath, { force: true })
  rmSync(data, { recursive: true, force: true, maxRetries: 12, retryDelay: 200 })
}
console.log(
  'NATIVE',
  JSON.stringify({
    os: process.platform,
    arch: process.arch,
    exit: smoke.status,
    binary: sha(bin),
    helper: sha(relay),
    reader: sha(reader),
    ack: !!report,
  }),
)
