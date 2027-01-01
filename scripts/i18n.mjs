// Checks the translations. English is written in the code and every other
// language is a catalog keyed by that English, so this fails when
//   - a key used in the code is missing from a catalog,
//   - a catalog keeps a key the code no longer uses,
//   - a translation drops or adds a {placeholder},
//   - a screen or message is written in Korean outside a catalog.
// Keys must be string literals: tr('…'), trn(n, '…', '…'), and in Rust
// tr("…"), trf("…", …), trn(n, "…", "…", …) or lang.tr("…").
// A line may keep Korean on purpose when it, or the line before it, says
// `i18n-ok`; a block may, between `i18n-ok-start` and `i18n-ok-end`.
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// fileURLToPath, not URL.pathname: on Windows the pathname is "/D:/…" and
// join() turns it into "D:\D:\…".
const root = fileURLToPath(new URL('..', import.meta.url))
const files = (dir, ext) =>
  readdirSync(join(root, dir)).flatMap((name) => {
    const path = join(dir, name)
    if (statSync(join(root, path)).isDirectory()) return files(path, ext)
    return ext.some((e) => name.endsWith(e)) ? [path] : []
  })

const hangul = /[\uAC00-\uD7A3\u3131-\u318E]/
const jsString = String.raw`'((?:\\.|[^'\\\n])*)'|"((?:\\.|[^"\\\n])*)"|\x60((?:\\.|[^\x60\\$])*)\x60`
const rustString = String.raw`"((?:\\.|[^"\\])*)"`
const rust = {
  one: new RegExp(String.raw`\btrf?\(\s*${rustString}`, 'g'),
  plural: new RegExp(String.raw`\btrn\(\s*[^,]+,\s*${rustString}\s*,\s*${rustString}`, 'g'),
  unescape: (s) =>
    s
      .replace(/\\u\{([0-9a-fA-F]+)\}/g, (_, h) => String.fromCodePoint(parseInt(h, 16)))
      .replace(/\\(.)/g, (_, c) => ({ n: '\n', t: '\t', r: '\r', 0: '\0' })[c] ?? c),
}
const sides = [
  {
    name: 'ui',
    catalogs: 'ui/src/locales',
    sources: files('ui/src', ['.ts']),
    one: new RegExp(String.raw`\btr\(\s*(?:${jsString})`, 'g'),
    plural: new RegExp(
      String.raw`\btrn\(\s*[^,()]+(?:\([^()]*\))?\s*,\s*(?:${jsString})\s*,\s*(?:${jsString})`,
      'g',
    ),
    unescape: (s) => JSON.parse('"' + s.replace(/\\(['"`])/g, '$1').replace(/"/g, '\\"') + '"'),
  },
  {
    name: 'rust',
    catalogs: 'crates/buddy/locales',
    // What the 0.2 app runs. The earlier engine crates and the examples
    // are not shown to anyone.
    sources: [...files('crates/buddy/src', ['.rs']), ...files('src-tauri/src', ['.rs'])],
    ...rust,
  },
  {
    name: 'terminal',
    catalogs: 'crates/terminal/locales',
    sources: files('crates/terminal/src', ['.rs']),
    ...rust,
  },
]

const problems = []
const holes = (s) =>
  [...s.matchAll(/\{([A-Za-z0-9_]+)\}/g)]
    .map((m) => m[1])
    .sort()
    .join(',')

for (const side of sides) {
  const used = new Map()
  for (const file of side.sources) {
    let text = readFileSync(join(root, file), 'utf8')
    // Rust tests may say anything; they are not shown to anyone.
    if (file.endsWith('.rs')) text = text.split('#[cfg(test)]')[0]
    const add = (raw, at) => {
      const key = side.unescape(raw)
      if (!used.has(key)) used.set(key, `${file}:${text.slice(0, at).split('\n').length}`)
    }
    for (const m of text.matchAll(side.one))
      add(
        m.slice(1).find((x) => x !== undefined),
        m.index,
      )
    for (const m of text.matchAll(side.plural)) {
      const parts = m.slice(1).filter((x) => x !== undefined)
      add(parts[parts.length - 1], m.index)
    }
    let allowed = false
    text.split('\n').forEach((line, i, lines) => {
      if (line.includes('i18n-ok-start')) allowed = true
      if (line.includes('i18n-ok-end')) allowed = false
      if (
        !hangul.test(line) ||
        allowed ||
        line.includes('i18n-ok') ||
        lines[i - 1]?.includes('i18n-ok')
      )
        return
      problems.push(`${file}:${i + 1}: Korean outside a catalog: ${line.trim().slice(0, 90)}`)
    })
  }
  for (const name of readdirSync(join(root, side.catalogs)).filter((n) => n.endsWith('.json'))) {
    const path = join(side.catalogs, name)
    const catalog = JSON.parse(readFileSync(join(root, path), 'utf8'))
    // Work in progress can be checked before it is merged:
    // I18N_EXTRA_UI=/tmp/a.json,/tmp/b.json adds those entries to ko.json.
    for (const extra of (process.env[`I18N_EXTRA_${side.name.toUpperCase()}`] || '')
      .split(',')
      .filter(Boolean))
      if (name === 'ko.json') Object.assign(catalog, JSON.parse(readFileSync(extra, 'utf8')))
    for (const [key, where] of used)
      if (!(key in catalog)) problems.push(`${path}: missing ${JSON.stringify(key)} (used at ${where})`)
    for (const [key, value] of Object.entries(catalog)) {
      if (!used.has(key)) problems.push(`${path}: unused ${JSON.stringify(key)}`)
      else if (typeof value !== 'string' || !value.trim())
        problems.push(`${path}: empty translation for ${JSON.stringify(key)}`)
      else if (holes(key) !== holes(value))
        problems.push(
          `${path}: placeholders differ for ${JSON.stringify(key)}: {${holes(key)}} vs {${holes(value)}}`,
        )
    }
  }
  console.log(`I18N ${side.name}: ${used.size} keys in ${side.sources.length} files`)
}

if (problems.length) {
  for (const p of problems) console.error(p)
  console.error(`I18N failed: ${problems.length} problem(s)`)
  process.exit(1)
}
console.log('I18N passed')
