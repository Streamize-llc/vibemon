// Goes into every piece before its own code. It gives the piece a clock that
// only moves when a picture is taken, so that each one is the same however long
// drawing it takes, and it looks for what a viewer could not read.
(() => {
  const HAS = /*HAS*/ {}
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'WebTransport', 'WebSocket', 'EventSource', 'Worker', 'SharedWorker'])
    try {
      Object.defineProperty(globalThis, name, { value: undefined, configurable: false, writable: false })
    } catch {}
  const real = { raf: requestAnimationFrame.bind(globalThis), wait: setTimeout.bind(globalThis) }
  const STEP = 1000 / HAS.fps
  const START = Date.UTC(2030, 0, 1)
  let now = 0
  let ids = 0
  let seed = 20300101
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0
    let x = Math.imul(seed ^ (seed >>> 15), 1 | seed)
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296
  }
  let timers = []
  let frames = []
  const later = (every) => (run, ms = 0, ...args) => {
    const gap = Math.max(every ? 1 : 0, Number(ms) || 0)
    timers.push({ id: ++ids, at: now + gap, every: every && gap, run, args })
    return ids
  }
  const drop = (id) => void (timers = timers.filter((t) => t.id !== id))
  globalThis.setTimeout = later(false)
  globalThis.setInterval = later(true)
  globalThis.clearTimeout = globalThis.clearInterval = drop
  globalThis.requestAnimationFrame = (run) => (frames.push({ id: ++ids, run }), ids)
  globalThis.cancelAnimationFrame = (id) => void (frames = frames.filter((f) => f.id !== id))
  performance.now = () => now
  Date.now = () => START + now

  // Movements made in CSS or with animate() begin when they first appear on
  // the piece's own clock.
  const born = new WeakMap()
  const move = () => {
    for (const a of document.getAnimations()) {
      if (!born.has(a)) {
        born.set(a, now)
        a.pause()
      }
      const at = now - born.get(a)
      const end = Number(a.effect?.getComputedTiming().endTime)
      if (Number.isFinite(end) && at >= end) {
        if (a.playState !== 'finished') a.finish()
      } else a.currentTime = at
    }
  }
  const tick = (to) => {
    now = to
    const due = timers.filter((t) => t.at <= now + 0.01).sort((a, b) => a.at - b.at)
    for (const t of due) {
      if (!timers.includes(t)) continue
      if (t.every) t.at += t.every
      else drop(t.id)
      if (typeof t.run === 'function') t.run(...t.args)
    }
    const all = frames
    frames = []
    for (const f of all) f.run(now)
    move()
  }

  // What was filmed is a row of pictures with the time each came at.
  const clipAt = (name, t) => {
    const clip = HAS.clips[name]
    if (!clip) throw Error(`There is no clip called "${name}". There are: ${Object.keys(HAS.clips).join(', ') || 'none'}.`)
    let [low, high] = [0, clip.times.length - 1]
    while (low < high) {
      const mid = (low + high + 1) >> 1
      if (clip.times[mid] <= t) low = mid
      else high = mid - 1
    }
    return `/clip/${name}/${low}.jpg`
  }
  const loaded = new Map()
  const load = (src) => {
    if (!loaded.has(src)) {
      const img = new Image()
      img.src = src
      loaded.set(src, img.decode().then(() => img))
      if (loaded.size > 90) loaded.delete(loaded.keys().next().value)
    }
    return loaded.get(src)
  }
  globalThis.clip = (name, t) => load(clipAt(name, t))
  const number = (text, or) => (Number.isFinite(parseFloat(text)) ? parseFloat(text) : or)
  const show = (t) => {
    for (const img of document.querySelectorAll('img[data-clip]')) {
      const { clip: name, at, from, speed, loop } = img.dataset
      let when = number(from, 0) + Math.max(0, t - number(at, 0)) * number(speed, 1)
      const whole = HAS.clips[name]?.seconds
      if (loop !== undefined && whole) when %= whole
      const src = clipAt(name, when)
      if (img.getAttribute('src') !== src) img.src = src
    }
  }
  const settle = async () => {
    await Promise.all([...document.images].map((img) => img.decode().catch(() => {})))
    await new Promise((done) => real.raf(() => real.raf(done)))
  }
  const cards = () => [...document.querySelectorAll('section')].filter((s) => !s.parentElement.closest('section'))
  let begun = false
  const begin = async () => {
    if (begun) return
    begun = true
    await document.fonts.ready
    move()
  }
  // The moment t, in seconds. A piece is only ever gone through forwards.
  const to = async (t) => {
    await begin()
    if (HAS.kind === 'cards') {
      cards().forEach((c, i) => (c.hidden = i !== t))
      document.documentElement.style.setProperty('--t', 0)
    } else {
      const end = t * 1000
      while (now < end - 0.01) tick(Math.min(end, now + STEP))
      move()
      document.documentElement.style.setProperty('--t', t)
    }
    await globalThis.frame?.(t)
    show(HAS.kind === 'cards' ? 0 : t)
    await settle()
  }

  // ---- what a viewer could not read ----
  const numbers = (c) => (c.match(/[\d.]+/g) || []).map(Number)
  const light = (c) => {
    const [r, g, b] = c.map((x) => ((x /= 255) <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }
  const opacity = (el) => {
    let o = 1
    for (let a = el; a; a = a.parentElement) o *= Number(getComputedStyle(a).opacity)
    return o
  }
  const solid = (el) => {
    const s = getComputedStyle(el)
    const c = numbers(s.backgroundColor)
    return opacity(el) > 0.95 && (c.length === 3 || c[3] === 1 || (/^(IMG|CANVAS|VIDEO)$/.test(el.tagName) && el.complete !== false))
  }
  // Something solid stands before it, as the next scene does.
  const covered = (el, x, y) => {
    for (const a of document.elementsFromPoint(x, y)) {
      if (a === el || a.contains(el)) return false
      if (!el.contains(a) && solid(a)) return true
    }
    return false
  }
  // The flat colour behind it. Before a picture only eyes can tell.
  const behind = (el, x, y) => {
    let seen = false
    for (const a of document.elementsFromPoint(x, y)) {
      if (a === el) seen = true
      if (!seen) continue
      const s = getComputedStyle(a)
      if (s.backgroundImage !== 'none' || /^(IMG|CANVAS|VIDEO|svg)$/.test(a.tagName)) return null
      const c = numbers(s.backgroundColor)
      if (c.length === 3 || c[3] === 1) return c.slice(0, 3)
      if (c[3] > 0) return null
    }
    return [255, 255, 255]
  }
  const own = (el) => [...el.childNodes].map((n) => (n.nodeType === 3 ? n.data : '')).join('').replace(/\s+/g, ' ').trim()
  const words = () => {
    const all = []
    for (const el of document.querySelectorAll('body, body *')) {
      if (/^(SCRIPT|STYLE|TITLE|DEFS|NOSCRIPT|TEMPLATE)$/i.test(el.tagName) || !own(el)) continue
      const s = getComputedStyle(el)
      if (s.visibility === 'hidden' || s.display === 'none' || opacity(el) < 0.85) continue
      const range = document.createRange()
      range.selectNodeContents(el)
      const q = range.getBoundingClientRect()
      if (!q.width || !q.height) continue
      const [x, y] = [q.left + q.width / 2, q.top + q.height / 2]
      const within = x >= 0 && y >= 0 && x < innerWidth && y < innerHeight
      if (within ? covered(el, x, y) : q.right < 0 || q.left > innerWidth || q.bottom < 0 || q.top > innerHeight) continue
      all.push({ el, s, q, x, y, within, text: (el.innerText ?? el.textContent).replace(/\s+/g, ' ').trim() })
    }
    return all
  }
  const faults = new Map()
  const add = (kind, text, at, amount = 0) => {
    const key = kind + text.slice(0, 40).replace(/\d+/g, '#')
    if (!faults.has(key)) faults.set(key, { kind, text: text.slice(0, 60), at, amount: Math.round(amount * 10) / 10 })
  }
  // How long a sentence stays, to compare with how long it takes to read.
  const stays = new Map()
  // The last that stood in each place: a number that runs claims what it ends at.
  const said = new Map()
  const look = (t, gap) => {
    const all = words()
    for (const { el, text } of all) {
      if (!said.has(el)) said.set(el, new Map())
      said.get(el).set(text.replace(/[\d.,]+/g, '#'), text.slice(0, 300))
    }
    const short = Math.min(innerWidth, innerHeight)
    for (const { el, s, q, x, y, within, text } of all) {
      const out = Math.max(q.right - innerWidth, -q.left, q.bottom - innerHeight, -q.top)
      let cut = 0
      for (let a = el; a && a !== document.documentElement; a = a.parentElement) {
        const c = getComputedStyle(a)
        if (c.overflowX === 'visible' && c.overflowY === 'visible') continue
        const box = a.getBoundingClientRect()
        cut = Math.max(cut, q.right - box.right, box.left - q.left, (q.bottom - box.bottom) / 2, (box.top - q.top) / 2)
      }
      if (out > 4 || cut > 6) add('cut', text, t, Math.max(out, cut))
      const scale = el.getBoundingClientRect().width / (el.offsetWidth || el.getBoundingClientRect().width || 1)
      const size = parseFloat(s.fontSize) * (scale || 1) * (1080 / short)
      if (size < 27.5) add('small', text, t, size)
      const ink = numbers(s.webkitTextFillColor || s.color)
      const back = within && ink.length && (ink[3] ?? 1) > 0.5 ? behind(el, x, y) : null
      if (back) {
        const [a, b] = [light(ink.slice(0, 3)), light(back)]
        const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
        if (ratio < (size >= 56 ? 3 : 4.5) - 0.05) add('contrast', text, t, ratio)
      }
      // The places where the apps put their own buttons and captions.
      if (HAS.kind === 'video' && innerHeight > innerWidth * 1.5 && (q.bottom > innerHeight * 0.84 || q.top < innerHeight * 0.06)) add('covered', text, t)
    }
    for (let i = 0; i < all.length; i++)
      for (let j = i + 1; j < all.length; j++) {
        const [a, b] = [all[i], all[j]]
        if (a.el.contains(b.el) || b.el.contains(a.el)) continue
        const w = Math.min(a.q.right, b.q.right) - Math.max(a.q.left, b.q.left)
        const h = Math.min(a.q.bottom, b.q.bottom) - Math.max(a.q.top, b.q.top)
        if (w > 6 && h > Math.min(a.q.height, b.q.height) * 0.3) add('overlap', `${a.text.slice(0, 26)} / ${b.text.slice(0, 26)}`, t)
      }
    if (HAS.kind !== 'video') return
    for (const { el } of all) {
      const text = own(el)
      const had = stays.get(el)
      // One that is being typed is read as it grows, and a number that runs is
      // the same sentence.
      const same = had && had.text.replace(/\d+/g, '#') === text.replace(/\d+/g, '#')
      if (same || (had && text.startsWith(had.text))) Object.assign(had, { text, to: t, last: same ? had.last : t })
      else stays.set(el, { text, from: t, last: t, to: t, gap })
    }
  }
  const weight = (text) => [...text].reduce((n, c) => n + (/[\u1100-\u11ff\u3040-\u30ff\u3130-\u318f\u3400-\u9fff\uac00-\ud7af]/.test(c) ? 2.1 : 1), 0)
  const report = () => {
    for (const { text, last, to, gap } of stays.values()) {
      if (!/\p{L}{2}/u.test(text)) continue
      const need = 0.35 + weight(text) / 21
      const had = to - last + gap
      if (had < need - 0.2 && to < HAS.seconds - gap * 1.5) add('quick', text, last, had)
    }
    for (const img of document.images) if (img.complete && !img.naturalWidth && img.getAttribute('src')) add('missing', img.getAttribute('src'), 0)
    return [...faults.values()].slice(0, 24)
  }

  // ---- sound ----
  const studio = (ctx) => {
    const out = ctx.createDynamicsCompressor()
    Object.assign(out.threshold, { value: -10 })
    out.ratio.value = 6
    const gain = ctx.createGain()
    gain.gain.value = 0.9
    out.connect(gain).connect(ctx.destination)
    const noise = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate)
    const data = noise.getChannelData(0)
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1
    const shape = (at, peak, attack, hold) => {
      const g = ctx.createGain()
      g.gain.setValueAtTime(0.0001, at)
      g.gain.exponentialRampToValueAtTime(Math.max(0.0002, peak), at + attack)
      g.gain.exponentialRampToValueAtTime(0.0001, at + attack + hold)
      g.connect(out)
      return g
    }
    const tone = (at, hz, { level = 0.2, attack = 0.005, hold = 0.2, type = 'sine', to = hz } = {}) => {
      const o = ctx.createOscillator()
      o.type = type
      o.frequency.setValueAtTime(hz, at)
      if (to !== hz) o.frequency.exponentialRampToValueAtTime(to, at + attack + hold)
      o.connect(shape(at, level, attack, hold))
      o.start(at)
      o.stop(at + attack + hold + 0.05)
    }
    const air = (at, { level = 0.2, attack = 0.005, hold = 0.1, from = 2000, to = from, kind = 'bandpass', q = 0.8 } = {}) => {
      const n = ctx.createBufferSource()
      n.buffer = noise
      n.loop = true
      const f = ctx.createBiquadFilter()
      f.type = kind
      f.Q.value = q
      f.frequency.setValueAtTime(from, at)
      f.frequency.exponentialRampToValueAtTime(to, at + attack + hold)
      n.connect(f).connect(shape(at, level, attack, hold))
      n.start(at)
      n.stop(at + attack + hold + 0.05)
    }
    const s = {
      ctx,
      out,
      seconds: HAS.seconds,
      tone,
      air,
      tick: (at, level = 0.16) => (tone(at, 1900, { level, hold: 0.03 }), air(at, { level: level * 0.7, hold: 0.02, from: 5200 })),
      pop: (at, level = 0.24) => tone(at, 420, { level, hold: 0.09, to: 880 }),
      whoosh: (at, level = 0.2) => air(at, { level, attack: 0.16, hold: 0.26, from: 420, to: 3400, q: 1.1 }),
      hit: (at, level = 0.55) => (tone(at, 120, { level, hold: 0.42, to: 42 }), air(at, { level: level * 0.3, hold: 0.07, from: 1800 })),
      rise: (from, to, level = 0.16) => (air(from, { level, attack: Math.max(0.05, to - from), hold: 0.05, from: 300, to: 5200, q: 1.4 }), tone(from, 180, { level: level * 0.5, attack: Math.max(0.05, to - from), hold: 0.05, type: 'triangle', to: 540 })),
      chime: (at, level = 0.15) => [784, 988, 1175].forEach((hz, i) => tone(at + i * 0.07, hz, { level, hold: 0.7 })),
      wrong: (at, level = 0.18) => [233, 185].forEach((hz, i) => tone(at + i * 0.13, hz, { level, hold: 0.2, type: 'triangle' })),
      // A quiet pulse to keep time under everything else.
      beat: (from, to, bpm = 100, level = 0.3) => {
        const gap = 60 / bpm
        for (let at = from, i = 0; at < to - 0.05; at += gap / 2, i++) {
          if (i % 2 === 0) tone(at, 96, { level: i % 8 === 0 ? level : level * 0.72, hold: 0.16, to: 46 })
          air(at, { level: level * (i % 2 ? 0.2 : 0.09), hold: 0.035, from: 7800, kind: 'highpass' })
        }
      },
      pad: (from, to, notes = [196, 247, 294], level = 0.05) => {
        for (const hz of notes) tone(from, hz, { level, attack: Math.min(0.8, (to - from) / 3), hold: Math.max(0.1, to - from - 0.8), type: 'triangle' })
      },
    }
    return s
  }
  const b64 = (bytes) => {
    let text = ''
    for (let i = 0; i < bytes.length; i += 32768) text += String.fromCharCode(...bytes.subarray(i, i + 32768))
    return btoa(text)
  }
  // The sound of the piece, compressed, or why there is none.
  const hear = async () => {
    if (typeof globalThis.sound !== 'function') return { none: 'asked' }
    const rate = 48000
    const ctx = new OfflineAudioContext(2, Math.ceil(rate * HAS.seconds), rate)
    await globalThis.sound(studio(ctx))
    const heard = await ctx.startRendering()
    const sides = [heard.getChannelData(0), heard.getChannelData(1)]
    let peak = 0
    for (const x of sides[0]) peak = Math.max(peak, Math.abs(x))
    if (peak < 0.001) return { none: 'silent' }
    const how = { codec: 'mp4a.40.2', sampleRate: rate, numberOfChannels: 2, bitrate: 160000 }
    const can = globalThis.AudioEncoder && (await AudioEncoder.isConfigSupported(how).catch(() => null))
    if (!can?.supported) return { none: 'browser' }
    const parts = []
    let setup = ''
    let broke
    const encoder = new AudioEncoder({
      output: (chunk, meta) => {
        if (meta?.decoderConfig?.description) setup = b64(new Uint8Array(meta.decoderConfig.description.slice?.(0) ?? meta.decoderConfig.description))
        const data = new Uint8Array(chunk.byteLength)
        chunk.copyTo(data)
        parts.push(data)
      },
      error: (e) => (broke = e),
    })
    encoder.configure(how)
    const each = rate
    for (let at = 0; at < heard.length; at += each) {
      const n = Math.min(each, heard.length - at)
      const both = new Float32Array(n * 2)
      sides.forEach((side, i) => both.set(side.subarray(at, at + n), i * n))
      const data = new AudioData({ format: 'f32-planar', sampleRate: rate, numberOfFrames: n, numberOfChannels: 2, timestamp: Math.round((at / rate) * 1e6), data: both })
      encoder.encode(data)
      data.close()
    }
    await encoder.flush()
    if (broke) throw broke
    const whole = new Uint8Array(parts.reduce((n, p) => n + p.length, 0))
    parts.reduce((at, p) => (whole.set(p, at), at + p.length), 0)
    return { setup, sizes: parts.map((p) => p.length), data: b64(whole) }
  }
  Object.defineProperty(globalThis, '__piece', { value: { to, look, report, hear, words: () => [...new Set([...said.values()].flatMap((m) => [...m.values()]))].slice(0, 400), cards: () => cards().length } })
})()
