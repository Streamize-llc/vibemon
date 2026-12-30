// Resolve axe's indeterminate backgrounds at the text pixels in this frame.
// It is a sample, not a full contrast or platform accessibility certification.
export async function inspectBackground(page, pending) {
  if (!pending?.nodes.length) return []
  const selectors = pending.nodes.map((n) => n.target.join(' '))
  const frame = async (style = '') =>
    (
      await page.screenshot({
        animations: 'disabled',
        caret: 'hide',
        style,
      })
    ).toString('base64')
  const ink = await frame()
  const background = await frame(
    selectors
      .map((s) => s + ' { -webkit-text-fill-color: transparent !important; text-shadow:none !important; }')
      .join('\n') +
      // Keep the actual system backplate while hiding glyphs in a forced-colors frame.
      '\n@media(forced-colors: active){' +
      selectors
        .map((s) => s + ' {forced-color-adjust:none; -webkit-text-fill-color:transparent !important;}')
        .join(' ') +
      '}',
  )
  const control = await frame()
  return page.evaluate(
    async ({ selectors, ink, background, control }) => {
      const canvas = document.createElement('canvas')
      const read = async (encoded) => {
        const img = new Image()
        img.src = 'data:image/png;base64,' + encoded
        await img.decode()
        canvas.width = img.naturalWidth
        canvas.height = img.naturalHeight
        const ctx = canvas.getContext('2d', { willReadFrequently: true })
        ctx.drawImage(img, 0, 0)
        return ctx.getImageData(0, 0, canvas.width, canvas.height).data
      }
      const pixels = await read(ink)
      const under = await read(background)
      const frozen = await read(control)
      const ctx = canvas.getContext('2d')
      const lum = (rgb) =>
        rgb
          .map((x) => x / 255)
          .map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4))
          .reduce((sum, x, i) => sum + x * [0.2126, 0.7152, 0.0722][i], 0)
      const dpr = canvas.width / innerWidth
      return selectors.map((selector) => {
        const el = document.querySelector(selector)
        if (!el) throw Error('Axe target changed ' + selector)
        const style = getComputedStyle(el)
        const size = parseFloat(style.fontSize)
        const large = size >= 24 || (size >= 56 / 3 && Number(style.fontWeight) >= 700)
        const threshold = large ? 3 : 4.5
        const ranges = []
        for (let node of el.childNodes) {
          if (node.nodeType !== Node.TEXT_NODE || !node.textContent.trim()) continue
          const range = document.createRange()
          range.selectNodeContents(node)
          ranges.push(...range.getClientRects())
        }
        if (!ranges.length && /^(INPUT|TEXTAREA)$/.test(el.nodeName)) ranges.push(el.getBoundingClientRect())
        let alpha = 1
        for (let parent = el; parent; parent = parent.parentElement)
          alpha *= Number(getComputedStyle(parent).opacity)
        ctx.clearRect(0, 0, 1, 1)
        ctx.fillStyle = style.color
        ctx.fillRect(0, 0, 1, 1)
        const rgba = Array.from(ctx.getImageData(0, 0, 1, 1).data)
        alpha *= rgba[3] / 255
        let minimum = Infinity,
          count = 0
        for (const rect of ranges) {
          for (
            let y = Math.max(0, Math.floor(rect.top * dpr));
            y < Math.min(canvas.height, rect.bottom * dpr);
            ++y
          ) {
            for (
              let x = Math.max(0, Math.floor(rect.left * dpr));
              x < Math.min(canvas.width, rect.right * dpr);
              ++x
            ) {
              const pos = (y * canvas.width + x) * 4
              const difference = (arr) =>
                Math.max(...[0, 1, 2].map((i) => Math.abs(arr[pos + i] - pixels[pos + i])))
              if (difference(frozen) > 2 || difference(under) < 10) continue
              const bg = [under[pos], under[pos + 1], under[pos + 2]]
              const fg = bg.map((c, i) => rgba[i] * alpha + c * (1 - alpha))
              const [d, l] = [lum(bg), lum(fg)].sort((a, b) => a - b)
              minimum = Math.min(minimum, (l + 0.05) / (d + 0.05))
              count++
            }
          }
        }
        return {
          selector,
          count,
          threshold,
          minimum: count ? Math.floor(100 * minimum) / 100 : null,
          below: count > 0 && minimum < threshold,
        }
      })
    },
    { selectors, ink, background, control },
  )
}

// Render the exact PNG returned by the Rust bridge at one browser pixel per
// feed pixel. Measure the screenshot, including browser downsampling.
export async function feedCard(page, image, path) {
  const src = await image.getAttribute('src')
  if (!src?.startsWith('data:image/png;base64,')) throw Error('Only a local raster is supported')
  const feed = await page.context().newPage()
  try {
    await feed.setViewportSize({ width: 480, height: 252 })
    await feed.evaluate(async (src) => {
      const img = new Image()
      img.src = src
      await img.decode()
      if (img.naturalWidth !== 1200 || img.naturalHeight !== 630) throw Error('Unexpected dimensions')
      img.width = 480
      img.style.display = 'block'
      document.body.style.margin = '0'
      document.body.append(img)
    }, src)
    const pic = await feed.locator('img').screenshot({ path, scale: 'css' })
    return await feed.evaluate(async (data) => {
      const frame = new Image()
      frame.src = 'data:image/png;base64,' + data
      await frame.decode()
      const w = frame.width,
        h = frame.height
      const canvas = document.createElement('canvas')
      canvas.width = w
      canvas.height = h
      const ctx = canvas.getContext('2d')
      ctx.drawImage(frame, 0, 0)
      const pixels = ctx.getImageData(0, 0, w, h).data
      const curve = (v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)
      const lum = (x, y) => {
        const i = 4 * (w * y + x)
        return 0.2126 * curve(pixels[i]) + 0.7152 * curve(pixels[i + 1]) + 0.0722 * curve(pixels[i + 2])
      }
      function measure(left, top, right, bottom) {
        const contrast = []
        const rows = new Set()
        for (let y = top; y <= bottom; y++) {
          const bg = lum(left - 5, y)
          for (let x = left; x <= right; x++) {
            const ratio = (lum(x, y) + 0.05) / (bg + 0.05)
            if (ratio >= 4.5) {
              rows.add(y)
              contrast.push(ratio)
            }
          }
        }
        contrast.sort((a, b) => a - b)
        return [
          rows.size,
          contrast.length,
          Number((contrast[Math.floor(contrast.length / 2)] || 0).toFixed(2)),
        ]
      }
      return {
        width: w,
        height: h,
        title: measure(26, 20, 140, 45),
        benchmark: measure(310, 25, 455, 42),
        before: measure(26, 81, 108, 104),
        after: measure(252, 81, 337, 104),
        first: measure(26, 110, 220, 153),
        second: measure(252, 110, 444, 153),
      }
    }, pic.toString('base64'))
  } finally {
    await feed.close()
  }
}
