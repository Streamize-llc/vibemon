// A private look at your own data: draws the screens from a report that
// `cargo run --release -p buddy --example probe -- 8 --report <file>` built
// from this computer's history. Give it the report and a folder outside the
// checkout for the pictures. Nothing here is part of `npm run check`, and the
// pictures show real project names, so delete them when you are done.
import { chromium } from 'playwright'
import { createServer } from 'vite'
import { mkdirSync, readFileSync } from 'node:fs'
import { resolve, sep } from 'node:path'

const [file, out] = process.argv.slice(2)
if (!file || !out) throw new Error('usage: node tests/e2e/own.mjs <report.json> <picture folder>')
if (resolve(out).startsWith(resolve('.') + sep)) throw new Error('choose a folder outside the checkout')
const report = JSON.parse(readFileSync(file, 'utf8'))
mkdirSync(out, { recursive: true })

const server = await createServer({
  mode: 'test',
  logLevel: 'error',
  server: { host: '127.0.0.1', port: 0, hmr: false },
})
await server.listen()
const browser = await chromium.launch({ channel: 'chrome' }).catch(() => chromium.launch())
const problems = []
const fits = {}
let rows = 0
let clipped = 0
for (const [name, width, height] of [
  ['main', 1230, 800],
  ['pop', 372, 728],
]) {
  const context = await browser.newContext({ viewport: { width, height }, locale: 'ko-KR' })
  const page = await context.newPage()
  page.on('pageerror', (error) => problems.push(`${name}: ${error.message}`))
  await page.exposeFunction('crewTest', async (query) =>
    query.op === 'load' || query.op === 'act' ? report : null,
  )
  await page.goto(server.resolvedUrls.local[0] + (name === 'pop' ? '?window=pop' : ''))
  await page.waitForSelector(name === 'pop' ? '.popover' : '.mainHost')
  const inside = () =>
    page.evaluate(
      () =>
        document.documentElement.scrollWidth <= innerWidth &&
        document.documentElement.scrollHeight <= innerHeight,
    )
  if (name === 'pop') {
    await page.screenshot({ path: `${out}/pop.png` })
    fits.pop = await inside()
    continue
  }
  const show = (name) =>
    page.evaluate((c) => dispatchEvent(new CustomEvent('buddy-route', { detail: c })), name)
  for (const route of [
    'board',
    'market',
    'home',
    'ideas',
    'projects',
    'sessions',
    'context',
    'activity',
    'weekly',
    'card',
  ]) {
    await show(route)
    await page.waitForTimeout(120)
    await page.screenshot({ path: `${out}/${route}.png` })
    fits[route] = await inside()
  }
  await show('projects')
  rows = await page.locator('.bScroll[data-key^="projects:"] [data-results] .lrow').count()
  if (rows) {
    await page.click('.bScroll[data-key^="projects:"] [data-results] .lrow')
    await page.waitForTimeout(120)
    await page.screenshot({ path: `${out}/project.png` })
  }
  // Text that runs past its own box without a scroll bar or an ellipsis.
  clipped = await page.evaluate(
    () =>
      [...document.querySelectorAll('.bScroll *')].filter(
        (el) =>
          el.children.length === 0 &&
          el.scrollWidth > el.clientWidth + 2 &&
          getComputedStyle(el).overflowX === 'visible',
      ).length,
  )
}
await browser.close()
await server.close()
const passed =
  !problems.length && !clipped && rows === report.projects.length && Object.values(fits).every(Boolean)
console.log(
  'OWN_UI',
  JSON.stringify({ passed, projects: report.projects.length, rows, clipped, fits, problems }),
)
process.exit(passed ? 0 : 1)
