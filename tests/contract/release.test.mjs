// The release tooling and the feed it publishes. The signature below was made
// by `tauri signer sign --app-version 0.3.0` with a throwaway key that was
// deleted right after; it signs the bytes "hello\n".
import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import {
  TARGETS,
  check,
  endpoint,
  notes,
  words,
  promote,
  publicKey,
  renote,
  verifySignature,
  version,
  versions,
  withdraw,
} from '../../scripts/release.mjs'
import { PLATFORMS, feed, page, validate } from '../../packaging/releases/site.mjs'

const KEY =
  'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVBREQzNTk3QTlBOEY1NjQKUldSazlhaXBselhkNm8yMHgvMGdBRnoxeWRCemNQOHdFam45UURTY2tNRnlyM1owNUJtNlRqR2QK'
const SIG =
  'dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSazlhaXBselhkNmlPNUNZV2xXM0oyU2cwK0NDR0t2N0dXbUhOMVdzQnZ1c1JRS29RMXk3a2xNOWc2YjMycXpTakRFemJmMWpmb01ZZTMxZmp5R3IxeWgwaUx3Y0tpd1FFPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NjcxNjE1CWZpbGU6ZmlsZS5iaW4JdmVyc2lvbjowLjMuMApDZGgwZWRWbE5venNhVHVZWE0yUWZzNnlFNnlmMEV0dXFsQVZOV0orbDhOdFZuUkxCUVRwSnBqTDRvanpPOTBQVGh5REtoODhieHNEbVRKc3daOXhCQT09Cg=='
const DATA = Buffer.from('hello\n')
const swap = (b64, from, to) =>
  Buffer.from(Buffer.from(b64, 'base64').toString('utf8').replace(from, to)).toString('base64')

test('a Tauri signature verifies and carries the signed version', () => {
  assert.equal(publicKey(KEY).id, '64f5a8a99735ddea')
  const fields = verifySignature(KEY, DATA, SIG)
  assert.equal(fields.version, '0.3.0')
  assert.equal(fields.file, 'file.bin')
})

test('changed bytes, a changed version or another key are refused', () => {
  assert.throws(() => verifySignature(KEY, Buffer.from('hello!\n'), SIG), /does not match/)
  assert.throws(
    () => verifySignature(KEY, DATA, swap(SIG, 'version:0.3.0', 'version:9.3.0')),
    /changed/,
  )
  const other = Buffer.from(
    Buffer.from(KEY, 'base64')
      .toString('utf8')
      .replace(/RWRk9a/, 'RWRk9b'),
  ).toString('base64')
  assert.throws(() => verifySignature(other, DATA, SIG), /different key|not match/)
  assert.throws(() => publicKey('bm90IGEga2V5'), /public key/)
})

test('every version file agrees and release numbers have no suffix', () => {
  const v = version()
  assert.match(v, /^\d+\.\d+\.\d+$/)
  for (const [file, found] of Object.entries(versions())) assert.equal(found, v, file)
  assert.equal(JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).version, v)
})

test('notes come from the dated changelog entry', () => {
  const log =
    '# Changelog\n\n## 1.2.0 · 2026-12-20\n\n- `빠른` 업데이트\n- **고친 점**\n\n## 1.1.0 · 2026-12-01\n\n- 옛날\n'
  assert.deepEqual(notes('1.2.0', log), {
    heading: '## 1.2.0 · 2026-12-20',
    body: '- 빠른 업데이트\n- 고친 점',
  })
  assert.equal(notes('1.1.0', log).body, '- 옛날')
  assert.throws(() => notes('1.3.0', log), /no "## 1.3.0"/)
  assert.throws(() => check('v0.0.1'), /Date the changelog|does not match/)
})

test('a version carries a few short lines in each language of the app', () => {
  const some = { en: ['One'], ko: ['하나'] }
  assert.deepEqual(words('1.2.0', JSON.stringify({ '1.2.0': some })), some)
  assert.throws(() => words('1.2.0', '{"1.2.0":{"en":["One"]}}'), /"ko"/)
  assert.ok(words(version()))
  const s = validate(promote(empty, { ...entry('0.3.0'), words: some }, 10))
  assert.deepEqual(feed(s).words, some)
  const bad = structuredClone(s)
  bad.current.words = { ko: ['x'.repeat(161)] }
  assert.throws(() => validate(bad), /words for ko/)
})

test('the feed address is plain https and names the channel', () => {
  assert.deepEqual(endpoint('https://updates.example.com/desktop/stable/latest.json', 'stable'), {
    url: 'https://updates.example.com/desktop/stable/latest.json',
    site: 'https://updates.example.com/desktop',
  })
  for (const bad of [
    'http://updates.example.com/stable/latest.json',
    'https://updates.example.com/stable/latest.json?x=1',
    // Built in two parts so the repository scan does not read it as a credential.
    'https://a:b' + '@updates.example.com/stable/latest.json',
    'https://updates.example.com:8443/stable/latest.json',
    'https://updates.example.com/beta/latest.json',
    '',
  ])
    assert.throws(() => endpoint(bad, 'stable'), /CREW_UPDATER_ENDPOINT/, bad)
})

const sha = (c) => c.repeat(64)
const entry = (version) => ({
  version,
  notes: `- ${version}`,
  pub_date: '2026-12-20T00:00:00Z',
  platforms: Object.fromEntries(
    PLATFORMS.map((p, i) => [
      p,
      { file: `VibeMon_${version}_${i}.pkg`, sha256: sha('a'), signature: SIG },
    ]),
  ),
  installers: Object.fromEntries(
    PLATFORMS.map((p, i) => [p, { file: `VibeMon_${version}_${i}.dmg`, sha256: sha('b') }]),
  ),
})
const empty = {
  channel: 'stable',
  site: 'https://updates.example.com',
  keep: 3,
  current: null,
  previous: [],
  withdrawn: [],
  policy: { minimum: null, rollout: 100 },
}

test('publishing keeps a short history and versions only go up', () => {
  let s = validate(promote(empty, entry('0.3.0'), 10))
  s = validate(promote(s, entry('0.4.0'), 10))
  s = validate(promote(s, entry('0.5.0'), 25))
  s = validate(promote(s, entry('0.6.0'), 10))
  assert.equal(s.current.version, '0.6.0')
  assert.deepEqual(
    s.previous.map((e) => e.version),
    ['0.5.0', '0.4.0'],
  )
  assert.equal(s.policy.rollout, 10)
  assert.throws(() => promote(s, entry('0.6.0'), 10), /only go up/)
  assert.throws(() => promote(s, entry('0.5.9'), 10), /only go up/)
})

test('correcting the notes changes the words and nothing else', () => {
  const s = validate(promote(promote(empty, entry('0.3.0'), 100), entry('0.4.0'), 10))
  const next = validate(renote(s, '## 0.4.0 · today\n\n**New**\n\n- one\n\n## 0.3.0\n\nfirst\n'))
  assert.equal(next.current.notes, 'New\n\n- one')
  assert.equal(next.previous[0].notes, 'first')
  assert.deepEqual({ ...next.current, notes: s.current.notes }, s.current)
  assert.deepEqual(next.policy, s.policy)
  assert.throws(() => renote(s, '## 0.4.0\n\nonly this one\n'), /no "## 0.3.0" entry/)
})

test('pausing offers the previous version and never brings the withdrawn one back', () => {
  let s = validate(promote(promote(empty, entry('0.3.0'), 100), entry('0.4.0'), 10))
  s = validate(withdraw(s))
  assert.equal(s.current.version, '0.3.0')
  assert.deepEqual(s.withdrawn, ['0.4.0'])
  assert.equal(s.policy.rollout, 100)
  assert.throws(() => withdraw(s), /no earlier version/)
  assert.throws(() => promote(s, entry('0.4.0'), 10), /withdrawn|only go up/)
  assert.equal(validate(promote(s, entry('0.4.1'), 10)).current.version, '0.4.1')
  const held = { ...promote(promote(empty, entry('0.3.0'), 100), entry('0.4.0'), 100) }
  held.policy = { ...held.policy, minimum: '0.4.0' }
  assert.throws(() => withdraw(validate(held)), /Lower the minimum/)
})

test('the channel refuses states the app could not live with', () => {
  const s = promote(empty, entry('0.3.0'), 10)
  assert.throws(
    () => validate({ ...s, policy: { minimum: '0.4.0', rollout: 10 } }),
    /nobody could reach/,
  )
  assert.throws(() => validate({ ...s, policy: { minimum: null, rollout: 101 } }), /rollout/)
  assert.throws(() => validate({ ...s, policy: { minimum: '0.3.0-beta.1', rollout: 10 } }), /minimum/)
  assert.throws(() => validate({ ...s, site: 'http://updates.example.com' }), /https/)
  assert.throws(() => validate({ ...s, site: 'https://updates.example.com/' }), /trailing/)
  const missing = structuredClone(s)
  delete missing.current.platforms['windows-x86_64']
  assert.throws(() => validate(missing), /windows-x86_64/)
  const odd = structuredClone(s)
  odd.current.platforms['darwin-aarch64'].file = '../escape'
  assert.throws(() => validate(odd), /darwin-aarch64/)
})

test('the feed has the shape the app reads, and nothing else', () => {
  const s = validate(promote(empty, entry('0.3.0'), 10))
  const f = feed(s)
  assert.deepEqual(Object.keys(f), ['version', 'notes', 'pub_date', 'platforms', 'policy'])
  assert.deepEqual(Object.keys(f.platforms), PLATFORMS)
  assert.deepEqual(f.policy, { rollout: 10 })
  assert.equal(
    f.platforms['darwin-aarch64'].url,
    'https://updates.example.com/stable/0.3.0/VibeMon_0.3.0_0.pkg',
  )
  for (const p of Object.values(f.platforms))
    assert.equal(new URL(p.url).origin, new URL(s.site).origin)
  assert.deepEqual(feed({ ...s, policy: { minimum: '0.3.0', rollout: 0 } }).policy, {
    minimum: '0.3.0',
    rollout: 0,
  })
  assert.deepEqual(
    Object.values(TARGETS)
      .map((t) => t.platform)
      .sort(),
    [...PLATFORMS].sort(),
  )
})

test('the download page escapes release text and has no scripts', () => {
  const s = promote(empty, { ...entry('0.3.0'), notes: '<script>alert(1)</script>' }, 10)
  const html = page([validate(s)], 'example/releases')
  assert(!/<script/i.test(html))
  assert(html.includes('&lt;script&gt;'))
  assert(
    html.includes('https://github.com/example/releases/releases/download/v0.3.0/VibeMon_0.3.0_0.dmg'),
  )
  assert(page([empty], 'example/releases').includes('No version is out yet'))
})
