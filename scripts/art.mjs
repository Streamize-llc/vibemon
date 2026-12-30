// Rasterize the project's pixel artwork at build time. The app has no browser dependency.
import { build } from 'esbuild'
import { chromium } from 'playwright'
import { writeFileSync, mkdirSync, rmSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
const { outputFiles } = await build({
  stdin: {
    contents: `import {iconArt} from "./ui/src/crew/icon.jsx";import {render,modes} from "./ui/src/crew/sprites.js";window.art={iconArt,render,modes};`,
    resolveDir: process.cwd(),
  },
  bundle: true,
  write: false,
  format: 'iife',
  target: 'es2020',
})
const browser = await chromium.launch({ channel: process.env.CREW_BROWSER || 'chrome', headless: true })
const dir = 'src-tauri/icons'
mkdirSync(dir, { recursive: true })
try {
  const page = await browser.newPage({ offline: true })
  await page.addScriptTag({ content: outputFiles[0].text })
  const result = await page.evaluate(() => {
    const { render, modes, iconArt } = window.art
    const canvas = document.createElement('canvas')
    canvas.width = 48 * 8
    canvas.height = 44 * 4 * 3
    const c = canvas.getContext('2d')
    for (let skin = 0; skin < 3; skin++)
      for (let mode = 0; mode < 4; mode++)
        for (let frame = 0; frame < 8; frame++) {
          c.setTransform(2, 0, 0, 2, 48 * frame, (skin * 4 + mode) * 44)
          render(c, 0, modes[mode], frame, 1, false, skin)
        }
    return { bar: canvas.toDataURL().split(',')[1], icon: iconArt(4).toDataURL().split(',')[1] }
  })
  writeFileSync(dir + '/crew.png', Buffer.from(result.bar, 'base64'))
  mkdirSync('artifacts', { recursive: true })
  writeFileSync('artifacts/app.png', Buffer.from(result.icon, 'base64'))
  const out = spawnSync(
    process.execPath,
    ['node_modules/@tauri-apps/cli/tauri.js', 'icon', 'artifacts/app.png', '-o', dir],
    { stdio: 'inherit' },
  )
  if (out.status !== 0) throw Error('Icon generation failed')
  for (const platform of ['ios', 'android'])
    rmSync(dir + '/' + platform, { recursive: true, force: true })
} finally {
  await browser.close()
}
