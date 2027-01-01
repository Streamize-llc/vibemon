// Shows a dot widget on a page: on a card of a board, in its full view and on
// a phone. The dots go on a canvas and the words over it stay real words. It
// is put in after `dots.js`, and the widget's own file follows in a script of
// its own. The terminal does without this file.
;(() => {
  'use strict'
  /** A picture begins as if it had been moving for this long. */
  const LEAD = 3
  /** Milliseconds between two pictures: as a rule, in a game, and for what
   * only counts on where nothing may move. */
  const [CALM, QUICK, COUNT] = [100, 33, 1000]
  const CSS = `*{box-sizing:border-box}html,body{margin:0;height:100%}
body{display:flex;flex-direction:column;overflow:hidden;font:500 13px/1.4 Pretendard,-apple-system,BlinkMacSystemFont,"Apple SD Gothic Neo","Segoe UI","Malgun Gothic",sans-serif;word-break:keep-all}
#all{position:relative;flex:1 1 0;min-height:0;overflow:hidden}
.dots{position:absolute;left:0;top:0;display:block;image-rendering:pixelated}
img.dots{top:0!important;width:100%!important;height:100%!important}
#say{position:absolute;inset:0;background:linear-gradient(#0000,#0000)}
#say span{position:absolute;white-space:pre;letter-spacing:-.01em}
#press button{position:absolute;margin:0;border:0;padding:0;background:none;cursor:pointer;touch-action:manipulation;-webkit-tap-highlight-color:#0000}
#press button.row:hover{background:#0000000f}
#press button:focus{outline:0}
#press button:focus-visible{outline:3px solid #241f16;outline-offset:-3px;box-shadow:inset 0 0 0 5px #fff7dc}
#form{flex:none;display:flex;flex-wrap:wrap;gap:10px 12px;align-items:end;padding:12px 30px 18px}
#form:empty{display:none}
#form label{flex:1 1 180px;max-width:520px;min-width:0;display:flex;flex-direction:column;gap:5px;font-weight:650}
#form label.date{flex:0 1 180px}
#form input{width:100%;min-width:0;height:40px;margin:0;border:0;border-radius:0;padding:0 12px;font:500 15px/1.3 inherit;font-family:inherit;color:#241f16;background:#fffdf6;-webkit-appearance:none;appearance:none}
#form input::placeholder{color:#6f675b;opacity:1}
#form button{flex:none;height:40px;border:0;border-radius:0;padding:0 18px;font:650 15px/1 inherit;font-family:inherit;color:#241f16;background:#ffd84f;cursor:pointer}
#form :focus-visible{outline:3px solid #241f16;outline-offset:-3px}
@media (max-width:479px){#form{padding:10px 20px 16px;gap:10px}#form label{flex-basis:130px}#form label.date{flex:1 1 130px}#form input,#form button{height:46px;font-size:16px}}`
  const root = document.documentElement
  const post = (type, more) => parent.postMessage({ type, ...more }, '*')
  const full = () => root.classList.contains('full')
  const make = (tag, more) => Object.assign(document.createElement(tag), more)
  const now = () => performance.now()

  let ko = false
  let given = false
  /** How long the widget has been moving, in seconds. It stops with it. */
  let time = LEAD
  let last = now()
  let sheet = null

  // ---- one picture ----------------------------------------------------------
  const box = make('div', { id: 'all' })
  const canvas = make('canvas', { className: 'dots' })
  canvas.setAttribute('aria-hidden', 'true')
  // Behind the words is a picture, and the app is told so: whether they can be
  // read on it is looked at where the dots are known (tests/contract/dots).
  const says = make('div', { id: 'say' })
  const press = make('div', { id: 'press' })
  const form = make('div', { id: 'form' })
  const g = canvas.getContext('2d')
  const pen = document.createElement('canvas').getContext('2d')
  let [dot, family, image, pixels] = [3.5, '', null, null]
  /** How much of the row on top does not fit into the page, in pixels. */
  let spare = 0
  const size = (o) => (o?.head ? 5 : 3.55) * dot
  const weight = (o) => (o?.bold ? 700 : 500)
  // Measuring is slow and most words stay, so each is measured once.
  const widths = new Map()
  const wide = (text, o) => {
    const key = `${o?.head ? 1 : 0}${o?.bold ? 1 : 0}${text}`
    let w = widths.get(key)
    if (w === undefined) {
      pen.font = `${weight(o)} ${size(o)}px ${family}`
      w = (pen.measureText(text).width * 1.01) / dot
      if (widths.size > 3000) widths.clear()
      widths.set(key, w)
    }
    return w
  }
  Dots.ruler(wide)
  const show = (w, h) => {
    if (!image || canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
      image = g.createImageData(w, h)
      pixels = new Uint32Array(image.data.buffer)
    }
    canvas.style.width = `${w * dot}px`
    canvas.style.height = `${h * dot}px`
    canvas.style.top = `${-spare}px`
    const { dots } = sheet
    for (let i = 0; i < dots.length; i++) {
      const c = dots[i]
      pixels[i] = 0xff000000 | ((c & 255) << 16) | (c & 0xff00) | (c >> 16)
    }
    g.putImageData(image, 0, 0)
  }
  let written = ''
  const write = (words, W, H) => {
    const key = JSON.stringify([words, dot, spare, W, H])
    if (key === written) return
    written = key
    // In parts of the whole, so that a picture of the page fits a box of
    // another width.
    const part = (px, all) => `${((px * 100) / all).toFixed(2)}%`
    says.replaceChildren(
      ...words.map((o) => {
        const e = make('span', { textContent: o.text })
        e.style.cssText = `color:${o.c};font-weight:${weight(o)};font-size:${size(o).toFixed(2)}px;line-height:${(o.head ? sheet.top : sheet.line) * dot}px;top:${part(o.y * dot - spare, H)};${o.end ? `right:${(100 - (o.x * dot * 100) / W).toFixed(2)}%` : `left:${part(o.x * dot, W)}`}`
        return e
      }),
    )
  }
  const hex = (c) => '#' + c.toString(16).padStart(6, '0')
  let ground = ''
  /** The page stands on the colour on top, which the phone goes on with above
   * it, and the fields on the one below. */
  const stand = () => {
    const { dots, w, h } = sheet
    const [over, under] = full() ? [hex(dots[0]), hex(dots[(h - 1) * w])] : ['', '']
    if (over + under === ground) return
    ground = over + under
    document.body.style.background = over
    form.style.background = under
    const [r, green, b] = [1, 3, 5].map((i) => (parseInt(under.slice(i, i + 2), 16) / 255) ** 2.2)
    form.style.color = under && 0.2126 * r + 0.7152 * green + 0.0722 * b > 0.2 ? '#241f16' : '#fff7dc'
  }
  function paint() {
    const [W, H] = [box.clientWidth, box.clientHeight]
    if (!W || !H || !given || !Dots.has()) return
    const big = full()
    const phone = big && innerWidth < 480
    const ratio = globalThis.devicePixelRatio || 1
    // A dot is a whole number of the screen's own, so all are equally wide.
    // What is left over is cut off at the right and on top, where there is
    // nothing but ground. Words often stand right at the bottom.
    const d = Math.max(1, Math.round(Math.min(big ? (phone ? 5 : 6) : 3.5, W / 24, H / 24) * ratio)) / ratio
    const letters = getComputedStyle(document.body).fontFamily
    if (d !== dot || letters !== family) widths.clear()
    ;[dot, family] = [d, letters]
    const [w, h] = [W, H].map((x) => Math.max(24, Math.ceil(x / d - 0.05)))
    Dots.clock(Date.now() / 1000)
    try {
      sheet = Dots.paint(w, h, { t: time, line: 5, top: 7, pad: 5, edge: big ? 6 : 3.5, still: still.matches, phone })
    } catch (why) {
      says.replaceChildren(make('span', { textContent: ko ? '그리지 못했어요' : 'This could not be drawn', style: 'left:16px;top:14px;font-size:15px;color:#241f16;background:#fff7dc;padding:2px 6px' }))
      written = ''
      throw why
    }
    spare = Math.max(0, Math.floor((h * d - H) * ratio + 0.01) / ratio)
    show(w, h)
    write(sheet.words, W, H)
    reach(big ? sheet.taps : [])
    stand()
  }

  // ---- what can be pressed --------------------------------------------------
  let reached = ''
  function reach(taps) {
    const key = JSON.stringify([taps, sheet.w, sheet.h, dot, spare, box.clientWidth, box.clientHeight])
    if (key === reached) return
    reached = key
    const at = document.activeElement?.closest?.('#press button')?.dataset.tap
    press.replaceChildren(
      ...taps.map((a) => {
        const e = make('button', { type: 'button' })
        e.dataset.tap = a.id
        // One that is the whole picture is said in the widget's own words.
        const all = a.w >= sheet.w && a.h >= sheet.h
        if (!all) e.className = 'row'
        const name = a.name || Dots.press() || Dots.name()
        e.setAttribute('aria-label', name)
        if (!all) e.title = name
        const top = Math.max(0, a.y * dot - spare)
        e.style.cssText = `left:${a.x * dot}px;top:${top}px;width:${Math.min(a.w * dot, box.clientWidth - a.x * dot)}px;height:${Math.min((a.y + a.h) * dot - spare, box.clientHeight) - top}px`
        return e
      }),
    )
    if (at !== undefined) [...press.children].find((e) => e.dataset.tap === at)?.focus({ preventScroll: true })
  }
  let kept = ''
  /** Tells the app what the widget keeps now. Only the full view may. */
  const keep = () => {
    const next = JSON.stringify(Dots.kept())
    if (next === kept) return
    kept = next
    if (full()) post('tile:keep', { kept: JSON.parse(next) })
  }
  const after = (got) => {
    keep()
    if (got?.open && full()) post('tile:open', { id: got.open })
    fields()
    paint()
    go()
  }
  const tap = (id) => {
    if (!full() || !given) return
    Dots.clock(Date.now() / 1000)
    after(Dots.tap(id, time + Math.min(0.1, (now() - last) / 1000)))
  }
  // A game answers as soon as it is touched. Anything else waits for the whole
  // press, so that a finger can still slide off it.
  press.addEventListener('pointerdown', (e) => {
    const b = e.target.closest('button')
    if (b && Dots.plays() && e.button === 0) tap(b.dataset.tap)
  })
  press.addEventListener('click', (e) => {
    const b = e.target.closest('button')
    if (b && !Dots.plays()) tap(b.dataset.tap)
  })
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || ![' ', 'Enter', 'ArrowUp'].includes(e.key)) return
    const from = e.target instanceof Element ? e.target : document.body
    if (from.closest('#form')) return
    const own = from.closest('#press button')
    const { children } = press
    // With one thing to press, it need not be chosen first.
    const b = own ?? (children.length === 1 ? children[0] : null)
    if (!b || (e.key === 'ArrowUp' && !Dots.plays())) return
    e.preventDefault()
    if (!e.repeat) tap(b.dataset.tap)
  })

  // ---- what can be typed ----------------------------------------------------
  let asked = ''
  const inputs = () => [...form.querySelectorAll('input')]
  /** A field called "add" takes something new each time and has a button. Any
   * other shows what is kept, and takes a change as it is typed. */
  const put = (input) => {
    const { id } = input.dataset
    const before = JSON.stringify(Dots.kept())
    const got = Dots.put(id, input.value)
    if (id === 'add' && JSON.stringify(Dots.kept()) !== before) input.value = ''
    after(got)
  }
  function fields() {
    // A hint may name a day of this year.
    Dots.clock(Date.now() / 1000)
    const list = full() && given ? Dots.form() : []
    const key = JSON.stringify([ko, list.map(({ value, ...f }) => f)])
    if (key !== asked) {
      asked = key
      const from = document.activeElement
      const [at, typed] = [from?.dataset?.id, new Map(inputs().map((x) => [x.dataset.id, x.value]))]
      form.replaceChildren(
        ...list.flatMap((f) => {
          const label = make('label', { textContent: f.label, className: f.kind })
          const input = make('input', { type: f.kind, placeholder: f.hint, maxLength: f.max, autocomplete: 'off', spellcheck: false, enterKeyHint: 'done' })
          input.dataset.id = f.id
          // What is being typed stays, also when the words around it change.
          if (f.id === 'add' || f.id === at) input.value = typed.get(f.id) ?? ''
          input.addEventListener('keydown', (e) => {
            // Enter also ends a Korean syllable that is still being typed.
            if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) put(input)
          })
          // Letter by letter, because a phone closes the page without leaving
          // the field first. A day is only one once all of it is there.
          if (f.id !== 'add') for (const type of f.kind === 'date' ? ['change'] : ['input', 'change']) input.addEventListener(type, () => put(input))
          label.append(input)
          if (f.id !== 'add') return [label]
          const add = make('button', { type: 'button', textContent: ko ? '추가' : 'Add' })
          add.addEventListener('click', () => (input.value.trim() ? put(input) : input.focus()))
          return [label, add]
        }),
      )
      if (at) inputs().find((x) => x.dataset.id === at)?.focus({ preventScroll: true })
    }
    for (const f of list) {
      const input = inputs().find((x) => x.dataset.id === f.id)
      if (input && f.id !== 'add' && input !== document.activeElement && input.value !== f.value) input.value = f.value
    }
  }

  // ---- when it is drawn -----------------------------------------------------
  const still = matchMedia('(prefers-reduced-motion: reduce)')
  let seen = true
  let [timer, frame] = [0, 0]
  const stop = () => {
    clearTimeout(timer)
    cancelAnimationFrame(frame)
    timer = frame = 0
  }
  const moves = () => !still.matches || Dots.playing()
  const pace = () => (Dots.playing() ? QUICK : still.matches ? COUNT : CALM)
  /** Draws on while it is on screen. Out of sight there is no next turn, and
   * new records are drawn when they come. */
  function go() {
    stop()
    if (!given || !seen || document.hidden || !Dots.has()) return
    // A little early, because the screen's next turn is waited for as well.
    timer = setTimeout(() => (frame = requestAnimationFrame(turn)), Math.max(0, pace() - 12 - (now() - last)))
  }
  function turn() {
    const at = now()
    // What was away for a while goes on where it was.
    if (moves()) time += Math.min(0.25, (at - last) / 1000)
    last = at
    paint()
    // A game may end by itself, with something to keep.
    if (Dots.plays()) keep()
    go()
  }
  const again = () => {
    paint()
    go()
  }
  addEventListener('message', (e) => {
    const d = e.data
    if (d?.type !== 'vibemon:data' || !d.payload) return
    Dots.feed(d.payload, d.kept ?? {})
    kept = JSON.stringify(Dots.kept())
    ko = d.payload.lang === 'ko'
    root.lang = ko ? 'ko' : 'en'
    given = true
    fields()
    again()
  })
  addEventListener('DOMContentLoaded', () => {
    document.head.append(make('style', { textContent: CSS }))
    box.append(canvas, says, press)
    document.body.append(box, form)
    addEventListener('resize', again)
    document.addEventListener('visibilitychange', again)
    still.addEventListener('change', again)
    // The app makes it a full view by the page's class.
    new MutationObserver(() => (fields(), again())).observe(root, { attributeFilter: ['class'] })
    new ResizeObserver(again).observe(box)
    new IntersectionObserver((all) => {
      seen = all[all.length - 1].isIntersecting
      go()
    }).observe(root)
    // Words are measured again once the letters they are drawn in are there.
    document.fonts?.ready.then(() => (widths.clear(), again()))
    document.fonts?.addEventListener?.('loadingdone', () => (widths.clear(), again()))
    post('tile:ready')
  })
})()
