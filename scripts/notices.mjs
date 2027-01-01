// Run on the release workstation after fetching dependencies for all three targets.
// Includes development dependencies. Never serialize registry cache paths.
import { execFileSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { readFileSync, readdirSync, mkdirSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import assert from 'node:assert/strict'
const sort = (a, b) => (a < b ? -1 : a > b ? 1 : 0)
const write = process.argv.includes('--write')
const emit = (path, text) => {
  const data = text.trimEnd() + '\n'
  if (write) writeFileSync(path, data)
  else assert.equal(readFileSync(path, 'utf8').replaceAll('\r\n', '\n'), data, path + ' needs review')
}
mkdirSync('licenses', { recursive: true })
const targets = ['aarch64-apple-darwin', 'x86_64-pc-windows-gnu', 'x86_64-pc-windows-msvc']
const inventory = new Map()
const texts = new Map()
function gather(id, dir) {
  let found = 0
  for (const file of readdirSync(dir, { withFileTypes: true }).sort((a, b) => sort(a.name, b.name))) {
    if (!file.isFile() || !/^(licen[cs]e|copying|notice|unlicense)([._-].*)?$/i.test(file.name))
      continue
    const s = readFileSync(join(dir, file.name), 'utf8').replaceAll('\r\n', '\n').trim()
    if (!s || s.includes('\0') || s.includes('\ufffd')) continue
    const digest = createHash('sha256').update(s).digest('hex')
    const entry = texts.get(digest) || { text: s, from: [] }
    entry.from.push(id + ' / ' + file.name)
    texts.set(digest, entry)
    found++
  }
  return found
}
// Code of somebody else inside a crate, with a license file of its own.
const inside = { 'rquickjs-sys': 'quickjs' }
const crates = new Map()
for (const [i, target] of targets.entries()) {
  const data = JSON.parse(
    execFileSync(
      'cargo',
      ['metadata', '--format-version', '1', '--locked', '--offline', '--filter-platform', target],
      { maxBuffer: 128 * 1024 * 1024 },
    ),
  )
  for (const p of data.packages) {
    if (!p.source) continue
    assert.equal(p.source, 'registry+https://github.com/rust-lang/crates.io-index')
    const id = p.name + '@' + p.version
    if (!crates.has(id))
      crates.set(id, {
        license: p.license || 'review',
        source: 'https://crates.io/crates/' + p.name + '/' + p.version,
        targets: [],
        files: ['.', inside[p.name]]
          .filter(Boolean)
          .reduce((n, dir) => n + gather('cargo ' + id, join(dirname(p.manifest_path), dir)), 0),
      })
    const c = crates.get(id)
    assert.equal(c.license, p.license || 'review')
    c.targets.push(['Mac', 'GNU', 'MSVC'][i])
  }
}
const missing = []
for (const [id, c] of crates) {
  inventory.set(
    'cargo ' + id,
    [c.license, c.targets.join(','), c.files + ' files', c.source].join(' | '),
  )
  if (!c.files) missing.push(id + ' | ' + c.license + ' | ' + c.source)
}
const npm = JSON.parse(readFileSync('package-lock.json')).packages
const licenses = []
const runtime = []
for (const path of Object.keys(npm).sort(sort)) {
  if (!path) continue
  const p = npm[path],
    name = path.split('node_modules/').at(-1)
  const id = 'npm ' + name + '@' + p.version
  const key = p.dev ? 'development' : 'production'
  inventory.set(id, [p.license || 'review', key].join(' | '))
  if (p.dev) continue
  assert(gather(id, path) > 0, 'Missing front-end notice for ' + name)
  runtime.push(id)
  for (const f of readdirSync(path)
    .filter((x) => /^license([.-]|$)/i.test(x))
    .sort(sort)) {
    licenses.push(
      id + ' / ' + f + '\n\n' + readFileSync(join(path, f), 'utf8').replaceAll('\r\n', '\n').trim(),
    )
  }
}
emit('licenses/frontend.txt', licenses.join('\n\n' + '-'.repeat(72) + '\n\n'))
emit(
  'licenses/dependencies.txt',
  [
    'Locked external packages. Includes development, optional and build dependencies.',
    'Rust platforms: Mac = Apple Silicon, GNU and MSVC = Windows x64.',
    'File counts include top-level notices. A zero needs upstream review.',
    'The npm index includes optional platform variants across the lockfile.',
    '',
    ...[...inventory.keys()].sort(sort).map((key) => key + ' | ' + inventory.get(key)),
  ].join('\n'),
)
const full = [...texts.values()]
  .sort((a, b) => sort(a.from[0], b.from[0]))
  .map((x) => x.from.sort(sort).join('\n') + '\n\n' + x.text)
mkdirSync('artifacts/notices', { recursive: true })
writeFileSync('artifacts/notices/upstream.txt', full.join('\n\n' + '='.repeat(72) + '\n\n') + '\n')
writeFileSync('artifacts/notices/check-upstream.txt', missing.sort(sort).join('\n') + '\n')
console.log(
  'INVENTORY',
  JSON.stringify({
    packages: inventory.size,
    crates: crates.size,
    frontend: runtime.length,
    uniqueTexts: full.length,
    reviewUpstream: missing.length,
    rights: 'pending',
  }),
)
