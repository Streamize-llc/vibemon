// Release tooling. The policy and the order of steps are in docs/releasing.md.
//
//   version X.Y.Z                 set every version file and open a changelog entry
//   check [--tag vX.Y.Z]          versions agree, the changelog entry is dated
//   build --target T [--out D]    signed update packages for one target (CI)
//   build … --sign-later          the same on a computer without the signing key
//   sign D                        sign what was built that way
//   draft D --tag vX.Y.Z          verify every target, make a draft release (CI)
//   publish X.Y.Z [--rollout N] [--allow-unsigned]
//   rollout N                     share of computers offered it automatically
//   pause                         withdraw the current version, offer the previous
//   minimum X.Y.Z|none            versions below this must update before use
//   notes [--dry-run]             put the changelog's words on every offered version
//   status                        channel state and the live feed
//   init --endpoint URL           set up the public releases repository
//   readme [--dry-run]            copy the README, its pictures and PRIVACY.md to it
//
// Only `build` and `sign` read the updater signing key. Nothing here prints it.
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash, createPublicKey, verify } from 'node:crypto'
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join, posix, resolve } from 'node:path'
import { PLATFORMS, compare, feed, plain, validate } from '../packaging/releases/site.mjs'

const root = resolve(import.meta.dirname, '..')
const at = (...p) => join(root, ...p)
const read = (p) => readFileSync(at(p), 'utf8')
const fail = (message) => {
  throw Error(message)
}
export const config = () => JSON.parse(read('packaging/releases/config.json'))

/// Targets that are built for every release, and where their packages land.
export const TARGETS = {
  'aarch64-apple-darwin': { platform: 'darwin-aarch64', arch: 'aarch64', os: 'macos' },
  'x86_64-apple-darwin': { platform: 'darwin-x86_64', arch: 'x64', os: 'macos' },
  'x86_64-pc-windows-msvc': { platform: 'windows-x86_64', arch: 'x64', os: 'windows' },
}

// ---- signatures -------------------------------------------------------------

const rows = (b64) =>
  Buffer.from(b64.trim(), 'base64').toString('utf8').replace(/\r\n/g, '\n').split('\n')

/// Reads a public key as Tauri prints it: base64 of a minisign key file.
export function publicKey(b64) {
  const raw = Buffer.from((rows(b64)[1] || '').trim(), 'base64')
  if (raw.length !== 42 || raw.subarray(0, 2).toString('latin1') !== 'Ed')
    fail('Not an updater public key')
  return {
    id: raw.subarray(2, 10).toString('hex'),
    key: createPublicKey({
      key: { kty: 'OKP', crv: 'Ed25519', x: raw.subarray(10).toString('base64url') },
      format: 'jwk',
    }),
  }
}

/// Checks an updater signature the way the app does and returns its trusted
/// fields (`timestamp`, `file`, `version`). Throws on any mismatch.
export function verifySignature(pub, data, sig) {
  const { id, key } = publicKey(pub)
  const [, line, trusted, global] = rows(sig)
  if (!trusted?.startsWith('trusted comment: ')) fail('The signature has no trusted comment')
  const raw = Buffer.from(line.trim(), 'base64')
  if (raw.length !== 74) fail('The signature is malformed')
  if (raw.subarray(2, 10).toString('hex') !== id) fail('Signed with a different key')
  const alg = raw.subarray(0, 2).toString('latin1')
  const signature = raw.subarray(10)
  const message =
    alg === 'ED' ? createHash('blake2b512').update(data).digest() : alg === 'Ed' ? data : null
  if (!message || !verify(null, message, key, signature)) fail('The signature does not match the file')
  const comment = trusted.slice('trusted comment: '.length)
  if (
    !verify(
      null,
      Buffer.concat([signature, Buffer.from(comment)]),
      key,
      Buffer.from(global.trim(), 'base64'),
    )
  )
    fail('The trusted comment was changed')
  return Object.fromEntries(
    comment.split('\t').map((f) => [f.slice(0, f.indexOf(':')), f.slice(f.indexOf(':') + 1)]),
  )
}

// ---- versions and notes -------------------------------------------------------

export function versions() {
  const lock = JSON.parse(read('package-lock.json'))
  const crate = read('Cargo.lock').match(/\nname = "vibemon-desktop"\nversion = "([^"]+)"/)
  return {
    'package.json': JSON.parse(read('package.json')).version,
    'package-lock.json': lock.version,
    'package-lock.json packages': lock.packages[''].version,
    'src-tauri/tauri.conf.json': JSON.parse(read('src-tauri/tauri.conf.json')).version,
    'Cargo.toml': read('Cargo.toml').match(/\[workspace\.package\]\nversion = "([^"]+)"/)?.[1],
    'Cargo.lock': crate?.[1],
  }
}
export function version() {
  const all = versions()
  const set = new Set(Object.values(all))
  if (set.size !== 1)
    fail(
      'Version files disagree: ' +
        JSON.stringify(all) +
        '. Run: node scripts/release.mjs version X.Y.Z',
    )
  const [v] = set
  if (!plain(v)) fail(`${v} is not X.Y.Z. Release numbers have no suffix.`)
  return v
}

/// The changelog entry for a version: its heading and its text as plain
/// lines, which the app shows as the release notes.
export function notes(v, text = read('CHANGELOG.md')) {
  const lines = text.replace(/\r\n/g, '\n').split('\n')
  const start = lines.findIndex((l) => l === `## ${v}` || l.startsWith(`## ${v} `))
  if (start < 0) fail(`CHANGELOG.md has no "## ${v}" entry`)
  const end = lines.findIndex((l, i) => i > start && l.startsWith('## '))
  const body = lines
    .slice(start + 1, end < 0 ? undefined : end)
    .join('\n')
    .replace(/\*\*|`/g, '')
    .trim()
  if (!body) fail(`The CHANGELOG.md entry for ${v} is empty`)
  return { heading: lines[start], body: body.slice(0, 4000) }
}

/// A few short lines about a version in each language of the app. The update
/// screens show them; the changelog stays the full story.
export function words(v, text = read('ui/src/whatsnew.json')) {
  const all = JSON.parse(text)[v]
  for (const lang of ['en', 'ko'])
    if (!Array.isArray(all?.[lang]) || !all[lang].length || all[lang].length > 4)
      fail(`ui/src/whatsnew.json needs one to four lines for ${v} in "${lang}"`)
  return all
}

/// Fails unless this tree can be released as `tag`. A local test build may
/// skip the date.
export function check(tag, undated = false) {
  const v = version()
  const n = notes(v)
  if (!undated && (/unreleased/i.test(n.heading) || !/\d{4}-\d{2}-\d{2}/.test(n.heading)))
    fail(`Date the changelog entry first, for example "## ${v} · 2026-12-20"`)
  words(v)
  if (tag !== undefined && tag !== 'v' + v) fail(`The tag ${tag} does not match the version ${v}`)
  return { version: v, notes: n.body }
}

function bump(next) {
  if (!plain(next)) fail('Give a version as X.Y.Z, without a suffix')
  const now = version()
  if (compare(next, now) <= 0) fail(`${next} must be above ${now}. Versions are never reused.`)
  const json = (p, edit) => {
    const data = JSON.parse(read(p))
    edit(data)
    writeFileSync(at(p), JSON.stringify(data, null, 2) + '\n')
  }
  json('package.json', (d) => (d.version = next))
  json('package-lock.json', (d) => {
    d.version = next
    d.packages[''].version = next
  })
  json('src-tauri/tauri.conf.json', (d) => (d.version = next))
  writeFileSync(
    at('Cargo.toml'),
    read('Cargo.toml').replace(/(\[workspace\.package\]\nversion = ")[^"]+"/, `$1${next}"`),
  )
  execFileSync('cargo', ['update', '--workspace', '--offline'], { cwd: root, stdio: 'inherit' })
  const log = read('CHANGELOG.md')
  if (!log.includes(`\n## ${next}`))
    writeFileSync(
      at('CHANGELOG.md'),
      log.replace('# Changelog\n', `# Changelog\n\n## ${next} · unreleased\n\n- \n`),
    )
  version()
  console.log(
    `VERSION ${now} -> ${next}. Write the changelog entry and its lines in ui/src/whatsnew.json, date it, then run check.`,
  )
}

// ---- building -----------------------------------------------------------------

/// The feed address baked into a build. It must end in /<channel>/latest.json.
export function endpoint(url, channel = config().channel) {
  let u
  try {
    u = new URL(url || '')
  } catch {
    fail('CREW_UPDATER_ENDPOINT is not set to an address')
  }
  if (u.protocol !== 'https:' || u.username || u.password || u.search || u.hash || u.port)
    fail('CREW_UPDATER_ENDPOINT must be a plain https address')
  const tail = `/${channel}/latest.json`
  if (!u.pathname.endsWith(tail)) fail(`CREW_UPDATER_ENDPOINT must end with ${tail}`)
  return { url: u.href, site: u.href.slice(0, -tail.length) }
}

const sha256 = (file) => createHash('sha256').update(readFileSync(file)).digest('hex')
const only = (dir, test) => {
  const found = readdirSync(dir).filter(test)
  if (found.length !== 1) fail(`Expected one package in ${dir}, found ${found.length}`)
  return join(dir, found[0])
}
const git = (...a) => spawnSync('git', a, { cwd: root, encoding: 'utf8' }).stdout?.trim() || ''

function osSignature(t, app, installer) {
  if (t.os === 'macos') {
    const info = spawnSync('/usr/bin/codesign', ['-dv', '--verbose=2', app], { encoding: 'utf8' })
    const signed = /^Authority=Developer ID Application: /m.test(info.stderr || '')
    const stapled = spawnSync('/usr/bin/xcrun', ['stapler', 'validate', app], { stdio: 'ignore' })
    return { signed, notarized: signed && stapled.status === 0 }
  }
  const ps = spawnSync(
    'powershell',
    ['-NoProfile', '-Command', '(Get-AuthenticodeSignature -LiteralPath $env:CREW_FILE).Status'],
    { encoding: 'utf8', env: { ...process.env, CREW_FILE: installer } },
  )
  return { signed: (ps.stdout || '').trim() === 'Valid', notarized: false }
}

function build(triple, out, debug, later) {
  const t = TARGETS[triple] || fail('Unknown target. Use one of ' + Object.keys(TARGETS).join(', '))
  // A Mac's update package is only made together with its signature.
  if (later && t.os !== 'windows') fail('Only the Windows package can be signed later')
  const { version: v } = check(process.env.CREW_RELEASE_TAG || undefined, debug)
  const pub = process.env.CREW_UPDATER_PUBKEY || fail('CREW_UPDATER_PUBKEY is not set')
  const key = publicKey(pub)
  const feedUrl = endpoint(process.env.CREW_UPDATER_ENDPOINT)
  if (!later && !process.env.TAURI_SIGNING_PRIVATE_KEY) fail('TAURI_SIGNING_PRIVATE_KEY is not set')
  // Empty secrets arrive as empty strings, which Tauri would try to use.
  for (const [k, value] of Object.entries(process.env)) if (value === '') delete process.env[k]
  if (!process.env.CARGO_ENCODED_RUSTFLAGS && !process.env.RUSTFLAGS)
    process.env.CARGO_ENCODED_RUSTFLAGS = [
      [homedir(), 'home'],
      [process.env.CARGO_HOME || join(homedir(), '.cargo'), 'cargo'],
      [process.env.RUSTUP_HOME || join(homedir(), '.rustup'), 'rust'],
      [root, 'desktop'],
    ]
      .map(([from, to]) => '--remap-path-prefix=' + from + '=' + to)
      .join(String.fromCharCode(31))
  // The committed config has no key; Tauri checks its signatures against this one.
  const settings = {
    bundle: { createUpdaterArtifacts: !later },
    plugins: { updater: { pubkey: pub } },
  }
  // Without a Developer ID the whole bundle gets an ad hoc seal, so the
  // update package holds a consistent app. See docs/releasing.md.
  if (t.os === 'macos' && !process.env.APPLE_SIGNING_IDENTITY)
    settings.bundle.macOS = { signingIdentity: '-' }
  if (t.os === 'windows' && process.env.WINDOWS_SIGN_COMMAND)
    settings.bundle.windows = { signCommand: process.env.WINDOWS_SIGN_COMMAND }
  const relay = spawnSync(
    process.execPath,
    ['scripts/stage-relay.mjs', triple, ...(debug ? [] : ['--release'])],
    {
      cwd: root,
      stdio: 'inherit',
    },
  )
  if (relay.status !== 0) fail('Could not build the relay and the terminal program')
  const args = ['node_modules/@tauri-apps/cli/tauri.js', 'build', '--ci', '--target', triple]
  args.push('--bundles', t.os === 'macos' ? 'app,dmg' : 'nsis', '--config', JSON.stringify(settings))
  if (debug) args.push('--debug')
  // Notarizing with an App Store Connect key: Tauri reads the key from a file.
  let notary
  if (t.os === 'macos' && process.env.APPLE_API_PRIVATE_KEY && !process.env.APPLE_API_KEY_PATH) {
    notary = mkdtempSync(join(tmpdir(), 'vibemon-notary-'))
    process.env.APPLE_API_KEY_PATH = join(notary, `AuthKey_${process.env.APPLE_API_KEY || 'notary'}.p8`)
    writeFileSync(process.env.APPLE_API_KEY_PATH, process.env.APPLE_API_PRIVATE_KEY, { mode: 0o600 })
  }
  delete process.env.APPLE_API_PRIVATE_KEY
  let r
  try {
    r = spawnSync(process.execPath, args, { cwd: root, stdio: 'inherit' })
  } finally {
    if (notary) rmSync(notary, { recursive: true, force: true })
  }
  if (r.status !== 0) fail('tauri build failed')

  const bundle = join(
    process.env.CARGO_TARGET_DIR || at('target'),
    triple,
    debug ? 'debug' : 'release',
    'bundle',
  )
  const app = join(bundle, 'macos', 'VibeMon.app')
  const updater =
    t.os === 'macos'
      ? join(bundle, 'macos', 'VibeMon.app.tar.gz')
      : only(join(bundle, 'nsis'), (f) => f.endsWith('-setup.exe'))
  const installer = t.os === 'macos' ? only(join(bundle, 'dmg'), (f) => f.endsWith('.dmg')) : updater
  const signature = later ? '' : readFileSync(updater + '.sig', 'utf8')
  if (!later) {
    const signed = verifySignature(pub, readFileSync(updater), signature)
    if (signed.version !== v) fail(`The package is signed for ${signed.version}, not ${v}`)
  }

  mkdirSync(out, { recursive: true })
  const names =
    t.os === 'macos'
      ? { updater: `VibeMon_${v}_${t.arch}.app.tar.gz`, installer: `VibeMon_${v}_${t.arch}.dmg` }
      : {
          updater: `VibeMon_${v}_${t.arch}-setup.exe`,
          installer: `VibeMon_${v}_${t.arch}-setup.exe`,
        }
  copyFileSync(updater, join(out, names.updater))
  if (!later) writeFileSync(join(out, names.updater + '.sig'), signature)
  if (installer !== updater) copyFileSync(installer, join(out, names.installer))
  const file = (name) => ({
    file: name,
    sha256: sha256(join(out, name)),
    size: statSync(join(out, name)).size,
  })
  const manifest = {
    version: v,
    target: triple,
    platform: t.platform,
    commit:
      [process.env.GITHUB_SHA, git('rev-parse', 'HEAD')].find((c) => /^[a-f0-9]{40}$/.test(c || '')) ||
      null,
    endpoint: feedUrl.url,
    key: key.id,
    updater: { ...file(names.updater), signature },
    installer: file(names.installer),
    os: osSignature(t, app, installer),
    debug: !!debug,
  }
  writeFileSync(join(out, `manifest-${triple}.json`), JSON.stringify(manifest, null, 2) + '\n')
  console.log(
    'RELEASE_BUILD',
    JSON.stringify({ ...manifest, updater: { ...manifest.updater, signature: '…' } }),
  )
}

/// Signs the packages in `dir` that were built without the key. Each has to
/// be the very file its manifest describes, for the version and the source
/// that are checked out here.
export function signLater(dir, run = signer) {
  const { version: v } = check(process.env.CREW_RELEASE_TAG || undefined)
  const pub = process.env.CREW_UPDATER_PUBKEY || fail('CREW_UPDATER_PUBKEY is not set')
  const waiting = readdirSync(dir)
    .filter((f) => /^manifest-[a-z0-9_-]+\.json$/.test(f))
    .map((f) => [join(dir, f), JSON.parse(readFileSync(join(dir, f), 'utf8'))])
    .filter(([, m]) => m.updater.signature === '')
  if (!waiting.length) fail(`Nothing in ${dir} waits for a signature`)
  for (const [path, m] of waiting) {
    const p = join(dir, m.updater.file)
    if (m.version !== v) fail(`${m.target} was built as ${m.version}, not ${v}`)
    if (!existsSync(p) || sha256(p) !== m.updater.sha256) fail(`${m.updater.file} is missing or changed`)
    run(p, v)
    const signature = readFileSync(p + '.sig', 'utf8')
    const signed = verifySignature(pub, readFileSync(p), signature)
    if (signed.version !== v) fail(`The package is signed for ${signed.version}, not ${v}`)
    m.updater.signature = signature
    writeFileSync(path, JSON.stringify(m, null, 2) + '\n')
    console.log('SIGNED', m.updater.file)
  }
}
function signer(file, v) {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) fail('TAURI_SIGNING_PRIVATE_KEY is not set')
  const args = ['node_modules/@tauri-apps/cli/tauri.js', 'signer', 'sign', '--app-version', v, file]
  const r = spawnSync(process.execPath, args, { cwd: root, stdio: ['ignore', 'ignore', 'inherit'] })
  if (r.status !== 0) fail(`Could not sign ${file}`)
}

/// Checks a folder of built packages against each other and the public key.
export function verifyFolder(dir, v, pub, need = Object.keys(TARGETS)) {
  const manifests = readdirSync(dir)
    .filter((f) => /^manifest-[a-z0-9_-]+\.json$/.test(f))
    .map((f) => JSON.parse(readFileSync(join(dir, f), 'utf8')))
  const key = publicKey(pub)
  const targets = manifests.map((m) => m.target).sort()
  if (JSON.stringify(targets) !== JSON.stringify([...need].sort()))
    fail(`Expected builds for ${need.join(', ')}, found ${targets.join(', ') || 'none'}`)
  const endpoints = new Set(manifests.map((m) => m.endpoint))
  if (endpoints.size !== 1) fail('The builds were made for different feeds')
  for (const m of manifests) {
    const t = TARGETS[m.target]
    if (!t || m.platform !== t.platform) fail(`${m.target}: unexpected platform`)
    if (m.version !== v) fail(`${m.target} was built as ${m.version}, not ${v}`)
    if (m.key !== key.id) fail(`${m.target} was signed with key ${m.key}, not ${key.id}`)
    if (m.debug) fail(`${m.target} is a debug build`)
    for (const f of [m.updater, m.installer]) {
      const p = join(dir, f.file)
      if (!existsSync(p) || sha256(p) !== f.sha256 || statSync(p).size !== f.size)
        fail(`${f.file} is missing or changed`)
    }
    if (readFileSync(join(dir, m.updater.file + '.sig'), 'utf8') !== m.updater.signature)
      fail(`${m.updater.file}.sig does not match its manifest`)
    const fields = verifySignature(pub, readFileSync(join(dir, m.updater.file)), m.updater.signature)
    if (fields.version !== v) fail(`${m.updater.file} is signed for ${fields.version}`)
  }
  return { manifests, endpoint: [...endpoints][0] }
}

const files = (manifests) =>
  [
    ...new Set(manifests.flatMap((m) => [m.updater.file, m.updater.file + '.sig', m.installer.file])),
  ].sort()

// ---- GitHub ---------------------------------------------------------------------

function gh(args, input) {
  const r = spawnSync('gh', args, { encoding: 'utf8', input, maxBuffer: 64 * 1024 * 1024 })
  if (r.status !== 0)
    fail(`gh ${args.slice(0, 3).join(' ')} failed: ${(r.stderr || '').trim().slice(0, 400)}`)
  return r.stdout
}
const ghOk = (args) => spawnSync('gh', args, { stdio: 'ignore' }).status === 0

function draft(dir, tag) {
  const { version: v, notes: body } = check(tag)
  const pub = process.env.CREW_UPDATER_PUBKEY || fail('CREW_UPDATER_PUBKEY is not set')
  const { manifests } = verifyFolder(dir, v, pub)
  const list = files(manifests)
  writeFileSync(
    join(dir, 'SHA256SUMS'),
    list.map((f) => `${sha256(join(dir, f))}  ${f}`).join('\n') + '\n',
  )
  writeFileSync(join(dir, 'NOTES.md'), body + '\n')
  const repo = process.env.GITHUB_REPOSITORY || config().source
  const paths = [...list, 'SHA256SUMS', ...manifests.map((m) => `manifest-${m.target}.json`)].map((f) =>
    join(dir, f),
  )
  const existing = spawnSync('gh', ['release', 'view', tag, '-R', repo, '--json', 'isDraft'], {
    encoding: 'utf8',
  })
  if (existing.status === 0) {
    if (!JSON.parse(existing.stdout).isDraft) fail(`${tag} is already released. Make a new version.`)
    gh(['release', 'upload', tag, '-R', repo, '--clobber', ...paths])
  } else {
    gh([
      'release',
      'create',
      tag,
      '-R',
      repo,
      '--draft',
      '--verify-tag',
      '--title',
      `Vibemon ${v}`,
      '--notes-file',
      join(dir, 'NOTES.md'),
      ...paths,
    ])
  }
  const unsigned = manifests.filter((m) => !m.os.signed).map((m) => m.target)
  console.log('DRAFT', JSON.stringify({ tag, repo, files: list.length, unsigned }))
}

const STATE = (channel) => `channels/${channel}.json`
// Commits in the public repository are made as this, so that GitHub does not
// put the address of whoever runs the command in them.
const BY = { name: 'Streamize', email: '8098724+nullarch@users.noreply.github.com' }

function readState(cfg) {
  const out = gh(['api', `repos/${cfg.releases}/contents/${STATE(cfg.channel)}`])
  const meta = JSON.parse(out)
  return {
    state: validate(JSON.parse(Buffer.from(meta.content, 'base64').toString('utf8'))),
    sha: meta.sha,
  }
}
function putFile(repo, path, content, message, sha) {
  const body = {
    message,
    committer: BY,
    author: BY,
    content: Buffer.from(content).toString('base64'),
    ...(sha ? { sha } : {}),
  }
  gh(['api', '-X', 'PUT', `repos/${repo}/contents/${path}`, '--input', '-'], JSON.stringify(body))
}
function writeState(cfg, state, sha, message) {
  validate(state)
  putFile(cfg.releases, STATE(cfg.channel), JSON.stringify(state, null, 2) + '\n', message, sha)
  console.log('CHANNEL', message)
  console.log('The site rebuilds in a minute or two. Check with: node scripts/release.mjs status')
}

/// The channel after publishing `entry`: the old version moves to previous.
export function promote(state, entry, rollout) {
  if (state.current && compare(entry.version, state.current.version) <= 0)
    fail(`${entry.version} is not above ${state.current.version}. Versions only go up.`)
  if (state.withdrawn.includes(entry.version))
    fail(`${entry.version} was withdrawn. Make a new version.`)
  return {
    ...state,
    current: entry,
    previous: [state.current, ...state.previous].filter(Boolean).slice(0, state.keep - 1),
    policy: { ...state.policy, rollout },
  }
}
/// The channel after withdrawing its current version.
export function withdraw(state) {
  if (!state.current) fail('Nothing is published')
  if (!state.previous.length) fail('There is no earlier version to offer instead')
  const [back, ...rest] = state.previous
  if (state.policy.minimum && compare(state.policy.minimum, back.version) > 0)
    fail(`Lower the minimum below ${back.version} first`)
  return {
    ...state,
    current: back,
    previous: rest,
    withdrawn: [...state.withdrawn, state.current.version],
    policy: { ...state.policy, rollout: 100 },
  }
}
const share = (n) => {
  const x = Number(n)
  if (!Number.isInteger(x) || x < 0 || x > 100) fail('Give the rollout as a whole number from 0 to 100')
  return x
}

function publish(v, rollout, allowUnsigned) {
  if (!plain(v)) fail('Give the version as X.Y.Z')
  const cfg = config()
  const pub =
    process.env.CREW_UPDATER_PUBKEY || fail('Set CREW_UPDATER_PUBKEY to the updater public key')
  const tag = 'v' + v
  const dir = mkdtempSync(join(tmpdir(), 'vibemon-release-'))
  try {
    const info = JSON.parse(gh(['release', 'view', tag, '-R', cfg.source, '--json', 'body,isDraft']))
    gh(['release', 'download', tag, '-R', cfg.source, '-D', dir, '-p', '*'])
    const { manifests, endpoint: url } = verifyFolder(dir, v, pub)
    const { site } = endpoint(url, cfg.channel)
    const unsigned = manifests.filter((m) => !m.os.signed).map((m) => m.target)
    if (unsigned.length && !allowUnsigned)
      fail(
        `Not signed for the operating system: ${unsigned.join(', ')}. ` +
          'Sign them, or pass --allow-unsigned for a test channel (docs/releasing.md).',
      )
    const { state, sha } = readState(cfg)
    if (state.site !== site)
      fail(`These builds read ${site}, but the channel is served at ${state.site}`)
    const by = Object.fromEntries(manifests.map((m) => [m.platform, m]))
    const entry = {
      version: v,
      notes: (info.body || '').trim().slice(0, 4000),
      words: words(v),
      pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, 'Z'),
      platforms: Object.fromEntries(
        PLATFORMS.map((p) => [
          p,
          {
            file: by[p].updater.file,
            sha256: by[p].updater.sha256,
            signature: by[p].updater.signature,
          },
        ]),
      ),
      installers: Object.fromEntries(
        PLATFORMS.map((p) => [p, { file: by[p].installer.file, sha256: by[p].installer.sha256 }]),
      ),
    }
    const next = promote(state, entry, rollout ?? cfg.rollout)
    const list = files(manifests)
    const assets = [...list, 'SHA256SUMS'].map((f) => join(dir, f))
    const view = spawnSync('gh', ['release', 'view', tag, '-R', cfg.releases, '--json', 'assets'], {
      encoding: 'utf8',
    })
    if (view.status === 0) {
      // A publish that stopped halfway: the same files are already there.
      const have = JSON.parse(view.stdout).assets.map((a) => a.name)
      const missing = [...list, 'SHA256SUMS'].filter((f) => !have.includes(f))
      if (missing.length)
        gh(['release', 'upload', tag, '-R', cfg.releases, ...missing.map((f) => join(dir, f))])
    } else {
      writeFileSync(join(dir, 'NOTES.md'), entry.notes + '\n')
      gh([
        'release',
        'create',
        tag,
        '-R',
        cfg.releases,
        '--title',
        `Vibemon ${v}`,
        '--notes-file',
        join(dir, 'NOTES.md'),
        '--latest',
        ...assets,
      ])
    }
    writeState(cfg, next, sha, `Publish ${v} on ${cfg.channel} to ${next.policy.rollout}%`)
    if (info.isDraft) console.log(`The source draft ${tag} stays a draft. It is the build record.`)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

function edit(change, message) {
  const cfg = config()
  const { state, sha } = readState(cfg)
  const next = change(state)
  writeState(cfg, next, sha, message(next))
}

/// The channel with the words of `text` for each version it holds.
export function renote(state, text) {
  const said = (e) => ({ ...e, notes: notes(e.version, text).body })
  return { ...state, current: said(state.current), previous: state.previous.map(said) }
}
/// The changelog can be corrected after a version is out. The packages, their
/// signatures and the share of computers they are offered to stay as they are.
function rewrite(dry) {
  const cfg = config()
  const { state, sha } = readState(cfg)
  if (!state.current) fail('Nothing is published')
  const next = renote(state, read('CHANGELOG.md'))
  const was = [state.current, ...state.previous]
  const changed = [next.current, ...next.previous].filter((e, i) => e.notes !== was[i].notes)
  for (const e of changed) console.log(dry ? 'DRY-RUN' : 'NOTES', e.version, e.notes.length)
  if (dry || !changed.length) return
  for (const e of changed)
    gh(['release', 'edit', 'v' + e.version, '-R', cfg.releases, '--notes-file', '-'], e.notes + '\n')
  writeState(cfg, next, sha, `Correct the notes of ${changed.map((e) => e.version).join(', ')}`)
}

async function status() {
  const cfg = config()
  const { state } = readState(cfg)
  const c = state.current
  console.log(
    'CHANNEL',
    JSON.stringify({
      channel: state.channel,
      current: c?.version ?? null,
      previous: state.previous.map((e) => e.version),
      withdrawn: state.withdrawn,
      policy: state.policy,
    }),
  )
  if (!c) return
  const url = `${state.site}/${state.channel}/latest.json`
  const res = await fetch(url, { redirect: 'manual', cache: 'no-store' })
  if (res.status !== 200)
    fail(`${url} answered ${res.status}. The app refuses anything but 200 or 204.`)
  const live = await res.json()
  const want = feed(state)
  const same =
    live.version === want.version && JSON.stringify(live.policy) === JSON.stringify(want.policy)
  console.log(
    'LIVE',
    JSON.stringify({ url, version: live.version, policy: live.policy, current: same }),
  )
  if (!same) console.log('The site has not caught up yet. GitHub Pages can take a few minutes.')
}

function init(url) {
  const cfg = config()
  const { site } = endpoint(url, cfg.channel)
  const repo = cfg.releases
  const exists = (p) => {
    const r = spawnSync('gh', ['api', `repos/${repo}/contents/${p}`], { encoding: 'utf8' })
    return r.status === 0 ? JSON.parse(r.stdout).sha : null
  }
  const put = (p, content) => putFile(repo, p, content, `Set up ${p}`, exists(p))
  put('site.mjs', read('packaging/releases/site.mjs'))
  put('.github/workflows/pages.yml', read('packaging/releases/pages.yml'))
  // A placeholder until `readme` copies the real one; never over it.
  if (!exists('README.md'))
    put(
      'README.md',
      `# Vibemon desktop releases\n\nSigned packages and the update feed for the Vibemon desktop app. The source is at https://github.com/Streamize-llc/vibemon.\n\n` +
        `- Feed: ${site}/${cfg.channel}/latest.json\n- Downloads: ${site}/\n\n` +
        'Every file here is published by the release tooling. Do not edit by hand.\n',
    )
  if (!exists(STATE(cfg.channel))) {
    const empty = {
      channel: cfg.channel,
      site,
      keep: cfg.keep,
      current: null,
      previous: [],
      withdrawn: [],
      policy: { minimum: null, rollout: 100 },
    }
    putFile(
      repo,
      STATE(cfg.channel),
      JSON.stringify(validate(empty), null, 2) + '\n',
      `Open the ${cfg.channel} channel`,
    )
  }
  if (!ghOk(['api', `repos/${repo}/pages`]))
    gh(['api', '-X', 'POST', `repos/${repo}/pages`, '-f', 'build_type=workflow'])
  console.log(`INIT ${repo}. Build with CREW_UPDATER_ENDPOINT=${site}/${cfg.channel}/latest.json`)
}

// The page people land on from search and links is the public releases
// repository, so it carries this README. Parts marked source-only (building
// from source, the code map, the license file) stay in this repository.
const PUBLIC_DOCS = ['README.md', 'docs/README.ko.md', 'PRIVACY.md']
const ABOUT = {
  description:
    'Vibemon turns your Claude Code and Codex sessions into X and Threads post drafts: a menu bar app for macOS and Windows that tells you when you shipped something worth posting. Signed installers and the update feed. Source: github.com/Streamize-llc/vibemon',
  topics: [
    'build-in-public',
    'buildinpublic',
    'indie-hacker',
    'indiehackers',
    'claude-code',
    'codex',
    'codex-cli',
    'ai-agents',
    'twitter',
    'threads',
    'social-media',
    'developer-marketing',
    'marketing-automation',
    'menubar-app',
    'macos',
    'windows',
    'tauri',
  ],
}
export const publicDoc = (text) =>
  text
    .replace(/<!-- source-only:start -->[\s\S]*?<!-- source-only:end -->/g, '')
    .replace(/\n{3,}/g, '\n\n')

function publicFiles() {
  const files = new Map()
  for (const doc of PUBLIC_DOCS) {
    const text = publicDoc(read(doc))
    files.set(doc, Buffer.from(text))
    for (const [, src] of text.matchAll(/src="([^":]+)"/g)) {
      const path = posix.normalize(posix.join(posix.dirname(doc), src))
      if (!existsSync(at(path))) fail(`${doc} shows ${src}, which does not exist`)
      files.set(path, readFileSync(at(path)))
    }
    for (const [, href] of text.matchAll(/\]\(([^)#:]+)(?:#[^)]*)?\)/g)) {
      const path = posix.normalize(posix.join(posix.dirname(doc), href))
      if (!PUBLIC_DOCS.includes(path)) fail(`${doc} links to ${href}, which is not published`)
    }
  }
  return files
}

// One commit with every changed file, then the description and topics.
function readme(dry) {
  const repo = config().releases
  const files = publicFiles()
  const api = (method, path, body) =>
    JSON.parse(
      gh(
        ['api', '-X', method, `repos/${repo}${path && '/' + path}`, '--input', '-'],
        JSON.stringify(body),
      ),
    )
  const head = JSON.parse(gh(['api', `repos/${repo}/git/ref/heads/main`])).object.sha
  const base = JSON.parse(gh(['api', `repos/${repo}/git/commits/${head}`])).tree.sha
  const remote = new Map(
    JSON.parse(gh(['api', `repos/${repo}/git/trees/${base}?recursive=1`])).tree.map((e) => [
      e.path,
      e.sha,
    ]),
  )
  const blob = (bytes) =>
    createHash('sha1').update(`blob ${bytes.length}\0`).update(bytes).digest('hex')
  const changed = [...files].filter(([path, bytes]) => remote.get(path) !== blob(bytes))
  for (const [path, bytes] of files)
    console.log(`${changed.some(([p]) => p === path) ? 'CHANGE' : 'SAME  '} ${path} ${bytes.length}`)
  if (dry) return console.log(`DRY-RUN ${repo}: ${changed.length} of ${files.size} files would change`)
  if (changed.length) {
    const tree = changed.map(([path, bytes]) => ({
      path,
      mode: '100644',
      type: 'blob',
      sha: api('POST', 'git/blobs', { content: bytes.toString('base64'), encoding: 'base64' }).sha,
    }))
    const sha = api('POST', 'git/trees', { base_tree: base, tree }).sha
    const commit = api('POST', 'git/commits', {
      message: 'Update the README',
      author: BY,
      committer: BY,
      tree: sha,
      parents: [head],
    })
    api('PATCH', 'git/refs/heads/main', { sha: commit.sha })
  }
  api('PATCH', '', { description: ABOUT.description })
  api('PUT', 'topics', { names: ABOUT.topics })
  console.log(
    `README ${repo}: ${changed.length} files changed, description and ${ABOUT.topics.length} topics set`,
  )
}

// ---- command line -------------------------------------------------------------

async function main([cmd, ...rest]) {
  const flag = (name) => rest.includes(name)
  const value = (name) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : undefined)
  const positional = []
  for (let i = 0; i < rest.length; i++)
    if (!rest[i].startsWith('--')) positional.push(rest[i])
    else if (['--target', '--out', '--rollout', '--tag', '--endpoint'].includes(rest[i])) i++
  const first = positional[0]
  switch (cmd) {
    case 'version':
      return bump(first)
    case 'check': {
      const r = check(value('--tag'))
      return console.log('CHECK', JSON.stringify({ version: r.version, notes: r.notes.length }))
    }
    case 'build':
      return build(
        value('--target') || fail('Give --target'),
        resolve(value('--out') || at('artifacts/release')),
        flag('--debug'),
        flag('--sign-later'),
      )
    case 'sign':
      return signLater(resolve(first || fail('Give the folder of builds')))
    case 'draft':
      return draft(
        resolve(first || fail('Give the folder of builds')),
        value('--tag') || fail('Give --tag'),
      )
    case 'notes':
      return rewrite(flag('--dry-run'))
    case 'publish':
      return publish(
        first,
        value('--rollout') === undefined ? undefined : share(value('--rollout')),
        flag('--allow-unsigned'),
      )
    case 'rollout': {
      const n = share(first)
      return edit(
        (s) => ({
          ...(s.current ? s : fail('Nothing is published')),
          policy: { ...s.policy, rollout: n },
        }),
        (s) => `Offer ${s.current.version} automatically to ${n}%`,
      )
    }
    case 'pause':
      return edit(withdraw, (s) => `Withdraw ${s.withdrawn.at(-1)}, offer ${s.current.version}`)
    case 'minimum': {
      const m = first === 'none' ? null : plain(first) ? first : fail('Give X.Y.Z or none')
      return edit(
        (s) => ({ ...s, policy: { ...s.policy, minimum: m } }),
        () => (m ? `Require ${m} or newer` : 'Remove the minimum version'),
      )
    }
    case 'status':
      return status()
    case 'init':
      return init(value('--endpoint') || process.env.CREW_UPDATER_ENDPOINT)
    case 'readme':
      return readme(flag('--dry-run'))
    default:
      console.log(read('scripts/release.mjs').split('\n').slice(0, 18).join('\n'))
      process.exitCode = cmd ? 2 : 0
  }
}

if (process.argv[1]?.endsWith('release.mjs'))
  main(process.argv.slice(2)).catch((e) => {
    console.error('RELEASE', e.message)
    process.exitCode = 1
  })
