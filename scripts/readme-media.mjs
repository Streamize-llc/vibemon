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
import { jumps, notes, roads } from './readme-art.mjs'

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
    // The stand-in's day is a Friday, and proposals come on Monday morning.
    for (const p of data.value?.projects ?? []) for (const o of p.content.offers) o.made -= 4 * 86400 + 6 * 3600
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
// (src-tauri/src/sample.rs).
const MARK = [
  ...readFileSync('src-tauri/src/sample.rs', 'utf8').matchAll(/^\s*"([.#op]{46})",$/gm),
].map((m) => [...m[1]])
if (MARK.length !== 40) throw Error('The slime grid in sample.rs changed shape')
const PAD = 2

const trayItem = ({ lit, count, open }) =>
  `<span class="tray${open ? ' open' : ''}">${slime(lit)}${count ? `<b>${count}</b>` : ''}</span>`

// What the invented products show: the cover of a proposal, a still of the film
// and, while it is being made, the moments the tool looked at.
const words = say(['Left or right?', 'Watch both', 'Right made it'], ['왼쪽? 오른쪽?', '둘 다 가 봤어요', '오른쪽만 살았어요'])
let wall = ''
function picture(path) {
  const name = path.split('/').filter(Boolean)
  if (name.at(-1) === 'look.jpg') {
    const moments = [0.06, 0.2, 0.34, 0.5, 0.62, 0.74, 0.86, 0.97]
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2200 960" width="2200" height="960">${moments
      .map((t, i) => roads(t, words).replace('<svg ', `<svg x="${i * 275 + 2}" `).replace('width="1080" height="1920"', 'width="270" height="480"'))
      .join('')}</svg>`.replace('0 0 2200 960" width="2200" height="960"', '0 0 2200 480" width="2200" height="480"')
  }
  if (name.at(-1) === wall + '.jpg') return notes(say('that thing', '그거'))
  if (/^0*a[01f]$/.test(name[0])) return jumps(say('How many?', '몇 번?'))
  return name.length > 1 && name.at(-1) === 'cover.jpg' ? roads(0.1, words) : roads(0.3)
}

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
    await page.route('http://made.localhost/**', (route) => {
      const path = new URL(route.request().url()).pathname
      return route.fulfill({ contentType: 'image/svg+xml', body: picture(path) })
    })
    const url = origin + '__readme_stage__'
    await page.route(url, (route) => route.fulfill({ contentType: 'text/html', body: stage(options) }))
    await page.goto(url)
    const frame = page.frames().find((f) => f !== page.mainFrame())
    await frame.waitForSelector(options.ready)
    // There is no film to play, so the player would only show that it waits.
    await frame.addStyleTag({ content: 'video::-webkit-media-controls{display:none!important}' })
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
    await route(frame, 'board', 'board')
  }
  // Three products at different points of the same week.
  await query({ op: 'contents' })
  const { projects } = await query({ op: 'load' })
  wall = projects.flatMap((p) => p.content.offers).find((o) => o.back === 'drawing').id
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
    await shoot('content', async (f) => {
      await route(f, 'content', 'content')
      await f.waitForSelector('.ctCard img')
    })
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
  // The whole way once: three ideas on Monday, one is picked, the person's own
  // tool makes it, it is watched to the end, posted, and what came of it.
  if (!only || only === 'demo') {
    const fps = 20
    await query({ op: 'contentStep', step: 0 })
    const options = {
      width: 1340,
      height: 940,
      background: 'linear-gradient(150deg,#FFF3C9 0%,#FFE38A 55%,#FFD65C 100%)',
      win: { x: 55, y: 34, w: 1230, h: 800, src: origin },
      ready: '.boardApp',
      caption: { bottom: 30 },
    }
    // One device pixel per point keeps the animation under the size limit.
    const { page, frame } = await open(options, 1)
    await route(frame, 'content', 'content')
    await frame.waitForSelector('.ctCard img')
    await page.evaluate(() => (document.querySelector('.cursor').style.display = 'block'))
    const frames = join(tmp, 'frames')
    mkdirSync(frames)
    let count = 0
    let x = 760
    let y = 470
    const file = (i) => join(frames, 'f' + String(i).padStart(5, '0') + '.png')
    const draw = async () => {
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
        if (i < live) await draw()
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
    // answers.
    const tap = async (selector, { after, press = true } = {}) => {
      const target = frame.locator(selector).first()
      const box = await target.boundingBox()
      await glide(box.x + box.width / 2, box.y + box.height / 2)
      await page.evaluate(
        ([cx, cy]) => {
          const r = document.querySelector('.ring')
          r.style.left = cx + 'px'
          r.style.top = cy + 'px'
        },
        [x, y],
      )
      const ring = async (list) => {
        for (const at of list) {
          await page.evaluate(([op, sc]) => {
            const r = document.querySelector('.ring')
            r.style.opacity = String(op)
            r.style.transform = `scale(${sc})`
          }, at)
          await draw()
        }
      }
      await ring([
        [0.55, 0.5],
        [0.45, 0.8],
      ])
      if (press) await target.click()
      if (after) await frame.waitForSelector(after)
      await ring([
        [0.3, 1.1],
        [0.12, 1.35],
        [0, 1.5],
      ])
    }
    const step = async (n) => {
      await query({ op: 'contentStep', step: n })
      await frame.evaluate(() => window.dispatchEvent(new CustomEvent('buddy-refresh', { detail: 'content' })))
    }

    await caption('1', say('Monday: three ideas for your products, covers already made', '월요일, 내 제품으로 만들 제안 세 개가 표지까지 만들어져 와요'))
    await hold(2.4)
    await tap('.ctCard >> nth=2 >> [data-do^="ctMake:"]', { after: '.ctSteps' })
    await caption('2', say('Pick one. Your own Claude Code or Codex makes it from the real product', '하나를 고르면 내 Claude Code나 Codex가 진짜 제품으로 만들어요'))
    await hold(1.1)
    for (const n of [1, 2, 3, 4]) {
      await step(n)
      await frame.waitForTimeout(250)
      await hold(n > 2 ? 1.1 : 0.7)
    }
    await step(5)
    const made = (await query({ op: 'load' })).projects.flatMap((p) => p.content.pieces).find((p) => p.stage === 'ready')
    await route(frame, 'ctOpen:' + made.id, 'content')
    await frame.waitForSelector('video.ctMedia')
    await frame.evaluate(() => document.querySelector('.boardApp .toast, [role=status].toast')?.remove())
    await frame.waitForTimeout(300)
    await caption('3', say('Watch it to the end. Say in your own words what to change', '끝까지 보고, 고칠 곳은 말로 해요'))
    await hold(0.6)
    await tap('video.ctMedia', { press: false })
    // The film itself, drawn picture by picture in the place of the player.
    await frame.evaluate(() => {
      const v = document.querySelector('video.ctMedia')
      const img = document.createElement('img')
      img.className = v.className
      img.style.cssText = v.style.cssText
      v.replaceWith(img)
    })
    const film = 4.6 * 10
    for (let i = 0; i <= film; i++) {
      await frame.evaluate(async (src) => {
        const img = document.querySelector('img.ctMedia')
        img.src = src
        await img.decode()
      }, 'data:image/svg+xml;base64,' + Buffer.from(roads(i / film, words)).toString('base64'))
      await draw()
      copyFileSync(file(count - 1), file(count++))
    }
    await hold(0.7)
    await tap('[data-do^="ctPost:"]', { after: '.ctPlaces' })
    await caption('4', say('Post it when you like it. Nothing goes out without you', '마음에 들면 올려요. 승인 없이는 아무것도 올라가지 않아요'))
    await hold(2.2)
    await tap('.bTabs [data-do="content:out"]', { after: '.ctBars' })
    await caption('5', say('How far it went goes into next Monday’s ideas', '얼마나 퍼졌는지가 다음 월요일 제안에 반영돼요'))
    await hold(2.8)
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

// Plain, it is a template image in the menu bar's own colour. Lit, while a
// draft worth posting waits, it is yellow with a dark outline.
function slime(lit = false, height = 19) {
  const body = MARK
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
${trayItem(tray)}${wifi}${battery}<span>${say('Fri 1:31 PM', '12월 18일 (금) 오후 1:31')}</span></div>`
}
