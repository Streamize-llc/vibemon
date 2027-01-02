// Takes a clean picture of every screen, in the order a person meets them, with
// the same invented projects the browser checks use. For looking over the whole
// app at once; nothing here reads real sessions.
//
//   node scripts/screens.mjs <folder>            every part, side by side
//   node scripts/screens.mjs <folder> week team  only these parts
//   SCREENS_THEME=cobalt node scripts/screens.mjs <folder> make   in other colors
//   SCREENS_LANG=en SCREENS_WIDTH=900 node scripts/screens.mjs <folder> claude    in English, in a narrow window
//   VIBEMON_MADE=<file> node scripts/screens.mjs <folder> make    with pages a real tool drew
//
// SCREENS_WEBKIT=<path of a WebKit> draws with the engine the Mac app uses.
// Build the stand-in first: cargo build --locked -p vibemon-desktop --example bridge
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { spawn } from 'node:child_process'
import { existsSync, mkdirSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { join } from 'node:path'

const [out = 'artifacts/screens', ...only] = process.argv.slice(2)
mkdirSync(out, { recursive: true })
const exe = join(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'examples', process.platform === 'win32' ? 'bridge.exe' : 'bridge')
const server = await createServer({ mode: 'test', logLevel: 'error', server: { host: '127.0.0.1', port: 0, strictPort: false, hmr: false } })
await server.listen()
const origin = server.resolvedUrls.local[0]
const safari = process.env.SCREENS_WEBKIT
/** SCREENS_GPU=1 draws the opening scene in 3D (on a Mac), still without a window. */
const gpu = process.env.SCREENS_GPU ? ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] : []
const browser = safari ? await webkit.launch({ executablePath: safari }) : await chromium.launch({ args: gpu }).catch(() => chromium.launch({ channel: 'chrome', args: gpu }))
console.log('ENGINE', browser.browserType().name(), browser.version())
const TALL = 2600

/** One stand-in app with its own records, so parts never disturb each other. */
async function stand() {
  const app = spawn(exe, [], { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, VIBEMON_LANG: process.env.SCREENS_LANG || 'ko' } })
  const queue = []
  createInterface({ input: app.stdout }).on('line', (s) => {
    const data = JSON.parse(s)
    const [done, fail] = queue.shift()
    if (data.error) fail(new Error(data.error))
    else done(data.value)
  })
  const query = (o) => new Promise((done, fail) => (queue.push([done, fail]), app.stdin.write(JSON.stringify(o) + '\n')))
  const open = async (window = 'main', width = +(process.env.SCREENS_WIDTH || 1230), height = 800) => {
    const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2, locale: 'ko-KR', timezoneId: 'Asia/Seoul', permissions: safari ? [] : ['clipboard-read', 'clipboard-write'], reducedMotion: 'reduce' })
    context.setDefaultTimeout(8000)
    const page = await context.newPage()
    await page.exposeFunction('crewTest', query)
    await page.goto(origin + (window === 'main' ? '' : '?window=' + window))
    await page.waitForSelector(window === 'pop' ? '.popover' : window === 'main' ? '.mainHost' : '.ownHost')
    // What just happened is not part of the screen.
    await page.addStyleTag({ content: '#toast{display:none!important}' })
    return page
  }
  return { query, open, end: () => app.kill() }
}
/** Files of a piece: real ones where a folder is given, drawn ones otherwise. */
const standIn = (route) => {
  const path = new URL(route.request().url()).pathname.slice(1)
  const name = path.includes('/') ? path.split('/')[1] : 'offer.jpg'
  const real = process.env.SCREENS_MADE && join(process.env.SCREENS_MADE, name)
  if (real && existsSync(real)) return route.fulfill({ path: real })
  if (name.endsWith('.mp4')) return route.fulfill({ status: 404 })
  const [w, h] = name === 'look.jpg' ? [1540, 548] : [1080, 1920]
  return route.fulfill({
    contentType: 'image/svg+xml',
    body: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}"><path fill="#305b4c" d="M0 0h${w}v${h}H0z"/><path fill="#ffda61" d="M0 ${h * 0.72}h${w}v${h * 0.28}H0z"/><circle cx="${w / 2}" cy="${h * 0.6}" r="${w * 0.13}" fill="#d8431f"/></svg>`,
  })
}
const pane = (r) => `.bScroll[data-key^="${r}:"]`
const route = (page, command) => page.evaluate((c) => window.dispatchEvent(new CustomEvent('buddy-route', { detail: c })), command)
const tell = async (page, ...words) => {
  await page.waitForTimeout(200)
  await page.evaluate((all) => all.forEach((detail) => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail }))), words)
  await page.waitForTimeout(300)
}
const to = async (page, r, at = pane(r.split(':')[0])) => {
  if (await page.$('.setnav')) await page.click('.setnav [data-do="content"]')
  await route(page, r)
  await page.waitForSelector(at)
}
/** The whole page, however long: the window grows to what it holds. */
const snap = async (page, name) => {
  const size = page.viewportSize()
  await page.mouse.move(1, 1)
  await page.evaluate(() => document.activeElement?.blur?.())
  await page.waitForTimeout(250)
  const more = await page.evaluate(() =>
    document.querySelector('dialog[open]') ? 0 : Math.max(0, ...[...document.querySelectorAll('*')].filter((e) => /auto|scroll/.test(getComputedStyle(e).overflowY) && e.clientHeight > innerHeight * 0.35 && !e.closest('.bSide,.setnav')).map((e) => e.scrollHeight - e.clientHeight)),
  )
  if (more > 4) await page.setViewportSize({ width: size.width, height: Math.min(TALL, size.height + more + 2) })
  await page.waitForTimeout(more > 4 ? 350 : 50)
  await page.screenshot({ path: join(out, name + '.png') })
  if (more > 4) await page.setViewportSize(size)
  console.log('SHOT', name, size.height + (more > 4 ? more : 0))
}

/** Types into a page nobody here knows: a date, then three things to do. */
const fillPage = async (p) => {
  const page = p.frameLocator('.fullStage iframe')
  const say = ['결제 연결하기', '스토어 심사 넣기', '소개 글 쓰기']
  for (const [n, text] of say.entries()) {
    const day = page.locator('input[type=date]:visible').first()
    if ((await day.count()) && !(await day.inputValue())) await day.fill('2026-12-30')
    const boxes = page.locator('input:not([type]):visible, input[type=text]:visible')
    const box = boxes.nth((await boxes.count()) > 2 ? n : 0)
    if (!(await box.count())) break
    await box.fill(text)
    await box.press('Enter')
    await p.waitForTimeout(250)
  }
  return page
}

const parts = {
  async start({ query, open }) {
    await query({ op: 'act', action: { op: 'restart' } })
    const p = await open()
    await p.waitForSelector('.startPC .vista')
    await p.waitForTimeout(1600)
    await snap(p, 'start-welcome')
    await query({ op: 'shell', operation: 'logout' })
    await p.reload()
    await p.click('[data-do="number"]')
    await tell(p, 'social')
    await p.waitForSelector('.digits')
    await snap(p, 'start-number')
    await query({ op: 'reset', lang: 'ko' })
    await query({ op: 'act', action: { op: 'restart' } })
    await p.reload()
    await p.waitForSelector('.startPC .vista')
    await p.click('[data-do="step:1"]')
    for (let i = 1; i <= 4; i++) {
      await p.waitForFunction((i) => document.querySelector('.pageHead small')?.textContent === i + ' / 4', i)
      await p.waitForTimeout(700)
      await snap(p, 'start-' + i)
      await p.click('.page footer .btn.gold')
    }
  },
  async board({ query, open }) {
    await query({ op: 'weeks' })
    const p = await open()
    await p.waitForSelector(pane('board'))
    await snap(p, 'board')
    await to(p, 'market')
    await snap(p, 'market')
    await to(p, 'plugin:undone')
    await snap(p, 'plugin')
  },
  // The board a coding tool gets to see before it draws a plugin. Kept with
  // fewer colours as src-tauri/src/workshop/board-<language>.png.
  async guide({ query, open }) {
    await query({ op: 'weeks' })
    const p = await open()
    await p.waitForSelector(pane('board') + ' .tiles')
    await p.setViewportSize({ width: 1230, height: 1700 })
    await p.waitForTimeout(500)
    await p.locator(pane('board') + ' .tiles').first().screenshot({ path: join(out, 'guide.png'), scale: 'css' })
  },
  // Arranging a board: the cards ready to move, one in the hand, and after a
  // change of width with one taken off.
  async arrange({ query, open }) {
    await query({ op: 'weeks' })
    const p = await open()
    await p.waitForSelector(pane('board'))
    await p.click('[data-do="bLay:me"]')
    await p.waitForSelector('.laying')
    await snap(p, 'arrange-start')
    const card = (id) => p.locator(`.tiles > [data-key="${id}"]`)
    const [a, b] = [await card('limit').boundingBox(), await card('tell').boundingBox()]
    await p.mouse.move(a.x + 70, a.y + 60)
    await p.mouse.down()
    await p.mouse.move(b.x + 150, b.y + 96, { steps: 12 })
    await p.waitForTimeout(400)
    await p.screenshot({ path: join(out, 'arrange-carry.png') })
    await p.mouse.move(b.x + 70, b.y + 60, { steps: 4 })
    await p.mouse.up()
    await p.waitForTimeout(300)
    await p.click('[data-do="bLaySpan:post:1"]')
    await p.click('[data-do="bLayOff:chat"]')
    await snap(p, 'arrange-off')
    await p.click('[data-do="bLayDone"]')
    await p.waitForSelector('.laying', { state: 'detached' })
    await snap(p, 'arrange-done')
  },
  // Making an app: say it, watch it, change it, alerts, work for a session.
  async make({ query, open }) {
    const p = await open()
    const stage = (view) => query({ op: 'stage', view })
    await to(p, 'make:')
    await snap(p, 'make-start')
    await p.click('[data-do="bLook:own"]')
    await p.click('[data-do="bFeel:0"]')
    await p.fill('[data-say]', '출시까지 남은 일을 한눈에 보고 싶어. 크게 볼 때는 끝낼 때마다 한 칸씩 올라가게 하고, 하루 전에 알려 줘')
    await p.click('[data-do="bStart"]')
    await p.waitForSelector('.aiMenu.start')
    await snap(p, 'make-ai')
    await stage({ hold: true })
    await p.click('[data-do="bAi:claude"]')
    await p.waitForSelector('.heard')
    await stage({ shows: '출시 전에 할 일과 지금 몇 칸 왔는지', press: '끝낸 일 표시하기, AI에게 맡기기', keeps: '끝낸 표시', ago: 27 })
    await tell(p, 'making')
    await snap(p, 'make-drawing')
    await query({ op: 'drawn' })
    await tell(p, 'made')
    // A page with faults goes back to the tool first, twice at most.
    await p.waitForSelector('dialog[open] .askSheet', { timeout: 30000 })
    if (process.env.VIBEMON_MADE) {
      // With a page a real tool drew: ask for one change, then use it, so the
      // alert has something to count.
      await p.keyboard.press('Escape')
      await p.fill('[data-say]', '배경은 밤하늘로 바꾸고, 3일 동안 하나도 못 끝내면 알려 줘')
      await p.click('[data-do="bSay"]')
      await p.waitForFunction(() => document.querySelectorAll('.mineSay').length > 1)
      await p.waitForSelector('.bHead [data-do^="bPlace:"]')
      await p.waitForTimeout(500)
      if (await p.$('dialog[open]')) await p.keyboard.press('Escape')
      await p.click('[data-do="bView:full"]')
      await p.waitForTimeout(700)
      await fillPage(p)
      await snap(p, 'make-full')
      await p.click('[data-do="bAim"]')
      await p.frameLocator('.fullStage iframe').locator('button:visible').first().click()
      await p.waitForSelector('.inputBox .at')
      await p.fill('[data-say]', '노란색으로 바꿔 줘')
      await snap(p, 'make-point')
      await p.fill('[data-say]', '')
      await p.click('.inputBox .at')
      await p.click('[data-do="bBells"]')
      await p.waitForSelector('dialog[open] .askSheet')
    }
    await snap(p, 'make-allow')
    await p.click('dialog [data-do="bAllow:1"]')
    await p.waitForSelector('.bells')
    await snap(p, 'make-bells')
    await p.click('[data-do="bView:full"]')
    await p.waitForTimeout(600)
    if (!process.env.VIBEMON_MADE) await snap(p, 'make-full')
    await p.click('[data-do="bView:phone"]')
    await p.waitForTimeout(500)
    await snap(p, 'make-phone')
    await p.click('[data-do="bView:card"]')
    await snap(p, 'make-card')
    await p.click('[data-do="bView:window"]')
    await p.waitForTimeout(500)
    await snap(p, 'make-window')
    await p.click('[data-do="bSets"]')
    await snap(p, 'make-settings')
    await p.click('dialog [data-do="close"]')
    await p.click('.bHead [data-do^="bPlace:"]')
    await p.waitForSelector('.pale.done')
    await p.click('.pale.done')
    await p.waitForSelector(pane('board'))
    await p.waitForTimeout(900)
    await snap(p, 'board-made')
  },
  // The three apps there are to copy.
  async apps({ open }) {
    const p = await open()
    for (const id of ['first10', 'cockpit', 'building']) {
      await to(p, 'make:')
      await p.click(`[data-do="bCopy:${id}"]`)
      await p.waitForSelector('.fullStage iframe')
      await p.waitForTimeout(700)
      const page = p.frameLocator('.fullStage iframe')
      if (id === 'first10') {
        // Four invented people, one of them all the way to signing up.
        for (const [name, from] of [['도윤', 'Threads'], ['서아', '디스콰이엇'], ['민준', 'X'], ['하린', 'Threads']]) {
          await page.locator('button', { hasText: '찾은 사람 적기' }).click()
          await page.locator('[data-at="new-name"]').fill(name)
          await page.locator('[data-at="new-from"]').fill(from)
          await page.locator('.key', { hasText: '적어 두기' }).click()
          await p.waitForTimeout(250)
        }
        for (const [name, steps] of [['도윤', ['말 걸었어요', '써 봤대요', '가입했어요']], ['서아', ['말 걸었어요']]]) {
          await page.locator('.one', { hasText: name }).click()
          for (const step of steps) {
            await page.locator('.key', { hasText: step }).click()
            await p.waitForTimeout(250)
          }
        }
        await page.locator('body').evaluate(() => {
          for (const e of [document.scrollingElement, ...document.querySelectorAll('*')]) e.scrollTop = 0
        })
      }
      await snap(p, 'app-' + id)
      if (id === 'cockpit') {
        await page.locator('.order').first().click()
        await p.waitForSelector('dialog[open] .askSheet')
        await snap(p, 'app-work')
        await p.click('dialog [data-do="close"]')
      }
      await p.click('[data-do="bView:phone"]')
      await p.waitForTimeout(500)
      await snap(p, 'app-' + id + '-phone')
      await p.click('[data-do="bView:card"]')
      await p.waitForTimeout(400)
      await snap(p, 'app-' + id + '-card')
      await p.click('.bHead [data-do^="bPlace:"]')
      await p.waitForSelector('.pale.done')
    }
    await to(p, 'board')
    await p.waitForTimeout(700)
    await snap(p, 'app-board')
    await p.click('[data-do^="full:building"]')
    await p.waitForSelector('.fullPage iframe')
    await p.waitForTimeout(600)
    await snap(p, 'app-open')
    const building = await p.evaluate(() => document.querySelector('[data-do^="bWindow:"]')?.dataset.do.split(':')[1])
    if (building) {
      const alone = await open('own-' + building, 1100, 760)
      await alone.waitForTimeout(900)
      await snap(alone, 'app-window')
    }
  },
  // The plugins of the market that are pages of their own: the page about each
  // and its full view, before it is on a board.
  async shelf({ query, open }) {
    await query({ op: 'history' })
    const first = await open()
    const all = await first.evaluate(async () => (await import('/src/board/catalog.ts')).catalog().filter((x) => x.page && x.full).map((x) => x.id))
    for (const goal of ['all', 'miss', 'tell', 'look', 'save', 'fun']) {
      await to(first, 'market')
      await first.click(`[data-do="bGoal:${goal}"]`)
      await first.waitForTimeout(700)
      await snap(first, 'market-' + goal)
    }
    const queue = [...all]
    await Promise.all(
      Array.from({ length: 4 }, async () => {
        const p = await open()
        for (let id = queue.shift(); id; id = queue.shift()) {
          await to(p, 'plugin:' + id)
          await p.waitForSelector(`[data-do="full:${id}"]`)
          await p.waitForTimeout(900)
          await snap(p, 'plugin-' + id)
          await p.click(`[data-do="full:${id}"]`)
          await p.waitForSelector('.fullPage iframe')
          await p.waitForTimeout(700)
          await snap(p, 'plugin-' + id + '-full')
        }
      }),
    )
  },
  // A page a real tool drew (see src-tauri/examples/make.rs), only when named:
  //   VIBEMON_MADE=<file> node scripts/screens.mjs <folder> real
  async real({ open }) {
    if (!process.env.VIBEMON_MADE) return
    const p = await open()
    await to(p, 'make:')
    await p.fill('[data-say]', '크게 볼 때도 쓰게 만들어 줘')
    await p.click('[data-do="bStart"]')
    if (await p.$('.aiMenu.start')) await p.click('[data-do="bAi:claude"]')
    await p.waitForSelector('.bHead [data-do^="bPlace:"]')
    if (await p.$('dialog[open] [data-do="bAllow:1"]')) await p.click('dialog [data-do="bAllow:1"]')
    await p.click('[data-do="bView:full"]')
    await p.waitForTimeout(900)
    await snap(p, 'real-empty')
    const page = await fillPage(p)
    await snap(p, 'real-typed')
    const press = page.locator('button:visible, input[type=checkbox]:visible')
    console.log('BUTTONS', JSON.stringify(await press.evaluateAll((all) => all.map((x) => (x.getAttribute('aria-label') || x.textContent || x.type).trim().slice(0, 24)))))
    await p.click('[data-do="bView:card"]')
    await p.waitForTimeout(500)
    await snap(p, 'real-card')
    await p.click('[data-do="bBells"]').catch(() => {})
    await p.waitForTimeout(400)
    await snap(p, 'real-bells')
  },
  // An app that reads once a day: understood, changed by hand, in full, on the
  // phone, on the board, and what it shows a day later.
  async daily({ query, open }) {
    const stage = (view) => query({ op: 'stage', view })
    await query({ op: 'history' })
    const p = await open()
    await to(p, 'make:')
    await p.click('[data-do="bLook:own"]')
    await p.fill('[data-say]', '하루에 한 번씩 내가 코딩한 전체 내역을 기반으로 애니메이션을 만들어')
    await p.click('[data-do="bStart"]')
    await p.waitForSelector('.aiMenu.start')
    await stage({ hold: true })
    await p.click('[data-do="bAi:claude"]')
    await p.waitForSelector('.heard')
    await stage({
      shows: '코딩한 날들이 객차로 이어진 기차 애니메이션',
      press: '큰 화면에서 기차 전체와 지난 장면을 봐요',
      again: 'day 21:00',
      instead: '전체 내역은 앱에 남아 있는 날부터 최대 1년치이고, 카드에는 최근 14일만 나와요.',
      ago: 27,
    })
    await tell(p, 'making')
    await snap(p, 'daily-heard')
    await p.click('.heard [data-do="bPace"]')
    await p.waitForSelector('.paceSheet')
    await snap(p, 'daily-pace')
    await p.click('dialog footer [data-do="close"]')
    await query({ op: 'drawn' })
    await stage({ hold: false })
    await tell(p, 'made')
    await p.waitForSelector('.talk .paceLine')
    await p.click('[data-do="bView:full"]')
    await p.waitForTimeout(1500)
    await snap(p, 'daily-full')
    await p.click('[data-do="bView:phone"]')
    await p.waitForTimeout(1200)
    await snap(p, 'daily-phone')
    await p.click('[data-do="bSets"]')
    await snap(p, 'daily-settings')
    await p.click('dialog [data-do="close"]')
    await p.click('.bHead [data-do^="bPlace:"]')
    await p.waitForSelector('.pale.done')
    await p.click('.pale.done')
    await p.waitForSelector(pane('board'))
    await p.waitForTimeout(1200)
    await snap(p, 'daily-board')
    await stage({ later: 86_400 })
    await query({ op: 'checkedWeek' })
    await tell(p, 'due')
    await p.waitForTimeout(1500)
    await snap(p, 'daily-next')
  },
  // What someone new meets in the content tab. Without a graphics card the
  // scene is its three cards, lying flat; then the place to connect a channel.
  async intro({ query, open }) {
    await query({ op: 'newcomer' })
    const p = await open()
    await p.waitForSelector('.itUi[data-step="plain"], .itUi[data-step="feed"]')
    await p.waitForTimeout(900)
    await snap(p, 'intro-scene')
    await p.evaluate(() => document.querySelector('.itActs .main, .itSkip').click())
    await p.waitForSelector('.itChannels, .pickCards')
    await snap(p, 'intro-channel')
  },
  // The first menu: three ideas, one being made, a finished one and how far
  // they went. SCREENS_MADE=<folder> puts real files in place of the drawn ones.
  async content({ query, open }) {
    const act = (id, change) => query({ op: 'act', action: { op: 'content', id, change } })
    const p = await open()
    await p.route('http://made.localhost/**', standIn)
    await to(p, 'content')
    await snap(p, 'content-none')
    await query({ op: 'contents' })
    await tell(p, 'content')
    await snap(p, 'content-decide')
    const all = (await query({ op: 'load' })).projects
    const game = all[2]
    const [doing, done] = ['making', 'ready'].map((s) => game.content.pieces.find((x) => x.stage === s).id)
    await to(p, 'content:making')
    await snap(p, 'content-making')
    await to(p, 'ctOpen:' + done, '.ctWords')
    await snap(p, 'content-finished')
    await p.click(`[data-do="ctPost:${done}"]`)
    await p.waitForSelector('.ctPlaces')
    await snap(p, 'content-places')
    await p.click(`[data-do="ctTo:${done}:instagram"]`)
    await p.waitForSelector('[data-bind=ctLink]')
    await snap(p, 'content-asked')
    await act(game.id, { do: 'out', piece: done, place: 'instagram', url: '' })
    await tell(p, 'content')
    await to(p, 'content')
    await p.waitForSelector('.ctCards')
    await snap(p, 'content-three')
    await to(p, 'content:out')
    await snap(p, 'content-results')
    await to(p, 'ctOpen:' + done, '.ctCount')
    await snap(p, 'content-numbers')
    await p.click(`[data-do="ctDropAsk:${done}"]`)
    await snap(p, 'content-delete')
    await p.click('dialog [data-do="close"]')
    await query({ op: 'act', action: { op: 'picks', on: false, join: [] } })
    for (const x of all) for (const o of x.content.offers) await act(x.id, { do: 'pass', offer: o.id })
    await tell(p, 'content')
    await to(p, 'content')
    await p.waitForSelector('.wkAgree')
    await snap(p, 'content-off')
    const small = await open('pop', 420, 720)
    await snap(small, 'content-menubar')
    void doing
  },
  async week({ query, open }) {
    const promo = (id, change) => query({ op: 'act', action: { op: 'promo', id, change } })
    await query({ op: 'act', action: { op: 'picks', on: false, join: [] } })
    await query({ op: 'act', action: { op: 'products', ids: [] } })
    const p = await open()
    await to(p, 'home')
    await p.waitForSelector('.pickCard')
    await p.locator('.pickCard', { hasText: 'framekit' }).click()
    await p.locator('.pickCard', { hasText: 'notes-app' }).click()
    await snap(p, 'week-choose')
    await query({ op: 'reset', lang: 'ko' })
    await p.reload()
    await p.waitForSelector(pane('board'))
    await p.addStyleTag({ content: '#toast{display:none!important}' })
    const me = (await query({ op: 'load' })).projects[0].id
    await to(p, 'home')
    await p.waitForSelector('.postInput')
    await snap(p, 'week-post')
    await p.evaluate(() => document.querySelector('[data-do="toggleMedia"]').click())
    await p.waitForSelector('.inkMedia .coverSvg')
    await snap(p, 'week-picture')
    await p.evaluate(() => document.querySelector('[data-do="toggleMedia"]').click())
    await p.click('.bFoot [data-do="intent"]')
    await p.waitForSelector('[data-do="wkSent"]')
    await p.fill('[data-bind=site]', 'framekit.example.com')
    await p.click(`[data-do="wkSite:${me}"]`)
    await p.waitForSelector('[data-do="wkSiteCopy"]')
    await snap(p, 'week-asked')
    await p.click('[data-do="wkSent"]')
    await p.waitForSelector('[data-bind=asked]')
    await p.fill('[data-bind=asked]', '영상 하나 만드는 데 하루가 걸려요. 다들 어떻게 하세요?')
    await p.click('.gateAsk')
    await p.waitForSelector('[data-bind=answer]')
    await snap(p, 'week-answer')
    await p.click('[data-do="wkAnswerCopy"]')
    await p.click('[data-do="wkReplied"]')
    await p.waitForSelector('[data-do^="wkReplies:"]')
    await snap(p, 'week-replies')
    await p.click('[data-do="wkChecked"]')
    await p.waitForSelector('.wkDone')
    await p.waitForTimeout(500)
    await snap(p, 'week-done')
    await to(p, 'queue:' + me)
    await snap(p, 'week-sent')
    await promo(me, { do: 'goal', goal: 3 })
    await promo(me, { do: 'place', place: 'naver', on: true })
    await to(p, 'board')
    await to(p, 'home:' + me)
    await p.waitForSelector('[data-do="wkPiece:naver"]')
    await snap(p, 'week-launch')
    await p.click('[data-do="wkPiece:naver"]')
    await tell(p, 'change')
    await p.waitForSelector('.ink.piece')
    await snap(p, 'week-piece')
    await to(p, 'finding:' + me)
    await snap(p, 'week-settings')
    await to(p, 'channels')
    await snap(p, 'sns-out')
    await p.click('[data-do="login:google"]')
    await tell(p, 'social')
    await p.click('[data-do="snsLink:threads"]')
    await tell(p, 'social')
    await p.waitForFunction(() => document.querySelector('[data-net="threads"]')?.textContent?.includes('@sample_dev'))
    await snap(p, 'sns-linked')
    await to(p, 'direction')
    await snap(p, 'sns-direction')
    await query({ op: 'reset', lang: 'ko' })
    await query({ op: 'shell', operation: 'login', value: 'google' })
    await p.reload()
    await p.waitForSelector(pane('board'))
    await p.addStyleTag({ content: '#toast{display:none!important}' })
    await tell(p, 'social')
    await to(p, 'channels')
    await p.click('[data-do="snsLink:threads"]')
    await tell(p, 'social')
    await p.waitForFunction(() => document.querySelector('[data-net="threads"]')?.textContent?.includes('@sample_dev'))
    await to(p, 'home')
    await p.click('.bFoot .gold')
    await p.waitForSelector(pane('review'))
    await snap(p, 'week-review')
  },
  async quiet({ query, open }) {
    const p = await open()
    await to(p, 'home')
    await p.waitForSelector('.postInput')
    for (let i = 0; i < 6 && (await p.locator(pane('home') + ' [data-do="passIdea"]').count()); i++) {
      await p.click(pane('home') + ' [data-do="passIdea"]')
      await p.waitForTimeout(400)
    }
    await query({ op: 'picked', reply: { ideas: [], none: '이번 주는 정리만 했어요.' } })
    await tell(p, 'picked')
    await p.waitForSelector('.wkQuiet')
    await snap(p, 'week-quiet')
  },
  async log({ query, open }) {
    const p = await open()
    const { projects } = await query({ op: 'load' })
    for (const r of ['projects', 'project:' + projects[1].id, 'sessions', 'context', 'saved', 'activity', 'weekly', 'card', 'persona']) {
      await to(p, r)
      await snap(p, 'log-' + r.split(':')[0])
    }
    await to(p, `evidence:${projects[0].id}:${projects[0].events[0].id}`)
    await snap(p, 'log-evidence')
    await to(p, 'sessions')
    await p.locator(pane('sessions') + ' [data-do^="liveSession:"]').first().click()
    await p.waitForSelector('.page-liveSession')
    await snap(p, 'log-live')
    await query({ op: 'history' })
    await to(p, 'persona')
    await p.click(pane('persona') + ' [data-do="personaStart"]')
    await p.waitForSelector(pane('persona') + ' .typeBox')
    await p.waitForTimeout(700)
    await snap(p, 'log-type')
    const go = (c) => p.evaluate((c) => document.querySelector(`[data-do="${c}"]`)?.click(), c)
    await go('personaCheck')
    await p.waitForSelector('.page-personaCheck')
    await snap(p, 'log-type-check')
    await go('personaAnswer:1:0')
    await p.waitForTimeout(150)
    await p.click('.page-personaCheck [data-do^="personaFocus:"]')
    await p.waitForTimeout(150)
    await go('personaConfirm')
    await p.waitForSelector(pane('persona') + ' .memo')
    await p.waitForTimeout(400)
    await snap(p, 'log-type-mine')
    await to(p, 'personaCard')
    await p.waitForTimeout(500)
    await snap(p, 'log-type-card')
  },
  async team({ query, open }) {
    const p = await open()
    await to(p, 'teams')
    await snap(p, 'team-signed-out')
    await query({ op: 'shell', operation: 'login', value: 'google' })
    await query({ op: 'shell', operation: 'team', value: '{"do":"list"}' })
    await tell(p, 'board', 'social')
    await snap(p, 'team-list')
    const crew = '10000000-0000-4000-8000-000000000001'
    await p.click(`.tree [data-do="tOpen:${crew}"]`)
    await p.waitForSelector(pane('teamboard'))
    const first = (await query({ op: 'load' })).projects[0].id
    await p.evaluate((c) => document.querySelector(`[data-do="${c}"]`)?.click(), `tShow:${crew}:${first}`)
    await tell(p, 'board', 'social')
    await p.waitForTimeout(500)
    await snap(p, 'team-board')
    for (const r of ['teamweek', 'people', 'teamsetup']) {
      await p.click(`.bTabs [data-do="tPage:${r}"]`)
      await p.waitForSelector(pane(r))
      await snap(p, 'team-' + r)
    }
    await to(p, 'teams')
    await p.click(pane('teams') + ' [data-do="tForm:new"]')
    await p.waitForSelector('.formBox')
    await snap(p, 'team-new')
    await to(p, 'join')
    await snap(p, 'team-join')
  },
  // People who are coding now, at twenty past one at night.
  async near({ query, open }) {
    const later = 11 * 3600 + 20 * 60
    await query({ op: 'stage', view: { later } })
    const p = await open()
    await p.clock.setFixedTime((await query({ op: 'load' })).now * 1000)
    const people = (n) => '70000000-0000-4000-8000-' + String(n).padStart(12, '0')
    const ask = (value) => query({ op: 'shell', operation: 'near', value: JSON.stringify(value) })
    await to(p, 'near')
    await snap(p, 'near-signed-out')
    await query({ op: 'shell', operation: 'login', value: 'google' })
    for (const as of ['none', 'offline']) {
      await ask({ do: 'test', as })
      await tell(p, 'social')
      await snap(p, 'near-' + as)
    }
    await ask({ do: 'test' })
    await to(p, 'board')
    await to(p, 'near')
    await p.waitForSelector('.nStart')
    await snap(p, 'near-start')
    await p.click('[data-do="nShown:off"]')
    await snap(p, 'near-start-off')
    await p.click('[data-do^="nShown:"]')
    await p.click('[data-do="nStart"]')
    await p.waitForSelector('.nHello')
    await snap(p, 'near-hello')
    await p.click(`[data-do="nOpen:${people(2)}"]`)
    await p.waitForSelector('.nSay')
    await snap(p, 'near-talk')
    await p.click('[data-do="nMenu"]')
    await snap(p, 'near-menu')
    for (const cmd of ['nReport', 'nHide']) {
      if (!(await p.$('.nMenu > div'))) await p.click('[data-do="nMenu"]')
      await p.click(`.nMenu [data-do="${cmd}:${people(2)}"]`)
      await p.waitForSelector('dialog[open]')
      await snap(p, 'near-' + cmd.slice(1).toLowerCase())
      await p.click('dialog [data-do="close"]')
    }
    for (const [n, name] of [[4, 'left'], [6, 'new'], [7, 'greeted']]) {
      await p.click(`[data-do="nOpen:${people(n)}"]`)
      await p.waitForTimeout(300)
      await snap(p, 'near-' + name)
    }
    await p.click('[data-do="nPlace"]')
    await p.waitForSelector('dialog[open]')
    await snap(p, 'near-place')
    await p.click('dialog [data-do="close"]')
    await to(p, 'plugin:near')
    await snap(p, 'near-plugin')
    await p.click('[data-do="bPut:near"]')
    await to(p, 'board')
    await p.waitForSelector(pane('board') + ' .v-near')
    await snap(p, 'near-board')
  },
  async claude({ query, open }) {
    const p = await open()
    await to(p, 'mcp')
    await snap(p, 'claude-signed-out')
    await query({ op: 'shell', operation: 'login', value: 'google' })
    const now = (await query({ op: 'load' })).now
    // What the service would say, on top of what the stand-in made of it.
    const say = async (change) => {
      const view = await query({ op: 'shell', operation: 'account' })
      await query({ op: 'social', view: { ...view, assistant: { ...view.assistant, ...change } } })
      await tell(p, 'social')
    }
    await say({ state: 'ok' })
    await to(p, 'board')
    await to(p, 'mcp')
    await tell(p, 'social')
    await snap(p, 'claude-start')
    for (const i of [1, 2]) {
      await p.click(`[data-do="aAsk:${i}"]`)
      await snap(p, 'claude-ask-' + i)
    }
    await p.click('[data-do="aAsk:0"]')
    await p.click('[data-do="aLink"]')
    await p.waitForSelector('[data-do="aStop"]')
    await snap(p, 'claude-waiting')
    await p.click('[data-do="aStop"]')
    await say({ state: 'offline' })
    await snap(p, 'claude-offline')
    await say({ state: 'none' })
    await snap(p, 'claude-not-open')
    const away = { device: 'dev-2', computer: '예시 PC', local: 'far', name: 'pocket-run', on: false, here: false }
    await say({ state: 'ok', links: [{ app: 'claude', at: now }], projects: [away] })
    await snap(p, 'claude-first')
    await p.click('[data-do^="aAllow:"][data-do$=":1"]')
    await p.waitForSelector('.mxCopy')
    await tell(p, 'social')
    await say({
      week: 9,
      told: [
        { app: 'claude', what: 'waiting', n: 1, project: '', at: now - 3600 },
        { app: 'claude', what: 'posts', n: 1, project: 'framekit', at: now - 20 * 3600 },
        { app: 'claude_code', what: 'waiting', n: 0, project: '', at: now - 23 * 3600 },
      ],
    })
    await snap(p, 'claude-on')
    await p.click('[data-do="aLeave"]')
    await p.waitForSelector('dialog[open]')
    await snap(p, 'claude-leave')
  },
  async settings({ query, open }) {
    const p = await open()
    await to(p, 'board')
    await p.click('.bHead [data-do="alerts"]')
    await p.waitForTimeout(500)
    await snap(p, 'top-alerts')
    await p.keyboard.press('Escape')
    await to(p, 'board')
    await p.click('.bHead [data-do="find"]')
    await p.waitForTimeout(500)
    await snap(p, 'top-search')
    await p.keyboard.press('Escape')
    await query({ op: 'shell', operation: 'login', value: 'google' })
    await tell(p, 'social')
    await p.click('.bMe [data-do="pref:general"]')
    await p.waitForSelector('.setnav')
    for (const c of await p.$$eval('.setnav [data-do^="pref:"]', (all) => all.map((x) => x.dataset.do))) {
      await p.click(`.setnav [data-do="${c}"]`)
      await p.waitForTimeout(250)
      await snap(p, 'set-' + c.slice(5))
    }
    await to(p, 'update')
    await snap(p, 'set-version')
  },
  async pop({ query, open }) {
    const p = await open('pop', 372, 728)
    await snap(p, 'pop-menu')
    for (const r of ['write', 'trace', 'handover', 'status', 'prefs']) {
      await route(p, 'pop:' + r)
      await p.waitForSelector('.pop-' + r)
      await snap(p, 'pop-' + r)
    }
    await route(p, 'pauseMac')
    await p.waitForSelector('.pop-sleep')
    await snap(p, 'pop-sleep')
    await query({ op: 'load' })
  },
}
let failed = 0
await Promise.all(
  Object.entries(parts)
    .filter(([name]) => !only.length || only.includes(name))
    .map(async ([name, run]) => {
      const s = await stand()
      if (process.env.SCREENS_THEME) await s.query({ op: 'act', action: { op: 'theme', name: process.env.SCREENS_THEME } })
      await run(s).catch((e) => {
        failed++
        console.log('STOPPED', name, String(e.message).split('\n').slice(0, 4).join(' | '))
      })
      s.end()
    }),
)
await browser.close()
await server.close()
process.exit(failed ? 1 : 0)
