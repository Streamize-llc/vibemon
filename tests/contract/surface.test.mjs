import { test } from 'node:test'
import { strict as assert } from 'node:assert'
import { readFileSync, readdirSync, existsSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import Ajv from 'ajv'
const read = (p) => readFileSync(p, 'utf8')
const json = (p) => JSON.parse(read(p))
const validate = new Ajv({ strict: true })
const schemas = Object.fromEntries(
  ['packet', 'request', 'response', 'report'].map((name) => [
    name,
    validate.compile(json('contracts/v1/' + name + '.schema.json')),
  ]),
)
test('v1 portable examples match strict schema, extra fields anywhere are rejected', () => {
  execFileSync(process.execPath, ['scripts/contracts.mjs'])
  for (const [name, check] of Object.entries(schemas)) {
    const entry = json('contracts/fixtures/' + name + '.json')
    assert(check(entry), JSON.stringify(check.errors))
    assert.equal(check({ ...entry, secret: 'synthetic' }), false)
  }
  const request = json('contracts/fixtures/request.json')
  for (const field of [
    'token',
    'authorization',
    'file',
    'user',
    'providerUrl',
    'shell',
    'session',
    'prompt',
  ]) {
    const forged = { ...request, approval: { ...request.approval, [field]: 'denied' } }
    assert.equal(schemas.request(forged), false)
  }
  const response = json('contracts/fixtures/response.json')
  for (const invalid of [
    'https://x.com.attacker.example/user/status/1',
    'http://x.com/sample/status/1',
    'javascript:noop',
    'file:///tmp/post',
  ])
    assert(!schemas.response({ ...response, url: invalid }))
  assert(!schemas.response({ ...response, metrics: { unknown: 1 } }))
  assert(!schemas.request({ op: 'detach' }))
  assert(!schemas.request({ op: 'receipt', metrics: true, id: '../secret' }))
  assert(!schemas.report({ ...json('contracts/fixtures/report.json'), result: { kind: 'released' } }))
})
test('actual Rust approvals, attachments and receipts match the public shape', () => {
  const bin = join(
    process.env.CARGO_TARGET_DIR || 'target',
    'debug',
    'examples',
    process.platform === 'win32' ? 'contract.exe' : 'contract',
  )
  assert(existsSync(bin), 'Build Rust examples before running contract tests')
  const connections = [
    {
      id: 'a'.repeat(64),
      channel: 'x',
      display: '@synthetic',
      writable: true,
      version: 1,
      media: true,
    },
    {
      id: 'b'.repeat(64),
      channel: 'threads',
      display: '@example',
      writable: true,
      version: 4,
      media: false,
    },
  ]
  const fixture = json('contracts/fixtures/response.json')
  return import('node:child_process').then(async ({ spawn }) => {
    const { createInterface } = await import('node:readline')
    const { once } = await import('node:events')
    const tool = spawn(bin, [], { stdio: ['pipe', 'pipe', 'inherit'] })
    const done = once(tool, 'close')
    try {
      const out = createInterface({ input: tool.stdout })[Symbol.asyncIterator]()
      tool.stdin.write(JSON.stringify(connections) + '\n')
      const values = JSON.parse((await out.next()).value)
      assert.equal(values.length, 2)
      const replies = values.map((v, i) => {
        assert(schemas.request(v), JSON.stringify(schemas.request.errors))
        assert.equal(v.approval.channel, connections[i].channel)
        if (i === 0) assert.equal(Buffer.from(v.image, 'base64').subarray(1, 4).toString(), 'PNG')
        else assert.equal(v.image, null)
        const reply = { ...fixture, jobId: String(i + 1).repeat(64), requestId: v.approval.requestId }
        assert(schemas.response(reply))
        return reply
      })
      tool.stdin.end(JSON.stringify(replies) + '\n')
      const receipts = JSON.parse((await out.next()).value)
      assert.equal(receipts.length, 2)
      assert(receipts.every((r) => r.status === 'linkPending' && r.url === null && r.hasId))
      assert.equal((await done)[0], 0)
    } finally {
      tool.kill()
    }
  })
})
test('no window is made before the app can answer its page', () => {
  // Windows answers the first page while it makes the second window, so both
  // are made at the end of the start. The Mac list replaces the common one.
  for (const file of ['src-tauri/tauri.conf.json', 'src-tauri/tauri.macos.conf.json'])
    assert(
      json(file).app.windows.every((w) => w.create === false),
      file,
    )
  const shell = readFileSync('src-tauri/src/shell.rs', 'utf8')
  const made = shell.indexOf('WebviewWindowBuilder::from_config')
  assert(made > 0)
  for (const held of ['Shell {', 'online::Online::new', 'upgrade::Upgrades::new', 'open.clone()'])
    assert(shell.indexOf(`app.manage(${held}`) < made, held)
})
test('offline windows have no remote, file, shell or unrestricted IPC capability', () => {
  const config = json('src-tauri/tauri.conf.json')
  const caps = json('src-tauri/capabilities/main.json')
  assert.deepEqual(caps.windows, ['main', 'pop', 'own-*'])
  assert.deepEqual(
    config.app.windows.map((w) => w.label),
    ['main', 'pop'],
  )
  assert.deepEqual(
    json('src-tauri/tauri.macos.conf.json').app.windows.map((w) => w.label),
    ['main', 'pop'],
  )
  assert.equal(caps.remote, undefined)
  assert.deepEqual(
    caps.permissions.slice().sort(),
    ['core:event:allow-listen', 'core:event:allow-unlisten', 'core:window:allow-start-dragging'].sort(),
  )
  assert.equal(config.app.withGlobalTauri, false)
  const csp = config.app.security.csp
  assert(
    csp.includes("script-src 'self'") &&
      csp.includes("form-action 'none'") &&
      !csp.includes('unsafe-eval'),
  )
  assert(!csp.includes('*') && !csp.includes('https:'))
  assert.equal(config.bundle.windows.nsis.installMode, 'currentUser')
  assert.equal(config.plugins.updater.requireSignedVersion, true)
  assert.deepEqual(config.plugins.updater.endpoints, [])
  assert.equal(config.plugins.updater.pubkey, '')
  const flat = (dir) =>
    readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
      entry.isDirectory() ? flat(join(dir, entry.name)) : [join(dir, entry.name)],
    )
  const production = flat('dist')
    .filter((s) => /\.(m?js|css|html)$/.test(s))
    .map(read)
    .join('')
  assert(!production.includes('crewTest'), 'Test adapter should be tree-shaken')
  assert(!production.includes('localhost:1420'))
  assert(
    !/api\.x\.com|graph\.threads\.net|x\.com\/i\/oauth|api\.anthropic\.com|api\.openai\.com|sk-ant-oat|auth\.json/.test(
      production,
    ),
  )
  assert(
    !/thread\/resume|turn\/start|item\/commandExecution\/requestApproval/.test(
      read('crates/providers/src/history.rs'),
    ),
  )
  assert(
    !/auth\.json|\.credentials\.json|query\(|createSession\(/.test(read('readers/claude/reader.mjs')),
  )
})
test('the window of a plugin can ask for little and never for an account or a post', () => {
  const shell = read('src-tauri/src/shell.rs')
  const list = shell.match(/const OF_OWN: \[&str; \d+\] = \[([^\]]*)\]/)
  assert.deepEqual(
    [...list[1].matchAll(/"(\w+)"/g)].map((m) => m[1]).sort(),
    ['account', 'main', 'minimize', 'pluginKeep', 'pluginWindow', 'pluginWork', 'ready', 'resumeText', 'zoom'],
  )
  // Both ways into the app ask first which window it is.
  const body = (name) => shell.slice(shell.indexOf(`async fn ${name}(`) + 1 || shell.indexOf(`fn ${name}(`)).slice(0, 700)
  assert.match(body('shell_action'), /guard\(&window\)\?;\s*require\(\s*!own\(&window\) \|\| OF_OWN\.contains/)
  assert.match(body('act'), /guard\(&window\)\?;\s*require\(\s*!own\(&window\) \|\| matches!\(&action, Action::Board/)
})
test('all client social traffic is routed through the VibeMon gateway', () => {
  const path = 'crates/providers/src/api.rs'
  assert.match(read(path), /\/functions\/v1\/api\/desktop\/v1/)
  for (const base of [
    'src-tauri/src',
    'crates/providers/src',
    'crates/buddy/src',
    'ui/src',
    'readers/claude',
  ]) {
    for (const item of readdirSync(base, { withFileTypes: true })) {
      if (!item.isFile()) continue
      const src = read(join(base, item.name))
      assert(
        !/api\.x\.com|graph\.threads\.net|\/i\/oauth2\/authorize|\/oauth2\/token|twitter\.com\/i\/oauth2/.test(
          src,
        ),
        item.name,
      )
    }
  }
})
test('the session reader works offline and keeps test hooks out of the shipped screens', () => {
  // The crate that reads local session files has no way to send them anywhere.
  const manifest = read('crates/buddy/Cargo.toml')
  assert(!/reqwest|ureq|hyper|tokio|curl|tungstenite|socket/.test(manifest), 'no network client')
  for (const item of readdirSync('crates/buddy/src')) {
    const src = read(join('crates/buddy/src', item))
    assert(!/TcpStream|UdpSocket|std::net|std::process|Command::new/.test(src), item)
  }
  // Screens reach the app through a fixed set of commands and nothing else.
  const bridge = read('ui/src/bridge.ts')
  const names = [...bridge.matchAll(/(?:call<[^>]+>|invoke)\(\s*["']([a-z_]+)["']/g)].map((m) => m[1])
  assert.deepEqual([...new Set(names)].sort(), ['act', 'load', 'report_error', 'shell_action', 'smoke_verified'])
  // Folders such as locales hold data, not code.
  for (const item of readdirSync('ui/src', { withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => e.name)) {
    if (item === 'bridge.ts') continue
    assert(
      !/@tauri-apps|fetch\(|XMLHttpRequest|WebSocket|eval\(/.test(read(join('ui/src', item))),
      item,
    )
  }
})
