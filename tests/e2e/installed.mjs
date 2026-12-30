// Browser interactions use synthetic state produced by the Rust integration
// test. The bridge accepts only 3 specific read-only diagnostics in order.
import { chromium } from 'playwright'
import { createServer } from 'vite'
import { AxeBuilder } from '@axe-core/playwright'
import { inspectBackground } from './contrast.mjs'
import { mkdirSync } from 'node:fs'
import assert from 'node:assert/strict'

export async function openInspection(readView, advance) {
  const server = await createServer({
    mode: 'test',
    logLevel: 'error',
    server: { host: '127.0.0.1', port: 0, strictPort: false, hmr: false },
  })
  let browser
  const close = async () => {
    try {
      await browser?.close()
    } finally {
      await server.close()
    }
  }
  try {
    await server.listen()
    const base = server.resolvedUrls.local[0]
    browser = await chromium.launch({ channel: 'chrome', headless: true })
    const context = await browser.newContext({
      viewport: { width: 448, height: 780 },
      reducedMotion: 'reduce',
      locale: 'en-US',
    })
    const page = await context.newPage()
    page.setDefaultTimeout(22000)
    const external = [],
      errors = [],
      screens = []
    await page.route('**/*', (route) => {
      const url = route.request().url()
      if (url.startsWith(base) || /^(data:|blob:)/.test(url)) return route.continue()
      external.push('blocked')
      return route.abort()
    })
    page.on('pageerror', () => errors.push('exception'))
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push('console')
    })
    const steps = [
      ['configured', 'codex', 'waiting'],
      ['reopened', 'codex', 'reviewed'],
      ['reviewed', 'claude', 'received'],
    ]
    let state = readView('configured'),
      index = 0
    const id = state.projects[0].id
    await page.exposeFunction('crewTest', async (action) => {
      if (action.op === 'window') return
      if (action.kind === 'read') return state
      const [stage, tool, dest] = steps[index]
      assert.deepEqual(action, { op: 'native', command: { kind: 'inspectHooks', project: id, tool } })
      await advance(stage, dest)
      state = readView(dest)
      index++
      return state
    })
    const press = (name) =>
      page
        .getByRole('button', { name, exact: typeof name === 'string' })
        .first()
        .click()
    const visible = (label) => page.getByText(label, { exact: true }).first().waitFor()
    async function snap(file) {
      await page.evaluate(async () => {
        await document.fonts.ready
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
      })
      const axe = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        .analyze()
      const sample = await inspectBackground(
        page,
        axe.incomplete.find((v) => v.id === 'color-contrast'),
      )
      assert.deepEqual(
        axe.violations.map((v) => v.id),
        [],
      )
      assert(!sample.some((s) => s.below))
      screens.push({ view: file, violations: 0, contrastSamples: sample.length })
      mkdirSync('artifacts/ui', { recursive: true })
      await page.screenshot({ path: 'artifacts/ui/' + file + '.png' })
    }
    await page.goto(base, { waitUntil: 'networkidle' })
    await visible('No sessions yet')
    await press('Review sources')
    await press(/^Isolated/)
    await press('Check hooks for Codex')
    await visible('Review in Codex')
    await visible('0 of 8 trusted')
    assert.equal(index, 1)
    await snap('trust')
    async function received() {
      await advance('waiting', 'reopened')
      state = readView('reopened')
      assert.equal(state.projects[0].id, id)
      assert.equal(state.sessions.length, 2)
      await page.reload({ waitUntil: 'networkidle' })
      await press('Settings')
      await press(/^Projects & writing/)
      await press(/^Isolated/)
      await press('Check hooks for Codex')
      await visible('8 of 8 trusted')
      await visible('5 events received')
      await press('Check hooks for Claude Code')
      await visible('14 of 14 found')
      await visible('4 events received')
      assert.equal(index, 3)
      assert.equal(await page.getByText(/recovered$/).count(), 2)
      await snap('capture')
      const widths = [360, 390, 448, 808, 1176]
      for (const width of widths) {
        await page.setViewportSize({ width, height: width === 360 ? 540 : 740 })
        assert(
          await page.evaluate(() =>
            [
              document.documentElement,
              document.querySelector('.scroll-area'),
              ...document.querySelectorAll('.capture-health'),
            ].every((v) => v && v.scrollWidth <= v.clientWidth + 1),
          ),
        )
      }
      assert.deepEqual(errors, [])
      assert.deepEqual(external, [])
      return {
        inspections: index,
        reopened: true,
        screens,
        widths: widths.length,
        externalRequests: external.length,
        errors: errors.length,
      }
    }
    return { received, close }
  } catch (error) {
    await close()
    throw error
  }
}
