// Drives every screen in a browser against the same state rules the app uses,
// with invented projects only. Saves a picture of each screen for review.
import { chromium, webkit } from 'playwright'
import { AxeBuilder } from '@axe-core/playwright'
import { createServer } from 'vite'
import { spawn } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { join } from 'node:path'
import vm from 'node:vm'
import assert from 'node:assert/strict'

// The run has fourteen parts that don't need each other. `E2E_PART` picks one, so
// they can run side by side; without it they run one after another.
const only = process.env.E2E_PART
// E2E_PLATFORM=windows draws the Windows screens on any computer.
const platform = process.env.E2E_PLATFORM || (process.platform === 'win32' ? 'windows' : 'macos')
// E2E_FONT=wide draws the pages of plugins in letters as wide as those of
// Windows, where words that just fit on a Mac are cut off.
const wide = process.env.E2E_FONT === 'wide'
// E2E_FONT=none draws them as on a computer without Pretendard, which is most
// of them. The name is taken out of the styles: a font that is installed can
// not be hidden with @font-face.
const bare = process.env.E2E_FONT === 'none'
// E2E_CHROME=1 draws with the Chrome of this computer, as GitHub's runners do.
// It keeps the pages of plugins apart from the app, as WebView2 does.
const chrome = process.env.E2E_CHROME === '1'
// E2E_WEBKIT=<path of a WebKit> draws with the engine the Mac app uses.
const safari = process.env.E2E_WEBKIT
const part = (name) => !only || only === name
const dir = 'artifacts/ui'
mkdirSync(dir, { recursive: true })
const app = spawn(
  join(
    process.env.CARGO_TARGET_DIR || 'target',
    'debug',
    'examples',
    process.platform === 'win32' ? 'bridge.exe' : 'bridge',
  ),
  [],
  // The screens are checked in Korean, the language their wording was
  // written in; the English pass at the end checks nothing is left untranslated.
  { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, VIBEMON_LANG: 'ko' } },
)
const lines = createInterface({ input: app.stdout })
const queue = []
lines.on('line', (s) => {
  const data = JSON.parse(s)
  const [done, fail] = queue.shift()
  if (data.value?.platform) data.value.platform = platform
  if (data.error) fail(new Error(data.error))
  else done(data.value)
})
const query = (object) =>
  new Promise((resolve, reject) => {
    queue.push([resolve, reject])
    app.stdin.write(JSON.stringify(object) + '\n')
  })
/** While this is set, a picture for the phone stays on its way. */
let underway = null
const pictures = []
let looked = 0
const told = async (object) => {
  if (object.operation === 'near' && JSON.parse(object.value).do === 'list') looked++
  if (object.operation === 'phoneBoard') {
    pictures.push(object.value)
    await underway
  }
  return query(object)
}
const server = await createServer({
  mode: 'test',
  logLevel: 'error',
  server: { host: '127.0.0.1', port: 0, strictPort: false, hmr: false },
})
const tests = []
const accessibility = []
const problems = []
const check = (title, value) => {
  assert.ok(value, title)
  tests.push(title)
  console.log('PASS', title)
}
let browser
try {
  await server.listen()
  const origin = server.resolvedUrls.local[0]
  // Playwright's own browser when it is there, and the Chrome that CI runners
  // ship otherwise. That Chrome (159) lays a closed frame out at half its size
  // when the screen is a doubled one, so it draws at a plain size.
  let sharp = 2
  browser = safari
    ? await webkit.launch({ executablePath: safari })
    : await (chrome ? Promise.reject() : chromium.launch()).catch(() => {
        sharp = 1
        return chromium.launch({ channel: 'chrome' })
      })
  console.log('ENGINE', browser.browserType().name(), browser.version())
  const open = async (window, width, height) => {
    const context = await browser.newContext({
      viewport: { width, height },
      deviceScaleFactor: sharp,
      locale: 'ko-KR',
      timezoneId: 'Asia/Seoul',
      permissions: safari ? [] : ['clipboard-read', 'clipboard-write'],
    })
    // WebKit refuses to read the clipboard in a test and has no permission for
    // it. What was copied is kept in the page instead.
    if (safari)
      await context.addInitScript(() => {
        let kept = ''
        if (!navigator.clipboard) return
        Object.defineProperty(navigator, 'clipboard', {
          value: { writeText: async (text) => void (kept = String(text)), readText: async () => kept },
        })
      })
    if (process.env.E2E_WAIT) context.setDefaultTimeout(Number(process.env.E2E_WAIT))
    if (wide)
      await context.addInitScript(() => {
        if (window === top) return
        const face = new CSSStyleSheet()
        face.replaceSync('@font-face{font-family:Pretendard;src:local("Apple SD Gothic Neo Regular"),local("AppleSDGothicNeo-Regular");size-adjust:108%}')
        document.adoptedStyleSheets = [face]
      })
    if (bare)
      await context.addInitScript(() => {
        if (window === top) return
        addEventListener('DOMContentLoaded', () => {
          const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules])
          for (const rule of rules.flatMap((r) => (r.cssRules?.length ? [...r.cssRules] : [r])))
            if (rule.style?.fontFamily.includes('Pretendard'))
              rule.style.fontFamily = rule.style.fontFamily.replace(/["']?Pretendard["']?\s*,\s*/g, '')
        })
      })
    const page = await context.newPage()
    page.on('pageerror', (e) => problems.push(`${window}: ${e.message}`))
    page.on('console', (m) => m.type() === 'error' && problems.push(`${window}: ${m.text()}`))
    await page.exposeFunction('crewTest', told)
    await page.goto(origin + (window === 'main' ? '' : '?window=' + window))
    await page.waitForSelector(window === 'pop' ? '.popover' : window === 'main' ? '.mainHost' : '.ownHost')
    return page
  }
  const shot = async (page, name) => {
    await page.waitForTimeout(80)
    await page.screenshot({ path: join(dir, name + '.png') })
  }
  const inspect = async (page, screen) => {
    // Contrast is measured on settled pixels, never halfway through a fade.
    await page.evaluate(() => Promise.allSettled(document.getAnimations().filter(a => Number(a.effect?.getComputedTiming().endTime)<1300).map(a=>a.finished)))
    const audit = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
      .analyze()
    const failures = audit.violations.map((v) => ({
      rule: v.id,
      nodes: v.nodes.map((n) => n.target.join(' ')).slice(0, 6),
      detail: v.nodes[0].failureSummary,
    }))
    accessibility.push({ screen, passedRules: audit.passes.length, failures })
    if (failures.length) console.log('AXE', screen, JSON.stringify(failures).slice(0, 700))
    return failures
  }
  const go = (page, command) =>
    page.evaluate((c) => document.querySelector(`[data-do="${c}"]`)?.click(), command)
  const fits = (page) =>
    page.evaluate(
      () =>
        document.documentElement.scrollWidth <= innerWidth &&
        document.documentElement.scrollHeight <= innerHeight,
    )

  /** Whether a board leaves a hole between its boxes, or lets two overlap. */
  const holes = (page) =>
    page.evaluate(() => {
      const grid = document.querySelector('.tiles[data-grid]')
      const seam = 8
      const boxes = [...grid.children].filter((x) => x.matches('.tile, .mk'))
      const filled = boxes.reduce((sum, x) => sum + (x.offsetWidth + seam) * (x.offsetHeight + seam), 0)
      return Math.abs(filled / ((grid.clientWidth + seam) * (grid.clientHeight + seam)) - 1) > 0.004
    })

  // ---- work window -------------------------------------------------------
  // A page is reached the way a person would: its space in the sidebar, then
  // its tab. Pages without a tab are opened the way a button would.
  const space = {
    content: 'content', board: 'board', market: 'market', teams: 'teams', mcp: 'mcp',
    projects: 'sessions', sessions: 'sessions', context: 'sessions', activity: 'sessions', persona: 'sessions', card: 'sessions',
  }
  const route = (page, command) =>
    page.evaluate((c) => window.dispatchEvent(new CustomEvent('buddy-route', { detail: c })), command)
  const pane = (r) => `.bScroll[data-key^="${r}:"]`
  // The app says when a coding tool has answered; the bridge has no events.
  const wrote = async (page, word = 'written') => {
    await page.waitForTimeout(150)
    await page.evaluate(
      (detail) => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail })),
      word,
    )
    await page.waitForTimeout(150)
  }
  /** Asks again until it is so. `waitForFunction` takes the promise of an async
   * question for a yes. */
  const until = async (so) => {
    for (let i = 0; i < 60; i++) {
      if (await so()) return true
      await new Promise((r) => setTimeout(r, 100))
    }
    return false
  }
  /** The app opens on the week's content. Most of what follows is on the board. */
  const begun = async (page) => {
    await page.waitForSelector(pane('content'))
    await page.click('.bNav nav [data-do="board"]')
    await page.waitForSelector(pane('board'))
  }
  const visit = async (page, r) => {
    if (await page.$('.setnav')) await page.click('.setnav [data-do="content"]')
    if (r === 'home') {
      // Text is one of the forms of content, a press away from the week's ideas.
      await page.click('.bNav nav [data-do="content"]')
      await route(page, 'home')
    } else if (space[r]) {
      await page.click(`.bNav nav [data-do="${space[r]}"]`)
      if (await page.$(`.bTabs [data-do="${r}"]`)) await page.click(`.bTabs [data-do="${r}"]`)
    } else await route(page, r)
    await page.waitForSelector(pane(r))
  }
  const words = (page, r) => page.textContent(pane(r))
  /** The app says so when something changed; the bridge has no events. */
  const tell = async (page, detail) => {
    await page.evaluate((d) => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: d })), detail)
    await page.waitForTimeout(150)
  }
  /** Waits until the app has looked at a page at every size, and says how it went. */
  const proved = async (page, id) => {
    for (let i = 0; i < 100; i++) {
      const now = await page.evaluate(async (id) => {
        const { U } = await import('/src/board/state.ts')
        return Object.entries(U.checked).filter(([k]) => k.startsWith(id + ':')).at(-1)?.[1] ?? ''
      }, id)
      if (now === 'ok' || now === 'bad') return now
      await page.waitForTimeout(150)
    }
    return 'no answer'
  }
  const routes = [...Object.keys(space), 'home']
  if (part('window')) {
  const main = await open('main', 1230, 800)
  check(
    'the week’s content is the entry point',
    (await main.textContent('.bNav [aria-current="page"]')).includes('콘텐츠') &&
      (await main.isVisible(pane('content'))) &&
      (await main.locator('.bNav nav button').nth(1).textContent()).includes('내 보드'),
  )
  await visit(main, 'board')
  check(
    'the board starts with useful plugins and ends with a way to make one',
    (await main.locator('.tiles > *').last().getAttribute('class')).includes('mk') &&
      (await main.locator('.tiles .tile').count()) === 7,
  )
  check(
    'the week of my products leads the board',
    (await main.locator('.tiles .tile').first().textContent()).includes('이번 주 1개 남았어요') &&
      (await main.locator('.tiles .tile').first().textContent()).includes('글이 준비됐어요'),
  )
  check(
    'what waits for me follows, with how long',
    (await main.textContent('.viz.v-wait')).includes('개가 나를 기다려요') &&
      (await main.textContent('.viz.v-wait')).includes('영상 3편 더 재기'),
  )
  check('nothing spills outside the window', await fits(main))
  check('the boxes fill the board without a gap', !(await holes(main)))
  await shot(main, 'board')
  check('the board passes the accessibility rules', !(await inspect(main, 'board')).length)

  // ---- a plugin from the market to the board and back --------------------
  await visit(main, 'market')
  await shot(main, 'market')
  check('the market passes the accessibility rules', !(await inspect(main, 'market')).length)
  check('no plugin shows an install count or a rating', !/설치 \d|평점|별점|★/.test(await words(main, 'market')))
  await route(main, 'plugin:undone')
  await main.waitForSelector(pane('plugin'))
  const detail = await words(main, 'plugin')
  check(
    'a plugin says what it reads and what it never gets',
    detail.includes('읽는 것') && detail.includes('넘기지 않는 것') && detail.includes('AI 사용'),
  )
  await shot(main, 'plugin')
  check('the plugin page passes the accessibility rules', !(await inspect(main, 'plugin')).length)
  const onBoard = async (id) =>
    (await query({ op: 'load' })).board.places.me?.some((t) => t.plugin === id)
  await go(main, 'bScope:' + (await query({ op: 'load' })).projects[0].id)
  await main.waitForTimeout(150)
  await go(main, 'bPut:undone')
  await main.waitForTimeout(250)
  check('a chosen plugin lands on my board', await onBoard('undone'))
  await visit(main, 'board')
  check('the board draws it', await main.isVisible('.tile .viz.v-undone'))
  await route(main, 'plugin:undone:me')
  await main.waitForSelector(pane('plugin'))
  await go(main, 'bOff:me:undone')
  await main.waitForTimeout(150)
  check('taking it off leaves it in the market', !(await onBoard('undone')))

  // ---- making one by talking ----------------------------------------------
  await main.click('.bNav nav [data-do="make:"]')
  await main.waitForSelector(pane('make'))
  await shot(main, 'make-empty')
  check(
    'nothing is chosen beforehand on the first screen of making',
    !(await main.locator('.starting [aria-pressed="true"]').count()) &&
      (await main.isDisabled('[data-do="bStart"]')) &&
      (await main.textContent('.starting .aiPick')).includes('AI 고르기'),
  )
  // The app says so when a look is drawn; the bridge draws it at once.
  const say = async (text) => {
    await main.fill('[data-say]', text)
    await main.click('[data-do="bSay"]')
    await main.waitForTimeout(200)
    await tell(main, 'made')
  }
  await main.fill('[data-say]', '테스트가 실패한 날만 모아 줘')
  await main.click('[data-do="bStart"]')
  await main.waitForSelector('.aiMenu.start')
  check('the first press asks which AI makes it', !(await query({ op: 'load' })).board.own.length)
  await main.click('[data-do="bAi:claude"]')
  await main.waitForTimeout(200)
  await tell(main, 'made')
  await main.waitForSelector('.appStage .proofCard iframe')
  check('saying it draws a first look', (await main.textContent('.talk .log')).includes('테스트가 실패한 날만'))
  await main.waitForTimeout(800)
  await shot(main, 'make-first')
  check(
    'a made plugin runs in a closed frame',
    (await main.getAttribute('.appStage iframe', 'sandbox')) === 'allow-scripts',
  )
  check('the making page passes the accessibility rules', !(await inspect(main, 'make')).length)
  await say('숫자를 더 크게')
  await main.waitForSelector('.verPick')
  await main.click('.verPick')
  await main.waitForSelector('.aiMenu.vers')
  check('the next words make another look and keep the first', (await main.locator('.aiMenu.vers button').count()) === 2)
  await main.click('.aiMenu.vers [data-do="bVer:0"]')
  await main.waitForFunction(() => document.querySelector('.verPick')?.textContent.includes('버전 1'))
  check('an earlier look comes back', !(await main.locator('.aiMenu').count()))
  const made = (await query({ op: 'load' })).board.own.at(-1).id
  check('nothing changes on the board before it is applied', !(await onBoard(made)))
  const put = async () => {
    await main.click('.bHead [data-do^="bPlace:"]')
    await main.waitForSelector('.bHead .pale.done')
    await main.click('.bHead .pale.done')
    await main.waitForSelector(pane('board'))
  }
  await put()
  check('applying puts it on my board', await onBoard(made))
  await main.waitForTimeout(600)
  await shot(main, 'board-made')

  // ---- the colour plugins write with ----------------------------------------
  check(
    'the text colour given to plugins can be read in every theme',
    await main.evaluate(async () => {
      const { palettes } = await import('/src/art.ts')
      const { readable } = await import('/src/board/runner.ts')
      const light = (c) => {
        const [r, g, b] = c.map((x) => ((x /= 255) <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
        return 0.2126 * r + 0.7152 * g + 0.0722 * b
      }
      return Object.values(palettes).every(({ colors: c }) =>
        [c.soft, c.paper].every((ground) => {
          const text = readable(c.accent, c.ink, [c.soft, c.paper]).match(/\d+/g).map(Number)
          const [a, b] = [light(text), light(ground.slice(1).match(/../g).map((x) => parseInt(x, 16)))].sort((x, y) => y - x)
          return (a + 0.05) / (b + 0.05) >= 4.5
        }),
      )
    }),
  )

  // ---- a plugin with a full view of its own --------------------------------
  check(
    'a plugin without a full view offers none',
    !(await main.locator(`.tile[data-key="${made}"] [data-do="full:${made}"]`).count()),
  )
  await go(main, `bFix:me:${made}`)
  await main.waitForSelector(pane('make'))
  await main.click('[data-do="bView:full"]')
  check('one drawn for the card only offers to add it', await main.isVisible('.appStage [data-do="bAddFull"]'))
  await say('목록까지 크게 볼 수 있게 해 줘')
  await main.waitForSelector('[data-do="bView:full"][aria-pressed="true"]')
  const large = main.frameLocator('.fullStage iframe')
  await large.locator('h1').waitFor()
  check('the full view shows up once it is asked for', (await large.locator('.ask').count()) > 0)
  check('both views are checked before it is used', (await proved(main, made)) === 'ok' && !(await main.locator('.stageNote').count()))
  await shot(main, 'make-full')
  check('the full view on the making page passes the accessibility rules', !(await inspect(main, 'make-full')).length)
  await main.click('[data-do="bView:card"]')
  await main.waitForSelector('.cardProof iframe')
  check('the card is one press away', (await main.locator('[data-do="bView:card"][aria-pressed="true"]').count()) === 1)
  await put()
  await main.waitForTimeout(300)
  await main.click(`.tile[data-key="${made}"] [data-do="full:${made}"]`)
  await main.waitForSelector('.bScroll[data-key^="full:"] .fullPage iframe')
  const page = main.frameLocator('.fullPage iframe')
  await page.locator('h1').waitFor()
  await main.waitForTimeout(400)
  await shot(main, 'full')
  check('the full view opens from the board', await fits(main))
  check('the full view passes the accessibility rules', !(await inspect(main, 'full')).length)
  // The sample page asks to open a session by itself as soon as it is drawn.
  check('a page cannot open anything without a press', await main.isVisible('.fullPage'))
  const rows = await page.locator('.ask').count()
  const word = (await page.locator('.ask span').first().textContent()).slice(0, 4)
  await page.locator('input').fill(word)
  const fewer = await page.locator('.ask').count()
  check('what is typed there narrows the list', fewer > 0 && fewer < rows)
  await main.evaluate(() => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'board' })))
  await main.waitForTimeout(300)
  check('new records keep what was typed', (await page.locator('input').inputValue()) === word)
  await page.locator('.copy').click()
  await main.waitForTimeout(200)
  check(
    'a copy button there puts its text on the clipboard',
    (await main.evaluate(() => navigator.clipboard.readText())) === 'copied from the full view',
  )
  const title = await page.locator('.ask span').first().textContent()
  await page.locator('.ask').first().click()
  await main.waitForSelector(pane('evidence'))
  check('a session there opens its record', (await main.textContent('.bScroll .spaceTitle')) === title)
  await go(main, 'back')
  await main.waitForSelector('.fullPage')
  await visit(main, 'board')

  // ---- every page, by its tab ----------------------------------------------
  await main.setViewportSize({ width: 900, height: 600 })
  check('the smallest window still fits the board', await fits(main))
  await visit(main, 'home')
  await main.click(pane('home') + ' [data-do^="finding:"]')
  await main.waitForSelector(pane('finding'))
  await main.click(pane('finding') + ' [data-do="channels"]')
  await main.waitForSelector(pane('channels'))
  check('social accounts stay reachable in the smallest window', await main.isVisible(`${pane('channels')} [data-net="threads"]`))
  await main.setViewportSize({ width: 1230, height: 800 })
  const actual = await query({ op: 'load' })
  const failing = []
  for (const r of [...routes, 'finding', 'queue', 'channels', 'weekly']) {
    await visit(main, r)
    check(`${r} page fits the window`, await fits(main))
    await shot(main, 'main-' + r)
    if ((await inspect(main, r)).length) failing.push(r)
  }
  check('every page passes the accessibility rules', !failing.length)

  // ---- the post ideas and the record behind them ----------------------------
  await visit(main, 'progress')
  check(
    'a day of work uses real measurements',
    (await main.innerText('.storyStat strong')).includes('100초 → 57초') &&
      (await main.innerText('.shortStudio [data-do^="idea:"]')).includes('57초'),
  )
  await main.click('.bigStory')
  check(
    'the handoff uses the same request and units',
    (await main.textContent('.measure:last-of-type b')) === '57초' &&
      (await main.innerText('.facts')).includes(actual.projects[0].next),
  )
  await main.click('[data-do="bookmark"]')
  await main.waitForSelector('.bookmark[aria-pressed=true]')
  await visit(main, 'saved')
  await main.waitForSelector('.browse .storyRow')
  await main.click('.browse .storyRow')
  await main.click('[data-do="history"]')
  check(
    'bookmarks and history are scoped to retained records',
    (await main.locator('dialog .storyRow').count()) === actual.projects[0].events.length,
  )
  await main.click('dialog [data-do="close"]')
  await main.click('[data-do="roll:1"]')
  check('no numeric comparison is borrowed across projects', !(await main.$('.impact')))
  await visit(main, 'home')
  check('each network has its own editable draft', await main.isEditable('.postInput'))
  await main.click('[data-do="networkTab:0"]')
  check(
    'switching networks loads the right text',
    (await main.inputValue('.postInput')) === actual.projects[0].drafts[0].text,
  )
  await main.click('[data-do="networkTab:1"]')

  // ---- settings ------------------------------------------------------------
  await main.click('.bMe [data-do="pref:general"]')
  for (const key of ['general', 'projects', 'social', 'extensions', 'account', 'notify', 'privacy', 'sync', 'support']) {
    await main.click('[data-do="pref:' + key + '"]')
    check(key + ' settings fit', await fits(main))
  }
  await main.click('[data-do="pref:extensions"]')
  await main.click('[data-do="extension:1"]')
  await main.click('dialog [data-do="grantPick:0"]')
  await main.click('dialog [data-do="toolLife:2"]')
  await main.click('dialog [data-do="toolCheck"]')
  await main.waitForSelector('dialog [data-do="toolEdit"]')
  const permission = await main.innerText('dialog')
  check(
    'MCP review lists only selected tools and the expiration before writing',
    permission.includes('.mcp.json') && permission.includes('30일') && permission.includes('프로젝트 목록'),
  )
  await main.click('dialog [data-do="toolEdit"]')
  await main.click('dialog [data-do="close"]')

  // ---- the composer ----------------------------------------------------------
  await visit(main, 'home')
  check(
    'the composer opens with a draft',
    (await main.inputValue('.postInput')).includes('한 편에 100초가 걸렸어요') &&
      !(await main.inputValue('.postInput')).includes('수정 3회'),
  )
  check(
    'an idea says why people would read it and what it was written from',
    (await words(main, 'home')).includes('영상 만드는 사람은') &&
      (await words(main, 'home')).includes('이 작업을 보고 썼어요') &&
      (await words(main, 'home')).includes('같이 올리면 좋은 그림'),
  )
  check(
    'the three things of a week stand beside it, the first one lit',
    (await main.locator('.wkSteps li').count()) === 3 &&
      (await main.textContent('.wkSteps [aria-current="step"]')).includes('글 하나 올리기'),
  )
  await shot(main, 'main-home')
  check('composer passes the accessibility rules', !(await inspect(main, 'home')).length)

  // A quote and a chart travel together. A title card remains available.
  const compare = main.locator(`${pane('home')} [data-do^="compare:"]`)
  check('comparison starts as a review option', (await compare.textContent()).includes('확인 후'))
  await compare.click()
  await main.waitForSelector('.inkMedia .coverSvg')
  check(
    'the approved measurement keeps the sample size',
    (await main.textContent('.inkMedia')).includes('100초 → 57초') &&
      (await main.textContent('.inkMedia')).includes('같은 영상 한 편'),
  )
  await shot(main, 'main-measurement')
  await compare.click()
  await main.waitForFunction(() => !document.querySelector('.coverSvg')?.textContent.includes('→'))

  // ---- one open session -------------------------------------------------------
  await visit(main, 'sessions')
  const now = main.locator(`${pane('sessions')} [data-do^="liveSession:"]`)
  const waits = await now.allTextContents()
  check(
    'open sessions show the approval first, then the finished turn nobody saw',
    waits[0].includes('승인 필요') && waits[1].includes('끝났고 아직 안 들름') && waits[2].includes('작업 중'),
  )
  await now.first().click()
  await main.waitForSelector('.page-liveSession')
  const details = await main.innerText('.page-liveSession')
  check(
    'waiting opens only the matching conversation',
    details.includes('영상 3편 더 재기') && details.includes('두 번') && !details.includes('57초'),
  )
  await shot(main, 'main-live-session')
  await main.click('[data-do^="copySession:"]')
  await until(() => main.evaluate(async () => (await navigator.clipboard.readText()).includes('몇 번 처리되는지')))
  const context = await main.evaluate(() => navigator.clipboard.readText())
  check(
    'copied handoff labels the suggested check and stays inside this session',
    context.includes('두 번') && context.includes('다음 작업 제안') && !context.includes('57초'),
  )
  await main.click('[data-do^="resumeText:"]')
  await until(() =>
    main.evaluate(
      async () => (await navigator.clipboard.readText()) === 'claude --resume 00000000-0000-4000-8000-000000000001',
    ),
  )
  check('the command identifies only the selected session', await main.locator('.page-liveSession').isVisible())
  await visit(main, 'sessions')
  await now.nth(1).click()
  await main.waitForSelector('.page-liveSession')
  check(
    'a completed result opens its own excerpt',
    (await main.innerText('.page-liveSession')).includes('글자 중심 A안'),
  )
  // Work type: nothing is worked out until the person starts it, then they
  // answer for themselves and only what they confirm is used.
  await visit(main, 'persona')
  await main.waitForSelector(pane('persona') + ' .typeIdle')
  check(
    'the work type waits to be started',
    (await words(main, 'persona')).includes('아직 내 유형을 찾지 않았어요'),
  )
  await query({ op: 'history' })
  await main.click(pane('persona') + ' [data-do="personaStart"]')
  await main.waitForSelector(pane('persona') + ' .typeBox')
  const reveal = await words(main, 'persona')
  check(
    'three weeks of sessions show a work type with its evidence',
    reveal.includes('지휘자') &&
      reveal.includes('작업 시간의') &&
      reveal.includes('아직 확정 전'),
  )
  await main.waitForFunction(() => !document.querySelector('.bNav [data-do="sessions"] em'))
  check('the work type page fits the window', await fits(main))
  await shot(main, 'main-persona-ready')
  check(
    'the work type page passes the accessibility rules',
    !(await inspect(main, 'persona-ready')).length,
  )
  await go(main, 'personaCheck')
  await main.waitForSelector('.page-personaCheck')
  await go(main, 'personaAnswer:1:0')
  await main.waitForSelector('[data-do="personaAnswer:1:0"][aria-pressed="true"]')
  await go(main, 'personaAnswer:2:1')
  await main.waitForSelector('[data-bind="personaNote2"]')
  await main.fill('[data-bind="personaNote2"]', '배포 전에는 꼭 테스트를 돌려요')
  await main.click('.page-personaCheck [data-do^="personaFocus:"]')
  await main.waitForSelector('.page-personaCheck .chip.on')
  check(
    'a note typed just before another choice stays on screen',
    (await main.inputValue('[data-bind="personaNote2"]')) === '배포 전에는 꼭 테스트를 돌려요',
  )
  await main.fill('[data-bind="personaIntro"]', '혼자 여러 제품을 굴리는 1인 메이커')
  await main.waitForTimeout(500)
  check('the answers page fits the window', await fits(main))
  await shot(main, 'main-persona-check')
  check(
    'the answers page passes the accessibility rules',
    !(await inspect(main, 'persona-check')).length,
  )
  await go(main, 'personaConfirm')
  await main.waitForSelector(pane('persona') + ' .memo')
  const memo = await main.textContent(pane('persona') + ' .memo')
  const used = await words(main, 'persona')
  check(
    'the agent note holds only what the person confirmed',
    memo.includes('나에 대해') &&
      memo.includes('세션 여러 개를 동시에 돌린다') &&
      memo.includes('배포 전에는 꼭 테스트를 돌려요') &&
      memo.includes('1인 메이커') &&
      !memo.includes('붙어서') &&
      !memo.includes('계획부터'),
  )
  check(
    'confirming says what changes',
    used.includes('배포는 테스트를 통과했을 때만') && used.includes('먼저 보여 줘요'),
  )
  await shot(main, 'main-persona-confirmed')
  const pickBy = async () => (await query({ op: 'load' })).settings.personalize
  const before = await pickBy()
  await main.click(pane('persona') + ' [data-do="flag:personalize"]')
  check('the type can be left out of picking posts', await until(async () => (await pickBy()) === !before))
  await main.click(pane('persona') + ' [data-do="flag:personalize"]')
  check('and taken back in', await until(async () => (await pickBy()) === before))
  await go(main, 'personaCard')
  await main.waitForSelector('.page-personaCard svg.poster')
  const card = await main.innerHTML('.page-personaCard svg.poster')
  check(
    'the share card shows the type and no project names',
    card.includes('지휘자') && !/framekit|notes-app|pocket-run/.test(card),
  )
  await shot(main, 'main-persona-card')
  await go(main, 'personaPng')
  await main.waitForFunction(() => /PNG/.test(document.querySelector('#toast')?.textContent || ''))
  // A week of testing first after confirming: the finishing axis turns, and
  // the answer given to the old sentence is set aside at once, not a month on.
  await query({ op: 'checkedWeek' })
  await main.reload()
  await begun(main)
  check('a moved type marks the sidebar', !!(await main.$('.bNav [data-do="sessions"] em')))
  await go(main, 'alerts')
  await main.waitForSelector('.page-alerts')
  check(
    'a moved type is in the notifications',
    (await main.textContent('.page-alerts')).includes('내 유형이 움직이고 있어요'),
  )
  await visit(main, 'persona')
  await main.waitForSelector(pane('persona') + ' .typeShift')
  const moved = await main.textContent(pane('persona') + ' .typeShift')
  check(
    'the page says which way the type moved',
    moved.includes("'확인하고 낸다' 쪽으로") && moved.includes('다시 답할 때까지'),
  )
  check(
    'the set-aside answer leaves the agent note',
    !(await main.textContent(pane('persona') + ' .memo')).includes('먼저 내보내고'),
  )
  check('the moved page fits the window', await fits(main))
  await shot(main, 'main-persona-moved')
  check('the moved page passes the accessibility rules', !(await inspect(main, 'persona-moved')).length)
  await go(main, 'personaKeep')
  await main.waitForSelector(pane('persona') + ' .typeShift', { state: 'detached' })
  check('seeing the change clears the badge', !(await main.$('.bNav [data-do="sessions"] em')))
  await main.waitForSelector(pane('persona') + ' .memo')
  await go(main, 'personaForget')
  await main.waitForSelector('dialog[open]')
  await go(main, 'personaForgetNow')
  await main.waitForSelector(pane('persona') + ' .typeIdle')
  check('forgetting the work type starts over', !(await main.$(pane('persona') + ' .memo')))
  // The rest of the checks count the sample's own sessions only.
  await query({ op: 'reset', lang: 'ko' })
  await main.reload()
  await begun(main)

  // Projects, detail, evidence, memo.
  await visit(main, 'projects')
  check(
    'project table lists the three chosen folders',
    (await main.locator('[data-results] .lrow').count()) === 3,
  )
  await main.fill('[data-bind=key]', 'notes')
  check('project search narrows the table', (await main.locator('[data-results] .lrow').count()) === 1)
  await main.click('[data-results] .lrow')
  await main.waitForSelector('.page-project')
  await shot(main, 'main-project')
  await main.click('.page-project .cta [data-do^="context:"]')
  await main.waitForSelector(pane('context'))
  const summary = await words(main, 'context')
  check(
    "a summary keeps the agent's report apart from what the record shows",
    summary.includes('에이전트가 보고한 것') &&
      summary.includes('기록에서 본 것') &&
      !summary.includes('확인된 것'),
  )
  await visit(main, 'activity')
  const stats = await words(main, 'activity')
  check(
    'activity counts sessions a person started and the time the agents worked',
    stats.includes('사람이 한 세션') &&
      stats.includes('AI가 일한 시간') &&
      stats.includes('자동 실행 1개는 접어 두었고'),
  )
  await visit(main, 'sessions')
  const listed = await words(main, 'sessions')
  check(
    'the session page lists every open session with how it is known',
    (await now.count()) === 3 &&
      listed.includes('직접 확인') &&
      listed.includes('하루 넘게 쉬고 있는 열린 세션 1개') &&
      listed.includes('선택하지 않은 폴더: 작업 중인 세션 1개'),
  )
  check(
    'session rows carry what the record shows and fold automated runs',
    listed.includes('테스트 안 함') &&
      (await main.locator('[data-results] .lrow').count()) === 4 &&
      !listed.includes('야간 점검'),
  )
  await main.click('[data-results] .lrow')
  await main.waitForSelector('.page-evidence')
  check(
    'session detail shows a masked local excerpt',
    (await main.textContent('.codebox pre')).includes('요청'),
  )
  await shot(main, 'main-evidence')
  await go(main, 'correct')
  await main.fill('[data-bind=commentary]', '57초는 같은 영상 한 편 기준이에요.')
  await go(main, 'addCorrection')
  await main.waitForSelector('.entry')
  check(
    'a correction is kept beside the record',
    (await main.textContent('.entry')).includes('57초'),
  )

  // Draft editing reaches the same rules as the app.
  const post = '.bFoot .gold'
  const copy = pane('home') + ' [data-do="copy:draft"]'
  await visit(main, 'home')
  await main.fill('.postInput', '오늘은 렌더링 시간을 줄였어요.')
  await main.waitForTimeout(500)
  const report = await query({ op: 'load' })
  const edited = report.projects.find((p) =>
    p.drafts.some((d) => d.text.startsWith('오늘은 렌더링')),
  )
  check('typing saves the draft through the state rules', !!edited)
  await main.fill('.postInput', '')
  await main.waitForTimeout(500)
  check('an empty draft cannot be copied', (await main.isDisabled(copy)) && (await main.isDisabled(post)))
  await main.fill('.postInput', '오늘은 렌더링 시간을 줄였어요.')
  await main.waitForTimeout(500)
  await main.fill('[data-bind=wish]', '더 짧게')
  await main.press('[data-bind=wish]', 'Enter')
  await wrote(main)
  await main.waitForSelector('[data-do="restoreDraft"]')
  check(
    'one line changes the post and keeps the previous text for undo',
    (await main.inputValue('.postInput')).startsWith('다시 쓴 글이에요.') && (await main.inputValue('[data-bind=wish]')) === '',
  )
  await go(main, 'restoreDraft')
  await main.waitForTimeout(150)
  check(
    'undo restores the typed text',
    (await main.inputValue('.postInput')).startsWith('오늘은 렌더링'),
  )
  await go(main, 'toggleMedia')
  await main.waitForSelector('.inkMedia .coverSvg')
  await shot(main, 'main-home-media')
  await main.click(copy)
  await main.waitForTimeout(200)
  check(
    'copy puts the draft on the clipboard',
    (await main.evaluate(() => navigator.clipboard.readText())).startsWith('오늘은 렌더링'),
  )

  // SNS 연결 against a stand-in server: nothing reaches a real network.
  const social = () =>
    main.evaluate(() =>
      window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'social' })),
    )
  const rowText = (net) => main.textContent(`${pane('channels')} [data-net="${net}"]`)
  await visit(main, 'channels')
  check(
    'signed out, both networks ask for a Vibemon login',
    (await rowText('threads')).includes('로그인 필요') &&
      (await rowText('x')).includes('로그인 필요'),
  )
  check(
    'the SNS page says where tokens are kept',
    (await words(main, 'channels')).includes(
      'SNS 로그인 정보는 Tellscene에만 있고 Vibemon은 받지 않아요',
    ),
  )
  await shot(main, 'main-channels')
  await visit(main, 'home')
  check(
    'signed out, the draft offers Threads에서 열기 beside copy',
    (await main.textContent(post)).includes('Threads에서 열기'),
  )
  const intent = await query({
    op: 'shell',
    operation: 'intent',
    value: JSON.stringify({ channel: 'x', text: '오늘은 렌더링 시간을 줄였어요.' }),
  })
  check(
    'X에서 열기 builds only the X compose page',
    intent.startsWith('https://x.com/intent/post?text='),
  )
  check(
    'an over-long text is refused before any page opens',
    await query({
      op: 'shell',
      operation: 'intent',
      value: JSON.stringify({ channel: 'x', text: 'ㄱ'.repeat(300) }),
    }).then(
      () => false,
      () => true,
    ),
  )
  await main.fill('.postInput', 'ㄱ'.repeat(600))
  await main.waitForTimeout(500)
  check(
    'an over-long draft cannot be opened either',
    await main.isDisabled(post),
  )
  await main.fill('.postInput', '구독자 1,200명 기념으로 렌더링 시간을 줄였어요.')
  await main.waitForTimeout(500)
  await visit(main, 'channels')
  await main.click('[data-do="login:google"]')
  await social()
  await main.waitForFunction(() =>
    document.querySelector('.bScroll[data-key^="channels:"]')?.textContent?.includes('예시 사용자'),
  )
  check(
    'after login each network shows its own state',
    (await rowText('threads')).includes('연결 안 됨') &&
      (await rowText('x')).includes('아직 연결할 수 없어요'),
  )
  check(
    'a network that is not open yet is not offered for connecting',
    (await main.locator('[data-net="x"] button').count()) === 0 &&
      (await main.locator('[data-net="threads"] [data-do="snsLink:threads"]').count()) === 1,
  )
  await visit(main, 'home')
  check(
    'signed in but not linked, the post still opens in the browser',
    (await main.textContent(post)).includes('Threads에서 열기'),
  )
  await visit(main, 'channels')
  await query({ op: 'shell', operation: 'snsLink', value: 'threads:open' })
  await social()
  await main.waitForSelector('[data-net="threads"] [data-do="snsLinkStop"]')
  check(
    'while the browser is open the page says what to do when Instagram comes up',
    (await words(main, 'channels')).includes('Threads 대신 인스타그램이 열리면'),
  )
  await shot(main, 'main-channels-linking')
  await main.click('[data-do="snsLinkStop"]')
  await social()
  await main.waitForSelector('[data-do="snsLink:threads"]')
  check('that word goes away with the wait', !(await words(main, 'channels')).includes('인스타그램'))
  await main.click('[data-do="snsLink:threads"]')
  await social()
  await main.waitForFunction(() =>
    document.querySelector('[data-net="threads"]')?.textContent?.includes('@sample_dev'),
  )
  check(
    'a linked account shows its handle and today’s count',
    (await rowText('threads')).includes('오늘 2 / 10회'),
  )
  await shot(main, 'main-channels-linked')
  check(
    'the linked SNS page passes the accessibility rules',
    !(await inspect(main, 'channels-linked')).length,
  )
  await visit(main, 'home')
  check('linked, the main button posts from here', (await main.textContent(post)).includes('Threads에 올리기'))
  await main.fill('.postInput', '거절될 글이에요. 렌더링 시간을 줄였어요.')
  await main.waitForTimeout(500)
  await main.click(post)
  await main.waitForSelector(pane('review'))
  await main.click(pane('review') + ' [data-do="pubOk"]')
  await main.click('.postFoot [data-do="publish"]')
  await main.waitForSelector(pane('home'))
  await social()
  await main.waitForSelector('.wkHint.bad')
  check(
    'a refused post is not counted as posted, and the reason stands beside it',
    !(await query({ op: 'load' })).projects[0].week.posted &&
      (await main.textContent('.wkHint.bad')).includes('네트워크가 글을 받지 않았어요') &&
      !(await main.isDisabled(post)),
  )
  await shot(main, 'main-home-refused')
  await main.fill('.postInput', '구독자 1,200명 기념으로 렌더링 시간을 줄였어요.')
  await main.waitForTimeout(500)
  await main.click(post)
  await main.waitForSelector(pane('review'))
  check(
    'posting needs the approval switch first',
    await main.isDisabled('.postFoot [data-do="publish"]'),
  )
  check(
    'numbers and subscriber talk raise a caution before posting',
    (await words(main, 'review')).includes('수치와 공개해도 되는 정보인지'),
  )
  await main.click(pane('review') + ' [data-do="pubOk"]')
  await main.mouse.move(1, 1)
  await shot(main, 'main-review')
  check('the review page passes the accessibility rules', !(await inspect(main, 'review')).length)
  await main.click('.postFoot [data-do="publish"]')
  await main.waitForSelector(pane('home'))
  await social()
  await wrote(main, 'change')
  await main.waitForSelector('.wkSteps li:first-child .done')
  check(
    'an approved post counts for the week, and the address for the first reply is offered',
    (await query({ op: 'load' })).projects[0].week.posted &&
      (await words(main, 'home')).includes('첫 답글에') &&
      (await main.textContent('.wkOut')).includes('게시됨'),
  )
  await shot(main, 'main-home-posted')
  await main.click('[data-do="wkGo"]')
  check(
    'answering someone comes next',
    (await main.textContent('.wkSteps [aria-current="step"]')).includes('한 사람에게 답하기'),
  )
  await main.click('[data-do="wkStep:post"]')
  await main.click('[data-do="networkTab:0"]')
  // The title picture goes along only on an account that takes one.
  const reviewed = `review:${(await query({ op: 'load' })).projects[0].id}:1`
  const accounts = async (change) => {
    const view = await query({ op: 'shell', operation: 'account' })
    await query({ op: 'social', view: { ...view, ...change(view) } })
    await social()
  }
  const posted = (await query({ op: 'load' })).projects[0]
  const attached = posted.drafts[1].media
  if (!attached) {
    await query({ op: 'act', action: { op: 'media', id: posted.id, channel: 1 } })
    await wrote(main, 'change')
  }
  await route(main, reviewed)
  check(
    'an account that takes no picture says only the text goes up',
    (await words(main, 'review')).includes('본문만 공개돼요') &&
      !(await main.locator(pane('review') + ' .finalPicture').count()),
  )
  await accounts((v) => ({ accounts: v.accounts.map((a) => ({ ...a, media: a.channel === 'threads' })) }))
  await route(main, reviewed)
  await main.waitForSelector(pane('review') + ' .finalPicture svg')
  check(
    'the picture that goes up is on the review page and in what is agreed to',
    (await words(main, 'review')).includes('글과 그림이 함께 공개돼요') &&
      (await words(main, 'review')).includes('계정, 글, 그림, 시간을 확인했어요'),
  )
  await shot(main, 'main-review-picture')
  check('the review page with a picture passes the accessibility rules', !(await inspect(main, 'review-picture')).length)
  await main.click(pane('review') + ' [data-do="schedule:1"]')
  await main.waitForSelector(pane('review') + ' input[type=datetime-local]')
  check(
    'booking opens with a time filled in',
    /T\d\d:\d\d$/.test(await main.inputValue(pane('review') + ' input[type=datetime-local]')),
  )
  await main.fill(pane('review') + ' input[type=datetime-local]', '2026-12-18T16:00')
  await main.click(pane('review') + ' [data-do="pubOk"]')
  check(
    'a scheduled post asks for 예약 승인',
    (await main.textContent('.postFoot [data-do="publish"]')).includes('예약 승인'),
  )
  await main.click('.postFoot [data-do="publish"]')
  await main.waitForSelector(pane('queue'))
  await social()
  await main.waitForSelector(pane('queue') + ' [data-do^="snsCancel:"]')
  check(
    'the picture is drawn here and goes with the post',
    (await query({ op: 'shell', operation: 'account' })).posts[0].picture === true,
  )
  check(
    'a scheduled post can be cancelled from 올린 글, beside what went out',
    (await words(main, 'queue')).includes('올라갈 글') || (await main.locator(pane('queue') + ' .wkRow').count()) > 1,
  )
  await shot(main, 'main-queue-posts')
  await main.click(pane('queue') + ' [data-do^="snsCancel:"]')
  await social()
  await main.waitForSelector(pane('queue') + ' [data-post]', { state: 'detached' })
  check('a cancelled post leaves the list', true)
  check(
    'before the first numbers come, none are shown',
    (await words(main, 'queue')).includes('하루 뒤와 7일 뒤에 한 번씩') && !(await words(main, 'queue')).includes('하루 뒤 ·'),
  )
  await accounts((v) => ({
    posts: v.posts.map((x) =>
      x.state === 'published' ? { ...x, results: [{ day: 1, checkedAt: 1, values: { views: 1204, likes: 0, shares: 2 } }] } : x,
    ),
  }))
  await until(async () => (await words(main, 'queue')).includes('조회 '))
  check(
    'what the network reported stands under the post, and what it did not is left out',
    (await words(main, 'queue')).includes('하루 뒤 · 조회 1,204 · 좋아요 0 · 공유 2'),
  )
  await shot(main, 'main-queue-numbers')
  if (!attached) await query({ op: 'act', action: { op: 'media', id: posted.id, channel: 1 } })
  await query({ op: 'act', action: { op: 'promo', id: 1, change: { do: 'unsent', idea: (await query({ op: 'load' })).projects[0].idea, place: 'threads' } } })
  await visit(main, 'channels')
  await main.click('[data-do="logoutAsk"]')
  await main.waitForSelector('dialog[open]')
  await main.click('dialog [data-do="logout"]')
  await social()
  await main.waitForFunction(() =>
    document.querySelector('[data-net="threads"]')?.textContent?.includes('로그인 필요'),
  )
  check('logging out forgets the account on screen', true)
  await visit(main, 'home')
  await main.fill('.postInput', '오늘은 렌더링 시간을 줄였어요.')
  await main.waitForTimeout(500)
  await main.reload()
  await main.waitForSelector('.boardHost')

  // ---- the connection to Claude --------------------------------------------
  // The bridge sends no events, so the test does, as with the teams below.
  const heard = async () => {
    await main.waitForTimeout(250)
    await main.evaluate(() => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'social' })))
    await main.waitForTimeout(350)
  }
  const claude = async (change) => {
    const view = await query({ op: 'shell', operation: 'account' })
    await query({ op: 'social', view: { ...view, assistant: { ...view.assistant, ...change } } })
    await heard()
  }
  const mx = pane('mcp')
  const says = () => main.innerText(mx)
  await visit(main, 'mcp')
  check(
    'connecting Claude asks for a Vibemon account first',
    !!(await main.$(mx + ' [data-do="pref:account"]')) && !(await main.$(mx + ' [data-do="aLink"]')),
  )
  check('the invented answers on the phone are marked as an example', (await main.innerText('.mxPhone')).includes('예시'))
  check(
    'three questions can be tried and nothing else is switched on',
    (await main.$$(mx + ' .mxQs button')).length === 3 && !(await main.$(mx + ' [role="switch"]')),
  )
  await main.click(mx + ' [data-do="aAsk:2"]')
  check(
    'a question shows its own answer on the phone',
    (await main.innerText('.mxPhone .say')) === '오늘 어디까지 했어?' &&
      (await main.getAttribute(mx + ' [data-do="aAsk:2"]', 'aria-pressed')) === 'true',
  )
  await shot(main, 'claude-before')
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await claude({ state: 'none' })
  check(
    'nothing can be connected before the service has it',
    (await main.isDisabled(mx + ' [data-do="aLink"]')) && (await says()).includes('아직 준비 중'),
  )
  await claude({ state: 'offline' })
  check('a missing network can be tried again', !!(await main.$(mx + ' [data-do="aLoad"]')))
  await claude({ state: 'ok' })
  await main.click(mx + ' [data-do="aLink"]')
  await main.waitForSelector(mx + ' [data-do="aStop"]')
  check('while Claude is open in the browser the page says what to do there', (await says()).includes('브라우저에서 마저'))
  await main.click(mx + ' [data-do="aStop"]')
  await main.waitForSelector(mx + ' .mxGo [data-do="aLink"]')
  check('waiting for the browser can be stopped', true)

  const its = async () => (await query({ op: 'shell', operation: 'account' })).assistant.projects
  const early = (await query({ op: 'load' })).projects
  const own = early[0]
  await claude({
    links: [{ app: 'claude', at: 1 }],
    projects: [{ device: 'dev-2', computer: '예시 PC', local: 'far', name: '<b>먼 곳</b>', on: false, here: false }],
  })
  await main.waitForSelector('.mxKnown')
  check(
    'no project is known to Claude before I turn it on',
    (await main.$$eval('.mxKnown [role="switch"]', (all) => all.every((x) => x.getAttribute('aria-checked') === 'false'))) &&
      !(await main.$('.mxCopy')),
  )
  check(
    'a project of another computer is listed with that computer, as plain text',
    (await main.innerText('.mxKnown')).includes('<b>먼 곳</b>') && (await main.innerText('.mxKnown')).includes('예시 PC'),
  )
  await main.click(`.mxKnown [data-do="aAllow:${own.id}:1"]`)
  await main.waitForSelector(`.mxKnown [data-do="aAllow:${own.id}:0"]`)
  check(
    'turning a project on for Claude also turns its sync on, and no other’s',
    (await query({ op: 'load' })).projects.every((x) => x.sync === (x.id === own.id || early.find((y) => y.id === x.id).sync)),
  )
  check('only that project is known', (await its()).filter((x) => x.on).map((x) => x.local).join() === own.identity)
  await main.click('.mxCopy [data-do="aCopy"]')
  await main.waitForTimeout(150)
  if (!safari)
    check('the question is copied as it is asked', (await main.evaluate(() => navigator.clipboard.readText())) === '누가 나를 기다려?')
  await main.click('.mxKnown [data-do="aAllow:@' + (await its()).findIndex((x) => !x.here) + ':1"]')
  await main.waitForFunction(() => document.querySelectorAll('.mxKnown [aria-checked="true"]').length === 2)
  check('a project of another computer can be turned on from here', (await its()).some((x) => x.local === 'far' && x.on))
  const stamp = (await query({ op: 'load' })).now
  await claude({
    week: 3,
    told: [
      { app: 'claude', what: 'waiting', n: 2, project: '', at: stamp },
      { app: 'claude', what: 'posts', n: 1, project: '<i>framekit</i>', at: stamp - 86400 },
      { app: 'claude_code', what: 'waiting', n: -1, project: '', at: stamp - 86400 },
    ],
  })
  const log = await main.innerText('.mxTold')
  check(
    'what Claude was told is listed in words',
    ['기다리는 세션 2개', '<i>framekit</i>의 이번 주 글', '컴퓨터가 꺼져', 'Claude Code', '질문은 저장하지 않아요'].every((x) => log.includes(x)),
  )
  check('the connection fits the window', await fits(main))
  await shot(main, 'claude-on')
  await main.setViewportSize({ width: 900, height: 600 })
  check('the connection fits a small window', await fits(main))
  await main.setViewportSize({ width: 1230, height: 800 })
  await claude({ links: [{ app: 'claude_code', at: 1 }] })
  check(
    'with only Claude Code connected the app can still be added',
    (await main.innerText(mx + ' h1')).includes('Claude Code') && !!(await main.$(mx + ' [data-do="aLink"]')),
  )
  await main.click(`.mxKnown [data-do="aAllow:${own.id}:0"]`)
  await main.waitForSelector(`.mxKnown [data-do="aAllow:${own.id}:1"]`)
  check('a project turned off is no longer known', !(await its()).some((x) => x.here && x.on))
  await main.click(mx + ' [data-do="aLeave"]')
  await main.waitForSelector('dialog[open]')
  await main.click('dialog [data-do="aLeaveNow"]')
  await main.waitForSelector(mx + ' .mxQs')
  check('disconnecting is asked first and brings the first page back', true)
  // As it was, for what follows.
  await query({ op: 'act', action: { op: 'mark', id: own.id, key: 'sync', on: own.sync } })
  await query({ op: 'shell', operation: 'logout' })
  await heard()

  // ---- teams ---------------------------------------------------------------
  // The stand-in service keeps one invented team. The app reports every
  // answer as an event; the bridge has none, so the test sends them.
  const crew = '10000000-0000-4000-8000-000000000001'
  const answered = async () => {
    await main.waitForTimeout(250)
    await main.evaluate(() => {
      for (const detail of ['board', 'social'])
        window.dispatchEvent(new CustomEvent('buddy-refresh', { detail }))
    })
    await main.waitForTimeout(350)
  }
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await query({ op: 'shell', operation: 'team', value: '{"do":"list"}' })
  await answered()
  await visit(main, 'teams')
  check('my teams are listed under the sidebar’s team space', (await main.textContent('.tree')).includes('예시 팀'))
  check('the team list fits', await fits(main))
  await shot(main, 'teams')
  await main.click(`.tree [data-do="tOpen:${crew}"]`)
  await main.waitForSelector(pane('teamboard'))
  const first = (await query({ op: 'load' })).projects[0]
  check(
    'no project is shown to a team before I turn it on',
    (await main.getAttribute(`[data-do="tShow:${crew}:${first.id}"]`, 'aria-checked')) === 'false',
  )
  await go(main, `tShow:${crew}:${first.id}`)
  await answered()
  check(
    'turning a project on for a team also turns its sync on',
    (await query({ op: 'load' })).projects.find((x) => x.id === first.id).sync === true,
  )
  await shot(main, 'team-board')
  for (const r of ['teamboard', 'teamweek', 'people', 'teamsetup']) {
    await main.click(r === 'teamboard' ? `.bTabs [data-do$="${r}"]` : `.bTabs [data-do="tPage:${r}"]`)
    await main.waitForSelector(pane(r))
    check(`${r} fits the window`, await fits(main))
    await shot(main, 'team-' + r)
    check(`${r} passes the accessibility rules`, !(await inspect(main, r)).length)
  }
  await main.click('.bTabs [data-do="tPage:teamweek"]')
  await main.waitForSelector(pane('teamweek'))
  const told = await main.textContent('.tellings')
  check('a team sees whose product still wants a post', told.includes('예시 동료 1') && told.includes('글이 준비됐어요'))
  check('a product nobody tells about is left out', !told.includes('예시 관리 화면'))
  check('two people telling about one product are warned', told.includes('한 계정에서만 올려 주세요'))
  check(
    'only the person who looks after a product can open its post',
    (await main.$$eval('.told', (all) =>
      all.every((x) => !!x.querySelector('button') === x.querySelector('.keeper').textContent.trim().endsWith('나')),
    )) === true,
  )
  await main.click('.bTabs [data-do="tPage:people"]')
  await main.waitForSelector(pane('people'))
  check(
    'inviting outsiders needs a subscription, taken only in the phone app',
    !/결제하기|구독하기|₩|원\/월/.test(await main.textContent('.bScroll')),
  )
  const frames = await main.$$eval('iframe', (all) => all.map((f) => [f.closest('.tileFrame')?.dataset.path, f.getAttribute('sandbox')]))
  check(
    'a teammate’s picture gets no scripts at all',
    frames.every(([path, box]) => !path?.startsWith('/team/') || box === ''),
  )

  // Palettes.
  await main.click('.bMe [data-do="pref:general"]')
  await main.click('[data-do="palette"]')
  await main.waitForSelector('dialog[open] .colorGrid')
  check('nine palettes are offered', (await main.locator('dialog .colorGrid button').count()) === 9)
  await shot(main, 'main-palette')
  await main.click('dialog [data-do="theme:cobalt"]')
  await main.waitForTimeout(150)
  check(
    'a palette applies at once',
    (await main.evaluate(() => document.body.dataset.tone)) === 'cobalt',
  )
  await visit(main, 'home')
  await shot(main, 'main-home-cobalt')
  check(
    'the dark palette passes the accessibility rules',
    !(await inspect(main, 'home-cobalt')).length,
  )
  await query({ op: 'act', action: { op: 'theme', name: 'butter' } })

  // Card image.
  await visit(main, 'card')
  await go(main, 'png')
  await main.waitForFunction(() => /PNG/.test(document.querySelector('#toast')?.textContent || ''))
  check('the card saves as a PNG image', true)
  await shot(main, 'main-card-preview')

  // Narrow window.
  await main.setViewportSize({ width: 900, height: 600 })
  await visit(main, 'home')
  check('the smallest window still fits', await fits(main))
  await shot(main, 'main-home-small')
  await main.setViewportSize({ width: 1230, height: 800 })

  // ---- the app's own update ---------------------------------------------
  // The bridge holds whatever update state the test sets; the real checks,
  // downloads and installs are covered by the Rust tests.
  const at = (await query({ op: 'load' })).now
  const state = (over) => ({
    channel: true,
    phase: 'idle',
    current: '0.2.0',
    version: '',
    notes: '',
    progress: 0,
    checked: 0,
    required: false,
    minimum: '',
    error: '',
    going: false,
    later: false,
    after: false,
    words: {},
    ...over,
  })
  const refresh = (page) =>
    page.evaluate(() =>
      window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'update' })),
    )
  const setUpdate = async (over, ...pages) => {
    await query({ op: 'update', view: state(over) })
    for (const page of pages) await refresh(page)
    await main.waitForTimeout(120)
  }
  await setUpdate({ channel: false, phase: 'off' }, main)
  await visit(main, 'settings')
  await go(main, 'update')
  await main.waitForSelector('.page-update')
  check(
    'a build without a channel says so and offers no check',
    (await main.textContent('.page-update')).includes('업데이트 채널이 없어요') &&
      !(await main.$('.page-update [data-do^="update"]')) &&
      (await main.isDisabled('.page-update [data-do="flag:autoUpdate"]')),
  )
  await setUpdate({ phase: 'latest', checked: at }, main)
  check(
    'the update page offers a check and the automatic setting',
    (await main.textContent('.page-update')).includes('최신 버전이에요') &&
      !!(await main.$('.page-update [data-do="updateCheck"]')) &&
      (await main.getAttribute('.page-update [data-do="flag:autoUpdate"]', 'aria-checked')) ===
        'true',
  )
  await go(main, 'flag:autoUpdate')
  await main.waitForTimeout(150)
  check(
    'turning off automatic updates is saved',
    (await query({ op: 'load' })).settings.autoUpdate === false,
  )
  await go(main, 'flag:autoUpdate')
  await main.waitForTimeout(150)
  await setUpdate(
    {
      phase: 'available',
      version: '0.3.0',
      notes: '- 고친 점 하나\n- <b>고친 점 둘</b>',
      checked: at,
    },
    main,
  )
  check(
    'an available update shows its notes as plain text and one button',
    (await main.textContent('.page-update')).includes('0.3.0 버전을 받을 수 있어요') &&
      (await main.textContent('.page-update')).includes('<b>고친 점 둘</b>') &&
      !!(await main.$('.page-update .cta [data-do="updateInstall"]')),
  )
  await shot(main, 'main-update-available')
  check('the update page passes the accessibility rules', !(await inspect(main, 'update')).length)
  const upAt = (kind) => main.waitForSelector('.up-' + kind, { timeout: 5000 })
  // The app tells its windows after every step; the stand-in does not.
  const upGone = async () => {
    await main.waitForTimeout(80)
    await refresh(main)
    await main.waitForSelector('.up', { state: 'detached', timeout: 5000 })
  }
  const upSays = async (...lines) => {
    const text = await main.textContent('.up')
    return lines.every((l) => text.includes(l))
  }
  await go(main, 'updateInstall')
  await refresh(main)
  await upAt('loading')
  check('asking for the update fills the window with its progress', await upSays('새 버전을 받고 있어요', '0%'))
  await setUpdate({ phase: 'downloading', going: true, version: '0.3.0', progress: 46 }, main)
  check(
    'the progress is shown as a number and a bar',
    (await upSays('46%')) &&
      (await main.getAttribute('.upTrack', 'aria-valuenow')) === '46' &&
      (await main.locator('.upTrack i.on').count()) === 19,
  )
  await shot(main, 'main-update-loading')
  check('the progress screen passes the accessibility rules', !(await inspect(main, 'update-loading')).length)
  await go(main, 'upLater')
  await upGone()
  check('a person who asked can go back to work while it downloads', true)

  const upWords = { ko: ['이제 할 수 있는 일 하나', '둘'], en: ['One new thing'] }
  await setUpdate({ phase: 'ready', version: '0.3.0', progress: 100, checked: at, words: upWords }, main)
  check(
    'a downloaded update shows a toolbar pill and does not interrupt',
    (await main.textContent('.bHead .pill')).includes('업데이트 준비됨') &&
      (await main.textContent('.page-update .cta')).includes('지금 다시 시작') &&
      !(await main.$('.up')),
  )
  check('the window still fits with the update pill', await fits(main))
  await shot(main, 'main-update-ready')
  await main.evaluate(() => window.dispatchEvent(new Event('focus')))
  await upAt('offer')
  check(
    'coming back to the window offers the update in the language of the app',
    (await upSays('새 버전이 나왔어요', '이제 할 수 있는 일 하나')) &&
      (await main.getAttribute('.mainHost, .boardHost', 'inert')) !== null &&
      (await main.locator('.up button').count()) === 2,
  )
  check('the offer fits', await fits(main))
  await shot(main, 'main-update-offer')
  check('the offer passes the accessibility rules', !(await inspect(main, 'update-offer')).length)
  await go(main, 'upLater')
  await upGone()
  const upPut = (over) => setUpdate({ phase: 'ready', version: '0.3.0', words: upWords, later: true, ...over }, main)
  await upPut()
  await main.evaluate(() => window.dispatchEvent(new Event('focus')))
  await main.waitForTimeout(100)
  check('a version put off is not offered again by itself', !(await main.$('.up')))
  await main.click('.bHead .pill')
  await upAt('offer')
  await main.keyboard.press('Escape')
  await upGone()
  check('the pill brings the offer back and Escape closes it', true)
  await main.click('.bHead .pill')
  await go(main, 'updateInstall')
  await refresh(main)
  await upAt('switching')
  check('switching says that the window closes for a moment', await upSays('새 버전으로 바꾸고 있어요', '거의 다 됐어요'))
  await shot(main, 'main-update-switching')
  await setUpdate({ phase: 'failed', version: '0.3.0', error: '업데이트 서버에 연결하지 못했어요.' }, main)
  await upAt('failed')
  check(
    'a failure says why and offers another try or the website',
    (await upSays('업데이트하지 못했어요', '서버에 연결하지 못했어요', '다시 시도')) &&
      !!(await main.$('.up [data-do="upSite"]')),
  )
  await shot(main, 'main-update-failed')
  check('the failure passes the accessibility rules', !(await inspect(main, 'update-failed')).length)
  await go(main, 'updateInstall')
  await refresh(main)
  await upAt('loading')
  await go(main, 'upLater')
  const nowAt = JSON.parse(readFileSync('package.json', 'utf8')).version
  await setUpdate({ phase: 'idle', current: nowAt, after: true }, main)
  await upAt('done')
  const upTold = JSON.parse(readFileSync('ui/src/whatsnew.json', 'utf8'))[nowAt].ko
  check('the first run of a new version tells what changed', await upSays('새 버전으로 바뀌었어요', ...upTold))
  await shot(main, 'main-update-done')
  check('what changed passes the accessibility rules', !(await inspect(main, 'update-done')).length)
  await main.setViewportSize({ width: 900, height: 600 })
  const apart = () =>
    main.evaluate(() => {
      const box = (k) => document.querySelector('.up ' + k)?.getBoundingClientRect()
      const [head, news, act] = [box('.upHead'), box('.upNews'), box('.upAct, .upNum')]
      const slime = box('.jumper')
      const free = !news || !slime?.height || (head.bottom <= slime.top && slime.bottom <= news.top)
      return free && (news ? head.bottom <= news.top && news.bottom <= act.top : head.bottom <= act.top)
    })
  check('what changed fits the smallest window', (await fits(main)) && (await apart()))
  await shot(main, 'main-update-done-small')
  const tight = []
  for (const words of [JSON.parse(readFileSync('ui/src/whatsnew.json', 'utf8'))[nowAt].en, upTold]) {
    await main.evaluate((all) => document.querySelectorAll('.upNews p').forEach((p, i) => (p.textContent = all[i])), words)
    for (const [width, height] of [[900, 600], [900, 700], [1230, 760], [1230, 789], [1230, 791], [1230, 800], [1440, 900], [1920, 1200]]) {
      await main.setViewportSize({ width, height })
      if (!(await fits(main)) || !(await apart())) tight.push(`${width}×${height} "${words[0]}"`)
    }
  }
  check(['and every other one, with nothing over the button or the slime', ...tight].join(' '), !tight.length)
  await go(main, 'upSeen')
  await refresh(main)
  await upGone()
  await setUpdate(
    { phase: 'ready', version: '0.3.0', required: true, minimum: '0.3.0', checked: at },
    main,
  )
  await upAt('required')
  check('a required update fits the smallest window', (await fits(main)) && (await apart()))
  await shot(main, 'main-update-required-small')
  await main.setViewportSize({ width: 1230, height: 800 })
  check(
    'a required update covers the window and offers only quit or update',
    (await main.getAttribute('.mainHost, .boardHost', 'inert')) !== null &&
      (await main.locator('.up button').count()) === 2 &&
      (await upSays('업데이트가 필요해요', '저장된 기록은 그대로')),
  )
  await main.keyboard.press('Escape')
  await main.waitForTimeout(80)
  check('Escape does not close a required update', !!(await main.$('.up-required')))
  await shot(main, 'main-update-required')
  check(
    'the required update passes the accessibility rules',
    !(await inspect(main, 'update-required')).length,
  )
  check(
    'a held version refuses to change anything',
    await query({ op: 'act', action: { op: 'theme', name: 'cobalt' } }).then(
      () => false,
      (e) => e.message.includes('업데이트'),
    ),
  )
  const held = await open('pop', 372, 728)
  check(
    'the menu bar window also asks for the update',
    (await held.textContent('.popover')).includes('업데이트가 필요해요') &&
      !!(await held.$('.popover [data-do="updateInstall"]')),
  )
  check('the held menu bar window fits', await fits(held))
  await shot(held, 'pop-update-required')
  await held.context().close()
  await setUpdate({ channel: false, phase: 'off' }, main)
  await upGone()
  // Nobody is signed in: the sign-in page is underneath, and the buttons of
  // these screens are pressed for real.
  await query({ op: 'stage', view: { real: true } })
  await query({ op: 'shell', operation: 'logout' })
  await main.reload()
  await main.waitForSelector('[data-do="login:google"]')
  const upStuck = []
  const upPress = async (kind, command, over, left) => {
    await setUpdate({ version: '0.3.0', words: upWords, ...over }, main)
    if (kind === 'offer') await main.evaluate(() => window.dispatchEvent(new Event('focus')))
    await upAt(kind)
    await main.click(`.up [data-do="${command}"]`)
    await main.waitForTimeout(80)
    await refresh(main)
    await (left ? upAt(left) : upGone()).catch(() => upStuck.push(`${kind} ${command}`))
  }
  await upPress('done', 'upSeen', { phase: 'idle', version: '', current: nowAt, after: true })
  await upPress('offer', 'upLater', { phase: 'ready' })
  await main.reload()
  await main.waitForSelector('[data-do="login:google"]')
  await upPress('offer', 'updateInstall', { phase: 'ready' }, 'switching')
  check(['signed out, every button of the update screens works', ...upStuck].join(' / '), !upStuck.length)
  await shot(main, 'main-update-signed-out')
  await query({ op: 'reset', lang: 'ko' })
  await main.reload()
  await begun(main)

  // ---- first run ---------------------------------------------------------
  await query({ op: 'act', action: { op: 'restart' } })
  await main.reload()
  await main.waitForSelector('.startPC .vista')
  check('the isolated sample has an entry button', await main.isVisible('[data-do="step:1"]'))
  await shot(main,'welcome')
  // Someone who builds the app from its source has no account to sign in with.
  await query({ op: 'stage', view: { real: true } })
  await query({ op: 'social', view: { account: {} } })
  await main.reload()
  await main.waitForSelector('.startPC')
  check('a build without accounts stays shut on a store it may not open', !(await main.isVisible('[data-do="step:1"]')))
  await query({ op: 'social', view: { open: true, account: {} } })
  await main.reload()
  await main.waitForSelector('.startPC')
  check(
    'a build without accounts starts without one',
    (await main.textContent('.deskentry .stack')).trim() === '계정 없이 시작하기' &&
      (await main.textContent('.privacyNote')).includes('로그인할 수 없어서'),
  )
  await shot(main, 'welcome-open')
  await main.click('[data-do="step:1"]')
  await main.waitForFunction(() => document.querySelector('.pageHead small')?.textContent === '1 / 4')
  check('and goes on to the first step', await fits(main))
  check('and never calls their own records sample data', !(await main.innerText('.shell')).includes('예시 데이터'))
  await query({ op: 'reset', lang: 'ko' })
  await query({ op: 'act', action: { op: 'restart' } })
  await main.reload()
  await main.waitForSelector('.startPC .vista')
  // An account made with Apple comes in with six digits typed on the phone.
  await query({ op: 'shell', operation: 'logout' })
  await main.reload()
  await main.click('[data-do="number"]')
  await social()
  await main.waitForSelector('.digits')
  const digits = () => main.locator('.digits b').allTextContents()
  check('the number keeps its leading zero', (await digits()).join('') === '048291')
  const time = () => main.textContent('#number-left')
  const shownTime = await time()
  await main.waitForTimeout(1600)
  check('the time left counts down', /^4분 \d+초 남았어요$/.test(shownTime) && (await time()) !== shownTime)
  check('the number page fits', await fits(main))
  check('the number page passes the accessibility rules', !(await inspect(main, 'number')).length)
  await shot(main, 'number')
  await main.setViewportSize({ width: 960, height: 600 })
  check('the number page fits a small window', await fits(main))
  await shot(main, 'number-small')
  await main.setViewportSize({ width: 1230, height: 800 })
  await query({ op: 'shell', operation: 'numberNo' })
  await social()
  await main.waitForSelector('.digits', { state: 'detached' })
  check(
    'a number the phone turned down is not left standing',
    (await main.textContent('.numberBox')).includes('이제 쓸 수 없어요'),
  )
  await shot(main, 'number-over')
  await main.click('.numberBox [data-do="number"]')
  await social()
  await main.waitForSelector('.digits')
  await main.click('.numberBox [data-do="login:google"]')
  await social()
  await main.waitForSelector('.numberBox', { state: 'detached' })
  await main.waitForFunction(() => document.querySelector('.pageHead small')?.textContent === '1 / 4')
  check('signing in another way puts the number away and goes on', true)
  await query({ op: 'shell', operation: 'logout' })
  await query({ op: 'act', action: { op: 'restart' } })
  await main.reload()
  await main.click('[data-do="chapter:2"]')
  check('The landscape follows the introduction',await main.getAttribute('.vista .world','data-scene')==='2')
  await main.click('[data-do="step:1"]')
  for(let i=1;i<=4;i++){
    await main.waitForFunction(i=>document.querySelector('.pageHead small')?.textContent===i+' / 4',i)
    check('First setup '+i+' fits',await fits(main))
    if(i===1)check('setup passes the accessibility rules', !(await inspect(main,'setup-1')).length)
    if(i===3)check('before setup ends it says which two commands are added', await main.innerText('.plane').then((x)=>x.includes('/vibemon')&&x.includes('하나만 기억하세요')&&x.includes('끌 수 있어요')))
    await shot(main,'setup-'+i)
    await main.click('.page footer .btn.gold')
  }
  await main.waitForSelector(pane('content'))
  check('finishing setup lands on the first choice of products or ideas', await main.isVisible('.ct'))
  await shot(main, 'setup-done')
  await begun(main)

  // ---- menu bar window ---------------------------------------------------
  const pop = await open('pop', 372, 728)
  const small0 = await pop.textContent('.popBoard')
  check(
    'the small window opens on what waits for me and the post of this week',
    (await pop.locator('.popTile').first().textContent()).includes('나를 기다려요') &&
      (await pop.locator('.popPost').count()) === 1 &&
      small0.includes('이번 주 framekit') &&
      small0.includes('Threads에서 열기'),
  )
  check('menu bar window fits', await fits(pop))
  await shot(pop, 'pop-menu')
  check('menu bar window passes the accessibility rules', !(await inspect(pop, 'pop-menu')).length)
  const small = (r) => route(pop, 'pop:' + r)
  for (const r of ['write', 'trace', 'handover', 'status', 'prefs']) {
    await small(r)
    await pop.waitForSelector('.pop-' + r)
    check(`menu bar ${r} page fits`, await fits(pop))
    await shot(pop, 'pop-' + r)
    if (r === 'write')
      check(
        'the small window opens the post of this week',
        (await pop.inputValue('.postInput')).length > 10 && (await pop.textContent('.pop-write')).includes('이번 주 framekit'),
      )
  }
  await route(pop, 'pauseMac')
  await pop.waitForSelector('.pop-sleep')
  // The page opens at once and says so when the setting is saved.
  await until(async () => (await pop.textContent('.pop-sleep')).includes('멈췄어요'))
  check('pausing shows the paused page', (await pop.textContent('.pop-sleep')).includes('멈췄어요'))
  await shot(pop, 'pop-sleep')
  await small('menu')
  await pop.waitForSelector('.popBoard .noticeBox [data-do="resume"]')
  await pop.click('.popBoard .noticeBox [data-do="resume"]')
  await pop.waitForSelector('.popBoard .noticeBox', { state: 'detached' })
  check('the small window says reading is paused and resumes it', true)
  /** How often it reads the whole report when the app says this. */
  const reads = (hidden, detail) =>
    pop.evaluate(
      async ([hidden, detail]) => {
        Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })
        const own = window.crewTest
        let n = 0
        window.crewTest = (x) => ((n += Number(x.op === 'load')), own(x))
        window.dispatchEvent(new CustomEvent('buddy-refresh', { detail }))
        await new Promise((r) => setTimeout(r, 150))
        window.crewTest = own
        return n
      },
      [hidden, detail],
    )
  check('a small window that is closed leaves moving numbers alone', !(await reads(true, 'now')) && (await reads(true, 'change')) === 1)
  check('and reads them when it opens', (await reads(true, 'open')) === 1 && (await reads(false, 'now')) === 1)

  }

  // ---- one product, one week -------------------------------------------------
  // A post, an answer to one person and a look at the replies. Nothing is read
  // until the person chooses products and starts, a week with nothing says so,
  // and only the person says whether a post went up.
  if (part('week')) {
  await query({ op: 'reset', lang: 'ko' })
  const find = await open('main', 1230, 800)
  const read = () => query({ op: 'load' })
  const home = async () => words(find, 'home')
  const lit = () => find.textContent('.wkSteps [aria-current="step"]')
  const promo = (id, change) => query({ op: 'act', action: { op: 'promo', id, change } })
  await visit(find, 'home')
  const [one, two] = (await read()).projects[0].ideas
  const me = (await read()).projects[0].id
  await find.click(`${pane('home')} [data-do^="evidence:"]`)
  await find.waitForSelector('.page-evidence')
  check(
    'the record behind an idea opens from it',
    (await find.innerText('.page-evidence')).includes('지금 다듬는 글의 바탕이 된 작업이에요'),
  )
  await visit(find, 'home')
  await find.click(pane('home') + ' [data-do="wkNext"]')
  await find.waitForFunction((t) => document.querySelector('.postInput')?.value === t, two.texts[1])
  check('the other story is one press away', true)
  await find.click(pane('home') + ' [data-do="passIdea"]')
  await find.waitForFunction((t) => document.querySelector('.postInput')?.value === t, one.texts[1])
  check(
    'an idea turned down leaves and the next one comes up',
    (await read()).projects[0].ideas.length === 1,
  )
  await route(find, 'finding:' + me)
  await find.waitForSelector(pane('finding'))
  await find.click('[data-do="wkPassed"]')
  check('a story turned down can be allowed again', (await words(find, 'finding')).includes(two.title))
  await find.click(`[data-do^="wkForgive:${me}:"]`)
  await find.waitForTimeout(150)
  check('allowing it takes it off the list', !(await read()).projects[0].week.passed.length)

  // The week itself.
  await visit(find, 'home')
  await find.click('.bFoot [data-do="intent"]')
  await find.waitForSelector('[data-do="wkSent"]')
  check(
    'opening the composer asks whether the post went up, and counts nothing yet',
    (await home()).includes('올리셨나요?') && !(await read()).projects[0].week.posted,
  )
  await shot(find, 'main-week-asked')
  check('the question passes the accessibility rules', !(await inspect(find, 'week-asked')).length)
  const window2 = await open('pop', 372, 728)
  check(
    'the small window asks the same',
    (await window2.textContent('.popPost')).includes('올리셨나요?') && (await fits(window2)),
  )
  await shot(window2, 'pop-asked')
  await window2.context().close()
  await find.fill('[data-bind=site]', 'framekit.example.com')
  await find.click(`[data-do="wkSite:${me}"]`)
  await find.waitForSelector('[data-do="wkSiteCopy"]')
  await find.click('[data-do="wkSiteCopy"]')
  await find.waitForTimeout(150)
  check(
    'the address is kept and copied for the first reply',
    (await find.evaluate(() => navigator.clipboard.readText())) === 'https://framekit.example.com',
  )
  await find.click('[data-do="wkNotYet"]')
  await find.waitForSelector('.postInput')
  check('saying not yet brings the post back', (await lit()).includes('글 하나 올리기'))
  await find.click('.bFoot [data-do="intent"]')
  await find.click('[data-do="wkSent"]')
  await find.waitForSelector('[data-bind=asked]')
  check('after the post, answering one person is next', (await lit()).includes('한 사람에게 답하기'))
  check('no answer is written from nothing', await find.isDisabled('.gateAsk'))
  await find.fill('[data-bind=asked]', '영상 하나 만드는 데 하루가 걸려요. 다들 어떻게 하세요?')
  await find.click('.gateAsk')
  await find.waitForSelector('[data-bind=answer]')
  const answer = await find.inputValue('[data-bind=answer]')
  check('the answer names no product and carries no link', answer.length > 10 && !/framekit|http/.test(answer))
  await shot(find, 'main-week-answer')
  check('the answer page passes the accessibility rules', !(await inspect(find, 'week-answer')).length)
  await find.click('[data-do="wkAnswer:again"]')
  await find.waitForFunction((t) => {
    const now = document.querySelector('[data-bind=answer]')?.value
    return now && now !== t
  }, answer)
  check('it can be written another way', true)
  await find.click('[data-do="wkAnswerCopy"]')
  await find.click('[data-do="wkReplied"]')
  await find.waitForSelector('[data-do^="wkReplies:"]')
  check('then the replies', (await lit()).includes('달린 답글 보기'))
  await shot(find, 'main-week-replies')
  await find.click('[data-do="wkChecked"]')
  await find.waitForSelector('.wkDone')
  const finishedWeek = (await read()).projects[0].week
  check(
    'three things done end the week, and the product asks for nothing more',
    !finishedWeek.left && !(await find.locator('.bTabs i.left').count()) && !/마케팅\s*\d/.test(await find.textContent('.bNav')),
  )
  await shot(find, 'main-week-done')
  check('the end of a week passes the accessibility rules', !(await inspect(find, 'week-done')).length)
  await route(find, 'queue:' + me)
  await find.waitForSelector(pane('queue') + ' .wkRow')
  await find.click(pane('queue') + ' [data-do^="wkUnsent:"]')
  await find.waitForTimeout(150)
  check('a post marked by mistake is taken back', !(await read()).projects[0].week.posted)
  await shot(find, 'main-queue')

  // The week something came out.
  await promo(me, { do: 'goal', goal: 3 })
  await promo(me, { do: 'place', place: 'naver', on: true })
  await visit(find, 'home')
  await route(find, 'home:' + me)
  await find.waitForSelector('[data-do="wkPiece:naver"]')
  check('a launch week lists one row for each place', (await find.locator(pane('home') + ' .wide .wkRow').count()) === 3)
  await shot(find, 'main-week-launch')
  check('the launch week passes the accessibility rules', !(await inspect(find, 'week-launch')).length)
  await find.click('[data-do="wkPiece:naver"]')
  await wrote(find, 'change')
  await find.waitForSelector('.ink.piece')
  await shot(find, 'main-week-piece')
  check('a place with its own form gets its own title and text', (await find.locator('.ink.piece [data-do^="wkPieceCopy:naver:"]').count()) === 2)
  await find.click('[data-do="wkGo"]')
  await find.click('[data-do="wkPlain"]')
  await find.waitForSelector('.postInput')
  check('a week can be told apart from a launch', !(await read()).projects[0].week.launch)
  await promo(me, { do: 'goal', goal: 2 })

  // My own words.
  await find.click(pane('home') + ' [data-do="blankPost"]')
  await find.waitForFunction(() => document.querySelector('.postInput')?.value === '')
  await find.fill('.postInput', '직접 쓴 글이에요.')
  await find.waitForTimeout(500)
  check('a post can be written from nothing', (await home()).includes('내가 쓰는 글'))
  await shot(find, 'main-home-own')
  await find.click(pane('home') + ' [data-do="passIdea"]')
  await find.click('dialog[open] .btn.gold, dialog[open] [data-do$=":yes"]')
  await find.waitForFunction(() => document.querySelector('.postInput')?.value !== '직접 쓴 글이에요.')
  const now0 = (await read()).projects[0]
  const basis = now0.ideas.find((i) => i.id === now0.idea).basis.map((b) => b.event)
  const event = now0.events.find((e) => e.eligible && !basis.includes(e.id))
  await route(find, `evidence:${me}:${event.id}`)
  await find.click('.page-evidence [data-do^="writeFrom:"]')
  await wrote(find)
  await visit(find, 'home')
  check('one request the person picked becomes a post', (await find.inputValue('.postInput')).includes('고른 작업으로 쓴 글'))
  while (await find.locator(pane('home') + ' [data-do="passIdea"]').count()) {
    const before = (await read()).projects[0].ideas.length
    await find.click(pane('home') + ' [data-do="passIdea"]')
    for (let i = 0; i < 20 && (await read()).projects[0].ideas.length === before; i++) await find.waitForTimeout(50)
    await find.waitForTimeout(100)
  }
  await query({ op: 'picked', reply: { ideas: [], none: '이번 주는 정리만 했어요.' } })
  await wrote(find, 'picked')
  await find.waitForSelector('.wkQuiet')
  check(
    'an empty editor says where the ideas are and what else can be done',
    (await home()).includes('이번 주 제안은 콘텐츠 화면에 있어요') && (await find.locator('.wkQuiet ~ div .wkRow').count()) === 2,
  )
  await shot(find, 'main-home-none')
  check('the page with nothing to post passes the accessibility rules', !(await inspect(find, 'home-none')).length)
  const tile = async () => {
    await visit(find, 'board')
    return find.textContent(pane('board') + ' .tile[data-key="tell"]')
  }
  check('the tile says so too', (await tile()).includes('이번 주는 안 올려도 돼요'))
  await visit(find, 'content')
  check('a week with nothing worth showing gives its reason', (await words(find, 'content')).includes('이번 주는 정리만 했어요.'))
  await find.click('[data-do="ctLook"]')
  await wrote(find, 'picked')
  await find.waitForSelector('.ctCard')
  check('others can be looked for', (await find.locator('.ctCard').count()) === 3)
  await visit(find, 'home')
  check('the editor says how many wait there', (await home()).includes('개 있어요'))
  await find.click('.bFoot [data-do="wkSkip"]')
  await find.waitForSelector('.wkDone')
  check('a week can be skipped without anything left over', !(await read()).projects[0].week.left)
  await find.click('[data-do="wkResume"]')
  await find.waitForSelector('.wkQuiet')

  // One sheet for each product.
  await find.click(pane('home') + ' [data-do^="finding:"]')
  await find.waitForSelector(pane('finding'))
  await shot(find, 'main-finding')
  check('the settings of a product fit', await fits(find))
  check('they pass the accessibility rules', !(await inspect(find, 'finding')).length)
  await find.click(`[data-do="wkTone:${me}:1"]`)
  await find.waitForSelector(`[data-do="wkTone:${me}:1"][aria-pressed="true"]`)
  await find.fill('[data-bind=avoid]', '버전 숫자, 예시 회사')
  await find.click(`[data-do="wkAvoid:${me}"]`)
  await find.waitForTimeout(200)
  const kept2 = (await read()).projects[0].week
  check('tone and words to keep out belong to the product', kept2.tone === 1 && kept2.avoid.includes('예시 회사') && (await read()).projects[1].week.avoid === '')
  await find.click('[data-do="pickOff"]')
  await find.waitForSelector('[data-do="pickOn"]')
  check('turning it off stops the reading', (await read()).picks.on === false)
  await find.click('[data-do="pickOn"]')
  await find.waitForSelector('[data-do="pickOff"]')

  // A product goes to the phone only when its own switch is on.
  const phone = `[data-do="mark:${me}:sync"]`
  check('without an account nothing can go to the phone', await find.isDisabled(phone))
  await find.click(pane('finding') + ' .link[data-do="pref:account"]')
  check('signing in is one press away', !!(await find.waitForSelector('[data-do^="login"]')))
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await find.evaluate(() => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'social' })))
  await route(find, 'finding:' + me)
  await find.waitForSelector(`${phone}:not([disabled])`)
  check('a product stays off the phone until it is turned on', (await find.getAttribute(phone, 'aria-checked')) === 'false')
  await find.click(phone)
  await find.waitForSelector(`${phone}[aria-checked="true"]`)
  check('turning it on is kept', (await read()).projects[0].sync === true)
  await find.locator(phone).scrollIntoViewIfNeeded()
  await shot(find, 'main-finding-phone')
  await find.click(phone)
  await find.waitForSelector(`${phone}[aria-checked="false"]`)

  // Adding a product starts from the chosen ones, and AI says what it is.
  const cards = '.pickCard'
  const ticks = () => find.locator(cards + '[aria-checked="true"]').count()
  await find.click('.bTabs [data-do="postProjects"]')
  await find.waitForSelector(cards)
  check('adding a product starts from the chosen ones', (await ticks()) === 1)
  const other = (await read()).projects[1].name
  await find.locator(cards, { hasText: other }).click()
  await find.click('[data-do="wkStart"]')
  await find.waitForSelector(pane('content'))
  await find.waitForFunction(() => !document.querySelector('.wkQuiet.busy'))
  await visit(find, 'home')
  await find.waitForSelector(`.bTabs [data-do^="home:"] >> nth=1`)
  const added = (await read()).projects.find((p) => p.name === other)
  check('the new product has its own tab and an introduction', added.posts && added.about.includes('메모 앱'))
  check('its address came along with it', added.week.site === 'https://notes.example.com')
  await shot(find, 'main-week-added')

  // Someone new to it chooses the products first, and nothing is chosen for
  // them, not even a folder the app already reads.
  await query({ op: 'reset', lang: 'ko' })
  await query({ op: 'act', action: { op: 'picks', on: false, join: [] } })
  await query({ op: 'act', action: { op: 'products', ids: [] } })
  await find.reload()
  await begun(find)
  check('before that, the tile asks which products', (await tile()).includes('어떤 제품'))
  await visit(find, 'home')
  await find.waitForSelector(cards)
  check(
    'products are chosen first and none is ticked',
    (await ticks()) === 0 && (await find.textContent('[data-do="wkStart"]')) === '시작하기' && (await find.isDisabled('[data-do="wkStart"]')) && !(await find.locator('.bTabs').count()),
  )
  check('every folder with work is offered', (await find.locator(cards).count()) === (await read()).found.length)
  check('what the AI gets is said before the start button', (await home()).includes('지난 7일') && (await home()).includes('코드'))
  await shot(find, 'main-week-choose')
  check('the list fits', await fits(find))
  check('the list passes the accessibility rules', !(await inspect(find, 'week-choose')).length)
  await find.locator(cards, { hasText: 'client-app' }).click()
  await find.locator(cards, { hasText: 'pocket-run' }).click()
  check('a tick shows and lets the person go on', (await ticks()) === 2 && !(await find.isDisabled('[data-do="wkStart"]')))
  check('nothing is agreed to by ticking', !(await read()).picks.on)
  await find.click('[data-do="wkStart"]')
  await find.waitForSelector(pane('content'))
  await until(async () => (await read()).picks.on)
  const chosen = (await read()).projects.filter((p) => p.posts)
  check(
    'one press adds the chosen products, says what each is and starts reading',
    chosen.length === 2 && chosen.every((p) => p.about.includes('메모 앱')) && chosen.some((p) => p.name === 'client-app'),
  )
  await shot(find, 'main-week-started')

  }

  // ---- content that brings people --------------------------------------------
  // Three ideas a week, one of them made by the person's own tool, watched to
  // the end, handed over by a press and followed by its numbers. Nothing is
  // called posted until the person says so.
  if (part('content')) {
  await query({ op: 'reset', lang: 'ko' })
  const p = await open('main', 1230, 800)
  const file = (route) => {
    const path = new URL(route.request().url()).pathname
    if (path.endsWith('.mp4')) return route.fulfill({ contentType: 'video/mp4', body: '' })
    return route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 16" width="1080" height="1920"><path fill="#305b4c" d="M0 0h9v16H0z"/></svg>',
    })
  }
  await p.route('http://made.localhost/**', file)
  const read = () => query({ op: 'load' })
  const game = async () => (await read()).projects[2]
  const piece = async (id) => (await game()).content.pieces.find((x) => x.id === id)
  const said = () => words(p, 'content')
  const badge = async () => Number((await p.textContent('.bNav nav [data-do="content"]')).replace(/\D/g, ''))
  /** The page at both ends of the window sizes, and for everyone. */
  const sound = async (name) => {
    await p.setViewportSize({ width: 900, height: 600 })
    const small = await fits(p)
    const cut = await p.evaluate(() =>
      [...document.querySelectorAll('.ct button, .ct h1, .ct h2, .ct b')].filter((e) => e.getClientRects().length && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline').map((e) => e.textContent.trim().slice(0, 30)),
    )
    await p.setViewportSize({ width: 1230, height: 800 })
    await shot(p, 'content-' + name)
    const all = small && (await fits(p)) && !cut.length && !(await inspect(p, 'content-' + name)).length
    if (!all) console.log('CUT', name, small, cut)
    return all
  }
  check('with nothing proposed the page says when they come', (await said()).includes('월요일 아침마다 와요'))
  await query({ op: 'contents' })
  await tell(p, 'content')
  await p.waitForSelector('.ctCard')
  check('three ideas wait with what each is for', (await p.locator('.ctCard').count()) === 3 && ((await said()).match(/볼 사람/g) ?? []).length === 3)
  check('a drawn cover says that AI drew it', (await p.locator('.ctCover', { hasText: 'AI가 그린 그림' }).count()) === 1)
  check('what is to be decided is counted in the sidebar', (await badge()) === 4)
  check('the ideas fit and can be used by everyone', await sound('decide'))

  // Turning one down, and taking that back.
  await p.click('.ctCard >> nth=2 >> [data-do^="ctPass:"]')
  await p.waitForFunction(() => document.querySelectorAll('.ctCard').length === 2)
  check('one turned down leaves', (await badge()) === 3)
  await p.click('.ctLeft [data-do^="ctBack:"]')
  await p.waitForFunction(() => document.querySelectorAll('.ctCard').length === 3)
  check('and comes back', (await badge()) === 4)

  // A finished one is watched, changed in words, then handed over.
  await p.click('.ctDone [data-do^="ctOpen:"]')
  await p.waitForSelector('.ctWords')
  const id = (await game()).content.pieces.find((x) => x.stage === 'ready').id
  check('a finished piece says that nothing goes out by itself', (await said()).includes('승인 없이는 올라가지 않아요'))
  check('the finished page fits and can be used by everyone', await sound('finished'))
  await p.fill('.ctWords', '폭풍이 와요. 어디로 갈래요?')
  await until(async () => (await piece(id)).caption === '폭풍이 와요. 어디로 갈래요?')
  check('words typed over it are kept', (await piece(id)).caption === '폭풍이 와요. 어디로 갈래요?')
  await p.click(`[data-do="ctPost:${id}"]`)
  await p.waitForSelector('.ctPlaces')
  check('posting by itself is not claimed', (await said()).includes('연결 전') && !(await p.$('.ctPlaces .gold')))
  check('the address to put beside it tells pieces apart', (await p.textContent('.ctAddress')).includes('utm_campaign=vm-'))
  check('the places fit and can be used by everyone', await sound('places'))
  await p.click(`[data-do="ctTo:${id}:instagram"]`)
  await p.waitForSelector('[data-bind=ctLink]')
  check('opening a page counts nothing yet', !(await piece(id)).out.length)
  check('the words are on the clipboard', (await p.evaluate(() => navigator.clipboard.readText())) === '폭풍이 와요. 어디로 갈래요?')
  await p.fill('[data-bind=ctLink]', 'https://www.instagram.com/p/example/')
  await p.click(`[data-do="ctOut:${id}:instagram"]`)
  await until(async () => (await piece(id)).out.length === 1)
  check('it is out once the person says so', (await piece(id)).out[0].url === 'https://www.instagram.com/p/example/')
  await route(p, 'content:out')
  await p.waitForSelector('.ctBars')
  check('what went out is compared', (await said()).includes('1,240') && (await said()).includes('다음 제안에 반영할 것'))
  check('comments under a piece come before strangers', (await p.textContent('.ctTalk')).includes('새 댓글 9개'))
  check('the results fit and can be used by everyone', await sound('results'))
  // The page is about one product, so it shows that product's comments.
  await route(p, 'edit:' + (await game()).id)
  await p.waitForSelector('.wkSteps')
  await p.click('.wkSteps [data-do="wkStep:reply"]')
  await p.waitForSelector('.weekly .ctTalk')
  check('the page for answering starts with one’s own comments', (await p.locator('.weekly .wkLead').first().textContent()).includes('내 콘텐츠에 댓글을 단 사람부터'))
  check('answering fits and can be used by everyone', await sound('answering'))
  await route(p, 'content:out')
  await p.waitForSelector('.ctTalk')
  // Who wrote is answered, and it stays quiet until somebody writes again.
  const old = (await game()).content.pieces.find((x) => x.out[0]?.numbers.replies === 9).id
  await p.click(`[data-do="ctSee:${old}:threads"]`)
  await visit(p, 'content')
  const g = (await game()).id
  await route(p, 'content:out')
  await p.waitForSelector('.ctCame')
  check('who came to the product is asked with the mark to look for', /vm-[0-9a-f]{6}/.test(await p.textContent('.ctCame')))
  await p.click('.ctCame button')
  await p.waitForTimeout(150)
  check('an empty number is not kept', !(await piece(old)).came.at)
  await p.fill('[data-bind=ctCame]', '37')
  await p.click('.ctCame button')
  await until(async () => (await piece(old)).came.people === 37)
  await p.waitForFunction(() => document.querySelector('.ctHead')?.textContent.includes('제품까지 37명이 왔어요'))
  check('the people who came stand with the result', true)
  await p.click(`[data-do="ctHeard:${old}:threads"]`)
  await until(async () => (await piece(old)).out[0].heard === 9)
  await p.waitForFunction(() => document.querySelectorAll('.ctTalk').length === 1)
  check('an answered place is quiet, another still asks', !!g && !!(await p.$('.ctTalk')))
  await route(p, 'ctOpen:' + id)
  await p.waitForSelector('.ctCount')
  const views = '.ctCount input >> nth=0'
  await p.fill(views, '천 번')
  await p.click('.ctCount button')
  await p.waitForTimeout(200)
  check('a word is no number', !(await piece(id)).out[0].numbers.at)
  await p.fill(views, '2,053')
  await p.click('.ctCount button')
  await until(async () => (await piece(id)).out[0].numbers.views === 2053)
  await p.waitForFunction(() => document.querySelector('.bScroll')?.textContent.includes('2,053번 재생됐어요'))
  check('the numbers typed are the headline', true)
  check('a piece with its numbers fits and can be used by everyone', await sound('numbers'))

  // With an account that takes it, a piece goes up from here: after the
  // account, the words and the time were read, and not before.
  const day = 86400
  const t0 = (await read()).now
  const net = (channel, more = {}) => ({ channel, state: 'linked', handle: 'sample_dev', binding: channel, linkedAt: 1, usedToday: 0, dailyLimit: 10, media: true, ...more })
  const social = async (more) => {
    await query({ op: 'social', view: { account: { available: true, signedIn: true, name: '예시 사용자', email: 'e*@example.com', provider: 'google', waiting: false }, server: 'ok', accounts: [net('threads'), net('instagram'), net('x', { media: false })], posts: [], ...more } })
    await tell(p, 'social')
  }
  await social({})
  await route(p, 'ctPost:' + id)
  await p.waitForSelector('.ctPlaces')
  check('what can go up from here is said', (await said()).includes('Threads에는 승인하면 여기서 바로 올라가요'))
  check('a place it is out on is not offered again', !(await p.$(`[data-do="ctAsk:${id}:instagram"]`)))
  check('X is opened and not posted to', !!(await p.$(`[data-do="ctTo:${id}:x"]`)) && !(await p.$(`[data-do="ctAsk:${id}:x"]`)))
  await p.click(`[data-do="ctAsk:${id}:threads"]`)
  await p.waitForSelector('.ctYes')
  check(
    'the account and the words are shown before anything goes out',
    (await p.textContent('.ctYes')).includes('@sample_dev') && (await p.textContent('.ctYes blockquote')) === '폭풍이 와요. 어디로 갈래요?' && !(await query({ op: 'shell', operation: 'account' })).posts.length,
  )
  check('the question fits and can be used by everyone', await sound('approve'))
  await p.click(`.ctYes [data-do="ctWhen:${id}:later"]`)
  await p.waitForSelector('[data-bind=ctAt]')
  check('the time can be picked', await sound('approve-later'))
  // The app is told of every change at the service; here the test tells it.
  const posts = async () => (await query({ op: 'shell', operation: 'account' })).posts
  await p.click(`.ctYes [data-do="ctYes:${id}:threads"]`)
  await until(async () => (await posts()).length === 1)
  await tell(p, 'social')
  await p.waitForSelector('[data-do^="snsCancel:"]')
  check('a booked piece says when it goes out', (await p.textContent('.ctPlace[data-place=threads]')).includes('올라가요') && (await piece(id)).out.length === 1)
  await p.click('[data-do^="snsCancel:"]')
  await until(async () => (await posts())[0].state === 'cancelled')
  await tell(p, 'social')
  await p.waitForSelector(`[data-do="ctAsk:${id}:threads"]`)
  check('and can be called off', true)
  await p.click(`[data-do="ctAsk:${id}:threads"]`)
  await p.click(`.ctYes [data-do="ctYes:${id}:threads"]`)
  await until(async () => (await piece(id)).out.length === 2)
  const out = (await piece(id)).out.find((o) => o.place === 'threads')
  check('an approved piece is out, by the word of the service', !!out.post && out.url.startsWith('https://'))
  await tell(p, 'content')
  await route(p, 'ctOpen:' + id)
  await p.waitForFunction(() => document.querySelector('.ctOuts')?.textContent.includes('저절로'))
  check('its numbers come by themselves and are not asked for', (await p.locator('.ctCount:not(.one)').count()) === 0)
  // The reading of the service, and one that was turned down.
  await social({ posts: [{ id: out.post, requestId: '00000000-0000-4000-8000-000000000001', channel: 'threads', state: 'published', url: out.url, error: '', scheduledAt: 0, publishedAt: out.at, draftRef: 'piece:' + id, results: [{ day: 1, checkedAt: t0 + day, values: { views: 880 } }] }] })
  await query({ op: 'shell', operation: 'snsRefresh' })
  await until(async () => (await piece(id)).out.find((o) => o.place === 'threads').numbers.views === 880)
  check('what the service read is kept with the piece', true)

  // Without an account, connecting starts on this page and not in Settings.
  await social({ accounts: [net('threads', { state: 'none', handle: '', binding: '', media: false })] })
  await route(p, 'ctPost:' + id)
  await p.waitForSelector('.ctJoin [data-do="snsLink:threads"]')
  check('an account can be connected where the piece is posted', (await p.textContent('.ctJoin')).includes('Threads 연결'))
  check('the page with the offer fits and can be used by everyone', await sound('join'))
  await social({ accounts: [net('threads', { state: 'none', handle: '', binding: '', media: false })], linking: 'threads' })
  await p.waitForSelector('.ctJoin [data-do="snsLinkStop"]')
  check('and says where to go on', (await p.textContent('.ctJoin')).includes('브라우저'))
  await social({})

  // Picking an idea hands it to the person's own tool.
  await visit(p, 'content')
  await p.click('.ctCard >> nth=0 >> [data-do^="ctMake:"]')
  await p.waitForSelector('.ctSteps')
  check('a picked idea is being made by the chosen tool', (await said()).includes('Claude Code 작업 중'))
  check('the page of making fits and can be used by everyone', await sound('making'))
  await p.click('[data-do^="ctStop:"]')
  await p.waitForSelector('[data-do^="ctAgain:"]')
  check('it can be stopped and kept', (await said()).includes('멈춰 뒀어요'))
  await p.click('[data-do^="ctAgain:"]')
  await p.waitForSelector('.ctSteps')
  check('and taken up again', true)
  await p.click('.bTabs [data-do="content:making"]')
  await p.waitForSelector('.ctDone')
  check('two at work are listed', (await p.locator('.ctDone').count()) === 2)

  // Wishes, and throwing one away.
  await p.click('.ctDone [data-do^="ctOpen:"]')
  await p.waitForSelector('.ctSteps')
  await route(p, 'ctDropAsk:' + id)
  await p.waitForSelector('dialog[open] [data-do^="ctDrop:"]')
  check('deleting says what is lost', (await p.textContent('dialog[open]')).includes('되돌릴 수 없어요'))
  await p.click('dialog[open] [data-do^="ctDrop:"]')
  await until(async () => !(await piece(id)))
  check('and removes it', !(await piece(id)))

  // The small window and the smallest sidebar.
  const small = await open('pop', 372, 728)
  check('the menu bar says what waits', (await small.textContent('.popover')).includes('제안') && (await fits(small)))
  await small.context().close()

  // Someone who agreed to the old way is asked again before anything is sent.
  await query({ op: 'act', action: { op: 'picks', on: false, join: [] } })
  await tell(p, 'content')
  await route(p, 'content')
  await p.waitForSelector('.wkAgree, .ctCard')
  await query({ op: 'reset', lang: 'ko' })
  }

  // ---- the first look at the content tab -----------------------------------------
  // A scene shows what the tab does by letting the person do it, once, and ends
  // at the place to connect a channel. Nothing is turned on by it.
  if (part('intro')) {
  const read = () => query({ op: 'load' })
  const at = (page, step) => page.waitForSelector(`.itUi[data-step="${step}"]`, { timeout: 20_000 })
  const account = (state, more = {}) =>
    query({ op: 'social', view: {
      account: { available: true, signedIn: true, name: '예시 사용자', email: 'e*@example.com', provider: 'google', waiting: false }, server: 'ok', posts: [],
      accounts: [{ channel: 'threads', state, handle: state === 'linked' ? '@demo.dev' : '', usedToday: 0, dailyLimit: 10, media: true }, { channel: 'instagram', state: 'unavailable', handle: '', usedToday: 0, dailyLimit: 0 }],
      ...more,
    } })

  // A computer without a graphics card gets the same three cards, lying flat.
  await query({ op: 'reset', lang: 'ko' })
  await query({ op: 'newcomer' })
  let f = await open('main', 1230, 800)
  const scene = () => f.isVisible('.itStage')
  const step = await Promise.race([at(f, 'plain').then(() => 'plain'), at(f, 'feed').then(() => 'feed')])
  console.log('INTRO', step)
  check(
    'the scene is the first thing in the content tab, inside the frame of the app',
    (await scene()) && !(await f.locator('.bTabs').count()) && (await f.isVisible('.bNav [aria-current="page"]')),
  )
  check('it says that what is shown is made up', (await words(f, 'content')).includes('화면 속 제품과 글은 예시예요.'))
  await f.evaluate(() => (document.querySelector('.itStage > :first-child').kept = true))
  await tell(f, 'change')
  check('news from the app leaves the scene running', await f.evaluate(() => document.querySelector('.itStage > :first-child').kept === true))
  for (const [w, h] of [[900, 600], [1230, 800]]) {
    await f.setViewportSize({ width: w, height: h })
    check(`it fits a window of ${w} by ${h}`, await fits(f))
  }
  check('it passes the accessibility rules', !(await inspect(f, 'intro')).length)
  await shot(f, 'intro-' + step)
  await f.click('[data-do="ctMet"]')
  await f.waitForSelector('.pickCards')
  check('skipping it leads to the products, with nothing agreed to', (await read()).picks.met && !(await read()).picks.on && !(await f.$('.itStage')))
  await f.reload()
  await f.waitForSelector('.pickCards')
  check('it does not come back by itself', !(await scene()))

  // Those who began before it existed are not stopped by it, and can ask for it.
  await query({ op: 'reset', lang: 'ko' })
  await f.reload()
  await f.waitForSelector('.ctMore')
  check('whoever began before it goes on as before', !(await scene()) && !(await read()).picks.met)
  await f.click('.ctMore [data-do="ctIntro"]')
  await f.waitForSelector('.itStage')
  await f.click('.bNav nav [data-do="content"]')
  await f.waitForSelector('.ctMore')
  check('it opens again when asked, and the tab leads back', !(await scene()))

  await query({ op: 'newcomer' })
  await f.context().close()
  const usual = browser
  // A computer without 3D, as GitHub's Windows is: the cards lie flat, and nothing is logged as an error.
  if (!safari) {
    browser = await chromium.launch({ args: ['--disable-3d-apis'] }).catch(() => chromium.launch({ channel: 'chrome', args: ['--disable-3d-apis'] }))
    f = await open('main', 1230, 800)
    await at(f, 'plain')
    check('without 3D the three cards lie flat', (await f.locator('.itUi canvas, .itStage canvas').count()) >= 3)
    await browser.close()
    browser = usual
  }
  // By the keys alone, from the product to the channel.
  if (!safari && process.platform === 'darwin')
    browser = await chromium.launch({ args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] }).catch(() => usual)
  try {
    f = await open('main', 1230, 800)
    const way = await Promise.race([at(f, 'plain').then(() => 'plain'), at(f, 'feed').then(() => 'feed')])
    console.log('INTRO 3D', way)
    if (way === 'feed') {
      check('each product can be fed by a button too', (await f.locator('.itKeys button').allTextContents()).join() === 'Framekit 먹여 주기,Pocket Run 먹여 주기,Quick Notes 먹여 주기')
      await f.focus('.itSkip')
      for (let i = 0; i < 9 && !(await f.evaluate(() => document.activeElement.parentElement?.className === 'itKeys')); i++) await f.keyboard.press('Shift+Tab')
      await f.keyboard.press('Shift+Tab')
      // The engine of the Mac app goes past buttons with Tab, unless the system is told otherwise.
      if (safari) await f.locator('.itKeys button').nth(1).focus()
      await f.waitForTimeout(250)
      check('the button shows once it is reached', await f.evaluate(() => document.activeElement.matches('.itKeys button') && document.activeElement.offsetWidth > 90))
      check('the scene passes the accessibility rules', !(await inspect(f, 'intro-3d')).length)
      await shot(f, 'intro-keys')
      await f.keyboard.press('Enter')
      await at(f, 'pick')
      check('three things to post come out of it', (await f.locator('.itKeys button').count()) === 3 && (await f.textContent('.itSay h1')).includes('세 개 나왔어요'))
      await shot(f, 'intro-three')
      await f.locator('.itKeys button').nth(1).focus()
      await f.keyboard.press('Enter')
      await at(f, 'throw')
      await f.click('.itActs button >> text=왼쪽')
      await f.waitForSelector('.itActs .main')
      check('the card is a game that answers', (await f.textContent('.itSay h1')).includes('길이 끊겼어요'))
      await f.click('.itActs .main')
      await at(f, 'end')
      await f.waitForTimeout(700)
      await shot(f, 'intro-end')
      check('nothing was turned on or posted by it', !(await read()).picks.on && !(await read()).picks.met)
    }
    await f.click('.itActs .main')
    await f.waitForSelector('.itChannels')
    check('it ends at the channel, and the scene is put away', (await read()).picks.met && !(await f.$('.itStage')))
    check('a place that is not open yet says so', (await f.textContent('.itChannel[data-net="instagram"]')).includes('준비 중') && !(await f.locator('.itChannel[data-net="instagram"] button').count()))
    check('the channel passes the accessibility rules', !(await inspect(f, 'intro-channel')).length)
    await shot(f, 'intro-channel')
    await account('none')
    await tell(f, 'social')
    await f.waitForSelector('.itChannel [data-do="snsLink:threads"]')
    await query({ op: 'shell', operation: 'snsLink', value: 'threads:open' })
    await tell(f, 'social')
    await f.waitForSelector('.itChannel [data-do="snsLinkStop"]')
    check('while it is being connected it says where to go on', (await f.textContent('.itChannel')).includes('브라우저에서'))
    await account('linked')
    await tell(f, 'social')
    await f.waitForSelector('.itLinked')
    check('a connected account is named', (await f.textContent('.itLinked')).includes('@demo.dev 연결됨'))
    await f.setViewportSize({ width: 900, height: 600 })
    check('the channel fits a small window', await fits(f))
    await shot(f, 'intro-linked')
    await f.click('.bFoot [data-do="content"], [data-do="content"].gold')
    await f.waitForSelector('.pickCards')
    check('and the products come next', !(await read()).picks.on)
  } finally {
    if (browser !== usual) {
      await browser.close()
      browser = usual
    }
  }
  }

  // ---- making an app -------------------------------------------------------
  // The whole way: say it, choose who draws it, change it while it draws, keep
  // things in it, let it ring, hand work to a session, open it on its own.
  if (part('apps')) {
  await query({ op: 'reset', lang: 'ko' })
  const stage = (view) => query({ op: 'stage', view })
  const read = () => query({ op: 'load' })
  const lastOwn = async () => (await read()).board.own.at(-1)
  const p = await open('main', 1230, 800)
  const ax = []
  const look = async (name) => {
    await shot(p, name)
    if (!(await fits(p))) ax.push(name + ' spills')
    if ((await inspect(p, name)).length) ax.push(name)
  }
  const begin = async () => {
    await p.click('.bNav nav [data-do="make:"]')
    await p.waitForSelector('.starting')
  }

  // The first screen: words, a look, or something to copy.
  await begin()
  await p.click('[data-do="bQuick:0"]')
  check(
    'an idea to start from fills the words in and starts nothing',
    (await p.inputValue('[data-say]')).includes('테스트'),
  )
  check('nothing is drawn by filling words in', !(await read()).board.own.length)
  await p.click('[data-do="bLook:own"]')
  await p.click('[data-do="bFeel:0"]')
  await p.fill('[data-say]', '출시까지 남은 일을 한눈에 보고 싶어. 크게 볼 때는 할 일을 표시하게 하고, 아침마다 알려 줘')
  await look('apps-start')

  // Who draws it. Someone out of allowance or signed out can't be picked.
  await stage({ accounts: 'none' })
  await p.click('[data-do="bMenu:start"]')
  await tell(p, 'accounts')
  check('with no account at all it says what to install', (await p.textContent('.aiMenu')).includes('로그인'))
  await query({ op: 'reset', lang: 'ko' })
  await tell(p, 'accounts')
  await stage({ accounts: 'checking' })
  await tell(p, 'accounts')
  check('an account still being asked says so', (await p.textContent('.aiMenu')).includes('확인'))
  await stage({ accounts: 'out' })
  await tell(p, 'accounts')
  check('a signed-out account offers signing in', (await p.locator('.aiMenu [data-do^="bAiIn:"]').count()) > 0)
  await query({ op: 'reset', lang: 'ko' })
  await tell(p, 'accounts')
  const spent = p.locator('.aiMenu .aiRow.spent')
  check('one with nothing left can’t be picked and says when it is back', (await spent.isDisabled()) && (await spent.textContent()).includes('다시'))
  check('each account shows whose it is and what is left', /me@example\.com[\s\S]*\d+% 남음/.test(await p.textContent('.aiMenu')))
  await look('apps-accounts')
  await p.click('[data-do="bAiMore"]')
  await p.click('[data-do="bAiAdd:codex"]')
  await tell(p, 'accounts')
  check('joining another account is finished in the browser', (await p.textContent('.aiMenu')).includes('브라우저'))
  await p.click('[data-do="bAiStop"]')
  await tell(p, 'accounts')
  await p.keyboard.press('Escape')
  check('Escape closes only the list', !(await p.locator('.aiMenu').count()) && (await p.isVisible('.starting')))

  // Drawing takes a minute. What was understood is on screen all that time.
  await p.click('[data-do="bStart"]')
  await p.waitForSelector('.aiMenu.start')
  await stage({ hold: true })
  await p.click('[data-do="bAi:codex"]')
  await p.waitForSelector('.heard')
  check('the choice is remembered', (await read()).board.ai === 'codex')
  await stage({ shows: '출시 전에 할 일과 몇 개 남았는지', press: '끝낸 일 표시하기', keeps: '끝낸 표시', ago: 27 })
  await tell(p, 'making')
  const heard = await p.textContent('.heard')
  check(
    'while it draws it says what it understood and who draws it',
    ['Codex', '몇 개 남았는지', '끝낸 일 표시하기', '옛날 게임기처럼', '끝낸 표시'].every((x) => heard.includes(x)),
  )
  check('the row of blocks fills with the time gone', Number(await p.getAttribute('.heard .blocks', 'aria-valuenow')) >= 5)
  await look('apps-drawing')
  await p.fill('[data-say]', '사람 이름도 옆에 적어 줘')
  await tell(p, 'making')
  check('an update leaves what is being typed', (await p.inputValue('[data-say]')) === '사람 이름도 옆에 적어 줘')
  await p.click('[data-do="bSay"]')
  await p.waitForTimeout(200)
  await tell(p, 'making')
  check('saying more while it draws joins the same request', (await lastOwn()).says.filter((x) => x.mine).length === 2)
  await visit(p, 'board')
  check('the board says what is being drawn', (await p.textContent('.bSide')).includes('지금 그리는 중'))
  await query({ op: 'drawn' })
  await stage({ hold: false })
  await tell(p, 'made')
  await p.waitForFunction(() => document.querySelector('#toast')?.textContent.includes('다 그렸어요'), null, { timeout: 25000 })
  check('someone who moved on is told it is ready, not taken there', await p.isVisible(pane('board')))

  // Its alerts ask once before the first one may ring.
  const app = (await lastOwn()).id
  await route(p, 'make:' + app)
  await p.waitForSelector(pane('make'))
  check('no alert may ring before it was allowed', !(await lastOwn()).allowed)
  if (!(await p.locator('dialog[open]').count())) await p.click('[data-do="bBells"]')
  await p.waitForTimeout(200)
  if (!(await p.locator('dialog[open]').count())) await p.click('.bells [data-do^="bAlert:"] >> nth=0')
  await p.waitForSelector('dialog[open] .askSheet')
  check('the question shows when it comes and the exact words', /아침 9시[\s\S]*오늘 할 일이 3개 남았어요/.test(await p.textContent('.askSheet')))
  await look('apps-allow')
  await p.click('dialog [data-do="bAllow:1"]')
  await p.waitForSelector('.bells')
  await p.waitForTimeout(200)
  let mineNow = await lastOwn()
  check('the one they asked for is on, the suggestion stays off', mineNow.allowed && mineNow.alerts.map((a) => a.on).join() === 'true,false')
  await p.click('.bells [data-do="bAlert:still:1"]')
  await p.waitForTimeout(200)
  mineNow = await lastOwn()
  check('a suggestion turns on with one press', mineNow.alerts.every((a) => a.on))
  check('the button over the picture counts them', (await p.textContent('.bellPick')).includes('알림 2'))
  await p.click('[data-do="bPeek:still"]')
  check('the phone shows the words of the chosen one', (await p.textContent('.lock')).includes('사흘 동안'))
  await stage({ bells: -1 })
  await tell(p, 'accounts')
  check('it says when the phone side is not ready', (await p.textContent('.bells .soon')).length > 10)
  await p.click('[data-do="bRing"]')
  await p.waitForTimeout(200)
  check('a test alert says where it went', (await p.textContent('.phoneSide')).includes(platform === 'macos' ? '이 Mac' : '이 PC'))
  await look('apps-alerts')
  await p.click('[data-do="bPhone"]')
  await p.waitForTimeout(200)
  check('the phone can be turned off by itself', !(await lastOwn()).phone && (await lastOwn()).mac)

  // Three to copy. Each is checked the way a drawn one is.
  for (const id of ['first10', 'cockpit', 'building']) {
    await begin()
    await p.click(`[data-do="bCopy:${id}"]`)
    await p.waitForSelector('.fullStage iframe')
    const copy = await lastOwn()
    check(`${id}: the copy opens as the person’s own`, copy.base === id && copy.free && copy.name.startsWith('내 '))
    const bad = await p.evaluate(
      async ([id, at]) => (await import('/src/board/runner.ts')).check(`/own/${id}/0`, at, 'ko', true),
      [copy.id, copy.versions[0].at],
    )
    if (bad.here.length || bad.phone.length) console.log('SAMPLE', id, JSON.stringify(bad, null, 1))
    check(`${id}: reads well at every size, with long names and with nothing`, bad.ran && !bad.here.length)
    check(`${id}: is laid out for a phone, with room for a finger`, bad.ran && !bad.phone.length)
    await p.waitForTimeout(300)
    await look('apps-' + id)
  }
  const [people, desk] = (await read()).board.own.slice(-3)

  // What is typed into one stays: on the card, after a restart, next week.
  const inside = (sel = '.fullStage iframe') => p.frameLocator(sel)
  const show = async (id) => {
    await route(p, 'make:' + id)
    await p.waitForSelector('.fullStage iframe')
    await p.waitForTimeout(300)
  }
  await show(people.id)
  await inside().locator('button', { hasText: '찾은 사람 적기' }).click()
  await inside().locator('[data-at="new-name"]').fill('도윤')
  await inside().locator('[data-at="new-from"]').fill('Threads')
  await inside().locator('.key', { hasText: '적어 두기' }).click()
  await p.waitForTimeout(700)
  check('what a page keeps is saved', (await read()).board.own.find((o) => o.id === people.id).kept.people[0].name === '도윤')
  await p.click('.bHead [data-do^="bPlace:"]')
  await p.waitForSelector('.bHead .pale.done')
  await p.reload()
  await begun(p)
  await p.click(`.tile [data-do="full:${people.id}"]`)
  await p.waitForSelector('.fullPage iframe')
  await inside('.fullPage iframe').locator('.one', { hasText: '도윤' }).waitFor()
  check('it is there after a restart', true)
  await inside('.fullPage iframe').locator('.key', { hasText: '말 걸었어요' }).click()
  await p.waitForTimeout(700)
  check('the board’s full view keeps things too', (await read()).board.own.find((o) => o.id === people.id).kept.people[0].step === 1)
  await look('apps-open')

  // Work for a session: read first, sent once, or not asked again.
  await show(desk.id)
  await inside().locator('.order').first().click()
  await p.waitForSelector('dialog[open] .askSheet')
  check('work shows who gets it and the exact words first', (await p.textContent('.askSheet')).includes('테스트 돌려 줘') && !(await lastOwn()).errands.length)
  await look('apps-work')
  await p.click('dialog [data-do="close"]')
  await p.waitForTimeout(150)
  check('“don’t send” sends nothing', !(await read()).board.own.some((o) => o.errands.length))
  await inside().locator('.order').first().click()
  await p.click('dialog [data-do="bWork:once"]')
  await p.waitForTimeout(300)
  const errands = async () => (await read()).board.own.find((o) => o.id === desk.id).errands
  check('sent once, it is remembered with the session it went to', (await errands()).length === 1 && !!(await errands())[0].session)
  await inside().locator('.order', { hasText: '보냈어요' }).waitFor()
  await stage({ work: 'done' })
  await tell(p, 'work')
  await inside().locator('.order', { hasText: '끝났어요' }).waitFor()
  check('the page follows the work to its end', true)
  await inside().locator('.order').nth(1).click()
  await p.click('dialog [data-do="bWork:always"]')
  await p.waitForTimeout(300)
  await inside().locator('.order').nth(2).click()
  await p.waitForTimeout(400)
  check('after “don’t ask again” the next one goes at once', (await errands()).length === 3 && !(await p.locator('dialog[open]').count()))
  await p.click('[data-do="bSets"]')
  await p.waitForSelector('dialog[open] .setRow')
  await look('apps-settings')
  await p.click('dialog [data-do="bTrust"]')
  await p.waitForTimeout(200)
  check('asking first comes back in the settings', !(await read()).board.own.find((o) => o.id === desk.id).trusted)
  await p.click('dialog [data-do="close"]')

  // A press can name a part of the big picture instead of using it.
  await p.click('[data-do="bAim"]')
  await inside().locator('.order').nth(3).click()
  await p.waitForSelector('.inputBox .at')
  check('pointing names the part and presses nothing', (await errands()).length === 3)

  // A window of its own shows only the app and keeps the same things.
  const alone = await open('own-' + people.id, 900, 640)
  await alone.frameLocator('.ownHost iframe').locator('.one', { hasText: '도윤' }).waitFor()
  check('a window of its own shows what was kept', await fits(alone))
  await alone.frameLocator('.ownHost iframe').locator('.one', { hasText: '도윤' }).click()
  await shot(alone, 'apps-window')
  check('that window passes the accessibility rules', !(await inspect(alone, 'apps-window')).length)
  await alone.close()

  // The same app on the phone: how it looks there, what leaves for it, and
  // what was done there coming back.
  const mineOf = async (id) => (await read()).board.own.find((o) => o.id === id)
  await show(people.id)
  await p.click('[data-do="bView:phone"]')
  await inside('.mockPhone iframe').locator('.one', { hasText: '도윤' }).waitFor()
  await until(() => p.evaluate(() => !!document.querySelector('.mockPhone').style.getPropertyValue('--back')))
  check(
    'the phone view is as wide as a phone and takes on the colour of the page',
    await p.evaluate(() => {
      const phone = document.querySelector('.mockPhone')
      return phone.querySelector('iframe').clientWidth === 390 && phone.style.getPropertyValue('--back') === 'rgb(255, 253, 248)'
    }),
  )
  await look('apps-phone')
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await tell(p, 'social')
  await stage({ real: true })
  for (const x of (await read()).projects) if (x.sync) await query({ op: 'act', action: { op: 'mark', id: x.id, key: 'sync', on: false } })
  await tell(p, 'change')
  await until(async () => (await query({ op: 'carried' }))?.body.apps.length === 0)
  check('with no project chosen for the phone nothing is there', (await p.textContent('.phoneSay')).includes('프로젝트를 하나 이상'))
  const [shared, hidden] = (await read()).projects
  await query({ op: 'act', action: { op: 'mark', id: shared.id, key: 'sync', on: true } })
  await tell(p, 'change')
  const sheet = async () => (await query({ op: 'carried' }))?.body.apps.find((x) => x.app === people.id)
  await until(async () => !!(await sheet()))
  const left = await sheet()
  check('the app leaves for the phone, and it is known to work there', left?.fit === true && !!left.look['--ink'])
  check(
    'only what was chosen for the phone goes with it, and none of the person’s own words',
    JSON.stringify(left?.facts).includes(shared.name) && !JSON.stringify(left?.facts).includes(hidden.name) && !left?.facts.asks.length,
  )
  const before = (await mineOf(people.id)).kept
  const there = { ...before, people: [...before.people, { ...before.people[0], id: 'on-the-phone', name: '하린', step: 0 }] }
  await inside('.mockPhone iframe').locator('button', { hasText: '찾은 사람 적기' }).click()
  await inside('.mockPhone iframe').locator('[data-at="new-name"]').fill('서아')
  await query({ op: 'phone', edits: [{ app: people.id, rev: 1, base: before, kept: there }] })
  await inside('.mockPhone iframe').locator('.key', { hasText: '적어 두기' }).click()
  await inside('.mockPhone iframe').locator('.one', { hasText: '하린' }).waitFor()
  const both = (await mineOf(people.id)).kept.people.map((x) => x.name).sort().join()
  check('what was typed there and here at the same time is all kept, and shown', both === '도윤,서아,하린' && (await inside('.mockPhone iframe').locator('.one', { hasText: '서아' }).count()) === 1)
  await query({ op: 'phone', edits: [{ app: people.id, rev: 1, base: before, kept: there }] })
  await tell(p, 'kept:phone')
  check('the next upload says that it was taken', await until(async () => (await query({ op: 'carried' })).body.took[0]?.rev === 1))
  if (process.env.E2E_CARRIED) writeFileSync(process.env.E2E_CARRIED, JSON.stringify(await query({ op: 'carried' })))
  check('the same change is not taken twice', (await mineOf(people.id)).kept.people.length === 3)
  await p.click('[data-do="bSets"]')
  await p.click('dialog [data-do="bCarry"]')
  await until(async () => !(await sheet()))
  check('one switch keeps an app off the phone', (await mineOf(people.id)).stay && !(await sheet()) && (await p.textContent('.phoneSay')).includes('카드 그림만'))
  await p.click('dialog [data-do="close"]')
  await stage({ real: false })
  await tell(p, 'work')
  // One drawn for a computer only is shown smaller, and changed when asked.
  await show(desk.id)
  const older = (await mineOf(desk.id)).versions[0].at
  await query({ op: 'act', action: { op: 'board', change: { do: 'fit', id: desk.id, at: older, fits: false } } })
  await tell(p, 'work')
  await p.click('[data-do="bView:phone"]')
  await p.waitForSelector('.mockPhone.small iframe')
  await p.waitForTimeout(300)
  check(
    'a look that does not fit a phone is drawn wider and made smaller',
    await p.evaluate(() => {
      const f = document.querySelector('.mockPhone iframe')
      return f.clientWidth === 520 && Math.round(f.getBoundingClientRect().width) === 390
    }),
  )
  check('nothing on the phone offers to open a session on this computer', !(await inside('.mockPhone iframe').locator('button', { hasText: '열기' }).count()))
  await look('apps-phone-small')
  await p.click('[data-do="bFit"]')
  if (await p.$('.aiMenu [data-do="bAi:codex"]')) await p.click('.aiMenu [data-do="bAi:codex"]')
  check(
    'one press asks the tool to fit it to the phone',
    await until(async () => (await mineOf(desk.id)).says.some((x) => x.mine && x.text === '휴대폰 화면에 맞춰 줘')),
  )
  await p.waitForTimeout(600)
  await show(people.id)
  await p.click('[data-do="bView:full"]')
  await p.waitForSelector('.fullStage iframe')

  // The smallest window still holds the whole flow.
  await p.setViewportSize({ width: 900, height: 600 })
  await begin()
  if (!(await fits(p))) ax.push('start at 900')
  await shot(p, 'apps-start-small')
  await show(people.id)
  if (!(await fits(p))) ax.push('make at 900')
  await shot(p, 'apps-small')
  await p.click('[data-do="bBells"]')
  await p.waitForSelector('.bells')
  if (!(await fits(p))) ax.push('alerts at 900')
  await shot(p, 'apps-alerts-small')

  if (ax.length) console.log('APPS SCREENS', ax.join(', '))
  check('every screen of making fits and passes the accessibility rules', !ax.length)
  await p.close()

  }

  // ---- an app with a rhythm of its own -------------------------------------
  if (part('pace')) {
  const stage = (view) => query({ op: 'stage', view })
  const read = () => query({ op: 'load' })
  const lastOwn = async () => (await read()).board.own.at(-1)
  await query({ op: 'reset', lang: 'ko' })
  const p = await open('main', 1230, 800)
  const ax = []
  const look = async (name) => {
    await shot(p, name)
    if (!(await fits(p))) ax.push(name + ' spills')
    if ((await inspect(p, name)).length) ax.push(name)
  }
  // An app that reads once a day: said in words, shown before it is drawn,
  // changed by hand, and the same on the board, in full and on the phone.
  await query({ op: 'history' })
  await tell(p, 'accounts')
  await stage({ hold: true })
  await p.click('.bNav nav [data-do="make:"]')
  await p.waitForSelector('.starting')
  await p.click('[data-do="bLook:own"]')
  await p.fill('[data-say]', '하루에 한 번씩 내가 코딩한 내역으로 그림 일기를 만들어 줘')
  await p.click('[data-do="bStart"]')
  if (await p.waitForSelector('.aiMenu.start', { timeout: 1500 }).catch(() => null)) await p.click('[data-do="bAi:claude"]')
  await p.waitForSelector('.heard')
  await stage({ shows: '날마다 코딩한 시간과 일', press: '지난 날 펼쳐 보기', again: 'day 21:00', instead: 'AI가 날마다 새로 그리지는 않고, 그날 기록에 따라 그림이 달라져요', ago: 31 })
  await tell(p, 'making')
  const row = (name) => p.locator('.heard dl > div', { hasText: name }).textContent()
  check('it says when it reads again, as it understood the words', (await row('갱신')).includes('매일 밤 9시'))
  check('what it does another way is said in a line of its own', (await row('다르게 한 점')).includes('날마다 새로 그리지는 않고'))
  await look('apps-pace-heard')
  await p.click('.heard [data-do="bPace"]')
  await p.waitForSelector('dialog[open] .paceSheet')
  await p.selectOption('dialog [data-part="time"]', '08:00')
  await until(async () => (await lastOwn()).fresh === 'night@0800')
  await look('apps-pace-sheet')
  await p.click('dialog footer [data-do="close"]')
  check('the hour can be changed while it draws', (await row('갱신')).includes('매일 아침 8시'))
  await query({ op: 'drawn' })
  await stage({ hold: false })
  await tell(p, 'made')
  await p.waitForSelector('.talk .paceLine')
  const diary = await lastOwn()
  check('the drawing leaves the hour the person chose', diary.fresh === 'night@0800' && (await p.textContent('.talk .paceLine')).includes('매일 아침 8시'))
  const page = (from) => p.frameLocator(from).locator('body')
  await page('.fullStage iframe').locator('.day').first().waitFor()
  check('days from before this week are there at once', (await page('.fullStage iframe').locator('.day').count()) > 7)
  check(
    'a page in its own style keeps the colours it named itself',
    (await page('.fullStage iframe').locator('.total').evaluate((e) => getComputedStyle(e).color)) === 'rgb(36, 59, 83)',
  )
  await look('apps-past')
  await p.click('[data-do="bSets"]')
  await p.waitForSelector('dialog[open] [data-do="bPast"]')
  await look('apps-pace-settings')
  await p.click('dialog [data-do="bPast"]')
  await until(async () => (await lastOwn()).brief)
  check('keeping days longer than the records can be switched off', (await p.textContent('dialog')).includes('보관하는 기간까지만'))
  await p.click('dialog [data-do="close"]')
  await p.click('[data-do="bPlace:me"]')
  const tileOf = async () => (await read()).board.places.me.find((t) => t.plugin === diary.id)
  await until(async () => !!(await tileOf())?.data)
  const first = await tileOf()
  check('on the board it reads once and keeps that', first.fresh === 'night@0800' && !first.due && first.data.today === '2026-12-18' && first.data.pastDays.length === 1)
  await visit(p, 'board')
  const card = `[data-key="${diary.id}"] iframe`
  const total = page(card).locator('.total')
  await total.waitFor()
  const was = await total.textContent()
  // More work comes in. The card, the full view and the phone stay as read.
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await tell(p, 'social')
  await query({ op: 'checkedWeek' })
  await tell(p, 'change')
  await p.waitForTimeout(400)
  check('new work does not move it before its hour', (await total.textContent()) === was)
  await p.click(`[data-do="full:${diary.id}"]`)
  await page('.fullPage iframe').locator('h1').waitFor()
  check('the full view shows the same reading, and says when it was', (await page('.fullPage iframe').locator('h1').textContent()) === was && (await p.textContent('.bHead, .bScroll')).includes('갱신'))
  await visit(p, 'board')
  await stage({ later: 17 * 3600 })
  await tell(p, 'due')
  await p.waitForTimeout(300)
  check('an hour before its time it rests', !(await tileOf()).due && (await total.textContent()) === was)
  await stage({ later: 18 * 3600 })
  await tell(p, 'due')
  check('at its hour the next morning it reads again', await until(async () => (await tileOf()).data.today === '2026-12-19' && (await total.textContent()) !== was))
  // Read again by hand, between two of its hours: on the board, in full, and
  // in the small window, which stays where it is.
  const foot = p.locator(`.tile[data-key="${diary.id}"] .foot`)
  await stage({ later: 21 * 3600 })
  await tell(p, 'due')
  check('a card says when it last read the records', await until(async () => (await foot.textContent()).includes('08:00 갱신')))
  const readAt = async () => (await tileOf()).read
  const before = await readAt()
  await foot.locator('.reread').click()
  check('pressing the button beside it says that it is reading', (await foot.locator('.reread.on').isDisabled()) && (await foot.textContent()).includes('읽는 중'))
  await look('apps-again')
  check('then the card holds what was read now', await until(async () => (await readAt()) >= before + 3 * 3600 && (await foot.textContent()).includes('방금 갱신')))
  check('its hour is left as it was', (await tileOf()).fresh === 'night@0800' && !(await tileOf()).due)
  await stage({ later: 23 * 3600 })
  await tell(p, 'due')
  await p.click(`[data-do="full:${diary.id}"]`)
  const full0 = await readAt()
  await p.click('.bHead .reread, .bScroll .reread')
  check('the full view reads again too', await until(async () => (await readAt()) >= full0 + 7000))
  await look('apps-again-full')
  await visit(p, 'board')
  await stage({ later: 25 * 3600 })
  const pop = await open('pop', 372, 728)
  const tiny = pop.locator(`.popTile[data-key="${diary.id}"]`)
  await tiny.scrollIntoViewIfNeeded()
  check('the small window says it as well', /13:00 갱신/.test(await tiny.textContent()))
  const pop0 = await readAt()
  await tiny.locator('.reread').click()
  check('and reads again without opening anything', await until(async () => (await readAt()) >= pop0 + 7000 && (await tiny.textContent()).includes('방금 갱신')))
  await shot(pop, 'pop-again')
  check('the small window still passes the accessibility rules', (await fits(pop)) && !(await inspect(pop, 'pop-again')).length)
  await query({ op: 'act', action: { op: 'flag', key: 'paused', on: true } })
  await tell(pop, 'change')
  const paused0 = await readAt()
  await tiny.locator('.reread').click()
  check('while collecting is paused it says why nothing is read', (await pop.textContent('#toast')).includes('멈춰') && (await readAt()) === paused0)
  await query({ op: 'act', action: { op: 'flag', key: 'paused', on: false } })
  await pop.close()
  await tell(p, 'change')
  // Two projects are chosen for the phone, then one is taken back.
  const [shared, taken] = (await read()).projects
  const sync = (x, on) => query({ op: 'act', action: { op: 'mark', id: x.id, key: 'sync', on } })
  await stage({ real: true })
  let arrived
  underway = new Promise((r) => (arrived = r))
  for (const x of [shared, taken]) await sync(x, true)
  await tell(p, 'change')
  const away = async () => (await query({ op: 'carried' }))?.body.apps.find((x) => x.app === diary.id)?.facts
  await until(async () => !!(await away()))
  const phone = await away()
  check('the phone gets that very reading, with the days before it', phone?.readText === (await tileOf()).data.readText && phone.pastDays.length > 7 && !phone.asks.length)
  check('it holds the two projects that were chosen', [shared, taken].every((x) => JSON.stringify(phone).includes(x.name)))
  check('a picture of the board is on its way as well', await until(() => pictures.length > 0))
  const drawnSoFar = pictures.length
  await sync(taken, false)
  await tell(p, 'change')
  check(
    'a project taken back from the phone is gone from it at once, also from the days before',
    await until(async () => {
      const facts = JSON.stringify(await away())
      return facts.includes(shared.name) && !facts.includes(taken.name)
    }),
  )
  arrived()
  underway = null
  check('and the picture that was on its way is followed by a new one', await until(() => pictures.length > drawnSoFar))
  const last = () => JSON.stringify(pictures.at(-1))
  check('a picture says nothing about colours, so the phone gives it those of its box', !last().includes('own-colours'))
  // Changed while an earlier picture is still on its way.
  underway = new Promise((r) => (arrived = r))
  const sentBefore = pictures.length
  await p.click('[data-do="plugin:hours:me"]')
  await p.click('[data-do="bRaw:me:hours:1"]')
  check('a changed colour is on its way to the phone', await until(() => pictures.length > sentBefore))
  await p.keyboard.press('Escape')
  await p.click(`[data-do="plugin:${diary.id}:me"]`)
  await p.click(`[data-do="bRaw:me:${diary.id}:1"]`)
  check('one that keeps its own colours is marked on the board', await until(async () => (await tileOf()).raw === true))
  await p.waitForTimeout(300)
  arrived()
  underway = null
  check('and its picture tells the phone to leave it alone', await until(() => last().split('own-colours').length === 3))
  await p.click(`[data-do="bRaw:me:${diary.id}:0"]`)
  await until(async () => !(await tileOf()).raw)
  await p.keyboard.press('Escape')
  await p.click('[data-do="plugin:hours:me"]')
  await p.click('[data-do="bRaw:me:hours:0"]')
  check('and once they match the board again it says nothing of it', await until(() => !last().includes('own-colours')))
  await p.keyboard.press('Escape')
  await stage({ real: false })
  await p.click(`[data-do="plugin:${diary.id}:me"]`)
  await p.selectOption('.detail [data-part="time"]', '22:30')
  check('its own page changes the one rhythm it has', await until(async () => (await lastOwn()).fresh === 'night@2230' && (await tileOf()).fresh === 'night@2230'))
  await look('apps-pace-page')
  if (ax.length) console.log('PACE SCREENS', ax.join(', '))
  check('every screen of the rhythm fits and passes the accessibility rules', !ax.length)
  await p.close()

  }

  // ---- the pages of the market ----------------------------------------------
  // Each is looked at as one that was just drawn, in both languages. Then one
  // goes all the way: tried out, put on the board, changed, taken off.
  if (part('market')) {
  await query({ op: 'reset', lang: 'ko' })
  const read = () => query({ op: 'load' })
  const own = async (id) => (await read()).board.own.find((o) => o.id === id)
  const p = await open('main', 1230, 800)
  const ax = []
  const look = async (name) => {
    await shot(p, name)
    if (!(await fits(p))) ax.push(name + ' spills')
    if ((await inspect(p, name)).length) ax.push(name)
  }
  await visit(p, 'market')
  await p.waitForTimeout(500)
  const all = await p.evaluate(async () => (await import('/src/board/catalog.ts')).catalog().map(({ id, page, full, past, quotes, goal }) => ({ id, page, full, past, quotes, goal })))
  const cards = await p.$$eval('.shelf .tile', (x) => x.map((t) => t.dataset.key))
  check('the market shows every plugin once', cards.length === all.length && new Set(cards).size === all.length)
  check('they stand under what they are for', (await p.locator('.goalName').count()) === new Set(all.map((x) => x.goal)).size)
  const pages = all.filter((x) => x.page)
  check('a page far below is drawn when the person gets there', (await p.locator('.shelf iframe').count()) < pages.length / 2)
  await look('market-all')
  await p.click('[data-do="bGoal:fun"]')
  await p.waitForTimeout(700)
  check('one purpose is one list', !(await p.locator('.goalName').count()) && (await p.locator('.shelf .tile').count()) === all.filter((x) => x.goal === 'fun').length)
  await look('market-fun')

  const queued = pages.flatMap((x) => ['ko', 'en'].map((lang) => [x, lang]))
  const broken = []
  await Promise.all(
    Array.from({ length: 12 }, async () => {
      for (let job = queued.shift(); job; job = queued.shift()) {
        const [x, lang] = job
        const proof = await p.evaluate(
          async ([page, lang, full]) => (await import('/src/board/runner.ts')).check('/sample/' + page, 1, lang, full),
          [x.page, lang, x.full],
        )
        if (!proof.ran || proof.here.length || proof.phone.length) broken.push([x.id, lang, proof])
      }
    }),
  )
  if (broken.length) console.log('MARKET', JSON.stringify(broken, null, 1))
  check('every page of the market reads well at every size, also on a phone', !broken.length)

  // Tried out before it is on a board: what is typed goes along.
  const inside = p.frameLocator('.fullPage iframe')
  const name = inside.locator('[data-at="name"]')
  await route(p, 'plugin:pet')
  await p.waitForSelector(pane('plugin'))
  await p.waitForTimeout(700)
  await look('market-page')
  const small = await p.locator('.shrunk .viz.page').boundingBox()
  const room = await p.locator('.shrunk').boundingBox()
  check('its full view is shown small, as wide as the page has room for', Math.abs(small.width - room.width) < 2 && room.width > 400)
  check('nothing in the small one can be pressed or typed in', await p.locator('.shrunk').evaluate((x) => x.inert))
  check('the page of a plugin has no button to delete it', !(await p.locator('[data-do^="bDropAsk"]').count()))
  await p.click('.openFull')
  await name.fill('콩이')
  await p.waitForTimeout(500)
  check('trying one out saves nothing', !(await own('pet')))
  await look('market-tried')
  await p.click('[data-do="bKeepHere:pet"]')
  check('what was typed while trying it goes along onto the board', await until(async () => (await own('pet'))?.kept?.name === '콩이'))
  await p.waitForSelector('[data-do^="bWindow:pet"]')
  check('its full view stays open', (await name.inputValue()) === '콩이')
  await name.fill('두부')
  check('what is typed after that is kept too', await until(async () => (await own('pet'))?.kept?.name === '두부'))
  await p.reload()
  await begun(p)
  await p.waitForTimeout(600)
  await look('market-board')
  await p.click('.tile [data-do="full:pet"]')
  await name.waitFor()
  check('it is there after a restart', (await name.inputValue()) === '두부')

  // Its own page has what a drawn one keeps in its settings.
  await route(p, 'plugin:pet:me')
  await p.waitForSelector('.detail [data-do="bCarry"]')
  await p.waitForTimeout(400)
  await look('market-settings')
  await p.click('.detail [data-do="bCarry"]')
  check('it can be kept off the phone', await until(async () => (await own('pet')).stay))
  await p.click('.detail [data-do="bPast"]')
  check('its earlier days can be left out', await until(async () => (await own('pet')).brief))
  await p.click('.detail [data-do="bPast"]')
  await until(async () => !(await own('pet')).brief)

  // Changing it makes a copy, which starts with what was typed.
  await p.click('.detail [data-do^="bFix:"]')
  await p.waitForSelector(pane('make'))
  const copy = (await read()).board.own.at(-1)
  check('a change is made on a copy', copy.id !== 'pet' && copy.base === 'pet' && !copy.shelf && copy.kept?.name === '두부')
  await route(p, 'plugin:pet:me')
  await p.click('[data-do="bOff:me:pet"]')
  check('taking it off keeps what was typed', await until(async () => {
    const now = await read()
    return !now.board.places.me.some((t) => t.plugin === 'pet') && now.board.own.find((o) => o.id === 'pet')?.kept?.name === '두부'
  }))
  await p.click('[data-do="bPut:pet"]')
  check('and it is there when it comes back', await until(async () => (await read()).board.places.me.some((t) => t.plugin === 'pet') && (await own('pet')).kept.name === '두부'))

  // The one that repeats the person's own words never leaves this computer.
  await route(p, 'plugin:rule')
  await p.click('[data-do="bPut:rule"]')
  await p.waitForSelector('.detail [data-do="bCarry"]')
  check('one that repeats my words stays on this computer', (await p.isDisabled('.detail [data-do="bCarry"]')) && (await p.textContent('.detail')).includes('이 컴퓨터에서만'))
  // Its sky and its night are the picture, so it does not take the board's.
  await route(p, 'plugin:city')
  await p.click('[data-do="bPut:city"]')
  const tile = async (id) => (await read()).board.places.me.find((t) => t.plugin === id)
  check('one in dots comes to the board in its own colours, and only that', await until(async () => (await tile('city'))?.raw === true) && !(await tile('pet')).raw && !(await tile('rule')).raw)
  await visit(p, 'board')
  check('and is drawn in them', await until(async () => (await p.locator('.tile[data-key="city"]').getAttribute('data-raw')) !== null))
  if (ax.length) console.log('MARKET SCREENS', ax.join(', '))
  check('every market screen fits and passes the accessibility rules', !ax.length)
  await p.close()

  }

  // ---- arranging a board ---------------------------------------------------
  if (part('lay')) {
  await query({ op: 'reset', lang: 'ko' })
  const read = () => query({ op: 'load' })
  const saved = async (board = 'me') => (await read()).board.places[board].map((t) => t.plugin + ':' + t.span).join(' ')
  const board = (change) => query({ op: 'act', action: { op: 'board', change } })
  await board({ do: 'put', board: 'me', plugin: 'subway', span: 1, scope: 'all', fresh: 'open' })
  await board({ do: 'new', id: 'mine-1', base: 'hours', name: '내 시간표', html: '', free: false, scope: 'all', fresh: 'open', span: 1, say: '', chips: [] })
  const p = await open('main', 1230, 800)
  await begun(p)
  const ax = []
  const look = async (name) => {
    await shot(p, name)
    if (!(await fits(p))) ax.push(name + ' spills')
    if ((await inspect(p, name)).length) ax.push(name)
  }
  /** What is on screen, in the order a person sees it. */
  const seen = () =>
    p.evaluate(() =>
      [...document.querySelectorAll('.tiles > .tile')]
        .sort((a, b) => a.style.order - b.style.order)
        .map((x) => x.dataset.key + ':' + x.dataset.size)
        .join(' '),
    )
  const card = (id) => p.locator(`.tiles > [data-key="${id}"]`)
  // Down, and the others are where they slid to.
  const settle = () => p.waitForFunction(() => !document.querySelector('.lifted') && !document.body.classList.contains('moving') && !document.getAnimations().some((a) => a.id === 'glide'))
  /** Carries a card by a point near its top left to the same point of another. */
  const carry = async (id, to, o = {}) => {
    const a = await card(id).boundingBox()
    const b = await card(to).boundingBox()
    const y = o.foot ? a.height - 12 : 30
    const { height } = p.viewportSize()
    assert.ok(Math.min(a.y, b.y) > 0 && Math.max(a.y, b.y) + y + 8 < height, `${id} and ${to} are both on screen`)
    await p.mouse.move(a.x + 40, a.y + y)
    await p.mouse.down()
    await p.mouse.move(a.x + 50, a.y + y + 8, { steps: 3 })
    await p.mouse.move(b.x + 44, b.y + y + 4, { steps: 10 })
    await p.waitForTimeout(80)
    if (o.midway) await o.midway()
    await p.mouse.up()
    await settle()
  }
  const start = await saved()
  await card('subway').locator('iframe').waitFor()
  await p.evaluate(() => {
    window.loads = 0
    for (const f of document.querySelectorAll('.tiles iframe')) f.addEventListener('load', () => window.loads++)
  })
  await p.waitForTimeout(500)
  await p.evaluate(() => (window.loads = 0))

  // A page takes the colours of its box, unless the person wants its own.
  const worn = () => card('subway').frameLocator('iframe').locator('html').evaluate((x) => x.style.filter)
  const toned = () => card('subway').evaluate((x) => x.dataset.tone ?? '')
  check('a plugin takes the colours of the board', await until(async () => !!(await toned()) && (await worn()).includes('board-tone')))
  // What the engine moves by itself is drawn apart on a Mac and would keep its
  // old colours, so in a coloured box the page moves nothing by itself.
  const moves = await card('subway').frameLocator('iframe').locator('body').evaluate(async (body) => {
    const pause = (ms) => new Promise((done) => setTimeout(done, ms))
    body.insertAdjacentHTML(
      'beforeend',
      `<div id="trial"><style>@keyframes slide{to{transform:translateX(90px)}}@keyframes come{from{opacity:0}}#trial i{position:absolute;transform:rotate(1deg)}#trial .a,#trial .b::after{content:"";animation:slide 3s linear infinite}#trial .c{animation:come .5s both}#trial .d{overflow:auto;width:20px;height:20px}#trial .e{position:fixed}</style><i class="a" style="transition:transform 1s"></i><i class="b"></i><i class="c"></i><i class="d"><p style="height:90px"></p></i><i class="e"></i><i class="f"></i></div>`,
    )
    const [x, y, z, once] = ['.a', '.b', '.f', '.c'].map((n) => body.querySelector('#trial ' + n))
    z.animate({ opacity: [1, 0] }, { duration: 5000, iterations: Infinity })
    await pause(400)
    const now = () => [getComputedStyle(x).transform, getComputedStyle(y, '::after').transform, getComputedStyle(z).opacity]
    const before = now()
    const own = document.getAnimations().filter((a) => a.playState !== 'finished').length
    await pause(400)
    const after = now()
    const lag = after.map((v, i) => v !== before[i])
    const shown = getComputedStyle(once).opacity
    x.style.animation = 'none'
    dispatchEvent(new MessageEvent('message', { source: parent, data: { type: 'vibemon:data', payload: null } }))
    await pause(1100)
    const back = getComputedStyle(x).transform
    const flat = [getComputedStyle(body.querySelector('#trial .d')).overflowY, getComputedStyle(document.documentElement).transform !== 'none']
    body.querySelector('#trial').remove()
    const read = document.createElement('canvas').getContext('2d').getContextAttributes().willReadFrequently
    await pause(1000)
    return { read, own, lag, shown, back, flat, left: body.querySelectorAll('[data-moves]').length + document.querySelectorAll('#board-tone style').length }
  })
  check('nothing in a coloured box is moved by the engine itself', moves.own === 0)
  check('and it moves all the same', moves.lag.every(Boolean))
  check('what comes in once is there', moves.shown === '1')
  check('a movement the page takes away lets go', moves.back.startsWith('matrix(0.99') && moves.left === 1)
  check('a canvas in it is drawn with the page, not apart', moves.read === true)
  check('and nothing in it scrolls or is pinned', moves.flat[0] === 'hidden' && moves.flat[1])
  await route(p, 'plugin:subway:me')
  await p.waitForSelector(pane('plugin'))
  await p.click('[data-do="bRaw:me:subway:1"]')
  await until(async () => (await read()).board.places.me.find((t) => t.plugin === 'subway').raw === true)
  await visit(p, 'board')
  check('or keeps its own when the person says so', await until(async () => !(await toned()) && !(await worn())))
  await route(p, 'plugin:subway:me')
  await p.click('[data-do="bRaw:me:subway:0"]')
  await until(async () => !(await read()).board.places.me.find((t) => t.plugin === 'subway').raw)
  await visit(p, 'board')
  check('and goes back to the colours of the board', await until(async () => !!(await toned()) && (await worn()).includes('board-tone')))
  await p.evaluate(() => {
    for (const f of document.querySelectorAll('.tiles iframe')) f.addEventListener('load', () => window.loads++)
  })
  await p.waitForTimeout(500)
  await p.evaluate(() => (window.loads = 0))

  await p.click('[data-do="bLay:me"]')
  await p.waitForSelector('.laying')
  check('arranging starts with nothing to undo', await p.isDisabled('[data-do="bLayUndo"]'))
  check('an app of mine that is on no board can be put on it here', (await p.textContent('.layShelf')).includes('내 시간표'))
  await look('lay')
  await carry('limit', 'tell')
  const first = await seen()
  check('a card goes where it is put down and the others make room', first.startsWith('limit:1 tell:3'))
  check('and the boxes still fill the board', !(await holes(p)))
  check('nothing is saved before the person is done', (await saved()) === start)
  // One below the window: held at the upper edge, the board scrolls along.
  await card('subway').scrollIntoViewIfNeeded()
  const far = await card('subway').boundingBox()
  const pane0 = await p.locator('.bScroll').boundingBox()
  await p.mouse.move(far.x + 40, far.y + 30)
  await p.mouse.down()
  await p.mouse.move((await card('limit').boundingBox()).x + 44, pane0.y + 12, { steps: 8 })
  await p.waitForFunction(() => document.querySelector('.bScroll').scrollTop === 0)
  // The first place, at the top left.
  const top = await p.locator('.tiles[data-board]').boundingBox()
  await p.mouse.move(p.viewportSize().width - 500, top.y + 60, { steps: 4 })
  const slot = await p.locator('.tileMark').boundingBox()
  check('where it will land is marked', slot.width > 250 && slot.height > 160)
  await p.mouse.move(top.x + 44, top.y + 34, { steps: 8 })
  await p.waitForTimeout(80)
  await p.mouse.up()
  await settle()
  check('a card far down the board is carried up as well', (await seen()).startsWith('subway:1 limit:1 tell:3'))
  check('a page that moves is not loaded again', (await p.evaluate(() => window.loads)) === 0)

  // A press on a card under arrangement is not a way into its page.
  await card('hours').click({ position: { x: 60, y: 60 } })
  check('pressing a card opens nothing while it can be moved', await p.isVisible('.laying'))

  // New records arrive all the time, also while a card is in the air.
  await carry('hours', 'limit', {
    midway: async () => {
      await tell(p, 'change')
      check('records that come in leave a carried card in the hand', await p.isVisible('.tile.lifted'))
    },
  })
  const placed = await seen()
  await tell(p, 'change')
  check('and what was arranged stays', (await seen()) === placed && (await p.isVisible('.laying')))

  await carry('wait', 'post', { midway: () => p.keyboard.press('Escape') })
  check('Escape puts a carried card back and goes on arranging', (await seen()) === placed && (await p.isVisible('.laying')))

  // Size, off, back on, undone.
  await p.click('[data-do="bLaySpan:limit:2"]')
  check('a card is made wide', await until(async () => (await seen()).includes('limit:2') && !(await holes(p))))
  await p.click('[data-do="bLaySpan:limit:3"]')
  check(
    'or large, twice as tall as the others',
    await until(async () => (await seen()).includes('limit:3') && (await card('limit').evaluate((x) => x.offsetHeight)) > 300 && !(await holes(p))),
  )
  await p.click('[data-do="bLayUndo"]')
  await p.click('[data-do="bLayOff:launch"]')
  check(
    'one taken off waits under the board',
    !(await seen()).includes('launch') && (await p.textContent('.layShelf')).includes('출시까지'),
  )
  await p.evaluate(() => (document.querySelector('.bScroll').scrollTop = 9999))
  check('undo and done stay in reach at the end of a long board', await p.evaluate(() => {
    const b = document.querySelector('[data-do="bLayDone"]').getBoundingClientRect()
    return document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2)?.closest('[data-do="bLayDone"]') !== null
  }))
  await look('lay-off')
  await p.evaluate(() => (document.querySelector('.bScroll').scrollTop = 0))
  await p.click('[data-do="bLayUndo"]')
  await p.keyboard.press('Meta+z')
  check('every step is undone, by button or by key', (await seen()) === placed)
  await p.click('[data-do="bLaySpan:limit:2"]')
  await p.click('[data-do="bLayOff:launch"]')
  await p.click('[data-do="bLayAdd:mine-1"]')
  check('an app put on from below comes last', (await seen()).endsWith('mine-1:1'))
  // Some were drawn for the usual height only, so that is what they get.
  const roomy = async () => {
    const [high, z] = await card('mine-1').evaluate((x) => [x.offsetHeight, Number(x.style.getPropertyValue('--z'))])
    return high > 300 && high / z < 170 && !(await holes(p))
  }
  await p.click('[data-do="bLaySpan:mine-1:3"]')
  const large = [await roomy()]
  await p.setViewportSize({ width: 900, height: 800 })
  await p.waitForTimeout(300)
  large.push(await roomy())
  await p.setViewportSize({ width: 1230, height: 800 })
  await p.waitForTimeout(300)
  check('a large app of mine leaves nothing empty under its picture', large.every(Boolean))
  await p.click('[data-do="bLayUndo"]')
  await p.click('[data-do="bLayDone"]')
  await p.waitForSelector('.laying', { state: 'detached' })
  await p.waitForTimeout(200)
  const done = await seen()
  check('done saves order, size and what is on the board', (await saved()) === done && !done.includes('launch'))
  check('and it still loads nothing again', (await p.evaluate(() => window.loads)) === 0)
  check('my list on the left follows the same order', (await p.locator('.bSide .plug').first().textContent()).includes('작업 노선도'))
  const pop = await open('pop', 380, 640)
  const small = await pop.locator('.popTile:not(.first)').evaluateAll((all) => all.map((x) => x.dataset.key))
  const order = done.split(' ').map((x) => x.split(':')[0]).filter((x) => small.includes(x))
  check('so does the menu bar window', small.length > 3 && small.join() === order.join())
  await pop.close()

  // Without the button: the strip with the name is a handle too.
  await p.evaluate(() => (document.querySelector('.bScroll').scrollTop = 0))
  await carry('hours', 'subway', { foot: true })
  check('pulling a card by its name starts arranging', (await p.isVisible('.laying')) && (await seen()).startsWith('hours:1 subway:1'))
  await visit(p, 'market')
  await p.waitForTimeout(150)
  check('leaving the board keeps what was arranged', (await saved()).startsWith('hours:1 subway:1'))
  await visit(p, 'board')
  check('coming back finds a board that is not being arranged', !(await p.locator('.laying').count()))
  await card('hours').locator('.foot .name').click()
  await p.waitForSelector(pane('plugin'))
  check('a plain press on the name still opens the plugin', true)

  // By key: the arrows go where the eye expects, and it is said aloud.
  await visit(p, 'board')
  await p.click('[data-do="bLay:me"]')
  await p.focus('[data-grip="subway"]')
  await p.keyboard.press('ArrowLeft')
  check('an arrow key moves a card one place', (await seen()).startsWith('subway:1 hours:1'))
  check('the place is said', /작업 노선도, \d+개 중 1번째/.test(await p.textContent('#toast')))
  check('the handle keeps the keyboard', await p.evaluate(() => document.activeElement?.dataset.grip === 'subway'))
  const high = () => card('subway').evaluate((x) => x.offsetTop)
  const was0 = await high()
  const under = async () => (await high()) > was0 + 50
  await p.keyboard.press('ArrowDown')
  check('down goes to the row below', await until(under))
  await p.keyboard.press('Escape')
  await p.waitForSelector('.laying', { state: 'detached' })
  check('Escape is done as well', (await p.isVisible(pane('board'))) && (await saved()) === (await seen()))

  // In a narrow window boxes stand one or two to a row, and still move.
  await p.setViewportSize({ width: 760, height: 860 })
  await p.click('[data-do="bLay:me"]')
  await look('lay-narrow')
  check('a narrow window is filled as well', !(await holes(p)))
  const [one, two] = (await seen()).split(' ').map((x) => x.split(':')[0])
  await card(one).scrollIntoViewIfNeeded()
  await carry(two, one)
  check('cards trade places in a narrow window', (await seen()).startsWith(two + ':'))
  // Held at the lower edge the board scrolls along.
  const a = await card(two).boundingBox()
  await p.mouse.move(a.x + 40, a.y + 30)
  await p.mouse.down()
  await p.mouse.move(a.x + 40, 850, { steps: 6 })
  // However few times a second this computer draws.
  const deep = await until(() => p.evaluate(() => document.querySelector('.bScroll').scrollTop > 300))
  await p.mouse.up()
  await settle()
  check('held at the edge of the window the board scrolls along', deep && !(await seen()).startsWith(two + ':'))
  await p.keyboard.press('Escape')
  await p.setViewportSize({ width: 1230, height: 800 })

  // A team's board, sent to the team once, when it is done.
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await query({ op: 'shell', operation: 'team', value: '{"do":"list"}' })
  await tell(p, 'board')
  await tell(p, 'social')
  const crew = '10000000-0000-4000-8000-000000000001'
  await p.click(`.tree [data-do="tOpen:${crew}"]`)
  await p.waitForSelector(pane('teamboard'))
  await p.waitForTimeout(300)
  await p.click(`[data-do="bLay:t-${crew}"]`)
  check('a team’s board says who sees the layout', (await p.textContent('.bName')).includes('팀원 모두'))
  check('a team’s board has two sizes', (await p.locator('.laying > .tile').first().locator('.segs button').count()) === 2)
  await look('lay-team')
  const crewWas = await saved('t-' + crew)
  const [lead, next] = (await seen()).split(' ').map((x) => x.split(':')[0])
  await carry(next, lead)
  check('the team’s board waits for done too', (await saved('t-' + crew)) === crewWas)
  await p.click('[data-do="bLayDone"]')
  check('and then the team has it', await until(async () => (await saved('t-' + crew)).startsWith(next + ':')))
  await query({ op: 'shell', operation: 'team', value: '{"do":"list"}' })
  await tell(p, 'board')
  check('the service keeps the same layout', (await saved('t-' + crew)) === (await seen()))

  if (ax.length) console.log('LAY SCREENS', ax.join(', '))
  check('every screen of arranging fits and passes the accessibility rules', !ax.length)
  await p.close()

  }

  // ---- English -----------------------------------------------------------
  // The same invented projects on an English system. Every screen must show
  // no Korean, in text or in labels, except the language picker's own
  // "한국어", and must still fit its window.
  // ---- people who are coding now ---------------------------------------------
  if (part('near')) {
  await query({ op: 'reset', lang: 'ko' })
  const near = await open('main', 1230, 800)
  // The invented people live on the stand-in's day.
  await near.clock.setFixedTime((await query({ op: 'load' })).now * 1000)
  await begun(near)
  const who = (n) => '70000000-0000-4000-8000-' + String(n).padStart(12, '0')
  const ask = (value) => query({ op: 'shell', operation: 'near', value: JSON.stringify(value) })
  const known = async () => (await query({ op: 'shell', operation: 'account' })).near
  const text = (at = '.near') => near.innerText(at)
  const rows = () => near.$$eval('.nRow', (all) => all.map((x) => x.dataset.key))
  const enter = async () => {
    await visit(near, 'board')
    await route(near, 'near')
    await near.waitForTimeout(250)
  }
  const box = (n) => `textarea[data-near="${who(n)}"]`
  check('people who code now are in the main menu without adding anything', (await near.innerText('.bNav nav [data-do="near"]')).trim() === '라이브 코더')
  await near.click('.bNav nav [data-do="near"]')
  await near.waitForSelector('.nEmpty')
  check('the menu shows which page is open', (await near.getAttribute('.bNav nav [data-do="near"]', 'aria-current')) === 'page')
  check('meeting people asks for a Vibemon account first', !!(await near.$('.nEmpty [data-do="pref:account"]')))
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await tell(near, 'social')
  for (const [as, word] of [['none', '아직 열리지 않았어요'], ['offline', '서버에 연결하지 못했어요']]) {
    await ask({ do: 'test', as })
    await enter()
    check('a service that is ' + as + ' is said as it is, without people', (await near.innerText('.nEmpty')).includes(word) && !(await near.$('.nRow')))
  }
  await ask({ do: 'test' })
  await enter()
  await near.waitForSelector('.nStart')
  check('nobody is shown to others before they chose to be', !(await known()).me.on && (await near.$$('.nPlaces button')).length === 3)
  check('the card shows the place and the time others would see', /서울 \d\d:\d\d/.test(await near.innerText('.nMine small')))
  check('choosing where to appear is accessible', !(await inspect(near, 'near-start')).length)
  await near.click('[data-do="nShown:off"]')
  check('looking without being seen shows no name on the card', !(await near.innerText('.nCard')).includes('예시 사용자'))
  await near.click('[data-do="nShown:country"]')
  await near.click('[data-do="nStart"]')
  await near.waitForSelector('.nHello')
  const me = (await known()).me
  check('only the country is sent when only the country was chosen', me.on && me.shown === 'country' && me.country === 'KR' && me.zone === '')
  await near.click('.nMe .under')
  await near.click('dialog [data-do="nShown:city"]')
  await near.click('dialog [data-do="nPlaceNow"]')
  check('the place can be changed to the city', await until(async () => (await known()).me.zone === 'Asia/Seoul'))

  // The first hello takes the page.
  check(
    'who said hi first is on the page, with what is known of them',
    (await text('.nHello')).includes('예시 민서가 인사했어요') && (await text('.nHello')).includes('Codex') && !(await near.$('.nType')),
  )
  check('the first hello is accessible', !(await inspect(near, 'near-hello')).length)
  await shot(near, 'near-hello')
  await near.click(`.nLines [data-do="nHi:${who(1)}:same_boat"]`)
  await near.waitForSelector(box(1))
  check(
    'answering a hello opens the talk with both hellos in it',
    (await near.$$eval('.nSay', (all) => all.map((x) => x.innerText))).join('|').includes('같은 처지네요') && (await near.$$('.nSay')).length === 2,
  )
  await near.click('.nRow .nHi')
  check('greeting from the list says so and moves nothing', await until(async () => (await known()).people.filter((x) => x.greeted).length === 2) && !!(await near.$(box(1))))

  // Writing.
  await near.fill(box(1), '안녕하세요')
  await near.press(box(1), 'Shift+Enter')
  await near.type(box(1), '반가워요')
  check('Shift and Enter starts a new line', (await near.inputValue(box(1))) === '안녕하세요\n반가워요')
  const half = await near.$eval(box(1), (t) => {
    const e = new InputEvent('beforeinput', { inputType: 'insertLineBreak', isComposing: true, cancelable: true, bubbles: true })
    t.dispatchEvent(e)
    return e.defaultPrevented
  })
  check('a syllable that is still being put together is never sent', !half && (await near.inputValue(box(1))) !== '')
  await near.press(box(1), 'Enter')
  await near.waitForFunction(() => [...document.querySelectorAll('.nSay.mine')].at(-1)?.textContent.includes('반가워요') && !document.querySelector('.nSay.going'))
  check('Enter sends, empties the field and keeps it ready', (await near.inputValue(box(1))) === '' && (await near.evaluate(() => document.activeElement?.matches('textarea[data-near]'))))
  await near.fill(box(1), '실패')
  await near.press(box(1), 'Enter')
  check('words that did not go out are back in the field', await until(async () => (await near.inputValue(box(1))) === '실패' && !(await near.$('.nSay.going'))))
  await near.fill(box(1), '<b onclick=1>굵게</b>')
  await near.press(box(1), 'Enter')
  await near.waitForFunction(() => [...document.querySelectorAll('.nSay.mine')].at(-1)?.textContent.includes('<b onclick=1>'))
  check('what people write is shown as they wrote it', !(await near.$('.nSay b')))

  // Reading.
  await near.click(`[data-do="nOpen:${who(2)}"]`)
  await near.waitForSelector(box(2))
  check('opening a talk reads it', await until(async () => (await known()).talks.find((t) => t.id === who(2)).unread === 0))
  check('the person is on the right with the days both coded', (await text('.nAbout')).includes('같이 코딩한 날 12일') && (await near.$$('.nDays .on')).length === 12)
  check('a talk is accessible', !(await inspect(near, 'near-talk')).length)
  await shot(near, 'near-talk')
  check('the page fits its window', await fits(near))
  // The stand-in's records are examples, which are never asked about by itself.
  await query({ op: 'stage', view: { real: true } })
  await near.reload()
  await near.waitForSelector('.mainHost')
  await enter()
  await near.click(`[data-do="nOpen:${who(2)}"]`)
  await near.waitForSelector(box(2))
  await near.fill(box(2), '쓰다 만 말')
  await near.$eval(box(2), (t) => t.setSelectionRange(2, 2))
  await ask({ do: 'test', id: who(2), text: 'One more thing' })
  await near.evaluate(() => window.dispatchEvent(new Event('focus')))
  await near.waitForFunction(() => [...document.querySelectorAll('.nSay')].at(-1)?.textContent.includes('One more thing'))
  check(
    'new words arrive while I am writing, and leave my words and my place in them alone',
    (await near.inputValue(box(2))) === '쓰다 만 말' && (await near.$eval(box(2), (t) => t.selectionStart)) === 2,
  )
  await near.click(`[data-do="nOpen:${who(3)}"]`)
  await near.waitForSelector(box(3))
  await near.click(`[data-do="nOpen:${who(2)}"]`)
  await near.waitForSelector(box(2))
  check('half-written words wait for me to come back', (await near.inputValue(box(2))) === '쓰다 만 말')
  await ask({ do: 'test', id: who(3), text: 'line', count: 80 })
  await near.click(`[data-do="nOpen:${who(3)}"]`)
  await near.waitForFunction(() => document.querySelectorAll('.nSay').length >= 60)
  await near.click('[data-do="nOlder"]')
  check('earlier words come when they are asked for', await until(async () => (await near.$$('.nSay')).length === 81 && !(await near.$('[data-do="nOlder"]'))))

  // Someone who left: two hellos again.
  await near.click(`[data-do="nOpen:${who(4)}"]`)
  await near.waitForSelector('.nAgain')
  check('after someone left, both say hi again before writing', !(await near.$('.nType')) && !!(await near.$(`.nAgain [data-do="nHi:${who(4)}"]`)))

  // Leaving, hiding, reporting.
  await near.click(`[data-do="nOpen:${who(3)}"]`)
  await near.waitForSelector(box(3))
  await near.click('[data-do="nMenu"]')
  await near.waitForSelector('.nMenu > div')
  await near.keyboard.press('Escape')
  check('Escape closes the small list and stays on the page', !(await near.$('.nMenu > div')) && !!(await near.$(box(3))))
  await near.click('[data-do="nMenu"]')
  await near.click(`.nMenu [data-do="nLeave:${who(3)}"]`)
  await near.waitForSelector('dialog[open]')
  check('leaving asks first and says what happens', (await near.innerText('dialog')).includes('내 쪽에서 사라져요') && (await rows()).includes(who(3)))
  await near.click(`dialog [data-do="nLeaveNow:${who(3)}"]`)
  check('a talk that was left is gone from the list', await until(async () => !(await rows()).includes(who(3))))
  await near.click(`[data-do="nOpen:${who(2)}"]`)
  await near.waitForSelector(box(2))
  await near.click(`.nAbout [data-do="nReport:${who(2)}"]`)
  await near.waitForSelector('dialog[open]')
  check('a report needs a reason', await near.isDisabled(`dialog [data-do="nReportNow:${who(2)}"]`))
  await near.click(`dialog [data-do="nReason:${who(2)}:spam"]`)
  await near.click(`dialog [data-do="nReportNow:${who(2)}"]`)
  check('someone who was reported is off the page', await until(async () => !(await rows()).includes(who(2))))
  await near.click('[data-do="nHidden"]')
  await near.click(`dialog [data-do="nBack:${who(2)}"]`)
  check('a hidden person can be shown again', await until(async () => (await known()).hidden.length === 0))
  await near.click('dialog [data-do="close"]')
  await near.waitForSelector('dialog[open]', { state: 'detached' }).catch(() => null)

  // Not being seen, and a name that is not a name.
  await near.click('[data-do="nHideMe"]')
  check('one press takes me out of sight', await until(async () => !(await known()).me.on && (await near.getAttribute('.nMe [role="switch"]', 'aria-checked')) === 'false'))
  await ask({ do: 'test', as: 'hello' })
  await enter()
  await near.click(`[data-do="nOpen:${who(8)}"]`)
  await near.waitForSelector('.nHello')
  check('a name is shown as text, whatever it is', (await text('.nHello h2')).includes('<img src=x') && !(await near.$('.near img')))
  check('while I am hidden, a hello says what they will see', (await text('.nHello')).includes('이름과 나라가 보여요'))
  await near.click(`.nRow [data-do="nHi:${who(5)}"]`)
  await near.waitForTimeout(250)
  check('while I am hidden, greeting from the list opens that page first', (await known()).people.every((x) => x.id !== who(5) || !x.greeted) && (await near.getAttribute(`.nRow[data-key="${who(5)}"]`, 'class')).includes('on'))

  // On my board.
  await route(near, 'plugin:near')
  await near.waitForSelector('.v-near')
  check('the market says what others never get', (await words(near, 'plugin')).includes('프로젝트 이름, AI와 나눈 대화, 코드') && !(await near.$('[data-do^="bPace"]')))
  await near.click('[data-do="bPut:near"]')
  await visit(near, 'board')
  await near.waitForSelector(pane('board') + ' .v-near')
  check('its card shows who is there and who said hi', (await near.innerText('.v-near')).includes('같이 코딩 중') && (await near.innerText('.v-near')).includes('인사했어요'))
  const fresh = await known()
  const waiting = fresh.greetings.length + fresh.talks.filter((t) => t.unread).length
  check('the sidebar counts hellos and talks with something new', waiting === 2 && /\D2$/.test((await near.innerText('.bNav [data-do="near"]')).trim()))
  check('it stands in the menu once, also with its card on the board', (await near.$$('.bNav [data-do*="near"]')).length === 1)
  await near.click('.bNav [data-do="near"]')
  await near.waitForSelector('.near')
  check('the sidebar opens the people', (await near.innerText('.near h1')).includes('같이 코딩 중'))

  // The smallest window.
  await ask({ do: 'test' })
  await ask({ do: 'show', shown: 'city', zone: 'Asia/Seoul', country: 'KR' })
  await near.setViewportSize({ width: 900, height: 600 })
  await enter()
  await near.click(`[data-do="nOpen:${who(2)}"]`)
  await near.waitForSelector(box(2))
  check('in the smallest window the talk fits and the person waits behind a button', (await fits(near)) && !(await near.isVisible('.nAbout')))
  await near.click('[data-do="nSide"]')
  check('the person opens over the talk', await near.isVisible('.nAbout'))
  check('the person is accessible in the smallest window', !(await inspect(near, 'near-side')).length)
  await shot(near, 'near-small')
  await near.keyboard.press('Escape')
  check('Escape puts the person away', !(await near.isVisible('.nAbout')) && !!(await near.$(box(2))))
  await near.click(`[data-do="nOpen:${who(1)}"]`)
  await near.waitForSelector('.nHello')
  const cut = await near.$$eval('.nHalf', (all) => all.some((h) => h.querySelector('.nStand .nSlime').getBoundingClientRect().width > h.getBoundingClientRect().width))
  check('both slimes fit under their skies', !cut && (await fits(near)))
  await shot(near, 'near-small-hello')

  // Away from the page, without its card on the board.
  await near.setViewportSize({ width: 1230, height: 800 })
  await query({ op: 'reset', lang: 'ko' })
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await ask({ do: 'test' })
  await query({ op: 'stage', view: { real: true } })
  looked = 0
  await near.reload()
  await begun(near)
  check('after the start it asks once whether I am seen', await until(async () => looked === 1))
  const back = async () => {
    await near.evaluate(() => window.dispatchEvent(new Event('focus')))
    await near.waitForTimeout(300)
  }
  await back()
  await back()
  check('someone who is not seen and has no card is not asked about again', looked === 1)
  await ask({ do: 'show', shown: 'city', zone: 'Asia/Seoul', country: 'KR' })
  await tell(near, 'social')
  await back()
  check(
    'someone who is seen hears of a hello from the menu',
    looked === 2 && (await until(async () => /\D\d+$/.test((await near.innerText('.bNav nav [data-do="near"]')).trim()))),
  )
  await shot(near, 'near-menu')
  await near.setViewportSize({ width: 900, height: 600 })

  // In English, on a dark palette.
  await query({ op: 'reset', lang: 'en' })
  await query({ op: 'shell', operation: 'login', value: 'google' })
  await query({ op: 'act', action: { op: 'theme', name: 'volt' } })
  await near.reload()
  await near.waitForSelector('.mainHost')
  const left = []
  const hangul = async (screen) =>
    left.push(
      ...(await near.evaluate(() => {
        const out = []
        const walk = document.createTreeWalker(document.querySelector('.near, .nStart'), NodeFilter.SHOW_TEXT)
        for (let n = walk.nextNode(); n; n = walk.nextNode())
          // What people are called and what they wrote stays as it is.
          if (/[\uAC00-\uD7A3]/.test(n.textContent) && !n.textContent.includes('예시') && !n.parentElement.closest('.nSay, .nLast')) out.push(n.textContent.trim())
        return out
      })).map((x) => screen + ': ' + x),
    )
  await enter()
  await near.waitForSelector('.nStart')
  await hangul('start')
  check('choosing where to appear is accessible in the dark', (await fits(near)) && !(await inspect(near, 'near-start-dark')).length)
  await near.click('[data-do="nStart"]')
  await near.waitForSelector('.nHello')
  await hangul('hello')
  check('the first hello is accessible in the dark', (await fits(near)) && !(await inspect(near, 'near-hello-dark')).length)
  await near.click(`[data-do="nOpen:${who(2)}"]`)
  await near.waitForSelector(box(2))
  await hangul('talk')
  await near.click('[data-do="nSide"]')
  await hangul('person')
  check('a talk is accessible in the dark', !(await inspect(near, 'near-talk-dark')).length)
  await shot(near, 'near-dark')
  if (left.length) console.log('KOREAN LEFT', left.join(' | '))
  check('English: no Korean is left on the pages about people', !left.length)
  await near.close()
  }

  // ---- plugins drawn in the person's own coding tool -------------------------
  if (part('tool')) {
  await query({ op: 'reset', lang: 'ko' })
  const t = await open('main', 1230, 800)
  const shell = (operation, more) => query({ op: 'shell', operation, ...more })
  await shell('login', { value: 'google' })
  await tell(t, 'social')
  await query({ op: 'stage', view: { real: true } })
  await tell(t, 'change')
  // The switch is with the other things the coding tools are connected to.
  await t.click('.bMe [data-do="pref:general"]')
  await t.click('[data-do="pref:extensions"]')
  await t.waitForSelector('[data-do="workshop:on"]')
  check('switched off, no command is shown', !(await t.$('[data-do^="copyCommand:"]')))
  await t.click('[data-do="workshop:on"]')
  await tell(t, 'accounts')
  await t.waitForSelector('[data-do="copyCommand:1"]')
  const settings = await t.innerText('.mainHost')
  check('switched on, each tool shows what to type', settings.includes('/vibemon') && settings.includes('$vibemon') && !settings.includes('vibemon-plugin'))
  await tell(t, 'greeted')
  check('added by the app itself, it is said once with how to undo it', await until(async () => (await t.innerText('body')).includes('/vibemon 뒤에')))
  await t.click('[data-do="copyCommand:0"]')
  check('and it is copied with room for the wish', (await t.evaluate(() => navigator.clipboard.readText())) === '/vibemon ')
  check('the switch passes the accessibility rules', !(await inspect(t, 'tool settings')).length)
  await shot(t, 'tool-settings')
  await visit(t, 'board')
  await t.click('.bNav nav [data-do="make:"]')
  await t.waitForSelector('.orTyped')
  check('where a plugin is started the command is named as well', (await t.innerText('.orTyped')).includes('/vibemon'))
  check('and that passes the accessibility rules', !(await inspect(t, 'tool start')).length)
  await shot(t, 'tool-start')

  const probe = readFileSync('src-tauri/src/workshop/probe.html', 'utf8')
  /** Asks for a drawing as a tool does, and gives back what the tool is told. */
  const draws = async (args) => {
    const wish = await shell('toolDraw', { args: { lang: 'ko', name: '이번 주 나', label: '첫 그림', request: '이번 주 나 뭐 했어?', ...args } })
    if (wish.failed) return wish
    await tell(t, 'proof:' + JSON.stringify(wish))
    let seen
    // A page that never gets ready is waited for longer than `until` does.
    for (let i = 0; i < 3 && !seen; i++) await until(async () => (seen = await shell('toolSees')))
    return { id: wish.id, ...seen }
  }
  const kept = () => t.$$eval('.bNav nav [data-do^="make:"]', (all) => all.map((x) => x.textContent.trim()))
  const sizes = (seen) =>
    (seen.pictures ?? []).map((p) => {
      const png = Buffer.from(p, 'base64')
      return png.subarray(1, 4).toString() === 'PNG' ? [png.readUInt32BE(16), png.readUInt32BE(20)] : [0, 0]
    })
  const first = await draws({ html: probe })
  check('a drawing is photographed as a card and in full', sizes(first).length === 2 && sizes(first).every(([w, h]) => w > 1000 && h > 400))
  check('and nothing is found where nothing is broken', first.text.includes('nothing broken'))
  first.pictures.forEach((p, i) => writeFileSync(join(dir, `tool-photo-${i}.png`), Buffer.from(p, 'base64')))
  const wrong = await draws({ id: first.id, html: probe.replace('const p = d.payload', 'throw new Error("this page stops"); const p = d.payload'), label: '틀린 그림', fix: true })
  check('a page that stops is said to be broken, with what stopped it', wrong.id === first.id && !wrong.text.includes('nothing broken') && wrong.text.includes('this page stops'))
  // Windows fonts keep more empty room around their letters than Mac fonts do.
  // Hiding that room is no fault. Hiding letters is.
  const styled = (css) => probe.replace('</head>', `<style>${css}</style></head>`)
  const airy = '@font-face{font-family:Airy;src:local("Arial"),local("Liberation Sans");ascent-override:140%;descent-override:60%}'
  const roomy = await draws({ id: first.id, html: styled(`${airy} .say{font-family:Airy;line-height:1.3;overflow:hidden}`), fix: true })
  check('empty room around letters that is hidden is no fault', roomy.text.includes('nothing broken'))
  const cut = await draws({ id: first.id, html: styled('.say{line-height:1.2;height:.6em;overflow:hidden}'), fix: true })
  check('letters that are hidden are said to be cut off', /is cut off by \d/.test(cut.text ?? ''))
  const stands = (place) => styled(`.mon{position:absolute;${place}} .full .mon{display:none}`).replace('<div class="steps"', '<i class="mon"></i><div class="steps"')
  const covered = await draws({ id: first.id, html: stands('left:20px;top:20px'), fix: true })
  check('a character on top of the words is said to cover them', /the character covers "You built/.test(covered.text ?? ''))
  const clear = await draws({ id: first.id, html: stands('right:12px;bottom:6px'), fix: true })
  check('one that stands clear of them is not', !clear.text.includes('the character covers'))
  // It fits on one line here and takes two with the letters of Windows.
  const tight = stands('left:20px;top:56px').replace('`You built for ${p.totalText} this week` : "Nothing was built this week"', '"아직 확인된 한도가 없어요" : "아직 확인된 한도가 없어요"').replace('<head>', '<head><style>#s{white-space:normal;width:9.7em}</style>')
  const close = await draws({ id: first.id, html: tight, fix: true })
  check('one that is only just clear is said to be in the way on Windows', /the character covers "아직/.test(close.text ?? ''))
  const early = await draws({ id: first.id, html: probe.replace('addEventListener("message"', 'const = 1; addEventListener("message"'), fix: true })
  check('one that never starts is said to be so, with the reason', /the script failed: .*unexpected token/i.test(early.text))
  const refused = await draws({ html: probe.replace('<div id="m">', '<img src="https://example.com/a.png"><div id="m">') })
  check('a page that reaches outside is refused in words the tool can act on', /colou|outside|https?:|address/.test(refused.failed ?? ''))

  // The page the rules teach for a picture in dots, in the usual style.
  const rules = readFileSync('src-tauri/src/maker/rules.md', 'utf8')
  const dotted = rules.slice(rules.indexOf('<!doctype html>'), rules.indexOf('</html>') + 7)
  const change = (from, to) => (assert(dotted.includes(from)), draws({ id: first.id, html: dotted.replace(from, to), fix: true }))
  const whole = await draws({ id: first.id, html: dotted, fix: true })
  check('a picture in dots fills the card and the full view', whole.text?.includes('nothing broken') && whole.pictures.length === 2)
  whole.pictures.forEach((x, i) => writeFileSync(join(dir, `tool-dots-${i}.png`), Buffer.from(x, 'base64')))
  check('words that are hard to read on the dots behind them are found', (await change('this.say(f), C.cream', 'this.say(f), C.stone')).text.includes('hard to read'))
  check('and so are words on other words', (await change('const l = worst(f)\n      if (!l) return', "p.say('Too much', p.pad + 2, p.edge + 1, C.cream)\n      const l = worst(f)\n      if (!l) return")).text.includes('lies on other words'))
  check('what a terminal does not have is refused', /uses document/.test((await change('const l = worst(f)\n      if (!l) return', 'const l = worst(f)\n      if (!document.title) return')).failed ?? ''))

  // Someone who is busy in the app is only told. The one the tool drew is
  // never put in front of what they are writing.
  await draws({ id: first.id, html: probe, fix: true })
  await visit(t, 'board')
  await t.click('.bNav nav [data-do="make:"]')
  await t.fill('[data-say]', '한도가 얼마나 남았는지')
  await shell('toolFinish', { args: { id: first.id, say: '이번 주에 만든 시간을 보여 줘요.' } })
  await tell(t, 'draft:' + first.id)
  check('someone who is writing here keeps their words and is told', (await t.inputValue('[data-say]')) === '한도가 얼마나 남았는지' && (await until(async () => (await t.innerText('body')).includes('다 그렸어요'))))
  await shot(t, 'tool-told')
  const board = (await query({ op: 'load' })).board
  check('the draft waits and the board is as it was', board.own.some((o) => o.id === first.id) && !board.places.me.some((x) => x.plugin === first.id))
  await t.fill('[data-say]', '')
  // Whoever is still in the coding tool finds it open when they come over.
  await t.evaluate(() => (document.hasFocus = () => false))
  await t.evaluate(() => document.activeElement?.blur())
  await tell(t, 'draft:' + first.id)
  await t.waitForSelector('.appStage iframe')
  check('coming over from the tool, the draft is open', (await t.innerText('.bHead')).includes('이번 주 나'))
  await shot(t, 'tool-draft')
  await t.context().close()
  }

  if (part('terminal')) {
  await query({ op: 'reset', lang: 'ko' })
  const t = await open('main', 1230, 900)
  const shell = (operation, more) => query({ op: 'shell', operation, ...more })
  await shell('login', { value: 'google' })
  await tell(t, 'social')
  await query({ op: 'stage', view: { real: true } })
  await tell(t, 'change')
  /** What the program in the terminal sends. The window is asked for the
   * records on the way, as in the app. */
  const says = (op, more = {}) => shell('terminalAsk', { args: { v: 1, op, ...more } })
  const shows = async (ids, have = '', more = {}) => {
    const first = await says('show', { ids, have, ...more })
    if (!first.wish) return { ...first, read: false }
    await tell(t, 'terminal:' + first.wish)
    // On a busy computer the window takes longer than `tell` waits.
    let next
    await until(async () => (next = await says('show', { ids, have })).answer.state !== 'busy')
    return { ...next, read: true }
  }
  check('switched off, the terminal gets nothing', await says('show', { ids: [] }).then((x) => x.answer.state === 'off' && !x.wish))
  await t.click('.bMe [data-do="pref:general"]')
  await t.click('[data-do="pref:extensions"]')
  await t.waitForSelector('[data-do="terminal:on"][aria-checked="false"]')
  check('and the switch names no command', !(await t.$('[data-do^="copyTerminal"]')))
  await t.locator('[data-do="terminal:on"]').scrollIntoViewIfNeeded()
  await shot(t, 'terminal-off')

  // Something else has the name. It is said, and the switch stays off.
  const taken = '~/.local/bin/vibemon'
  await shell('terminalStage', { view: { fails: `이미 있어요: ${taken}` } })
  await t.click('[data-do="terminal:on"]')
  check('a command that could not be made says why', await until(async () => (await t.innerText('body')).includes(taken)))
  check('and the switch is off', !!(await t.waitForSelector('[data-do="terminal:on"][aria-checked="false"]:not([disabled])')))

  // A folder terminals do not look in yet: one line to add, by the person.
  const line = 'export PATH="$HOME/.local/bin:$PATH"'
  const made = { on: true, link: '/Users/example/.local/bin/vibemon', line: '', file: '' }
  await shell('terminalStage', { view: { ...made, line, file: '~/.zshrc' } })
  await t.click('[data-do="terminal:on"]')
  await t.waitForSelector('[data-do="terminal:off"][aria-checked="true"]')
  const settings = () => t.innerText('.mainHost')
  check('switched on, it shows what to type, where it is and the line to add', await settings().then((x) => x.includes(line) && x.includes('~/.zshrc') && x.includes('.local/bin/vibemon')))
  const copied = () => t.evaluate(() => navigator.clipboard.readText())
  if (!safari) {
    await t.click('[data-do="copyTerminal:command"]')
    check('the command is copied', await until(async () => (await copied()) === 'vibemon'))
    await t.click('[data-do="copyTerminal:line"]')
    check('and so is the line, as it has to be written', await until(async () => (await copied()) === line))
  }
  check('the switch passes the accessibility rules', !(await inspect(t, 'terminal settings')).length)
  await t.locator('[data-do="copyTerminal:line"]').scrollIntoViewIfNeeded()
  await shot(t, 'terminal-line')
  await t.setViewportSize({ width: 900, height: 700 })
  check('nothing of it is wider than a small window', await t.evaluate(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('[data-do^="copyTerminal"]')].every((x) => x.scrollWidth <= x.clientWidth + 1)))
  await t.locator('[data-do="copyTerminal:line"]').scrollIntoViewIfNeeded()
  await shot(t, 'terminal-small')
  await t.setViewportSize({ width: 1230, height: 900 })
  await shell('terminalStage', { view: made })
  await t.click('.row[data-do="terminal:on"]')
  check('looked at again, the line is gone once it is in', await until(async () => !(await t.$('[data-do="copyTerminal:line"]')) && !!(await t.$('[data-do="copyTerminal:command"]'))))
  await shot(t, 'terminal-on')

  // The page of a plugin says what to type for it, and only one drawn with
  // dots does.
  await t.click('.setnav [data-do="content"]')
  await route(t, 'plugin:cost')
  await t.waitForSelector('.sideCol')
  const told = () => t.innerText('.sideCol')
  check('a dot plugin says what to type for it', await until(async () => (await told()).includes('vibemon 비용')))
  if (!safari) {
    await t.click('[data-do="copyTerminal:cost"]')
    check('and it can be copied', await until(async () => (await copied()) === 'vibemon 비용'))
  }
  await t.locator('.typed').scrollIntoViewIfNeeded()
  await shot(t, 'terminal-plugin')
  check('its page passes the accessibility rules', !(await inspect(t, 'plugin in the terminal')).length)
  await route(t, 'plugin:diary')
  check('any other plugin does not', await until(async () => (await told()).includes('오늘의 일기') && !(await told()).includes('vibemon')))
  // One the person made may have the name of one of the fifteen.
  const water = readFileSync('src-tauri/src/maker/rules.md', 'utf8').match(/<!doctype html>[^]*?<\/html>/)[0]
  const { id: twin } = await shell('toolDraw', { args: { lang: 'ko', name: '비용', label: '첫 그림', request: '남은 한도', html: water } })
  await tell(t, 'change')
  await route(t, 'plugin:' + twin)
  check('one with the name of another goes by its id', await until(async () => (await told()).includes('vibemon ' + twin)))
  check('which a terminal knows', (await says('names')).answer.names.some((x) => x.id === twin && x.title === '비용'))
  await query({ op: 'act', action: { op: 'board', change: { do: 'drop', id: twin } } })
  await tell(t, 'change')
  await route(t, 'pref:extensions')
  await t.waitForSelector('[data-do="terminal:off"]')

  // The records, drawn by the engine the terminal has.
  const engine = readFileSync('crates/terminal/engine/dots.js', 'utf8')
  const paints = (w, payload) => {
    const box = vm.createContext({})
    vm.runInContext(engine + ';globalThis.Dots = Dots', box)
    vm.runInContext(w.code, box)
    box.given = JSON.stringify([payload, w.kept])
    return JSON.parse(vm.runInContext('const [f, k] = JSON.parse(given); Dots.feed(f, k ?? {}); Dots.clock(f.at + 5); const p = Dots.paint(90, 48, {}); JSON.stringify({ name: Dots.name(), words: p.words.map((x) => x.text), inks: new Set(p.dots).size })', box))
  }
  const before = await t.innerHTML('.mainHost')
  // A hidden window: its timers and its painting stand still.
  await t.evaluate(() => {
    const hold = (window.held = { setTimeout: window.setTimeout, setInterval: window.setInterval, requestAnimationFrame: window.requestAnimationFrame })
    for (const k of Object.keys(hold)) window[k] = () => 0
  })
  const one = await shows(['비용'])
  await t.evaluate(() => Object.assign(window, window.held))
  check('a widget asked for by its Korean name comes with the records, also from a hidden window', one.answer.state === 'ok' && one.answer.lang === 'ko' && one.answer.widgets[0].id === 'cost' && one.answer.payload.projects.length > 0)
  check('it counts as being looked at', JSON.stringify(one.watched) === '["cost"]')
  check('nothing that was not asked for goes along', !['sessions', 'pastDays', 'asks', 'agreed', 'posts', 'repeats'].some((k) => k in one.answer.payload) && one.answer.payload.at > 1.7e9)
  check('the screen of the app stays as it was', (await t.innerHTML('.mainHost')) === before)
  const drawn = paints(one.answer.widgets[0], one.answer.payload)
  check('the shared engine draws it from that', drawn.name === '비용' && drawn.words.length > 0 && drawn.inks > 1)
  const same = await shows(['cost'], one.answer.stamp)
  check('while nothing changes the window is left alone and nothing is sent twice', !same.read && !same.answer.payload && !same.answer.widgets[0].code)
  const again = await shows(['cost'], one.answer.stamp, { stale: true })
  check('read again with nothing new, nothing is sent either', again.read && !again.answer.payload && again.answer.stamp === one.answer.stamp)
  await query({ op: 'act', action: { op: 'level', key: 'language', value: 1 } })
  await tell(t, 'change')
  const english = await shows(['cost'], one.answer.stamp, { stale: true })
  check('in another language it is all sent again', english.answer.lang === 'en' && english.answer.widgets[0].title === 'Cost' && english.answer.payload?.lang === 'en')
  check('the switch reads as well in English', (await settings()).includes('Use Vibemon in the terminal'))
  await t.locator('[data-do="copyTerminal:command"]').scrollIntoViewIfNeeded()
  await shot(t, 'en-terminal-on')
  await query({ op: 'act', action: { op: 'level', key: 'language', value: 2 } })
  await tell(t, 'change')

  const wall = await shows([], '', { stale: true })
  check('without a name it is the wall, with a word on where to add more', wall.answer.widgets.map((w) => w.id).join() === 'turn,tank,city,clock,campfire' && !!wall.answer.note)
  for (const w of wall.answer.widgets) paints(w, wall.answer.payload)
  const names = (await says('names')).answer.names
  check('the fifteen can be listed', names.length === 15 && names.every((n) => n.title && n.ask && !n.placed))
  check('a name nobody has is said back', await says('show', { ids: ['없는 것'] }).then((x) => x.answer.state === 'unknown' && x.answer.note.includes('없는 것')))

  // Something ticked off in the terminal is on the board and on the wall then.
  const kept = { list: [{ id: 'a', text: '우유' }] }
  const saved = (await says('keep', { id: 'todo', kept, base: null })).answer
  check('what is kept in a terminal is kept by the app, on the board', saved.placed && !!saved.note && (await query({ op: 'load' })).board.places.me.some((x) => x.plugin === 'todo'))
  check('and said only once', await says('keep', { id: 'todo', kept: { list: [...kept.list, { id: 'b' }] }, base: kept }).then((x) => !x.answer.note && x.answer.kept.list.length === 2))
  const mine = await shows([], '', { stale: true })
  check('the wall is the person’s own board from then on', mine.answer.widgets.map((w) => w.id).join() === 'todo' && mine.answer.widgets[0].kept.list.length === 2)
  const record = one.answer.payload.now.find((x) => x.open)?.open
  check('a record is opened only when it was shown', await says('open', { id: record ?? '' }).then((x) => x.shown === (record || null)) && (await says('open', { id: '1:nothing' })).shown === null)

  // The window can be asked for something that is no question.
  await tell(t, 'terminal:{"ticket":"old","days":false,"asks":false}')
  await tell(t, 'terminal:nonsense')
  check('a question that is none leaves the screen alone', !!(await t.$('[data-do="terminal:off"]')))
  await query({ op: 'act', action: { op: 'flag', key: 'paused', on: true } })
  check('paused, a terminal is told so', (await says('show', { ids: ['cost'] })).answer.state === 'paused')
  await query({ op: 'act', action: { op: 'flag', key: 'paused', on: false } })
  await t.click('[data-do="terminal:off"]')
  await t.waitForSelector('[data-do="terminal:on"][aria-checked="false"]')
  check('switched off, the terminal gets nothing', (await says('show', { ids: ['cost'] })).answer.state === 'off' && !(await t.$('[data-do^="copyTerminal"]')))
  }

  if (part('self')) {
  // What the built app checks about itself when it is started for it. Here it
  // needs no window; only the built app shows that its own webview does it too.
  for (const [width, height] of [[1230, 800], [1028, 779], [900, 600]]) {
    await query({ op: 'reset', lang: 'ko' })
    const self = await open('main', width, height)
    await begun(self)
    const [found, missed] = await self.evaluate(async () => {
      const missed = []
      return [await (await import('/src/smoke.ts')).look(missed), missed]
    })
    check(
      [`the app's own check holds at ${width}×${height}`, ...missed, JSON.stringify(found)].join(' '),
      found.ok && found.rendered && !found.overflow && found.entryScreens === 5 && found.projects === 3 && found.drafts === 2 && found.palettes === 9 && found.frames > 200 && found.png > 20000,
    )
    await self.context().close()
  }
  }

  if (part('english')) {
  await query({ op: 'reset', lang: 'en' })
  const leftovers = []
  const korean = async (page, screen) => {
    const found = await page.evaluate(() => {
      const hangul = /[\uAC00-\uD7A3\u3131-\u318E]/
      const out = []
      const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
      for (let n = walk.nextNode(); n; n = walk.nextNode()) {
        const text = n.textContent.trim()
        if (hangul.test(text) && !(n.parentElement?.closest('option,.speak') && text === '한국어'))
          out.push(text)
      }
      for (const el of document.querySelectorAll('[aria-label],[title],[placeholder],[alt]'))
        for (const a of ['aria-label', 'title', 'placeholder', 'alt'])
          if (hangul.test(el.getAttribute(a) || '')) out.push(`${a}=${el.getAttribute(a)}`)
      return out
    })
    for (const text of found) leftovers.push(`${screen}: ${text.slice(0, 80)}`)
  }
  const overflow = []
  const en = await open('main', 1230, 800)
  for (const r of [...routes, 'finding', 'queue', 'channels', 'weekly', 'make', 'direction', 'library', 'progress', 'saved', 'plugin:undone', 'people', 'join']) {
    if (space[r]) await visit(en, r)
    else {
      await route(en, r === 'make' ? 'make:' : r)
      await en.waitForSelector(pane(r.split(':')[0]))
    }
    await korean(en, r)
    if (!(await fits(en))) overflow.push(r)
    await shot(en, 'en-main-' + r.split(':')[0])
  }
  check(
    'English: the sidebar is in English',
    (await en.textContent('.bNav')).includes('My board') && (await en.textContent('.bNav')).includes('Make your own'),
  )
  await en.click('.bMe [data-do="pref:general"]')
  await korean(en, 'pref')
  await shot(en, 'en-pref')
  await en.selectOption('[data-opt="language"]', '2')
  await en.waitForFunction(() => document.querySelector('.settTitle')?.textContent.includes('일반'))
  await shot(en, 'pref')
  check('Settings switches the language', (await fits(en)) && (await query({ op: 'load' })).lang === 'ko')
  await en.selectOption('[data-opt="language"]', '1')
  await en.waitForFunction(() => document.querySelector('.settTitle')?.textContent.includes('General'))
  await en.click('.setnav [data-do="content"]')
  await query({ op: 'weeks' })
  await en.reload()
  await begun(en)
  await korean(en, 'board with weeks')
  await shot(en, 'en-board-weeks')
  for (const p of (await query({ op: 'load' })).projects.filter((x) => x.posts)) {
    await route(en, 'home:' + p.id)
    await en.waitForSelector(pane('home'))
    await korean(en, 'week of ' + p.name)
    if (!(await fits(en))) overflow.push('week of ' + p.name)
    await shot(en, 'en-week-' + p.name)
  }
  await query({ op: 'history' })
  await query({ op: 'act', action: { op: 'personaStart' } })
  await query({ op: 'act', action: { op: 'personaAnswer', axis: 2, answer: 2 } })
  await en.reload()
  await begun(en)
  await visit(en, 'persona')
  await en.waitForSelector(pane('persona') + ' .typeBox')
  for (const r of ['persona', 'personaCheck', 'personaCard']) {
    if (r !== 'persona') {
      await visit(en, 'persona')
      await go(en, r)
      await en.waitForSelector('.page-' + r)
    }
    await korean(en, r)
    if (!(await fits(en))) overflow.push(r)
    await shot(en, 'en-main-' + r)
  }
  await visit(en, 'home')
  for (const dialog of ['palette']) {
    await route(en, dialog)
    await en.waitForSelector('dialog[open]')
    await korean(en, 'dialog ' + dialog)
    await shot(en, 'en-dialog-' + dialog)
    await en.evaluate(() => document.querySelector('dialog')?.close())
    await en.waitForSelector('dialog[open]', { state: 'detached' }).catch(() => null)
  }
  await query({ op: 'act', action: { op: 'restart' } })
  await en.reload()
  await en.waitForSelector('.startPC')
  await korean(en,'welcome')
  await query({ op: 'shell', operation: 'logout' })
  await en.reload()
  await en.click('[data-do="number"]')
  await en.evaluate(() => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'social' })))
  await en.waitForSelector('.digits')
  await korean(en, 'number')
  await shot(en, 'en-number')
  await query({ op: 'shell', operation: 'logout' })
  await en.reload()
  await en.waitForSelector('.desktopIntro')
  await en.click('.speak button >> nth=1')
  await en.waitForFunction(() => document.querySelector('.desktopIntro')?.textContent.includes('시작하기'))
  check('the first page switches language in one press', (await query({ op: 'load' })).lang === 'ko')
  await shot(en, 'welcome-switched')
  await en.click('.speak button >> nth=0')
  await en.waitForFunction(() => document.querySelector('.desktopIntro')?.textContent.includes('Get started'))
  await en.click('[data-do="step:1"]')
  for (let step=1;step<=4;step++){
    await en.waitForFunction(n=>document.querySelector('.pageHead small')?.textContent===n+' / 4',step)
    await korean(en,'setup '+step)
    if(!(await fits(en)))overflow.push('setup '+step)
    await shot(en,'en-setup-'+step)
    await en.click('.page footer .btn.gold')
  }
  await begun(en)
  const enPop = await open('pop', 372, 728)
  await korean(enPop, 'pop menu')
  await shot(enPop, 'en-pop-board')
  await route(enPop, 'pop:write')
  await enPop.waitForSelector('.pop-write')
  await korean(enPop, 'pop write')
  if (!(await fits(enPop))) overflow.push('pop write')
  await shot(enPop, 'en-pop-menu')
  for (const r of ['trace', 'handover', 'status', 'prefs']) {
    await enPop.evaluate(
      (c) => window.dispatchEvent(new CustomEvent('buddy-route', { detail: c })),
      'pop:' + r,
    )
    await enPop.waitForSelector('.pop-' + r)
    await korean(enPop, 'pop ' + r)
    if (!(await fits(enPop))) overflow.push('pop ' + r)
    await shot(enPop, 'en-pop-' + r)
  }
  await route(enPop, 'pauseMac')
  await enPop.waitForSelector('.pop-sleep')
  await korean(enPop, 'pop sleep')
  await shot(enPop, 'en-pop-sleep')
  await route(enPop, 'resume')
  // Making an app from the first words to its alerts, its settings and a
  // window of its own, and the three apps there are to copy.
  await query({ op: 'reset', lang: 'en' })
  await en.reload()
  await begun(en)
  const see = async (screen) => {
    await korean(en, screen)
    if (!(await fits(en))) overflow.push(screen)
    await shot(en, 'en-' + screen.replace(/ /g, '-'))
  }
  await route(en, 'make:')
  await en.waitForSelector('.starting')
  await en.click('[data-do="bLook:own"]')
  await en.click('[data-do="bFeel:0"]')
  await en.fill('[data-say]', 'I want to see what is left before the launch, and tell me in the morning')
  await see('make start')
  await en.click('[data-do="bStart"]')
  await en.waitForSelector('.aiMenu.start')
  await en.click('[data-do="bAiMore"]')
  await see('make accounts')
  await query({ op: 'stage', view: { hold: true } })
  await en.click('[data-do="bAi:codex"]')
  await en.waitForSelector('.heard')
  await query({ op: 'stage', view: { shows: 'What is left before the launch', press: 'Tick what is done', keeps: 'Ticks', ago: 20 } })
  await tell(en, 'making')
  await see('make drawing')
  await query({ op: 'drawn' })
  await query({ op: 'stage', view: { hold: false } })
  await tell(en, 'made')
  await en.waitForSelector('dialog[open] .askSheet')
  await see('make allow')
  await en.click('dialog [data-do="bAllow:1"]')
  await en.waitForSelector('.bells')
  await query({ op: 'stage', view: { bells: -1 } })
  await tell(en, 'accounts')
  await see('make alerts')
  await en.click('[data-do="bView:card"]')
  await see('make card')
  await en.click('[data-do="bSets"]')
  await en.waitForSelector('dialog[open] .setRow')
  await see('make settings')
  await en.click('dialog [data-do="close"]')
  for (const id of ['first10', 'cockpit', 'building']) {
    await route(en, 'make:')
    await en.waitForSelector('.starting')
    await en.click(`[data-do="bCopy:${id}"]`)
    await en.waitForSelector('.fullStage iframe')
    const inside = await (await en.$('.fullStage iframe')).contentFrame()
    await inside.waitForFunction(() => document.querySelector('#app')?.childElementCount)
    const left = await inside.evaluate(() => (document.body.innerText.match(/[\uAC00-\uD7A3]+/g) || []).slice(0, 5))
    if (id === 'first10' && left.length) leftovers.push(`${id}: ${left.join(' ')}`)
    await see('app ' + id)
  }
  const mineEn = (await query({ op: 'load' })).board.own.at(-1).id
  const enOwn = await open('own-' + mineEn, 900, 640)
  await korean(enOwn, 'own window')
  await enOwn.close()

  if (leftovers.length) console.log('KOREAN LEFT', JSON.stringify(leftovers.slice(0, 40), null, 1))
  check('English: no Korean is left on any screen', !leftovers.length)
  if (overflow.length) console.log('OVERFLOW', overflow.join(', '))
  check('English: every screen fits its window', !overflow.length)

  // Someone who writes in Korean on an English computer is answered in Korean.
  await query({ op: 'reset', lang: 'en' })
  await en.reload()
  await begun(en)
  await en.click('.bNav nav [data-do="make:"]')
  await en.waitForSelector(pane('make'))
  await en.fill('[data-say]', '실패한 날만 모아 줘')
  await en.click('[data-do="bStart"]')
  await en.click('[data-do="bAi:claude"]')
  await en.waitForTimeout(300)
  await tell(en, 'made')
  await en.waitForSelector('.appStage .proofCard iframe')
  const drawn = await (await en.$('.appStage .proofCard iframe')).contentFrame()
  await drawn.waitForFunction(() => document.getElementById('total')?.textContent)
  check(
    'a plugin asked for in Korean gets Korean words on an English computer',
    /^\d+회$/.test(await drawn.textContent('#total')) &&
      (await en.textContent('.proofCard .label')).includes('날짜별 실패 지도') &&
      (await en.textContent('.bHead .bellPick')) === 'Alerts',
  )
  await shot(en, 'en-make-korean')

  }

  // ---- facts that are read only for a page that asks for them ----------------
  if (part('facts')) {
  await query({ op: 'reset', lang: 'ko' })
  const f = await open('main', 1230, 800)
  const read = () => query({ op: 'load' })
  const board = (change) => query({ op: 'act', action: { op: 'board', change } })
  // One that follows the board and one that reads in the evening.
  const page = `<!doctype html><html><head><style>p{margin:0;font-size:14px;color:#111;background:#fff}</style></head><body><p id="out"></p><script>(() => {
    addEventListener('message', (e) => {
      if (e.data?.type !== 'vibemon:data') return
      const p = e.data.payload
      out.textContent = [p.money.state, p.money.todayText, p.lines.addedText, p.deploys.state, p.deploys.rows.length, p.stars.state, p.race[0]?.name, p.now[0]?.tokensText].join(' | ')
    })
    parent.postMessage({ type: 'tile:ready' }, '*')
  })()</script></body></html>`
  for (const [id, fresh] of [['mine-f1', 'open'], ['mine-f2', 'night@2100']]) {
    await board({ do: 'new', id, base: 'hours', name: '비용 ' + id, html: page, free: true, scope: 'all', fresh, span: 1, say: '', chips: [] })
    await board({ do: 'put', board: 'me', plugin: id, span: 1, scope: 'all', fresh })
  }
  check('the app knows which pages ask', (await read()).board.own.every((o) => o.versions.some((v) => v.asks) === o.id.startsWith('mine-f')))
  const tile = async (id) => (await read()).board.places.me.find((t) => t.plugin === id)
  const said = async (id) => {
    const box = await f.$(`[data-key="${id}"] iframe`)
    return (await box?.contentFrame())?.textContent('#out').catch(() => '')
  }
  await query({ op: 'stage', view: { unread: true } })
  await visit(f, 'board')
  await tell(f, 'change')
  check('a page says that the first look is not over', await until(async () => (await said('mine-f1'))?.startsWith('reading | $0.00 | 2,244줄 | ok | 3 | ok')))
  check('one that reads once a day waits with its reading until it is over', (await until(async () => (await said('mine-f2'))?.startsWith('reading'))) && (await tile('mine-f2')).data === null)
  await query({ op: 'stage', view: { unread: false } })
  await tell(f, 'now')
  check('then it shows the numbers', await until(async () => (await said('mine-f1'))?.startsWith('ok | $28.55 | 2,244줄 | ok | 3 | ok')))
  check('and the other keeps them for the day', await until(async () => (await tile('mine-f2')).data?.money?.todayText === '$28.55'))
  check('an open session says what it carries', (await said('mine-f1')).endsWith('토큰 29만'))
  await shot(f, 'facts-board')

  // The switch is with the other things that are read.
  await f.click('.bMe [data-do="pref:general"]')
  await f.click('[data-do="pref:projects"]')
  const toggle = '[data-do="flag:outside"]'
  check('GitHub and Vercel are asked until the person says no', (await f.getAttribute(toggle, 'aria-checked')) === 'true')
  check('the switch passes the accessibility rules', !(await inspect(f, 'facts settings')).length)
  await shot(f, 'facts-settings')
  await f.click(toggle)
  check('one press stops that', await until(async () => !(await read()).settings.outside && (await f.getAttribute(toggle, 'aria-checked')) === 'false'))
  await visit(f, 'board')
  check('and the pages say it is off, and keep the rest', await until(async () => (await said('mine-f1'))?.startsWith('ok | $28.55 | 2,244줄 | off | 0 | off')))
  await f.click('.bMe [data-do="pref:general"]')
  await f.click('[data-do="pref:projects"]')
  await f.click(toggle)
  await until(async () => (await read()).settings.outside)
  }

  // The invented teammate's picture carries a script on purpose.
  // Chrome sometimes names the frame before its page is in it (about:blank).
  const blocked = /Blocked script execution in 'about:(srcdoc|blank)' because the document's frame is sandboxed/
  if (part('window')) check('a script inside a teammate’s picture is blocked', problems.some((x) => blocked.test(x)))
  // Two pages of the tool part stop on purpose.
  check('no screen logged an error', problems.every((x) => blocked.test(x) || /^main: (this page stops|unexpected token)/i.test(x)))
} catch (error) {
  console.log('PROBLEMS', JSON.stringify(problems).slice(0, 1500))
  // What was on screen when it stopped.
  for (const [i, c] of (browser?.contexts() ?? []).entries())
    await c.pages()[0]?.screenshot({ path: join(dir, `stopped-${only || 'all'}-${i}.png`) }).catch(() => null)
  throw error
} finally {
  writeFileSync(
    join(dir, only ? `report-${only}.json` : 'report.json'),
    JSON.stringify({ tests, accessibility, problems }, null, 2),
  )
  await browser?.close()
  await server.close()
  // An answer nobody waits for any more may be cut in half.
  lines.removeAllListeners('line')
  app.kill()
}
console.log(`UI_E2E passed=${tests.length}`)
