// The widgets of dots on a page, as the app and the phone show them: a closed
// frame with the app's own rules and its own measuring, without a window. The
// drawing itself is checked in tests/contract/dots.test.mjs.
//   node tests/e2e/dots.mjs [folder for pictures]
// E2E_WEBKIT=<path of a WebKit> draws with the engine the Mac app uses.
// E2E_CHROME=1 and E2E_FONT=wide|none are those of tests/e2e/desktop.mjs.
import { chromium, webkit } from 'playwright'
import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { join } from 'node:path'
import { AT, ENGINE, IDS, KEPT, blank, broken, facts, long, older, page as stored, standing } from '../fixtures/dots.mjs'

const out = process.argv[2]
if (out) mkdirSync(out, { recursive: true })
const read = (path) => readFileSync(new URL('../../' + path, import.meta.url), 'utf8')
const helper = read('src-tauri/src/maker/helper.js').replace('const OWN = false', 'const OWN = true')
const drawing = readFileSync(ENGINE + 'dots.js', 'utf8') + readFileSync(ENGINE + 'page.js', 'utf8')
/** The page as `document()` in maker.rs puts it together. */
const page = (id) => `<!doctype html><meta charset="utf-8"><script>${helper}</script>${stored(id).replace('/*DOTS_JS*/', () => drawing)}`
const policy = /pub const POLICY: &str = "([^"]+)"/.exec(read('src-tauri/src/maker.rs'))[1]

const server = createServer((q, a) => {
  const id = /^\/t\/(\w+)/.exec(q.url)?.[1]
  if (id) {
    const at = `http://127.0.0.1:${server.address().port}`
    a.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'content-security-policy': policy.replace(/frame-ancestors .*/, `frame-ancestors ${at}`) })
    return a.end(page(id))
  }
  a.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
  a.end('<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#fffef9}iframe{display:block;border:0}</style><body>')
})
await new Promise((done) => server.listen(0, '127.0.0.1', done))
const origin = `http://127.0.0.1:${server.address().port}/`

const passed = []
const check = (title, value) => {
  assert.ok(value, title)
  passed.push(title)
  console.log('PASS', title)
}
/** What the app does around a frame, in as few words as it can be said. */
const host = () => {
  const told = new Map()
  const seen = new WeakMap()
  addEventListener('message', (e) => {
    const f = [...document.querySelectorAll('iframe')].find((x) => x.contentWindow === e.source)
    if (!f) return
    seen.get(f)?.push(e.data)
    if (e.data.id && told.has(e.data.id)) told.get(e.data.id)(e.data)
  })
  window.put = async (id, width, height) => {
    const f = document.createElement('iframe')
    f.setAttribute('sandbox', 'allow-scripts')
    f.style.cssText = `width:${width}px;height:${height}px`
    f.src = '/t/' + id
    seen.set(f, [])
    document.body.append(f)
    // A computer of GitHub's is slow to start this many frames.
    for (let i = 0; i < 3000 && !seen.get(f).some((x) => x.type === 'tile:ready'); i++) await new Promise((r) => setTimeout(r, 10))
    if (!heard(f, 'tile:ready').length) throw new Error(id + ' never became ready')
    return f
  }
  window.say = (f, data) => f.contentWindow.postMessage(data, '*')
  window.ask = (f, data) =>
    new Promise((done) => {
      const id = 'q' + Math.random()
      told.set(id, done)
      say(f, { ...data, id })
      setTimeout(() => done({ faults: [{ kind: 'error', text: 'no answer', amount: 0 }] }), 30000)
    })
  window.show = (f, payload, { full = false, kept = null, tone = null } = {}) => {
    say(f, { type: 'vibemon:look', vars: {}, tone })
    say(f, { type: 'vibemon:view', full })
    say(f, { type: 'vibemon:data', payload, kept, work: [] })
  }
  window.heard = (f, type) => seen.get(f).filter((x) => x.type === type)
}
/** Words on a page that lie on each other or run out of it. */
const words = () => {
  const all = [...document.querySelectorAll('#say span')].map((x) => {
    const range = document.createRange()
    range.selectNodeContents(x)
    return [x.textContent, range.getBoundingClientRect()]
  })
  const { clientWidth: w, clientHeight: h } = document.getElementById('all')
  const found = all.length ? [] : ['no words']
  for (const [i, [text, a]] of all.entries()) {
    if (a.left < -1 || a.right > w + 1 || a.top < -3 || a.bottom > h + 1) found.push(`outside "${text}"`)
    for (const [other, b] of all.slice(i + 1)) if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > Math.min(a.height, b.height) * 0.35) found.push(`"${text}" on "${other}"`)
  }
  return found
}
const LANGS = ['en', 'ko']
const RECORDS = {
  week: facts, long, blank, older, broken,
  ...Object.fromEntries(['reading', 'signin', 'offline', 'off'].map((s) => [s, (lang) => standing(lang, s)])),
}
const TYPED = {
  todo: (lang) => ({ list: Array.from({ length: 50 }, (_, i) => ({ id: 'x' + i, text: (lang === 'ko' ? '결제 화면에서 환불 버튼이 눌리지 않는 이유를 다시 확인하기 ' : 'Check again why the refund button does not respond ') + i, done: i % 4 === 0 })) }),
  rocket: (lang) => ({ name: lang === 'ko' ? '가격 비교 서비스 관리자 화면 두 번째 판' : 'Price comparison service admin, second edition', date: '2027-01-31' }),
  timer: () => ({ start: AT, long: 1500 }),
  jump: () => ({ best: [123456] }),
}
// The fourth is a page in a large box, which is drawn larger as a whole.
const SIZES = [[317, 168], [280, 168], [650, 168], [280, 200], [398, 260], [520, 700, 1], [1000, 700, 1], [390, 700, 1], [360, 640, 1]]

// The Mac app draws with WebKit. That one takes longer over many frames.
const safari = process.env.E2E_WEBKIT
// The Chrome of GitHub's runners lays a closed frame out at half its size when
// the screen is a doubled one, so it draws at a plain size. It also starts a
// program for every frame, so it gets fewer pages at a time.
let sharp = (process.env.E2E_SHARP ?? '1,1.25,1.5,2').split(',').map(Number)
let most = safari ? 3 : 10
const chrome = () => ((sharp = [1]), (most = 2), chromium.launch({ channel: 'chrome' }))
const engines = [safari ? ['webkit', () => webkit.launch({ executablePath: safari })] : ['chromium', () => (process.env.E2E_CHROME === '1' ? chrome() : chromium.launch().catch(chrome))]]
/** Letters as wide as those of Windows, or those of a computer without
 * Pretendard, which is most of them. */
const letters = {
  wide: () => {
    if (window === top) return
    const face = new CSSStyleSheet()
    face.replaceSync('@font-face{font-family:Pretendard;src:local("Apple SD Gothic Neo Regular"),local("AppleSDGothicNeo-Regular");size-adjust:108%}')
    document.adoptedStyleSheets = [face]
  },
  none: () => {
    if (window === top) return
    addEventListener('DOMContentLoaded', () => {
      for (const sheet of document.styleSheets)
        for (const rule of sheet.cssRules)
          if (rule.style?.fontFamily.includes('Pretendard')) rule.style.fontFamily = rule.style.fontFamily.replace(/["']?Pretendard["']?\s*,\s*/g, '')
    })
  },
}[process.env.E2E_FONT]
const problems = []
try {
  for (const [engine, launch] of engines) {
    const browser = await launch()
    /** At a time of its own. What only reads the words stands still at it. */
    const open = async ({ fixed, ...more } = {}) => {
      const context = await browser.newContext({ viewport: { width: 1000, height: 800 }, deviceScaleFactor: sharp.at(-1), locale: 'en-US', ...more })
      await context.addInitScript(() => {
        // How often it draws, for the checks below.
        if (window === top) return
        const { putImageData } = CanvasRenderingContext2D.prototype
        window.drawn = 0
        window.felt = 0
        addEventListener('pointermove', () => window.felt++, true)
        CanvasRenderingContext2D.prototype.putImageData = function (...x) {
          window.drawn++
          return putImageData.apply(this, x)
        }
      })
      if (letters) await context.addInitScript(letters)
      const p = await context.newPage()
      p.on('pageerror', (e) => problems.push(e.message))
      p.on('console', (m) => m.type() === 'error' && problems.push(m.text()))
      if (fixed) await p.clock.setFixedTime((AT + 30) * 1000)
      else {
        await p.clock.install({ time: (AT + 30) * 1000 })
        await p.clock.resume()
      }
      await p.goto(origin)
      await p.evaluate(host)
      return p
    }

    // ---- everything can be read, at every size ----
    const found = new Map()
    // The measuring waits for a page to settle, so several are asked at once.
    const jobs = sharp.flatMap((deviceScaleFactor) => IDS.map((id) => ({ id, deviceScaleFactor })))
    await Promise.all(
      Array.from({ length: most }, async () => {
        for (let job = jobs.shift(); job; job = jobs.shift()) {
          const { id, deviceScaleFactor } = job
          const p = await open({ deviceScaleFactor, fixed: true })
          const cases = LANGS.flatMap((lang) => Object.entries(RECORDS).flatMap(([name, make]) => (name === 'blank' ? [null] : TYPED[id] && name === 'long' ? [TYPED[id](lang)] : [KEPT[id]?.(lang) ?? null]).map((kept) => ({ lang, name, payload: make(lang), kept }))))
          const wrong = []
          await p.evaluate(async ([id, sizes]) => void (window.all = await Promise.all(sizes.map(([width, height]) => put(id, width, height)))), [id, SIZES])
          const frames = p.frames().slice(1)
          for (const { lang, name, payload, kept } of cases) {
            const measured = await p.evaluate(
              ([sizes, payload, kept]) =>
                Promise.all(
                  all.map(async (f, i) => {
                    show(f, payload, { full: !!sizes[i][2], kept })
                    const { faults } = await ask(f, { type: 'vibemon:measure', look: true })
                    // Those about the app's own look are not meant for a page with a style of its own.
                    return faults.filter((x) => !['lead', 'over', 'wordy', 'round'].includes(x.kind)).map((x) => `${x.kind} "${x.text}" ${x.amount}`)
                  }),
                ),
              [SIZES, payload, kept],
            )
            // The app's measuring does not see words that lie on each other.
            const laid = await Promise.all(frames.map((f) => f.evaluate(words)))
            for (const [i, f] of frames.entries()) {
              const [width, height] = SIZES[i]
              for (const what of [...measured[i], ...laid[i]]) wrong.push([what, `${width}x${height} ${lang} ${name}`])
            }
          }
          for (const [what, where] of wrong) if (!found.has(id + what)) found.set(id + what, `${id} ${where} at ${deviceScaleFactor}: ${what}`)
          await p.close()
        }
      }),
    )
    if (found.size) console.log([...found.values()].slice(0, 60).join('\n'), found.size)
    check(`${engine}: all fifteen read well on a card, in the full view and on a phone`, !found.size)

    // ---- what can be pressed and typed ----
    const p = await open()
    const stage = async (id, kept, { width = 1000, height = 700, full = true, payload = facts('en') } = {}) => {
      await p.evaluate(() => document.querySelectorAll('iframe').forEach((f) => f.remove()))
      await p.evaluate(
        async ([id, width, height, payload, kept, full]) => {
          window.f = await put(id, width, height)
          show(f, payload, { full, kept })
        },
        [id, width, height, payload, kept, full],
      )
      const frame = p.frames().at(-1)
      await frame.waitForFunction(() => window.drawn > 0)
      await p.waitForTimeout(60)
      // A page that has just appeared is drawn before Chrome passes the mouse on
      // to it, and a press made in between reaches nothing. Nobody is that quick.
      for (let i = 0; !(await frame.evaluate(() => window.felt)); i++) {
        if (i > 500) throw new Error(id + ' never felt the mouse')
        await p.mouse.move(width / 2 + (i % 2), height / 2)
        await p.waitForTimeout(10)
      }
      await p.mouse.move(2, 798)
      return frame
    }
    // What a page says arrives a moment after the press.
    const heard = async (type) => {
      await p.waitForTimeout(80)
      return p.evaluate((type) => heard(f, type), type)
    }
    const kept = async () => (await heard('tile:keep')).at(-1)?.kept
    const rowOf = (frame, name) => frame.getByRole('button', { name })
    /** What is looked for, or what was there last on a slow computer. */
    const soon = async (read, is) => {
      let got = await read()
      for (const end = Date.now() + 5000; !is(got) && Date.now() < end; got = await read()) await p.waitForTimeout(50)
      return got
    }

    let w = await stage('todo', null)
    await w.getByLabel('Something to do').fill('  Fix   the refund button ')
    await w.getByLabel('Something to do').press('Enter')
    await w.getByLabel('Something to do').fill('Shorten the intro video')
    await w.getByRole('button', { name: 'Add' }).click()
    let list = (await kept()).list
    check(`${engine}: a thing to do is added by Enter and by its button`, list.length === 2 && list[0].text === 'Fix the refund button' && new Set(list.map((x) => x.id)).size === 2 && list.every((x) => x.done === false))
    check(`${engine}: the field is empty again and still has the typing`, (await w.getByLabel('Something to do').inputValue()) === '')
    await w.getByLabel('Something to do').fill('Half a')
    await w.getByLabel('Something to do').evaluate((x) => x.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true })))
    await p.evaluate((payload) => show(f, payload, { full: true, kept: heard(f, 'tile:keep').at(-1).kept }), { ...facts('en'), at: AT + 60 })
    await p.waitForTimeout(80)
    check(`${engine}: half a word survives a syllable being finished and new records`, (await w.getByLabel('Something to do').inputValue()) === 'Half a' && (await kept()).list.length === 2 && (await w.getByLabel('Something to do').evaluate((x) => x === document.activeElement)))
    await rowOf(w, 'Fix the refund button').click()
    check(`${engine}: a press ticks one off`, (await kept()).list.find((x) => x.text.startsWith('Fix')).done)
    await rowOf(w, 'Shorten the intro video').focus()
    await p.keyboard.press('Enter')
    check(`${engine}: so does the keyboard, and the focus stays on it`, (await kept()).list.every((x) => x.done) && (await w.evaluate(() => document.activeElement.getAttribute('aria-label'))).startsWith('Shorten'))
    check(`${engine}: the focus can be seen`, await w.evaluate(() => getComputedStyle(document.activeElement).outlineStyle === 'solid'))
    if (out) await p.screenshot({ path: join(out, `${engine}-todo-done.png`), clip: { x: 0, y: 0, width: 1000, height: 700 } })
    await rowOf(w, 'Clear the 2 done').click()
    check(`${engine}: what is done can be cleared`, (await kept()).list.length === 0)

    w = await stage('todo', KEPT.todo('en'), { width: 317, height: 168, full: false })
    check(`${engine}: a card has nothing to press or type in`, !(await w.locator('button, input').count()))
    await p.mouse.click(40, 60)
    check(`${engine}: and keeps nothing`, !(await heard('tile:keep')).length)

    w = await stage('turn', null)
    await rowOf(w, 'northlight').click()
    check(`${engine}: pressing a session asks for it to be opened`, (await heard('tile:open')).at(-1)?.id === '0:7')
    check(`${engine}: opening one keeps nothing`, !(await heard('tile:keep')).length)

    w = await stage('rocket', null)
    await w.getByLabel('What launches').pressSequentially('Framekit 1.0')
    check(`${engine}: a name is kept letter by letter, before the field is left`, (await kept())?.name === 'Framekit 1.0' && (await w.getByLabel('What launches').evaluate((x) => x === document.activeElement && x.value === 'Framekit 1.0')))
    await w.getByLabel('Day').fill('2027-01-12')
    check(`${engine}: the day that was chosen stays in its field`, (await w.getByLabel('Day').inputValue()) === '2027-01-12')
    await w.getByLabel('Day').press('Enter')
    check(`${engine}: the rocket keeps a name and a day`, JSON.stringify(await kept()) === JSON.stringify({ name: 'Framekit 1.0', date: '2027-01-12' }) && (await w.locator('#say').innerText()).includes('12 days until Framekit 1.0'))

    w = await stage('timer', null)
    await p.mouse.click(300, 300)
    const pressed = await soon(kept, (k) => k?.start > 0)
    const off = pressed?.start - (await p.evaluate(() => Date.now() / 1000))
    check(`${engine}: a press starts the hourglass (${JSON.stringify(pressed)}, ${off})`, off <= 1 && off > -8)
    await p.clock.fastForward(61_000)
    const left = await soon(() => w.locator('#say').innerText(), (x) => /24 min of focus left/.test(x))
    check(`${engine}: and it goes on by itself (${left})`, /24 min of focus left/.test(left))
    await p.keyboard.press(' ')
    const stopped = await soon(kept, (k) => k?.start === 0)
    check(`${engine}: the space bar stops it (${JSON.stringify(stopped)})`, stopped?.start === 0)

    w = await stage('jump', { best: [2] })
    const before = await w.evaluate(() => window.drawn)
    await p.waitForTimeout(1000)
    const calm = (await w.evaluate(() => window.drawn)) - before
    await p.mouse.move(500, 300)
    await p.mouse.down()
    await p.mouse.up()
    await p.waitForTimeout(1000)
    const quick = (await w.evaluate(() => window.drawn)) - before - calm
    // How many of them a slow computer manages says nothing about the pace.
    check(`${engine}: a widget draws at most ten times a second and a game thirty (${calm}, ${quick})`, calm >= 2 && calm <= 13 && quick >= calm * 1.5 && quick <= 38)
    await w.waitForFunction(() => /Press to go again/.test(document.getElementById('say').innerText), null, { timeout: 30000 })
    await p.waitForTimeout(150)
    check(`${engine}: the best round is kept when it ends by itself`, (await kept())?.best[0] > 2)
    check(`${engine}: words drawn on the page are real words`, (await w.locator('#say span').first().innerText()).length > 3 && (await w.evaluate(() => document.documentElement.lang)) === 'en')

    // ---- when it stands still ----
    w = await stage('campfire', null, { width: 317, height: 170, full: false })
    await p.evaluate(() => (f.style.marginTop = '3000px'))
    await p.waitForTimeout(400)
    const away = await w.evaluate(() => window.drawn)
    await p.waitForTimeout(900)
    check(`${engine}: nothing is drawn out of sight`, (await w.evaluate(() => window.drawn)) === away)
    await p.evaluate((payload) => show(f, payload), { ...facts('en'), streak: { days: 44, today: true } })
    await p.waitForTimeout(200)
    check(`${engine}: but new records are`, (await w.evaluate(() => window.drawn)) > away && (await w.locator('#say').innerText()).includes('44'))

    const picture = await p.evaluate(async () => (await ask(f, { type: 'vibemon:picture' })).html)
    check(`${engine}: its picture has the dots and the words and runs nothing`, /<img[^>]+src="data:image/.test(picture) && picture.includes('44 days') && !/<script|<canvas|<button/.test(picture))
    // A colleague or the phone may show it in a box of another size.
    const bare = await p.evaluate(async (html) => {
      const f = document.createElement('iframe')
      f.style.cssText = 'width:350px;height:170px'
      f.srcdoc = html
      document.body.append(f)
      await new Promise((done) => (f.onload = done))
      const { left, top, right, bottom } = f.contentDocument.querySelector('img.dots').getBoundingClientRect()
      f.remove()
      return [left, top, right, bottom]
    }, picture)
    check(`${engine}: and fills its box`, bare.join() === '0,0,350,170')
    if (out) writeFileSync(join(out, `${engine}-still.html`), picture)
    await p.close()

    const calmer = await open({ reducedMotion: 'reduce' })
    const quiet = await calmer.evaluate(
      async ([payload, kept]) => {
        const all = await Promise.all(['campfire', 'timer'].map((id) => put(id, 317, 168)))
        show(all[0], payload)
        show(all[1], payload, { kept })
      },
      [facts('en'), KEPT.timer()],
    )
    assert.equal(quiet, undefined)
    await calmer.waitForTimeout(300)
    const shot = async (n) => {
      const frame = calmer.frames()[n]
      return frame.evaluate(() => document.querySelector('canvas').toDataURL())
    }
    const [fire, glass] = [await shot(1), await shot(2)]
    await calmer.waitForTimeout(2300)
    check(`${engine}: with less movement asked for, the fire stands still and only the time goes on`, (await shot(1)) === fire && (await shot(2)) !== glass)
    await calmer.close()

    if (out) {
      const q = await open()
      for (const lang of LANGS)
        for (const [name, width, height, full, across] of [['card', 317, 168, false, 3], ['full', 1000, 700, true, 1], ['phone', 390, 700, true, 1]])
          for (const id of name === 'card' ? [null] : IDS) {
            await q.setViewportSize({ width: across * (width + 6), height: name === 'card' ? 5 * (height + 6) : height })
            await q.evaluate(
              async ([ids, width, height, full, payload, kept]) => {
                document.body.replaceChildren()
                document.body.style.cssText = 'display:flex;flex-wrap:wrap;gap:6px'
                const all = await Promise.all(ids.map((id) => put(id, width, height)))
                all.forEach((f, i) => show(f, payload, { full, kept: kept[i] }))
              },
              [id ? [id] : IDS, width, height, full, facts(lang), (id ? [id] : IDS).map((x) => KEPT[x]?.(lang) ?? null)],
            )
            await q.waitForTimeout(500)
            await q.screenshot({ path: join(out, `${engine}-${lang}-${name}${id ? '-' + id : ''}.png`) })
          }
      await q.close()
    }
    await browser.close()
  }
  assert.deepEqual(problems, [])
  console.log(`${passed.length} checks passed`)
} finally {
  server.close()
}
process.exit()
