// Proves in the real webview that the screens render from the built-in sample
// and that an image can be produced. Runs only when the app was started for it.
import { palettes } from './art'
import { route, toPng } from './app'
import { payload } from './board/facts'
import { still } from './board/runner'
import { native, verifySmoke } from './bridge'
import { $, $$, S } from './kit'
import { poster } from './views'

// A hidden or covered window may never get an animation frame, and its timers
// fire about once a second. Messages keep their pace there.
const settle = () =>
  new Promise<void>((done) => {
    const until = Date.now() + 120
    const { port1, port2 } = new MessageChannel()
    port1.onmessage = () => (Date.now() < until ? port2.postMessage(0) : done())
    port2.postMessage(0)
  })
// Exercise the actual command and WebView paint in the isolated --smoke store.
async function firstRun() {
  const state = async (expected: number) => {
    for (let i = 0; i < 24; i++) {
      await settle()
      if (S.R.setup === expected) return true
    }
    return false
  }
  const within = (selector: string) => {
    const box = $(selector)?.getBoundingClientRect()
    return (
      !!box &&
      box.width > 10 &&
      box.height > 10 &&
      box.left >= -1 &&
      box.top >= -1 &&
      box.right <= innerWidth + 1 &&
      box.bottom <= innerHeight + 1
    )
  }
  route('restart')
  if (!(await state(0)) || !within('.startPC [data-do="step:1"]') || !within('.startPC .google')) return 0
  let screens = 1
  const heading = $('.welcomeText h1')?.textContent
  route('chapter:2')
  await settle()
  if (!heading || heading === $('.welcomeText h1')?.textContent) return screens
  for (const step of [1, 3, 4, 5]) {
    const button = $<HTMLButtonElement>(
      step === 1 ? '.startPC [data-do="step:1"]' : '.page footer [data-do="step:' + step + '"]',
    )
    if (!button || button.disabled) return screens
    button.click()
    if (!(await state(step)) || !within('.page footer button:last-child') || !$('.plane h1')?.textContent)
      return screens
    screens++
  }
  route('finish')
  // What opens after the setup is the first page of the sidebar.
  if (!(await state(S.R.done))) return 0
  return within(`.bScroll[data-key^="${$('.bNav nav [data-do]')?.dataset.do}:"]`) ? screens : 0
}

// Use the visible shortcuts. Calling route directly would miss a missing sidebar link.
async function shortcuts() {
  const press = async (selector: string, page: string) => {
    const button = $<HTMLButtonElement>(selector)
    if (!button || button.getBoundingClientRect().height <= 0) return false
    button.click()
    await settle()
    return !!$(`.bScroll[data-key^="${page}:"]`)
  }
  for (const [command, page] of [
    ['sessions', 'sessions'],
    ['teams', 'teams'],
    ['mcp', 'mcp'],
    ['market', 'market'],
    ['make:', 'make'],
    ['content', 'content'],
  ])
    if (!(await press(`.bNav nav [data-do="${command}"]`, page))) return false
  if (!(await press('.ctMore [data-do^="home"]', 'home'))) return false
  if (!(await press('.bTop [data-do^="finding:"]', 'finding'))) return false
  if (!(await press('.setSheet [data-do="channels"]', 'channels'))) return false
  if (!['threads', 'x'].every((net) => $(`.boardHost [data-net="${net}"]`))) return false
  return press('.bNav nav [data-do="board"]', 'board')
}

/** Carries the last card to the first place on the board the way a hand does,
 * in the real webview: pressed by its name, moved, let go, done. How many
 * columns there are, and so whose place that is, depends on the window. */
async function arranged() {
  const all = () => $$<HTMLElement>('.tiles[data-board="me"] > .tile')
  const saved = () => S.R.board.places.me.map((t) => t.plugin).join()
  const shown = () => all().sort((a, b) => Number(a.style.order) - Number(b.style.order)).map((x) => x.dataset.key).join()
  const hand = (type: string, on: Element, x: number, y: number) =>
    on.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, isPrimary: true, pointerId: 1, button: type === 'pointermove' ? -1 : 0, buttons: type === 'pointerup' ? 0 : 1, clientX: x, clientY: y }))
  const was = saved()
  const id = was.split(',').pop() as string
  const card = () => all().find((x) => x.dataset.key === id)
  const goal = all().sort((a, b) => a.offsetTop - b.offsetTop || a.offsetLeft - b.offsetLeft)[0]
  const [from, name] = [card(), card()?.querySelector('.foot .name')]
  if (!from || !goal || !name || goal === from) return false
  const place = [goal.offsetLeft, goal.offsetTop].join()
  const [a, b] = [from.getBoundingClientRect(), goal.getBoundingClientRect()]
  hand('pointerdown', name, a.left + 40, a.top + 150)
  hand('pointermove', name, a.left + 60, a.top + 130)
  const up = !!$('.tile.lifted') && !!$('.tileMark')
  hand('pointermove', document.body, b.left + 40, b.top + 150)
  hand('pointerup', document.body, b.left + 40, b.top + 150)
  for (let i = 0; i < 20 && $('.lifted'); i++) await settle()
  $<HTMLButtonElement>('[data-do="bLayDone"]')?.click()
  for (let i = 0; i < 20 && saved() === was; i++) await settle()
  await settle()
  const now = card()
  return up && !!now && [now.offsetLeft, now.offsetTop].join() === place && saved() !== was && saved() === shown() && !$('.laying')
}

/** The same look without a window: `tests/e2e/desktop.mjs` takes it in a
 * browser, where `missed` says which step did not hold. */
export async function look(missed: string[] = []) {
  let ok = true
  let projects = 0
  let drafts = 0
  let png = 0
  let entryScreens = 0
  let frames = 0
  try {
    await settle()
    entryScreens = await firstRun()
    if (entryScreens !== 5) missed.push('first run')
    if (!(await shortcuts())) missed.push('shortcuts')
    else if (!(await arranged())) missed.push('arranging')
    // A plugin's page comes from the app's own address into a closed frame.
    // Only this run proves that the webview really serves and draws one.
    frames = (await still('/sample/subway', 1, 317, payload('all'))).length
    route('library')
    await settle()
    projects = $$('.projCard').length
    route('home')
    await settle()
    drafts = ['networkTab:0', 'networkTab:1'].filter((cmd) => {
      route(cmd)
      return !!$<HTMLTextAreaElement>('.postInput')?.value.trim()
    }).length
    if (!$('.ink .postInput')) missed.push('the draft')
    ok = !missed.length
    route('board')
    await settle()
    png = (await toPng(poster(), 1080, 1350)).length
  } catch (e) {
    missed.push(String(e))
    ok = false
  }
  return {
    ok,
    entryScreens,
    width: innerWidth,
    height: innerHeight,
    projects,
    drafts,
    overflow:
      document.documentElement.scrollWidth > innerWidth ||
      document.documentElement.scrollHeight > innerHeight,
    rendered:
      !!$('.bNav nav') && !!$('.bHead') && $$('.tiles .tile .viz').length >= S.R.board.places.me.length,
    frames,
    palettes: Object.keys(palettes).length,
    png,
  }
}

export async function smoke() {
  if (!native || !S.R.live.sample || S.R.setup !== S.R.done || S.win !== 'main') return
  await verifySmoke(await look())
}
