// The opening without 3D: the same three cards, side by side. Shown where the
// computer has no graphics for the scene, so nobody is left at an empty page.
import { E } from '../../kit'
import { tr } from '../../i18n'
import { examples, paint } from './art'
import { Face } from './face'
import type { Opening } from './stage'

export function open(root: HTMLElement, o: Pick<Opening, 'calm' | 'done'>): () => void {
  const row = document.createElement('div')
  row.className = 'itCards'
  const items = examples()[1].items
  row.innerHTML = items.map((it) => `<canvas width="600" height="760" role="img" aria-label="${E(it.title.replace('\n', ' '))}"></canvas>`).join('')
  root.prepend(row)
  const pens = Array.from(row.querySelectorAll('canvas'), (c) => c.getContext('2d') as CanvasRenderingContext2D)
  const face = new Face(root.querySelector('.itUi') as HTMLElement)
  face.at('plain')
  face.reach()
  face.say(tr('Three to post\nthis week'), tr('From what you built, every Monday. Only what you say yes to goes to your channel.'))
  face.offer([[tr('Connect my channel'), o.done, 'main']])
  const draw = (t: number) => pens.forEach((x, i) => paint(x, items[i], t + i * 0.7))
  draw(2.2)
  let next = 0
  let last = 0
  const frame = (ms: number) => {
    next = requestAnimationFrame(frame)
    // Twenty pictures a second are enough for a computer without graphics.
    if (ms - last < 50) return
    last = ms
    draw(2.2 + ms / 1000)
  }
  if (!o.calm) next = requestAnimationFrame(frame)
  return () => {
    cancelAnimationFrame(next)
    row.remove()
  }
}
