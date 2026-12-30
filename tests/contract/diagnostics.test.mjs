import test from 'node:test'
import assert from 'node:assert/strict'
import { buildSync } from 'esbuild'

const { outputFiles } = buildSync({
  entryPoints: ['ui/src/diagnostics.ts'],
  write: false,
  format: 'esm',
})
const { faultFor } = await import(
  'data:text/javascript;base64,' + Buffer.from(outputFiles[0].contents).toString('base64')
)

test('the webview passes only classifications and numeric bundle locations', () => {
  const error = new TypeError('sensitive post content')
  error.stack = 'secret\n    at save (file:///Users/example/key.js:81:14)'
  assert.deepEqual(faultFor('script', error), {
    source: 'script',
    kind: 'TypeError',
    line: 81,
    column: 14,
  })
  error.name = 'sensitive'
  assert.deepEqual(faultFor('script', error, 1, 2), {
    source: 'script',
    kind: 'Error',
    line: 1,
    column: 2,
  })
  assert.equal(
    JSON.stringify(faultFor('promise', { token: 'sensitive' }, -1, Infinity)),
    '{"source":"promise","kind":"Error"}',
  )
})

test('the native bridge catches scripts, rejected promises and failed calls without a report loop', async () => {
  const { outputFiles } = buildSync({
    entryPoints: ['ui/src/bridge.ts'],
    write: false,
    format: 'cjs',
    define: { 'import.meta.env.DEV': 'false' },
  })
  const handlers = new Map()
  const reports = []
  const invoke = async (command, body) => {
    if (command === 'report_error') {
      reports.push(body)
      throw new Error('report transport is unavailable')
    }
    if (command === 'act') throw 'expected refusal'
    throw new RangeError('private argument')
  }
  const module = { exports: {} }
  const imports = {
    '@tauri-apps/api/core': { isTauri: () => true, invoke },
    '@tauri-apps/api/window': {},
    '@tauri-apps/api/event': {},
    './i18n': {},
    './diagnostics': { faultFor },
  }
  Function(
    'window',
    'require',
    'module',
    outputFiles[0].text,
  )({ addEventListener: (name, run) => handlers.set(name, run) }, (name) => imports[name], module)
  const error = new TypeError('private draft')
  handlers.get('error')({ error, lineno: 7, colno: 10, filename: 'private' })
  handlers.get('unhandledrejection')({ reason: error })
  handlers.get('unhandledrejection')({ reason: { token: 'private' } })
  await assert.rejects(module.exports.load(), RangeError)
  await assert.rejects(
    module.exports.act({ prompt: 'private' }),
    (value) => value === 'expected refusal',
  )
  await new Promise((resolve) => setImmediate(resolve))
  assert.deepEqual(
    reports.map(({ fault }) => fault.source),
    ['script', 'promise', 'startup'],
  )
  assert.doesNotMatch(JSON.stringify(reports), /private|token|filename|prompt|expected refusal/)
})
