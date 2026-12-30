// Opt-in macOS test of the packaged relay with two installed CLI processes.
// No personal profiles, external models, service keys, account grants, or SNS.
// Only a fixed synthetic response is available at an ephemeral loopback port.
import assert from 'node:assert/strict'
import { openInspection } from '../tests/e2e/installed.mjs'
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import {
  copyFileSync,
  existsSync,
  readFileSync,
  writeFileSync,
  realpathSync,
  readdirSync,
  mkdtempSync,
  mkdirSync,
  symlinkSync,
  rmSync,
  lstatSync,
} from 'node:fs'
import { createServer } from 'node:http'
import { homedir } from 'node:os'
import { dirname, join, basename, resolve } from 'node:path'

assert.equal(process.platform, 'darwin')
assert.equal(process.arch, 'arm64')
const json = JSON.stringify
const marker = 'CLI_PRIVATE_PROMPT'
const answer = 'CLI_PRIVATE_REPLY'
const helper = resolve('target/release/bundle/macos/VibeMon.app/Contents/MacOS/vibemon-relay')
const hash = (p) => createHash('sha256').update(readFileSync(p)).digest('hex')
assert(lstatSync(helper).isFile(), 'Run npm run package first')
const relayHash = hash(helper)
assert.equal(relayHash, hash('target/release/vibemon-relay'))
const test = execFileSync(
  'cargo',
  ['test', '--locked', '-p', 'vibemon-desktop', '--test', 'local', '--no-run', '--message-format=json'],
  { encoding: 'utf8', maxBuffer: 16e6 },
)
  .trim()
  .split('\n')
  .map((s) => JSON.parse(s))
  .find((t) => t.executable && t.target.name === 'local')?.executable
assert(test)
const find = (t) => execFileSync('/usr/bin/which', [t], { encoding: 'utf8' }).trim()
const launcher = realpathSync(find('codex'))
const codex = realpathSync(
  basename(launcher) === 'codex.js'
    ? resolve(
        dirname(launcher),
        '../node_modules/@openai/codex-darwin-arm64/vendor/aarch64-apple-darwin/bin/codex',
      )
    : launcher,
)
const claude = realpathSync(
  existsSync(join(homedir(), '.local/bin/claude')) ? join(homedir(), '.local/bin/claude') : find('claude'),
)
for (const p of [codex, claude]) {
  assert(lstatSync(p).isFile() && ['claude', 'codex'].includes(basename(p)))
}
for (const p of [
  '/etc/codex/hooks.json',
  '/etc/codex/config.toml',
  '/etc/codex/requirements.toml',
  '/etc/codex/managed_config.toml',
  '/Library/Application Support/ClaudeCode/managed-settings.json',
  '/Library/Managed Preferences/com.anthropic.claudecode.plist',
]) {
  assert(!existsSync(p), 'Use an unmanaged isolated test system')
}
const home = realpathSync(mkdtempSync('/private/tmp/vmh-'))
assert.match(home, /^\/private\/tmp\/vmh-[A-Za-z0-9]{6}$/)
const co = join(home, '.codex'),
  cl = join(home, '.claude'),
  tools = join(home, '앱 Tools')
const cwd = join(home, '한글 synthetic'),
  other = cwd + '-excluded',
  relay = join(tools, 'vibemon-relay')
const testExe = join(home, 'local-test')
const config = join(co, 'config.toml'),
  hooks = join(co, 'hooks.json'),
  settings = join(cl, 'settings.json')
const records = [],
  calls = [],
  failures = []
const COUNT = { input_tokens: 53, output_tokens: 9 }
const create = (path, body) => {
  assert(path.startsWith(home + '/'))
  writeFileSync(path, body, { flag: 'wx', mode: 0o600 })
}
const server = createServer(async (req, res) => {
  try {
    assert.equal(req.socket.remoteAddress, '127.0.0.1')
    assert.equal(req.method, 'POST')
    const chunks = []
    let n = 0
    for await (const bytes of req) {
      n += bytes.length
      assert(n <= 4 * 1024 * 1024)
      chunks.push(bytes)
    }
    const payload = JSON.parse(Buffer.concat(chunks))
    const pathname = new URL(req.url, 'http://127.0.0.1').pathname
    if (pathname === '/v1/logs') {
      // Do not persist whole telemetry exports or account attributes, even in a fixture.
      const keys = new Set([
        'event.name',
        'session.id',
        'request_id',
        'input_tokens',
        'cache_read_tokens',
        'cache_creation_tokens',
        'output_tokens',
      ])
      for (const item of payload.resourceLogs)
        for (const scope of item.scopeLogs) {
          for (const row of scope.logRecords) {
            const attributes = row.attributes.filter((a) => keys.has(a.key))
            if (attributes.some((a) => a.key === 'event.name' && a.value.stringValue === 'api_request')) {
              records.push({ attributes, timeUnixNano: row.timeUnixNano })
            }
          }
        }
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end('{}')
      return
    }
    assert(json(payload).includes(marker))
    assert(payload.stream)
    const messages = []
    const push = (type, data = {}) =>
      messages.push('event: ' + type + '\ndata: ' + json({ type, ...data }) + '\n\n')
    if (pathname === '/v1/messages') {
      assert.equal(req.headers.authorization, 'Bearer fixture-only')
      calls.push('claude')
      const usage = {
        input_tokens: 43,
        output_tokens: 9,
        cache_creation_input_tokens: 4,
        cache_read_input_tokens: 6,
      }
      const message = {
        id: 'msg_synthetic',
        type: 'message',
        role: 'assistant',
        content: [],
        model: payload.model,
        stop_reason: null,
        stop_sequence: null,
        usage: { ...usage, output_tokens: 0 },
      }
      push('message_start', { message })
      push('content_block_start', { index: 0, content_block: { type: 'text', text: '' } })
      push('content_block_delta', { index: 0, delta: { type: 'text_delta', text: answer } })
      push('content_block_stop', { index: 0 })
      push('message_delta', { delta: { stop_reason: 'end_turn', stop_sequence: null }, usage })
      push('message_stop')
    } else {
      assert.equal(pathname, '/v1/responses')
      assert(!req.headers.authorization)
      calls.push('codex')
      const base = {
        id: 'resp_fixture',
        object: 'response',
        created_at: Math.floor(Date.now() / 1000),
        status: 'in_progress',
        output: [],
        model: payload.model,
      }
      push('response.created', { response: base })
      const start = {
        type: 'message',
        role: 'assistant',
        id: 'msg_1',
        phase: 'final_answer',
        status: 'in_progress',
        content: [],
      }
      push('response.output_item.added', { output_index: 0, item: start })
      push('response.output_text.delta', {
        output_index: 0,
        content_index: 0,
        item_id: start.id,
        delta: answer,
      })
      const item = {
        ...start,
        status: 'completed',
        content: [{ type: 'output_text', annotations: [], text: answer }],
      }
      push('response.output_item.done', { output_index: 0, item })
      const usage = {
        ...COUNT,
        total_tokens: 62,
        input_tokens_details: { cached_tokens: 6 },
        output_tokens_details: { reasoning_tokens: 0 },
      }
      push('response.completed', { response: { ...base, status: 'completed', output: [item], usage } })
    }
    res.writeHead(200, { 'content-type': 'text/event-stream', 'request-id': 'req-loopback-fixture' })
    res.end(messages.join(''))
  } catch (e) {
    failures.push('Unexpected local request')
    res.writeHead(400)
    res.end()
  }
})
const active = new Set()
function start(program, args, dir, extra = {}, port) {
  const env = {
    HOME: home,
    TMPDIR: join(home, 'tmp'),
    USER: 'fixture',
    LOGNAME: 'fixture',
    LANG: 'en_US.UTF-8',
    SHELL: '/bin/sh',
    PATH: '/usr/bin:/bin:/usr/sbin:/sbin',
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: '/dev/null',
    GIT_TERMINAL_PROMPT: '0',
    CODEX_HOME: co,
    CLAUDE_CONFIG_DIR: cl,
    CI: '1',
    DISABLE_TELEMETRY: '1',
    DISABLE_ERROR_REPORTING: '1',
    DISABLE_AUTOUPDATER: '1',
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: '1',
    NO_COLOR: '1',
    TERM: 'dumb',
    CLAUDE_CODE_DISABLE_AUTO_MEMORY: '1',
    ...extra,
  }
  const denied = [
    'com.apple.securityd',
    'com.apple.securityd.xpc',
    'com.apple.securityd.system',
    'com.apple.securityd.cloudkeychainproxy3',
    'com.apple.coreservices.appleevents',
  ]
  let policy = '(version 1)(allow default)(deny network*)'
  if (port) {
    assert.equal(server.address().port, port)
    policy += '(allow network-outbound (remote ip "localhost:' + port + '"))'
  }
  policy += '(deny mach-lookup ' + denied.map((s) => '(global-name ' + json(s) + ')').join(' ') + ')'
  policy +=
    '(deny file-read* file-write* (subpath ' +
    json(homedir()) +
    '))(deny file-write* (subpath "/"))(allow file-write* (subpath ' +
    json(home) +
    ')(literal "/dev/null"))'
  for (const exe of [codex, claude]) policy += '(allow file-read* (literal ' + json(exe) + '))'
  const child = spawn('/usr/bin/sandbox-exec', ['-p', policy, program, ...args], {
    env,
    cwd: dir,
    detached: true,
    stdio: ['pipe', 'pipe', 'pipe'],
  })
  active.add(child)
  const done = once(child, 'close').then(([code]) => {
    active.delete(child)
    return code
  })
  const timer = setTimeout(() => terminate(child), program === testExe ? 120000 : 35000)
  void done.finally(() => clearTimeout(timer))
  let out = ''
  child.stdout.setEncoding('utf8')
  child.stdout.on('data', (b) => {
    out += b
    if (out.length > 4e6) terminate(child)
  })
  if (program === testExe)
    child.stderr.on('data', (b) =>
      process.stderr.write(b.toString().replaceAll(home, '<temp>').replaceAll(homedir(), '<user>')),
    )
  else child.stderr.resume()
  return { child, done, out: () => out }
}
function terminate(child) {
  if (active.has(child))
    try {
      process.kill(-child.pid, 'SIGKILL')
    } catch {}
}
async function waitFor(proc, ready, deadlineMs = 16000) {
  const until = Date.now() + deadlineMs
  while (!ready()) {
    if (!active.has(proc.child) || Date.now() > until)
      throw Error('Isolated test did not acknowledge its stage')
    await new Promise((r) => setTimeout(r, 30))
  }
}
async function exec(program, args, dir, extra, port) {
  const proc = start(program, args, dir, extra, port)
  proc.child.stdin.end()
  const result = await proc.done
  assert.equal(result, 0, basename(program) + ' exited with status ' + result)
  return proc.out()
}

const events = [
  'SessionStart',
  'UserPromptSubmit',
  'PostToolUse',
  'PermissionRequest',
  'PostModelRequest',
  'Stop',
  'Interrupt',
  'SessionEnd',
]
async function readHooks() {
  const proc = start(codex, ['app-server', '--listen', 'stdio://'], cwd)
  const rpc = (method, params, id) => proc.child.stdin.write(json({ method, params, id }) + '\n')
  function result(id) {
    const line = proc
      .out()
      .split('\n')
      .slice(0, -1)
      .map((s) => JSON.parse(s))
      .find((x) => x.id === id && !x.method)
    if (line?.error) throw Error('Unsupported read-only RPC')
    return line?.result
  }
  rpc(
    'initialize',
    { clientInfo: { name: 'vibemon_fixture', version: '0.1.0' }, capabilities: { experimentalApi: false } },
    1,
  )
  await waitFor(proc, () => result(1))
  assert.equal(result(1).codexHome, co)
  rpc('initialized', {})
  rpc('hooks/list', { cwds: [cwd] }, 2)
  await waitFor(proc, () => result(2))
  const data = result(2).data
  proc.child.stdin.end()
  assert.equal(await proc.done, 0)
  assert.equal(data.length, 1)
  assert.equal(data[0].cwd, cwd)
  return data[0].hooks
}
const read = (p) => JSON.parse(readFileSync(p, 'utf8'))
const queued = () => {
  const pending = join(home, 'Library/Application Support/com.vibemon.crew/pending')
  if (!existsSync(pending)) return []
  const rows = readdirSync(pending)
    .filter((s) => s.endsWith('.event'))
    .map((f) => read(join(pending, f)))
  const payload = json(rows)
  for (const input of [home, marker, answer, 'fixture-only', 'req-loopback-fixture'])
    assert(!payload.includes(input))
  return rows.map((p) => p.signal.source + '.' + p.signal.kind).sort()
}
let browser
try {
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  const port = server.address().port
  const url = 'http://127.0.0.1:' + port
  for (const p of [cl, co, cwd, other, tools, join(home, 'tmp')]) mkdirSync(p, { mode: 0o700 })
  create(join(home, '.vibemon-isolated'), 'fixture')
  const toml = [
    'cli_auth_credentials_store = "file"',
    'model = "gpt-5.4"',
    'model_provider = "localtest"',
    '[model_providers.localtest]',
    'name = "synthetic"',
    'base_url = ' + json(url + '/v1'),
    'wire_api = "responses"',
    'request_max_retries = 0',
    'stream_max_retries = 0',
    '[analytics]',
    'enabled = false',
    '',
  ].join('\n')
  create(config, toml)
  copyFileSync(helper, relay)
  copyFileSync(test, testExe)
  symlinkSync(codex, join(tools, 'codex'))
  symlinkSync(claude, join(tools, 'claude'))
  // Model a desktop launch without a login shell. Test a priority conflict
  // using real binaries behind links in the temporary fixture only.
  for (const version of ['v9.9.9', 'v26.11.1']) {
    const bin = join(home, '.nvm/versions/node', version, 'bin')
    mkdirSync(bin, { recursive: true })
    symlinkSync(codex, join(bin, 'codex'))
  }
  mkdirSync(join(home, '.local/bin'), { recursive: true })
  symlinkSync(claude, join(home, '.local/bin/claude'))
  assert.equal(hash(relay), relayHash)
  const version = async (p) => (await exec(p, ['--version'], cwd)).trim().match(/\d+\.\d+\.\d+/)[0]
  const versions = { codex: await version(codex), claude: await version(claude) }
  assert.deepEqual(versions, { codex: '0.177.4', claude: '2.1.352' })
  const app = start(testExe, ['--exact', '--ignored', '--nocapture', 'installed::hooks_to_handoff'], home)
  // Setup runs the signed-out probe through both the discovered path and
  // the manually selected path. Each CLI enforces its own short timeouts.
  await waitFor(app, () => app.out().includes('DESKTOP_STAGE configured'), 45000)
  browser = await openInspection(
    (name) => read(join(home, name + '.json')),
    async (from, to) => {
      app.child.stdin.write(from + '\n')
      await waitFor(app, () => app.out().includes('DESKTOP_STAGE ' + to))
    },
  )
  // Check *all* command definitions and hashes. Never trust anything from a
  // real home, another layer, the network, or a caller-supplied command.
  const command = "'" + relay + "' codex"
  const codexSettings = read(hooks).hooks
  assert.deepEqual(Object.keys(codexSettings).sort(), [...events].sort())
  for (const ev of events) {
    assert.deepEqual(codexSettings[ev], [{ hooks: [{ type: 'command', timeout: 2, command }] }])
  }
  const cc = read(settings).hooks
  assert.equal(Object.keys(cc).length, 14)
  for (const group of Object.values(cc))
    assert.deepEqual(group, [{ hooks: [{ type: 'command', timeout: 2, command: relay, args: ['claude'] }] }])
  const initial = await readHooks()
  assert.equal(initial.length, 8)
  const names = events.map((s) => s[0].toLowerCase() + s.slice(1)).sort()
  assert.deepEqual(initial.map((x) => x.eventName).sort(), names)
  const fixtureConfig = []
  for (const h of initial) {
    assert(h.source === 'user' && h.sourcePath === hooks && h.enabled === true && !h.isManaged)
    assert.equal(h.command, command)
    assert.equal(h.timeoutSec, 2)
    assert.equal(h.trustStatus, 'untrusted')
    assert(h.key.startsWith(hooks + ':') && /^[a-z_]+:0:0$/.test(h.key.slice(hooks.length + 1)))
    assert.match(h.currentHash, /^sha256:[0-9a-f]{64}$/)
    fixtureConfig.push('[hooks.state.' + json(h.key) + ']\ntrusted_hash = ' + json(h.currentHash) + '\n')
  }
  const runCodex = async (dir) => {
    const out = await exec(
      codex,
      ['exec', '--skip-git-repo-check', '--sandbox', 'read-only', '--ephemeral', '--json', marker],
      dir,
      {},
      port,
    )
    assert(out.includes(answer), 'Expected test response from the loopback endpoint')
  }
  const runClaude = async (dir) => {
    const out = await exec(
      claude,
      [
        '--print',
        '--setting-sources',
        'user',
        '--strict-mcp-config',
        '--mcp-config',
        '{"mcpServers":{}}',
        '--tools',
        '',
        '--output-format',
        'json',
        '--no-session-persistence',
        marker,
      ],
      dir,
      {
        ANTHROPIC_BASE_URL: url,
        ANTHROPIC_AUTH_TOKEN: 'fixture-only',
        CLAUDE_CODE_ENABLE_TELEMETRY: '1',
        OTEL_LOGS_EXPORTER: 'otlp',
        OTEL_METRICS_EXPORTER: 'none',
        OTEL_TRACES_EXPORTER: 'none',
        OTEL_EXPORTER_OTLP_ENDPOINT: url,
        OTEL_EXPORTER_OTLP_PROTOCOL: 'http/json',
        OTEL_LOGS_EXPORT_INTERVAL: '150',
        OTEL_BLRP_SCHEDULE_DELAY: '100',
        OTEL_LOG_USER_PROMPTS: '0',
      },
      port,
    )
    assert.equal(JSON.parse(out).result, answer)
  }
  await runCodex(cwd)
  assert.deepEqual(queued(), [])
  // Represent a test user's deliberate review only in this generated test
  // profile. The application never sets CLI trust or bypasses the prompt.
  assert.equal(realpathSync(config), config)
  assert.equal(readFileSync(config, 'utf8'), toml)
  assert.equal(hash(relay), relayHash)
  writeFileSync(config, toml + fixtureConfig.join('\n'))
  const trusted = await readHooks()
  assert.equal(trusted.length, initial.length)
  assert(
    trusted.every(
      (h) =>
        h.trustStatus === 'trusted' &&
        initial.some((i) => h.key === i.key && h.currentHash === i.currentHash),
    ),
  )
  await runCodex(other)
  await runClaude(other)
  assert.deepEqual(queued(), [])
  await runCodex(cwd)
  const codexKinds = ['start', 'prompt', 'usage', 'stop', 'end'].map((x) => 'codex.' + x).sort()
  assert.deepEqual(queued(), codexKinds)
  await runClaude(cwd)
  const claudeKinds = ['start', 'prompt', 'stop', 'end'].map((x) => 'claude.' + x).sort()
  assert.deepEqual(queued(), [...codexKinds, ...claudeKinds].sort())
  assert.equal(records.length, 2)
  assert.deepEqual(calls, ['codex', 'codex', 'claude', 'codex', 'claude'])
  assert.deepEqual(failures, [])
  create(join(home, 'consented.json'), json({ resourceLogs: [{ scopeLogs: [{ logRecords: records }] }] }))
  const ui = await browser.received()
  app.child.stdin.end('received\n')
  const result = await app.done
  const output = app
    .out()
    .split('\n')
    .find((x) => x.startsWith('INSTALLED_FLOW '))
  assert.equal(result, 0, 'Desktop did not validate the CLI round trip')
  assert(output && app.out().includes('1 passed'))
  assert.deepEqual(queued(), [])
  for (const path of [hooks, settings]) assert.deepEqual(read(path).hooks, {})
  assert.equal((await readHooks()).length, 0)
  assert.deepEqual(failures, [])
  console.log(
    'CLI_HOOKS',
    json({
      ...versions,
      relay: relayHash,
      testAccounts: true,
      external: false,
      loopbackTurns: calls.length,
      untrusted: initial.length,
      untrustedPackets: 0,
      reviewed: trusted.length,
      excludedTurns: 2,
      excludedPackets: 0,
      records: records.length,
      events: { codex: codexKinds, claude: claudeKinds },
      afterRemoval: 0,
    }),
  )
  const discovery = app.out().split('\n').find((line) => line.startsWith('CLI_DISCOVERY '))
  assert(discovery)
  const states = app.out().split('\n').find((line) => line.startsWith('CLI_STATE '))
  assert(states)
  console.log(states)
  console.log(discovery)
  console.log(output)
  console.log('CLI_UI', json(ui))
} finally {
  try {
    await browser?.close()
  } finally {
    for (const child of active) terminate(child)
    server.closeAllConnections()
    server.close()
    rmSync(home, { recursive: true, force: true })
  }
}
