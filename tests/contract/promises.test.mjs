// What the market says a plugin reads and never gets, held against what its
// page really shows. A page that shows deploys has the app start programs that
// go online, so it can't promise that nothing does.
import { test } from 'node:test'
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { build } from 'esbuild'

const contents = `export { inLang } from './ui/src/i18n.ts'
export { catalog, mine } from './ui/src/board/catalog.ts'`
const packed = await build({ stdin: { contents, resolveDir: process.cwd() }, bundle: true, write: false, format: 'cjs', platform: 'node', loader: { '.css': 'empty' }, logLevel: 'silent' })
const none = new Proxy(function () {}, { get: (_, key) => (key === Symbol.toPrimitive ? () => '' : none), apply: () => none, construct: () => none })
const names = ['document', 'window', 'ResizeObserver', 'IntersectionObserver', 'MutationObserver', 'matchMedia', 'addEventListener', 'setInterval']
const box = { exports: {} }
new Function('module', 'exports', ...names, packed.outputFiles[0].text)(box, box.exports, ...names.map(() => none))
const { inLang, ...said } = box.exports
const catalog = () => inLang('en', said.catalog)
const mine = (own) => inLang('en', () => said.mine(own))

const ONLINE = 'Sending anything to the internet'
const RUNS = 'Running commands on this computer'
/** The usual list is said when a plugin has none of its own. */
const never = (p) => (p.never.length ? p.never : [ONLINE, RUNS])

test('a plugin that has programs started for it never says that none is', () => {
  const seen = []
  for (const p of catalog().filter((p) => p.page)) {
    const page = readFileSync(`src-tauri/src/maker/samples/${p.page}.html`, 'utf8')
    // In a page of dots `f` is always what the app hands over.
    const dots = page.split('<script data-dots>')[1] ?? ''
    const online = /\bf\.(deploys|stars)\b/.test(dots)
    const runs = online || /\bf\.lines\b/.test(dots)
    if (runs) seen.push(p.id)
    assert.equal(never(p).includes(RUNS), !runs, p.id)
    assert.equal(never(p).includes(ONLINE), !online, p.id)
  }
  assert.deepEqual(seen, ['deploy', 'star', 'lines'])
})
test('neither does one the person made, whatever it was made from', () => {
  const look = { label: '', free: false, at: 0, plain: false, name: '', lang: 'en', quotes: false, past: false, asks: false, dots: true, full: false, fit: 0 }
  const own = (base, more) => mine({ id: 'my-1', base, name: 'Mine', scope: 'all', fresh: 'open', span: 1, versions: [{ ...look, ...more }], cur: 0, shown: null })
  for (const base of ['', 'city', 'lines', 'deploy']) {
    const p = own(base, { asks: true })
    assert(!never(p).includes(RUNS) && !never(p).includes(ONLINE), base)
    assert(p.reads.some((r) => r.includes('“vercel”')), base)
  }
  assert.deepEqual(never(own('', {})), [ONLINE, RUNS])
  const typed = own('', { quotes: true })
  assert(typed.reads.includes('Your own words to the coding tools'))
  assert(!typed.never.includes('Conversations and code'))
})
