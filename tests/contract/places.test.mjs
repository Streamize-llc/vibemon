// Where people say they are: every time zone a computer can report has a
// country and a time, and a country shows a time only when it has just one.
import { test } from 'node:test'
import { strict as assert } from 'node:assert'
import { build } from 'esbuild'
import { createRequire } from 'node:module'

const contents = "export * from './ui/src/board/places.ts'; export { inLang } from './ui/src/i18n.ts'"
const packed = await build({ stdin: { contents, resolveDir: process.cwd() }, bundle: true, write: false, format: 'cjs', platform: 'node', logLevel: 'silent' })
const box = { exports: {} }
new Function('module', 'exports', 'require', packed.outputFiles[0].text)(box, box.exports, createRequire(import.meta.url))
const { cityName, countryName, countryOf, minutesAt, placeName, inLang, skyAt } = box.exports

test('every zone of this computer that names a place has a country', () => {
  const missing = Intl.supportedValuesOf('timeZone').filter((z) => z.includes('/') && !z.startsWith('Etc/') && !countryOf(z))
  assert.deepEqual(missing, [])
})
test('old names of zones are the same places', () => {
  assert.equal(countryOf('Asia/Calcutta'), 'IN')
  assert.equal(inLang('en', () => cityName('Asia/Saigon')), 'Ho Chi Minh City')
  assert.equal(countryOf('UTC'), '')
})
test('a country shows a time only when it has one', () => {
  const at = Date.UTC(2026, 11, 29, 16, 20)
  assert.equal(minutesAt({ country: 'KR', zone: '' }, at), 80)
  assert.equal(minutesAt({ country: 'CN', zone: '' }, at), 20)
  assert.equal(minutesAt({ country: 'US', zone: '' }, at), -1)
  assert.equal(minutesAt({ country: 'US', zone: 'America/New_York' }, at), 11 * 60 + 20)
  assert.equal(minutesAt({ country: '', zone: '' }, at), -1)
  assert.equal(minutesAt({ country: '', zone: 'Not/There' }, at), -1)
})
test('a place is named in one word, and nothing odd is passed on', () => {
  const both = (p) => ['en', 'ko'].map((l) => inLang(l, () => placeName(p)))
  assert.deepEqual(both({ country: 'KR', zone: 'Asia/Seoul' }), ['Seoul', '서울'])
  assert.deepEqual(both({ country: 'ZA', zone: '' }), ['South Africa', '남아공'])
  assert.equal(countryName('<b>'), '')
  assert.equal(countryName(''), '')
})
test('the sky follows the clock', () => {
  assert.deepEqual([0, 5 * 60 + 59, 6 * 60, 11 * 60, 17 * 60, 21 * 60].map(skyAt), ['dawn', 'dawn', 'morning', 'day', 'evening', 'night'])
})
