// Draws the pictures in docs/readme from the app's own screens, with the same
// invented projects the browser checks use. Nothing here reads real sessions.
//
//   npm run readme:media            all pictures
//   npm run readme:media -- demo    only the moving demo
//   npm run readme:media -- stills board    only that picture
//
// Needs Google Chrome (or Playwright's Chromium) and ffmpeg for the demo, which
// is an animated PNG so the repository keeps one image format.
import { chromium } from 'playwright'
import { createServer } from 'vite'
import { spawn, spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

// README_LANG=ko draws the Korean README's pictures into docs/readme/ko.
const lang = process.env.README_LANG === 'ko' ? 'ko' : 'en'
const say = (en, ko) => (lang === 'ko' ? ko : en)
const out = say('docs/readme', 'docs/readme/ko')
const only = process.argv[2]
// `stills board` draws that one picture.
const one = process.argv[3]
mkdirSync(out, { recursive: true })

const app = spawn(
  join(
    process.env.CARGO_TARGET_DIR || 'target',
    'debug',
    'examples',
    process.platform === 'win32' ? 'bridge.exe' : 'bridge',
  ),
  [],
  { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, VIBEMON_LANG: lang } },
)
// Half of the invented people write Korean. In the English pictures they do not.
const english = (s) =>
  lang === 'ko'
    ? s
    : s
        .replaceAll('예시 민서', 'Minseo')
        .replaceAll('예시 하람', 'Haram')
        .replaceAll('예시 팀', 'Side project club')
        .replaceAll('예시 사용자', 'You')
        .replaceAll('그럼 내일 또 봐요', 'See you tomorrow then')
        .replaceAll('서명 확인하기 전에 본문을 읽고 있지 않아요?', 'Are you reading the body before checking the signature?')
        .replaceAll('다행이에요. 저도 어제 두 시간 헤맸어요', 'Glad it helped. It cost me two hours yesterday')
        .replace(/Sample (?=Thabo|Wei|Nok|Femke|Owen)/g, '')
let away = 0
const queue = []
createInterface({ input: app.stdout }).on('line', (s) => {
  const data = JSON.parse(english(s))
  const [done, fail] = queue.shift()
  if (data.error) fail(new Error(data.error))
  else {
    // Minutes from UTC. The stand-in's own clock is in Seoul.
    if (away && data.value?.offset !== undefined) data.value.offset = away
    done(data.value)
  }
})
const query = (object) =>
  new Promise((resolve, reject) => {
    queue.push([resolve, reject])
    app.stdin.write(JSON.stringify(object) + '\n')
  })

const ink = '#211E19'
const paper = '#FFFDF8'
const font =
  '-apple-system,BlinkMacSystemFont,Inter,"Helvetica Neue",Arial,"Apple SD Gothic Neo","Noto Sans CJK KR",sans-serif'
// A macOS-style arrow, drawn here so no system artwork is copied.
const arrow = `<svg viewBox="0 0 24 32" width="24" height="32"><path d="M2 2v24l6.2-5.6L12.6 30l4.6-2-4.3-9.2H21z" fill="${ink}" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>`

// The menu bar slime, drawn from the grid of the app's own tray icon
// (src-tauri/src/sample.rs) with the poses of src-tauri/src/motion.rs.
const MARK = [
  ...readFileSync('src-tauri/src/sample.rs', 'utf8').matchAll(/^\s*"([.#op]{46})",$/gm),
].map((m) => [...m[1]])
if (MARK.length !== 40) throw Error('The slime grid in sample.rs changed shape')
const PAD = 2

const trayItem = ({ pose, eyes, lit, count, open }) =>
  `<span class="tray${open ? ' open' : ''}">${slime(pose, eyes, lit)}${count ? `<b>${count}</b>` : ''}</span>`

// One page holds the app in a frame, so the cursor, caption and background can
// be drawn around it. The app runs unchanged inside the frame.
const stage = ({ width, height, win, background, caption }) => `<!doctype html>
<html><head><meta charset="utf-8"><style>
html,body{margin:0;width:${width}px;height:${height}px;overflow:hidden}
body{background:${background};font-family:${font};-webkit-font-smoothing:antialiased}
.win{position:absolute;left:${win.x}px;top:${win.y}px;width:${win.w}px;height:${win.h}px;border-radius:${win.r ?? 12}px;overflow:hidden;background:${paper};
  box-shadow:0 40px 90px -30px rgba(70,46,0,.55),0 12px 30px -12px rgba(70,46,0,.35),0 0 0 1px rgba(33,30,25,.14)}
iframe{border:0;width:100%;height:100%;display:block}
.cursor{position:absolute;left:0;top:0;pointer-events:none;z-index:9;transform:translate(-3px,-3px);transition:none}
.ring{position:absolute;left:0;top:0;width:44px;height:44px;margin:-22px 0 0 -22px;border-radius:50%;border:3px solid ${ink};opacity:0;pointer-events:none;z-index:8}
.caption{position:absolute;left:50%;bottom:${caption?.bottom ?? 26}px;transform:translateX(-50%);white-space:nowrap;
  background:${ink};color:${paper};padding:11px 22px;border-radius:999px;font-weight:650;font-size:19px;letter-spacing:-.01em;
  box-shadow:0 10px 24px -10px rgba(33,30,25,.6);opacity:0}
.caption b{color:#FFDA61;font-weight:750;margin-right:9px}
.bar{position:absolute;left:0;top:0;right:0;height:34px;background:rgba(255,253,248,.72);backdrop-filter:blur(14px);
  box-shadow:0 1px 0 rgba(33,30,25,.08);display:flex;align-items:center;gap:22px;padding:0 18px;font-size:14px;color:${ink}}
.bar .gap{flex:1}.bar .tray{display:flex;align-items:center;justify-content:center;gap:5px;min-width:32px;height:24px;padding:0 6px;box-sizing:border-box;border-radius:6px}
.bar .tray.open{background:rgba(33,30,25,.12)}.bar .tray b{font-weight:600;font-size:14px}
.bar svg{display:block}
.caption{z-index:10}
.term{position:absolute;left:150px;top:150px;width:720px;height:390px;border-radius:12px;overflow:hidden;background:${ink};color:#F4EFE3;z-index:3;
  box-shadow:0 40px 90px -30px rgba(70,46,0,.55),0 12px 30px -12px rgba(70,46,0,.35)}
.term .top{height:34px;display:flex;align-items:center;gap:8px;padding:0 14px;background:#2E2A23}
.term .top i{width:12px;height:12px;border-radius:50%;background:#5A544A}
.term .top span{margin-left:10px;font-weight:600;font-size:13px;color:#BDB6A8}
.term .log{padding:22px 26px;font:16px/1.75 ui-monospace,SFMono-Regular,Menlo,monospace;white-space:pre}
.lens{position:absolute;top:58px;display:flex;align-items:center;gap:16px;padding:18px 26px;border-radius:24px;background:${paper};z-index:6;transform:translateX(-50%);
  box-shadow:0 24px 60px -24px rgba(70,46,0,.55),0 0 0 1px rgba(33,30,25,.1)}
.lens:before{content:'';position:absolute;left:50%;top:-8px;width:16px;height:16px;margin-left:-8px;background:${paper};transform:rotate(45deg);border-radius:3px 0 0 0;
  box-shadow:-1px -1px 0 rgba(33,30,25,.1)}
.lens b{font-weight:750;font-size:46px;line-height:1;color:${ink}}
.term .dim{color:#9C958A}.term .ok{color:#8BD39A}.term .you{color:#FFDA61}
</style></head><body>
<div class="win"><iframe src="${win.src}"></iframe></div>
<div class="ring"></div><div class="cursor">${arrow}</div><div class="caption"></div>
</body></html>`

const server = await createServer({
  mode: 'test',
  logLevel: 'error',
  server: { host: '127.0.0.1', port: 0, strictPort: false, hmr: false },
})
let browser
const tmp = mkdtempSync(join(tmpdir(), 'vibemon-readme-'))
try {
  await server.listen()
  const origin = server.resolvedUrls.local[0]
  browser = await chromium.launch({ channel: 'chrome' }).catch(() => chromium.launch())

  // Opens a stage at `scale` device pixels per point and waits for the app.
  async function open(options, scale = 1.25) {
    const context = await browser.newContext({
      viewport: { width: options.width, height: options.height },
      deviceScaleFactor: scale,
      locale: say('en-US', 'ko-KR'),
      timezoneId: options.zone || 'Asia/Seoul',
      permissions: ['clipboard-read', 'clipboard-write'],
    })
    const page = await context.newPage()
    await page.exposeFunction('crewTest', query)
    const url = origin + '__readme_stage__'
    await page.route(url, (route) => route.fulfill({ contentType: 'text/html', body: stage(options) }))
    await page.goto(url)
    const frame = page.frames().find((f) => f !== page.mainFrame())
    await frame.waitForSelector(options.ready)
    await page.mouse.move(-50, -50)
    await page.evaluate(() => (document.querySelector('.cursor').style.display = 'none'))
    return { page, frame }
  }
  const pick = (frame, selector) => frame.locator(selector).first()
  const press = async (frame, selector) => {
    await pick(frame, selector).click()
    await frame.waitForTimeout(250)
  }

  // Opens a page the way one of the app's own buttons would.
  const route = async (frame, to, pane) => {
    await frame.evaluate(
      (detail) => window.dispatchEvent(new CustomEvent('buddy-route', { detail })),
      to,
    )
    await frame.waitForSelector(`.bScroll[data-key^="${pane}:"]`)
  }
  // Picks a palette in Settings and goes back to the board.
  const colour = async (frame, theme) => {
    await press(frame, '.bMe [data-do="pref:general"]')
    await press(frame, '[data-do="palette"]')
    await frame.waitForSelector('dialog .colorGrid')
    await press(frame, `dialog [data-do="theme:${theme}"]`)
    await frame.evaluate(() => document.querySelector('dialog[open]')?.close())
    await press(frame, '.setnav [data-do="board"]')
  }
  // Three products at different points of the same week.
  await query({ op: 'weeks' })
  const { projects } = await query({ op: 'load' })
  const lead = projects.find((p) => p.name === 'framekit').id

  // ---- stills -----------------------------------------------------------
  const still = {
    width: 1326,
    height: 896,
    background: 'linear-gradient(150deg,#FFF3C9 0%,#FFE38A 55%,#FFD65C 100%)',
    win: { x: 48, y: 48, w: 1230, h: 800, src: origin },
    ready: '.boardApp',
  }
  async function shoot(name, prepare, zone) {
    if (one && one !== name) return
    const { page, frame } = await open({ ...still, zone })
    await prepare(frame)
    await frame.waitForTimeout(300)
    await page.screenshot({ path: join(out, name + '.png') })
    await page.context().close()
    console.log('WROTE', name, Math.round(statSync(join(out, name + '.png')).size / 1024) + ' KB')
  }
  if (!only || only === 'stills') {
    await shoot('board', async (f) => {
      await route(f, 'board', 'board')
    })
    await query({ op: 'shell', operation: 'login', value: 'google' })
    if (lang !== 'ko') away = -8 * 60
    await shoot('near', async (f) => {
      // The invented people live on the stand-in's day.
      await f.page().clock.setFixedTime((await query({ op: 'load' })).now * 1000)
      await route(f, 'near', 'near')
      await press(f, '[data-do="nShown:city"]')
      await press(f, '[data-do="nStart"]')
      await press(f, '.nRow[data-key$="0002"]')
      await f.waitForSelector('textarea[data-near]')
    }, say('America/Los_Angeles', 'Asia/Seoul'))
    away = 0
    await query({ op: 'shell', operation: 'logout' })
    await shoot('handoff', async (f) => {
      await route(f, 'project:' + lead, 'project')
    })
    await shoot('compose', async (f) => {
      await route(f, 'home:' + lead, 'home')
    })
    await shoot('card', async (f) => {
      await route(f, 'card', 'card')
    })

    // The small window under a menu bar, the way it opens from the tray icon,
    // in front of the work window, while a draft worth posting waits.
    if (!one) {
      const width = 1120
      const height = 660
      const { page } = await open(
        {
          width,
          height,
          background: 'linear-gradient(160deg,#FFF6D6 0%,#FFE7A1 45%,#FFD866 100%)',
          win: { x: width - 391, y: 44, w: 356, h: 560, r: 14, src: origin + '?window=pop' },
          ready: '.popBoard',
        },
        1.5,
      )
      await page.evaluate(
        ([html, src]) => {
          document.body.insertAdjacentHTML('afterbegin', html)
          document.querySelector('.win').style.zIndex = '2'
          document.body.insertAdjacentHTML(
            'beforeend',
            `<div class="win" style="left:40px;top:112px;width:1230px;height:800px;transform:scale(.6);transform-origin:0 0;z-index:1"><iframe src="${src}"></iframe></div>`,
          )
        },
        [menuBar({ lit: true, count: 1, open: true }), origin],
      )
      await page.waitForFunction(() =>
        [...document.querySelectorAll('iframe')].every((f) =>
          f.contentDocument?.querySelector('.boardApp, .popBoard'),
        ),
      )
      await page.waitForTimeout(400)
      await page.screenshot({ path: join(out, 'menubar.png') })
      await page.context().close()
      console.log('WROTE menubar')
    }

    // Three palettes side by side, from the same screen.
    if (!one) {
      const shots = []
      for (const theme of ['butter', 'cobalt', 'grove']) {
        const { page, frame } = await open(
          {
            ...still,
            width: 1230,
            height: 800,
            win: { x: 0, y: 0, w: 1230, h: 800, r: 0, src: origin },
          },
          1,
        )
        await colour(frame, theme)
        await route(frame, 'home:' + lead, 'home')
        await frame.waitForTimeout(250)
        shots.push((await page.screenshot()).toString('base64'))
        await page.context().close()
      }
      const width = 1500
      const height = 860
      const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 1.1 })
      const page = await context.newPage()
      const card = (data, x, y, z, rot) =>
        `<img src="data:image/png;base64,${data}" style="position:absolute;left:${x}px;top:${y}px;width:820px;border-radius:10px;z-index:${z};transform:rotate(${rot}deg);box-shadow:0 30px 70px -28px rgba(40,28,0,.6),0 0 0 1px rgba(33,30,25,.15)">`
      await page.setContent(
        `<body style="margin:0;width:${width}px;height:${height}px;overflow:hidden;background:linear-gradient(150deg,#FFF3C9,#FFD65C)">` +
          card(shots[2], 640, 150, 1, 3) +
          card(shots[1], 340, 110, 2, -1.5) +
          card(shots[0], 50, 70, 3, -4) +
          '</body>',
      )
      await page.waitForTimeout(200)
      await page.screenshot({ path: join(out, 'palettes.png') })
      await context.close()
      console.log('WROTE palettes')
    }
    // Back to the default palette for anything drawn after this.
    if (!one) {
      const { frame, page } = await open(still)
      await colour(frame, 'butter')
      await page.context().close()
    }
  }

  // ---- moving demo -----------------------------------------------------------
  // Leads with the moment the app is for: an agent ships something, the menu
  // bar slime turns yellow, and the post is already drafted.
  if (!only || only === 'demo') {
    const fps = 20
    const width = 1340
    const options = {
      width,
      height: 940,
      background: 'linear-gradient(150deg,#FFF3C9 0%,#FFE38A 55%,#FFD65C 100%)',
      win: { x: 80, y: 62, w: 1180, h: 770, src: origin },
      ready: '.boardApp',
      caption: { bottom: 34 },
    }
    // One device pixel per point keeps the animation under the size limit.
    const { page, frame } = await open(options, 1)
    await page.evaluate(
      ([bar, src, left, project]) => {
        document.body.insertAdjacentHTML('afterbegin', bar)
        document.querySelector('.win').style.opacity = '0'
        document.body.insertAdjacentHTML(
          'beforeend',
          `<div class="term"><div class="top"><i></i><i></i><i></i><span>${project}</span></div><div class="log"></div></div>` +
            '<div class="lens"></div>' +
            `<div class="win pop" style="left:${left}px;top:44px;width:356px;height:560px;border-radius:14px;opacity:0;z-index:5"><iframe src="${src}"></iframe></div>`,
        )
        document.querySelector('.cursor').style.display = 'block'
      },
      [menuBar(), origin + '?window=pop', width - 391, '~/work/framekit'],
    )
    await page.waitForFunction(() =>
      document.querySelector('.pop iframe').contentDocument?.querySelector('.popBoard'),
    )
    const pop = page.frames().find((f) => f.url().includes('window=pop'))
    const frames = join(tmp, 'frames')
    mkdirSync(frames)
    let count = 0
    let x = 760
    let y = 640
    const file = (i) => join(frames, 'f' + String(i).padStart(5, '0') + '.png')

    // The tray icon: steps while agents work, hops when there is news.
    const tray = { pose: 'rest', eyes: 'front', lit: false, count: 0, open: false }
    const STEP = ['left', 'squash', 'right', 'squash']
    const hop = []
    let working = false
    let beat = 0
    let shown = ''
    const paint = async () => {
      if (hop.length) {
        tray.pose = hop[0][0]
        if (--hop[0][1] <= 0) hop.shift()
      } else if (working) {
        // Two working sessions: a new pose every 420 ms.
        tray.pose = STEP[Math.floor(beat++ / 8) % STEP.length]
        tray.eyes = 'side'
      }
      const html = trayItem(tray)
      if (html !== shown) {
        shown = html
        // The same icon, enlarged under the menu bar, since at README size
        // the menu bar is only a few pixels tall.
        const big =
          slime(tray.pose, tray.eyes, tray.lit, 92) + (tray.count ? `<b>${tray.count}</b>` : '')
        await page.evaluate(
          ([h, b]) => {
            document.querySelector('.tray').outerHTML = h
            const t = document.querySelector('.tray').getBoundingClientRect()
            const lens = document.querySelector('.lens')
            lens.innerHTML = b
            lens.style.left = t.left + t.width / 2 + 'px'
          },
          [html, big],
        )
      }
    }
    const draw = async () => {
      await paint()
      await page.mouse.move(x, y)
      await page.evaluate(
        ([cx, cy]) => {
          const c = document.querySelector('.cursor')
          c.style.left = cx + 'px'
          c.style.top = cy + 'px'
        },
        [x, y],
      )
      await page.screenshot({ path: file(count++) })
    }
    // Repeats the last picture while nothing on screen moves.
    const hold = async (seconds, live = 3) => {
      const total = Math.round(seconds * fps)
      for (let i = 0; i < total; i++)
        if (i < live || working || hop.length) await draw()
        else copyFileSync(file(count - 1), file(count++))
    }
    const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2)
    const glide = async (tx, ty, seconds = 0.7) => {
      const [sx, sy] = [x, y]
      const steps = Math.max(2, Math.round(seconds * fps))
      for (let i = 1; i <= steps; i++) {
        const t = ease(i / steps)
        x = sx + (tx - sx) * t
        y = sy + (ty - sy) * t
        await draw()
      }
    }
    const fade = async (selector, to, steps = 4) => {
      const from = await page.evaluate(
        (s) => +getComputedStyle(document.querySelector(s)).opacity,
        selector,
      )
      for (let i = 1; i <= steps; i++) {
        await page.evaluate(
          ([s, o]) => (document.querySelector(s).style.opacity = String(o)),
          [selector, from + ((to - from) * i) / steps],
        )
        await draw()
      }
    }
    const caption = async (step, text) => {
      for (const o of [0, 0.35, 0.7, 1]) {
        await page.evaluate(
          ([s, t, op]) => {
            const c = document.querySelector('.caption')
            c.innerHTML = `<b>${s}</b>${t}`
            c.style.opacity = String(op)
          },
          [step, text, o],
        )
        await draw()
      }
    }
    // Moves to an element, presses it and keeps drawing while the screen
    // answers. `in` is the app frame, the menu bar window or the stage.
    const tap = async (selector, { dx = 0, dy = 0, after, in: where = frame } = {}) => {
      const box = await where.locator(selector).first().boundingBox()
      await glide(box.x + box.width / 2 + dx, box.y + box.height / 2 + dy)
      await page.evaluate(
        ([cx, cy]) => {
          const r = document.querySelector('.ring')
          r.style.left = cx + 'px'
          r.style.top = cy + 'px'
        },
        [x, y],
      )
      for (const [o, s] of [
        [0.55, 0.5],
        [0.45, 0.8],
      ]) {
        await page.evaluate(
          ([op, sc]) => {
            const r = document.querySelector('.ring')
            r.style.opacity = String(op)
            r.style.transform = `scale(${sc})`
          },
          [o, s],
        )
        await draw()
      }
      if (where !== page) await where.locator(selector).first().click()
      if (after) await where.waitForSelector(after)
      for (const [o, s] of [
        [0.3, 1.1],
        [0.12, 1.35],
        [0, 1.5],
      ]) {
        await page.evaluate(
          ([op, sc]) => {
            const r = document.querySelector('.ring')
            r.style.opacity = String(op)
            r.style.transform = `scale(${sc})`
          },
          [o, s],
        )
        await draw()
      }
    }
    // An invented session, the same project as the draft it leads to.
    const log = [
      [
        'you',
        say(
          '› Make rendering faster: reuse frames that were already converted',
          '› 렌더링 빠르게: 이미 변환한 프레임 다시 쓰기',
        ),
      ],
      [
        'dim',
        say('  Reusing converted frames in the encoder…', '  인코더에서 변환한 프레임을 다시 쓰는 중…'),
      ],
      ['', say('  One video: 100 s → 57 s', '  영상 한 편: 100초 → 57초')],
      ['', '  $ npm test                <span class="ok">✓ 42 passed</span>'],
      ['', '  $ git commit -m "Reuse converted frames"'],
      ['', '  $ git push origin main'],
    ]

    working = true
    await caption(
      '1',
      say('Code with Claude Code or Codex as usual', '평소처럼 Claude Code·Codex로 코딩해요'),
    )
    for (const [kind, line] of log) {
      await page.evaluate(
        ([k, l]) =>
          document
            .querySelector('.term .log')
            .insertAdjacentHTML('beforeend', `<div class="${k}">${l}</div>`),
        [kind, line],
      )
      await hold(0.5)
    }
    // The turn ends, the week is read, and the slime lights up and hops.
    working = false
    Object.assign(tray, { pose: 'rest', eyes: 'up', lit: true, count: 1 })
    hop.push(['squash', 2], ['rest', 3], ['squash', 2], ['rest', 5])
    await caption(
      '2',
      say(
        'Once a day your own AI reads the week. A story turns the slime yellow',
        '하루 한 번 내 AI가 읽고, 알릴 이야기가 있으면 슬라임이 노래져요',
      ),
    )
    await hold(1.5)
    await tap('.tray', { in: page })
    tray.open = true
    await page.evaluate(() => (document.querySelector('.lens').style.display = 'none'))
    await fade('.pop', 1, 3)
    await caption(
      '3',
      say('This week’s post is already written', '이번 주에 올릴 글이 벌써 써져 있어요'),
    )
    await hold(2.2)
    await route(frame, 'home:' + lead, 'home')
    await tap('.popPost [data-do^="idea:"]', { in: pop })
    // Opening the draft clears the signal.
    Object.assign(tray, { open: false, lit: false, count: 0, eyes: 'front' })
    await page.evaluate(() => {
      document.querySelector('.pop').style.opacity = '0'
      document.querySelector('.term').style.display = 'none'
    })
    await fade('.win:not(.pop)', 1, 4)
    await caption(
      '4',
      say(
        'Threads or X opens with the text filled in. You press Post',
        '글이 채워진 Threads·X 글쓰기 창을 열고, 게시는 직접 눌러요',
      ),
    )
    await hold(1.2)
    await tap('.ink [data-do="networkTab:0"]')
    await hold(1)
    await tap('.ink [data-do="networkTab:1"]')
    await hold(0.6)
    await tap('.bFoot [data-do="intent"]', { after: '.bScroll [data-do="wkSent"]' })
    await hold(1.2)
    await tap('.bScroll [data-do="wkSent"]')
    await hold(0.8)
    await frame.waitForSelector('.wkPaste')
    await caption(
      '5',
      say(
        'Then answer one person, read the replies, done for the week',
        '한 사람에게 답하고, 달린 답글을 보면 이번 주는 끝이에요',
      ),
    )
    await hold(2.6)
    await page.context().close()

    const target = join(out, 'demo.png')
    const run = spawnSync(
      'ffmpeg',
      [
        '-y',
        '-loglevel',
        'error',
        '-framerate',
        String(fps),
        '-i',
        join(frames, 'f%05d.png'),
        '-plays',
        '0',
        '-f',
        'apng',
        target,
      ],
      { stdio: 'inherit' },
    )
    if (run.status !== 0) throw Error('ffmpeg could not write the demo')
    console.log('WROTE demo', count, 'frames', Math.round(statSync(target).size / 1024) + ' KB')
  }
} finally {
  await browser?.close()
  await server.close()
  app.stdin.end()
  app.kill()
  rmSync(tmp, { recursive: true, force: true })
}

function cells(pose, eyes) {
  const grid = MARK.map((row) => [...row])
  const w = grid[0].length
  if (eyes !== 'front') {
    const [dx, dy] = eyes === 'side' ? [-2, 0] : [0, -3]
    const pupils = grid.flatMap((row, y) => row.flatMap((c, x) => (c === 'p' ? [[x, y]] : [])))
    for (const [x, y] of pupils) grid[y][x] = 'o'
    for (const [x, y] of pupils) grid[y + dy][x + dx] = 'p'
  }
  if (pose === 'squash') {
    for (const y of [39, 38, 29, 28]) grid.splice(y, 1)
    for (let i = 0; i < 4; i++) grid.unshift(Array(w).fill('.'))
  } else if (pose === 'left' || pose === 'right') {
    const [a, b] = pose === 'left' ? [8, 16] : [30, 38]
    for (const y of [38, 39]) for (let x = a; x < b; x++) grid[y][x] = '.'
  }
  return grid
}

// Plain, it is a template image in the menu bar's own colour. Lit, while a
// draft worth posting waits, it is yellow with a dark outline.
function slime(pose = 'rest', eyes = 'front', lit = false, height = 19) {
  const body = cells(pose, eyes)
  const w = body[0].length + 2 * PAD
  const empty = () => Array(w).fill('.')
  let grid = [
    ...Array.from({ length: PAD }, empty),
    ...body.map((row) => [...Array(PAD).fill('.'), ...row, ...Array(PAD).fill('.')]),
    ...Array.from({ length: PAD }, empty),
  ]
  const h = grid.length
  if (lit) {
    const near = (x, y) => {
      for (let ny = Math.max(0, y - PAD); ny <= Math.min(h - 1, y + PAD); ny++)
        for (let nx = Math.max(0, x - PAD); nx <= Math.min(w - 1, x + PAD); nx++)
          if (grid[ny][nx] !== '.') return true
      return false
    }
    grid = grid.map((row, y) => row.map((c, x) => (c === '.' && near(x, y) ? 'k' : c)))
  }
  const paint = lit ? { '#': '#FFDA61', p: ink, k: ink, o: '#fff' } : { '#': ink, p: ink }
  let rects = ''
  grid.forEach((row, y) => {
    for (let x = 0; x < w;) {
      const fill = paint[row[x]]
      let end = x + 1
      while (end < w && paint[row[end]] === fill) end++
      if (fill) rects += `<rect x="${x}" y="${y}" width="${end - x}" height="1" fill="${fill}"/>`
      x = end
    }
  })
  return `<svg height="${height}" viewBox="0 0 ${w} ${h}" shape-rendering="crispEdges">${rects}</svg>`
}

function menuBar(tray = {}) {
  const wifi = `<svg width="17" height="13" viewBox="0 0 17 13"><path fill="none" stroke="${ink}" stroke-width="1.7" stroke-linecap="round" d="M1.5 4.6a10 10 0 0 1 14 0M4 7.3a6.4 6.4 0 0 1 9 0M6.5 10a2.8 2.8 0 0 1 4 0"/></svg>`
  const battery = `<svg width="26" height="13" viewBox="0 0 26 13"><rect x=".8" y=".8" width="21.5" height="11.4" rx="3.2" fill="none" stroke="${ink}" stroke-opacity=".55" stroke-width="1.3"/><rect x="2.6" y="2.6" width="15" height="7.8" rx="1.8" fill="${ink}"/><path d="M24 4.4v4.2" stroke="${ink}" stroke-opacity=".55" stroke-width="1.6" stroke-linecap="round"/></svg>`
  const menus = say('File Edit View Window', '파일 편집 보기 윈도우').split(' ')
  return `<div class="bar"><b>Vibemon</b>${menus.map((m) => `<span>${m}</span>`).join('')}<span class="gap"></span>
${trayItem({ pose: 'rest', eyes: 'front', ...tray })}${wifi}${battery}<span>${say('Fri 1:31 PM', '12월 18일 (금) 오후 1:31')}</span></div>`
}
