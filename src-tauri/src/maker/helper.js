(() => {
  // The frame has no network. These would be a way around that, so they go
  // before any of the plugin's own code runs.
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCIceTransport', 'WebTransport', 'WebSocket', 'EventSource', 'Worker', 'SharedWorker'])
    try {
      Object.defineProperty(globalThis, name, { value: undefined, configurable: false, writable: false })
    } catch {}
  const host = parent
  const send = (type, more) => host.postMessage({ type, ...more }, '*')
  // Pages written before they could keep things ask for these and get an
  // error here, which would stop the rest of their script.
  for (const name of ['localStorage', 'sessionStorage'])
    try {
      const held = new Map()
      const store = { getItem: (k) => held.get(String(k)) ?? null, setItem: (k, v) => void held.set(String(k), String(v)), removeItem: (k) => void held.delete(String(k)), clear: () => held.clear() }
      Object.defineProperty(globalThis, name, { value: store, configurable: false })
    } catch {}
  const errors = []
  const note = (text) => errors.push(String(text || 'error').slice(0, 160))
  // Of a page in a closed frame the Mac's engine says "Script error." and no
  // more. So what drawing the records throws is noted on its way out.
  const MASKED = 'Script error.'
  const [listen, forget, noted] = [addEventListener.bind(globalThis), removeEventListener.bind(globalThis), new WeakMap()]
  const told = (run) => {
    if (!noted.has(run))
      noted.set(run, (e) => {
        try {
          return run.call(globalThis, e)
        } catch (why) {
          note(why?.message && `${why.name}: ${why.message}`)
          throw why
        }
      })
    return noted.get(run)
  }
  globalThis.addEventListener = (type, run, more) => listen(type, type === 'message' && typeof run === 'function' ? told(run) : run, more)
  globalThis.removeEventListener = (type, run, more) => forget(type, (type === 'message' && noted.get(run)) || run, more)
  // A script that stops before the page is ready says why when it runs as a
  // module. That is only done when the app asks what is wrong with the page.
  const mine = document.currentScript
  let again = false
  const replay = () => {
    if (again || !errors.length || errors.some((x) => x !== MASKED)) return
    again = true
    for (const from of document.querySelectorAll('script:not([src]):not([type])')) {
      if (from === mine) continue
      const twin = document.createElement('script')
      twin.type = 'module'
      twin.textContent = from.textContent
      document.documentElement.append(twin)
    }
  }
  let pointing = false
  // A page in the person's own style may name its colours as the app does.
  // Then its own stay.
  const OWN = false
  let names = null
  const dress = (vars) => {
    const root = document.documentElement
    names ??= Object.keys(vars).filter((k) => !OWN || !getComputedStyle(root).getPropertyValue(k).trim())
    for (const k of names) root.style.setProperty(k, vars[k])
  }
  // The full view scrolls, so only its sides can cut something off.
  const tall = () => document.documentElement.classList.contains('full')
  const phone = () => tall() && innerWidth < 480
  addEventListener('error', (e) => note(e.message))
  addEventListener('unhandledrejection', (e) => note(e.reason?.message))
  const numbers = (c) => (c.match(/[\d.]+/g) || []).map(Number)
  const light = (c) => {
    const [r, g, b] = c.map((x) => ((x /= 255) <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }
  // The flat colour behind an element, or nothing when a picture or a blend
  // is behind it and only eyes can judge.
  const behind = (el) => {
    for (let a = el; a; a = a.parentElement) {
      const s = getComputedStyle(a)
      if (s.backgroundImage !== 'none') return null
      const c = numbers(s.backgroundColor)
      if (c.length === 3 || c[3] === 1) return c.slice(0, 3)
      if (c[3] > 0) return null
    }
    return [255, 255, 255]
  }
  // On a page of dots the words stand on a picture: the colours of its dots
  // behind this place.
  const dotted = (sheet, left, top, right, bottom) => {
    const box = sheet.getBoundingClientRect()
    const at = (n, most) => Math.max(0, Math.min(most, Math.round((n * sheet.width) / box.width)))
    const [x, y] = [at(left - box.left, sheet.width - 1), at(top - box.top, sheet.height - 1)]
    const { data } = sheet.getContext('2d').getImageData(x, y, Math.max(1, at(right - box.left, sheet.width) - x), Math.max(1, at(bottom - box.top, sheet.height) - y))
    return Array.from({ length: data.length / 4 }, (_, i) => [...data.slice(i * 4, i * 4 + 3)])
  }
  // The colour the page stands on, so that what is around it on a phone can
  // take it on.
  let ground = ''
  const stand = () => {
    if (!tall() || !document.body) return
    const c = [document.body, document.documentElement].map((el) => numbers(getComputedStyle(el).backgroundColor)).find((c) => c.length === 3 || c[3] === 1)
    const back = c ? `rgb(${c.slice(0, 3).join(', ')})` : ''
    if (back && back !== ground) send('tile:ground', { back: (ground = back) })
  }
  // On a board the page takes the colours of the box it is in. Each of its
  // colours moves to the family's by how light it is, and what is red stays
  // red. A page in the app's own look only gets the box's variables.
  let tone = null
  let worn = ''
  let turns = 0
  const mix = (a, b, part) => a.map((x, i) => x + (b[i] - x) * part)
  const unit = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
  const steps = (from, t) => {
    const [G, I, A, B, C] = [t.g, t.k, t.a, t.b, t.c].map(unit)
    const at = (c) => 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
    const L = Math.min(0.97, Math.max(0.03, at(from)))
    const stops =
      L < 0.35
        ? [[0, mix(G, at(G) < 0.5 ? [0, 0, 0] : [1, 1, 1], 0.35)], [L, G], [L + (1 - L) * 0.3, mix(G, B, 0.75)], [L + (1 - L) * 0.62, A], [1, I]]
        : t.plain
          ? [[0, I], [L, G], [1, L > 0.93 ? G : C]]
          : [[0, I], [L * 0.44, mix(I, G, 0.07)], [L * 0.66, A], [L * 0.86, mix(B, G, 0.25)], [L, G], [1, L > 0.93 ? G : C]]
    const to = (x) => {
      const i = Math.max(1, stops.findIndex((s) => s[0] >= x))
      const [p, q] = [stops[i - 1], stops[i]]
      return mix(p[1], q[1], q[0] === p[0] ? 1 : (x - p[0]) / (q[0] - p[0]))
    }
    const list = Array.from({ length: 41 }, (_, i) => to(i / 40))
    return { dark: L < 0.35, night: at(G) < 0.45, tables: [0, 1, 2].map((c) => list.map((x) => x[c].toFixed(3)).join(' ')) }
  }
  // The colours are put on at the root of the page. The Mac's web engine draws
  // whatever is moving on a sheet of its own, which that never reaches. So a
  // movement is worked out here, one picture at a time, and shown as a plain
  // style. It also costs less: sixteen pictures a second, not seventy, and
  // none while the box is out of sight.
  const acts = new Map()
  let pacing = 0
  let shown = true
  let since = 0
  let marks = 0
  let taken = 0
  const drop = (a, x) => {
    acts.delete(a)
    x.rule.remove()
    x.names.forEach((name) => x.el.style.removeProperty(name))
  }
  const take = () => {
    for (const a of document.getAnimations()) {
      const e = a.effect
      const el = e?.target
      if (!el || acts.has(a) || a.playState === 'finished' || a.timeline !== document.timeline) continue
      if (globalThis.CSSTransition && a instanceof CSSTransition) continue
      const at = Number(a.currentTime)
      const end = Number(e.getComputedTiming().endTime)
      // What moves once and briefly is shown as it ends.
      if (end - at < 2000 && a.playbackRate > 0 && a.playState !== 'paused') {
        a.finish()
        continue
      }
      const part = e.pseudoElement || ''
      const props = [...new Set(e.getKeyframes().flatMap((k) => Object.keys(k)))]
        .filter((k) => !/^(offset|computedOffset|easing|composite|css[A-Z].*)$/.test(k))
        .map((k) => (k.startsWith('--') ? k : k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()).replace(/^webkit-/, '-webkit-')))
      // An element that was hidden and shown again starts its movement anew.
      for (const [b, x] of acts) if (x.el === el && x.part === part && x.called && x.called === a.animationName) drop(b, x)
      const mark = el.getAttribute('data-moves') || String(++marks)
      const turn = ++taken
      const names = props.map((_, i) => `--moves-${turn}-${i}`)
      const rule = document.createElement('style')
      rule.textContent = `[data-moves="${mark}"]${part}{transition:none!important;${props.map((p, i) => `${p}:var(${names[i]})!important`).join(';')}}`
      document.getElementById('board-tone').append(rule)
      acts.set(a, { el, part, props, names, rule, mark, at, end, called: a.animationName, still: a.playState === 'paused' })
    }
  }
  const pace = () => {
    clearTimeout(pacing)
    if (!tone || !document.getElementById('board-tone')) {
      for (const [a, x] of [...acts]) {
        drop(a, x)
        a.currentTime = x.at
        if (!x.still) a.play()
      }
      return
    }
    const now = performance.now()
    const step = Math.min(120, now - since)
    since = now
    take()
    for (const [a, x] of [...acts]) {
      if (!x.el.isConnected) drop(a, x)
      else if (x.at >= x.end) drop(a, x), a.finish()
    }
    const on = shown ? [...acts] : []
    // Its own style is off while the page says how the next picture looks.
    for (const [a, x] of on) {
      x.el.removeAttribute('data-moves')
      if (!x.still) x.at += step * a.playbackRate
      a.currentTime = x.at
    }
    const looks = on.map(([, x]) => {
      const s = getComputedStyle(x.el, x.part || null)
      const gone = x.called && !s.animationName.split(', ').includes(x.called)
      return gone ? null : x.props.map((p) => s.getPropertyValue(p))
    })
    for (const [a] of on) a.cancel()
    on.forEach(([a, x], i) => {
      if (!looks[i]) return drop(a, x)
      x.names.forEach((name, j) => x.el.style.setProperty(name, looks[i][j]))
      x.el.setAttribute('data-moves', x.mark)
    })
    pacing = setTimeout(pace, on.length ? 60 : 900)
  }
  if (OWN) {
    addEventListener('animationstart', () => tone && setTimeout(pace, 0))
    const { animate } = Element.prototype
    Element.prototype.animate = function (...how) {
      const a = animate.apply(this, how)
      if (tone) setTimeout(pace, 0)
      return a
    }
  }
  // The same goes for a canvas, which that engine draws apart unless it is
  // told that the page reads it back.
  if (OWN) {
    const { getContext } = HTMLCanvasElement.prototype
    HTMLCanvasElement.prototype.getContext = function (kind, how) {
      return getContext.call(this, kind, kind === '2d' ? { ...how, willReadFrequently: true } : how)
    }
  }
  if (OWN) new IntersectionObserver((all) => (shown = all[all.length - 1].isIntersecting)).observe(document.documentElement)
  // The same goes for what scrolls and for what is pinned to the window. A
  // card does neither: the app says so to whoever makes one.
  const flat = () => {
    if (!tone || !document.body) return
    let pinned = false
    for (const el of document.body.querySelectorAll('*')) {
      const s = getComputedStyle(el)
      if (s.position === 'fixed') pinned = true
      if (/auto|scroll/.test(s.overflowX + s.overflowY) && (el.scrollHeight > el.clientHeight + 1 || el.scrollWidth > el.clientWidth + 1)) el.setAttribute('data-flat', '')
    }
    document.documentElement.toggleAttribute('data-pinned', pinned)
  }
  const wear = () => {
    const root = document.documentElement
    if (!OWN || tall() || !document.body) return
    const s = getComputedStyle(document.body)
    const c = numbers(s.backgroundColor)
    const solid = c.length === 3 || c[3] === 1
    const from = solid ? c.slice(0, 3).map((x) => x / 255) : [1, 1, 1]
    const want = tone ? JSON.stringify([tone, from]) : ''
    if (want === worn) return
    worn = want
    // Movements let go of the old colours first and are taken up again below.
    const now = tone
    tone = null
    pace()
    tone = now
    document.getElementById('board-tone')?.remove()
    root.style.filter = ''
    if (!tone) return
    const { dark, night, tables } = steps(from, tone)
    if (solid && s.backgroundImage === 'none' && numbers(getComputedStyle(root).backgroundColor)[3] === 0) root.style.background = s.backgroundColor
    const red = !(from[0] - from[1] > 0.3) && (dark || !night)
    const id = 'board-tone-' + ++turns
    const box = document.createElement('div')
    box.id = 'board-tone'
    box.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden'
    box.innerHTML = `<svg width="0" height="0"><filter id="${id}" color-interpolation-filters="sRGB" x="0" y="0" width="100%" height="100%"><feColorMatrix in="SourceGraphic" type="matrix" values=".299 .587 .114 0 0 .299 .587 .114 0 0 .299 .587 .114 0 0 0 0 0 1 0"/><feComponentTransfer result="t">${['R', 'G', 'B'].map((x, i) => `<feFunc${x} type="table" tableValues="${tables[i]}"/>`).join('')}</feComponentTransfer>${red ? '<feColorMatrix in="SourceGraphic" type="matrix" values="1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 14 -14 -14 0 -1.9" result="h"/><feMerge><feMergeNode in="t"/><feMergeNode in="h"/></feMerge>' : ''}</filter></svg><style>*,*::before,*::after{transition-duration:.01ms!important;transition-delay:0s!important;will-change:auto!important}[data-flat]{overflow:hidden!important}html[data-pinned]{transform:translate(0);min-height:100vh}</style>`
    root.append(box)
    root.style.filter = `url(#${id})`
    flat()
    pace()
    send('tile:worn', { dark })
  }
  // How many pixels a finger has for something that can be pressed: its own
  // box, that of its label, or of the row around it that is pressed as one.
  const reach = (el) => {
    let size = 0
    for (let a = el; a && a !== document.body; a = a.parentElement) {
      const part = a === el || a.matches('label, button, summary, [role=button]') || getComputedStyle(a).cursor === 'pointer'
      if (!part) break
      const box = a.getBoundingClientRect()
      size = Math.max(size, Math.min(box.width, box.height))
    }
    const label = el.closest('label')?.getBoundingClientRect()
    return Math.max(size, label ? Math.min(label.width, label.height) : 0)
  }
  // A font keeps empty room above and below its letters, on Windows far more
  // than on a Mac. What hides only that room cuts nothing off.
  let pen
  const air = (el, s) => {
    pen ??= document.createElement('canvas').getContext('2d')
    pen.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`
    const own = [...el.childNodes].map((n) => (n.nodeType === 3 ? n.data : '')).join('')
    const m = pen.measureText(s.textTransform === 'uppercase' ? own.toUpperCase() : own)
    const scale = el.namespaceURI.includes('svg') ? el.getScreenCTM()?.a || 1 : 1
    return [m.fontBoundingBoxAscent - m.actualBoundingBoxAscent, m.fontBoundingBoxDescent - m.actualBoundingBoxDescent].map((x) => Math.max(0, x || 0) * scale)
  }
  const measure = (look) => {
    const faults = []
    let letters = 0
    let lead = { size: 0, text: '', at: null }
    const lines = []
    const seen = new Set()
    // What stopped the script is only of use in full. The rest names a place.
    const add = (kind, text, amount) => {
      if (!seen.has(kind) && seen.add(kind)) faults.push({ kind, text: text.slice(0, kind === 'error' ? 160 : 24), amount: Math.round(amount * 10) / 10 })
    }
    let words = 0
    const said = []
    const sheet = document.querySelector('canvas.dots')
    for (const el of document.querySelectorAll('body, body *')) {
      if (['SCRIPT', 'STYLE', 'TITLE', 'DEFS'].includes(el.tagName.toUpperCase())) continue
      if (![...el.childNodes].some((n) => n.nodeType === 3 && n.data.trim())) continue
      const s = getComputedStyle(el)
      if (s.visibility === 'hidden' || s.display === 'none' || Number(s.opacity) === 0) continue
      const range = document.createRange()
      range.selectNodeContents(el)
      const q = range.getBoundingClientRect()
      if (!q.width) continue
      words++
      const [over, under] = air(el, s)
      const top = q.top + over
      let { left, right } = q
      let bottom = q.bottom - under
      let cut = 0
      for (let a = el; a && a !== document.documentElement; a = a.parentElement) {
        const c = getComputedStyle(a)
        if (c.overflowX === 'visible' && c.overflowY === 'visible') continue
        const box = a.getBoundingClientRect()
        const scrolls = tall() && /auto|scroll/.test(c.overflowY)
        // Text that ends in dots after some lines was meant to, as on one line.
        if (c.webkitLineClamp !== 'none') bottom = Math.min(bottom, box.bottom)
        if (a !== document.body && !scrolls) cut = Math.max(cut, bottom - box.bottom, box.top - top)
        // On a phone, what the page's own edge hides is lost.
        if (a === document.body && phone()) continue
        right = Math.min(right, box.right)
        left = Math.max(left, box.left)
      }
      const text = el.textContent.trim()
      const down = tall() ? cut : Math.max(bottom - innerHeight, -top, cut)
      const side = Math.max(right - innerWidth, -left)
      if (down > 2) add('cut', text, down)
      if (side > 2) add('side', text, side)
      const drawn = sheet && !!el.closest('#say')
      if (drawn && said.some((x) => x.drawn && Math.min(x.q.right, q.right) - Math.max(x.q.left, q.left) > 1 && Math.min(x.q.bottom, q.bottom) - Math.max(x.q.top, q.top) > Math.min(x.q.height, q.height) * 0.35)) add('lies', text, 0)
      said.push({ range, over, under, text, drawn, q })
      const svg = el.namespaceURI.includes('svg')
      const size = parseFloat(s.fontSize) * (svg ? el.getScreenCTM()?.a || 1 : 1)
      if (size < 10.9) add('small', text, size)
      const at = el.getBoundingClientRect()
      lines.push({ text, at })
      if (size > lead.size) lead = { size, text, at }
      letters += [...el.childNodes].reduce((n, x) => n + (x.nodeType === 3 ? x.data.trim().length : 0), 0)
      const back = svg ? null : behind(el)
      const backs = drawn ? dotted(sheet, q.left, top, q.right, bottom) : back ? [back] : []
      const ink = numbers(s.webkitTextFillColor || s.color)
      if (backs.length && ink.length) {
        const alpha = ink.length > 3 ? ink[3] : 1
        const ratios = backs.map((back) => {
          const a = light(ink.slice(0, 3).map((v, i) => v * alpha + back[i] * (1 - alpha)))
          const b = light(back)
          return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
        })
        // A few dots behind a word do not hide it. A fifth of them does.
        const ratio = ratios.sort((a, b) => a - b)[Math.floor(ratios.length / 5)]
        const need = size >= 24 || (size >= 18.6 && Number(s.fontWeight) >= 700) ? 3 : 4.5
        if (ratio < need - 0.05) add('contrast', text, ratio)
      }
    }
    // The character stands where its page put it. Letters are wider on Windows
    // than on a Mac, so there a sentence can grow a line and run into it. Wider
    // gaps between the words show that here.
    const mons = [...document.querySelectorAll('.mon')].filter((m) => m.checkVisibility?.({ opacityProperty: true, visibilityProperty: true }) ?? true)
    const covers = () => {
      const spots = mons.map((m) => m.getBoundingClientRect())
      for (const { range, over, under, text } of said)
        for (const r of range.getClientRects())
          if (spots.some((m) => Math.min(m.right, r.right) - Math.max(m.left, r.left) > 3 && Math.min(m.bottom, r.bottom - under) - Math.max(m.top, r.top + over) > 3)) add('hides', text, 0)
    }
    if (mons.length) {
      covers()
      if (!/Windows/.test(navigator.userAgent)) {
        const wider = document.createElement('style')
        wider.textContent = '*{word-spacing:.35em!important}'
        document.head.append(wider)
        covers()
        wider.remove()
      }
    }
    if (phone()) {
      const shuts = [document.documentElement, document.body].some((a) => /hidden|clip/.test(getComputedStyle(a).overflowX))
      const over = document.scrollingElement.scrollWidth - innerWidth
      if (!shuts && over > 2) add('wide', '', over)
      for (const el of document.querySelectorAll('button, input, select, textarea, summary, [role=button], [role=tab], [role=checkbox], body *')) {
        const own = el.matches('button, input, select, textarea, summary, [role=button], [role=tab], [role=checkbox]')
        const s = getComputedStyle(el)
        // Anything with a pressing hand over it counts, once for each.
        if (!own && (s.cursor !== 'pointer' || getComputedStyle(el.parentElement).cursor === 'pointer' || el.querySelector('button, input, select, textarea'))) continue
        if (el.disabled || /^(hidden|range|file)$/.test(el.type) || s.visibility === 'hidden' || s.pointerEvents === 'none') continue
        const box = el.getBoundingClientRect()
        if (!box.width || !box.height) continue
        const size = reach(el)
        if (size && size < 35.5) add('tap', el.textContent.trim() || el.getAttribute('aria-label') || el.placeholder || el.tagName.toLowerCase(), size)
      }
    }
    if (look && !OWN) {
      if (words && lead.size < 17.5) add('lead', lead.text, lead.size)
      // A small label over the big words, with the same left edge or above them.
      const over = lead.at && lines.find((l) => l.at.bottom <= lead.at.top + 4 && l.at.left < lead.at.right && l.at.right > lead.at.left)
      if (over) add('over', over.text, 0)
      if (!tall() && letters > 150) add('wordy', '', letters)
      for (const el of document.querySelectorAll('body *')) {
        const s = getComputedStyle(el)
        const box = el.getBoundingClientRect()
        const flat = numbers(s.backgroundColor)
        const seen = (flat.length === 3 || flat[3] > 0) && box.width >= 16 && box.height >= 4 && s.visibility !== 'hidden'
        // What holds words may be a panel in the full view. A block never is.
        if (seen && parseFloat(s.borderTopLeftRadius) >= 3 && !el.matches('button, input, select, textarea') && !el.textContent.trim()) add('round', el.className?.toString() || el.tagName.toLowerCase(), parseFloat(s.borderTopLeftRadius))
      }
    }
    if (!words) add('blank', '', 0)
    if (errors.length) add('error', errors.find((x) => x !== MASKED) ?? MASKED, errors.length)
    return faults
  }
  // Chromium tells a page out of sight late of its new size, and leaves out
  // that it changed. So the page says when it has it, and hears of it here.
  let heard = [innerWidth, innerHeight].join()
  addEventListener('resize', () => (heard = [innerWidth, innerHeight].join()), true)
  const room = (id, width, height, turns = 40) => {
    if (turns && (Math.abs(innerWidth - width) > 1 || Math.abs(innerHeight - height) > 1)) return setTimeout(room, 50, id, width, height, turns - 1)
    if (heard !== [innerWidth, innerHeight].join()) dispatchEvent(new Event('resize'))
    send('tile:measured', { id, faults: [] })
  }
  // The page as it looks now, without anything that runs or loads. It is what
  // teammates and the person's own phone get to see.
  const picture = () => {
    const root = document.documentElement.cloneNode(true)
    const drawn = [...document.querySelectorAll('canvas')]
    root.querySelectorAll('canvas').forEach((c, i) => {
      const img = document.createElement('img')
      const from = drawn[i]
      const box = from.getBoundingClientRect()
      let src = from.toDataURL('image/png')
      if (src.length > 40000) src = from.toDataURL('image/jpeg', 0.75)
      img.src = src
      img.alt = ''
      img.className = c.className
      img.style.cssText = c.style.cssText + `;width:${box.width}px;height:${box.height}px`
      c.replaceWith(img)
    })
    for (const el of root.querySelectorAll('script,iframe,object,embed,link,meta,base,template,foreignObject,title,noscript')) el.remove()
    for (const el of [root, ...root.querySelectorAll('*')])
      for (const { name, value } of [...el.attributes]) {
        const loads = /^(src|srcset|href|xlink:href|action|poster|background)$/i.test(name)
        if (/^on|^data-/i.test(name) || (loads && !/^(data:image\/|#)/i.test(value.trim()))) el.removeAttribute(name)
      }
    return root.outerHTML
  }
  addEventListener(
    'message',
    (e) => {
      if (e.source !== host) return e.stopImmediatePropagation()
      const d = e.data || {}
      setTimeout(stand, 90)
      if (d.type === 'vibemon:data') {
        // The page may stand on another ground once it shows its records.
        if (tone) setTimeout(wear, 0), setTimeout(wear, 120), setTimeout(flat, 120)
        return
      }
      e.stopImmediatePropagation()
      if (d.type === 'vibemon:look') {
        tone = d.tone || null
        dress((!OWN && tone && tone.vars) || d.vars || {})
        if (OWN) wear()
        else if (tone) send('tile:worn', { dark: false })
      }
      if (d.type === 'vibemon:view') document.documentElement.classList.toggle('full', d.full === true)
      if (d.type === 'vibemon:point') {
        pointing = !!d.on
        document.documentElement.style.cursor = pointing ? 'crosshair' : ''
      }
      if (d.type === 'vibemon:picture')
        setTimeout(() => {
          let html = ''
          try {
            html = picture()
          } catch {}
          send('tile:picture', { id: d.id, html, height: document.documentElement.scrollHeight })
        }, 420)
      if (d.type === 'vibemon:room') room(d.id, d.width, d.height)
      if (d.type === 'vibemon:measure') replay(), setTimeout(() => send('tile:measured', { id: d.id, faults: measure(d.look === true) }), 420)
    },
    true,
  )
  addEventListener(
    'click',
    (e) => {
      if (!pointing) return
      e.preventDefault()
      e.stopImmediatePropagation()
      let el = e.target instanceof Element ? e.target : document.body
      while (el.parentElement && el !== document.body && !el.textContent.trim()) el = el.parentElement
      const text = el === document.body ? '' : el.textContent.replace(/\s+/g, ' ').trim()
      const box = el.getBoundingClientRect()
      send('tile:pick', { text: text.slice(0, 60), x: box.left, y: box.top, w: box.width, h: box.height })
    },
    true,
  )
  // A page may have a dark and a light side of its own.
  addEventListener('click', () => setTimeout(stand, 350))
  addEventListener('load', () => send('tile:loaded'))
})()
