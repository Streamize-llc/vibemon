import { $, $$, S, B, type View } from '../kit'
import { tr } from '../i18n'
import { mac } from './kit'
import { chapterText, welcome } from './start'
import { worldStyle } from './world'

const media = matchMedia('(prefers-reduced-motion: reduce)')
/** Whether the person asked for less movement. */
export const quiet = () => S.R.settings.reducedMotion || media.matches
const ease = 'cubic-bezier(.18,.78,.16,1)'
const tween = (el: Element | null, frames: Keyframe[], duration = 350, delay = 0) => {
  if (!el || quiet() || typeof el.animate !== 'function') return
  el.animate(frames, { duration, delay, easing: ease, fill: 'backwards' })
}
export function frame(body: string) {
  const ctl = mac()
    ? ''
    : `<header class="nativeTitle" data-drag><span>Vibemon</span><div class="winCtl">${B('−', 'win:min', '', tr('Minimize'))}${B('□', 'win:zoom', '', tr('Maximize'))}${B('×', 'win:close', 'closeCtl', tr('Close'))}</div></header>`
  return `<div class="butterHost mainHost" data-pane="0">${ctl}<div class="deviceStage">${body}</div></div>`
}
let last = '',
  origin: DOMRect | undefined
export function beforePaint() {
  document.body.classList.toggle('lessMotion', S.R.settings.reducedMotion)
  const cards = $$('.butterHost .world')
  // Keep the animation clock on live refresh. Do not hold project text or input nodes.
  const stable = (scene: HTMLElement) => scene.dataset.scene + '-' + scene.className
  return (v: View, setup: boolean, keep: boolean) => {
    const key = setup ? 'setup' + S.R.setup : v.page + ':' + v.idx + ':' + v.p
    const same = last === key,
      prev = last
    last = key
    if (same) {
      $$('.butterHost .world').forEach((scene, i) => {
        if (cards[i] && stable(cards[i]) === stable(scene)) scene.replaceWith(cards[i])
      })
      return
    }
    if (keep && prev.split(':')[0] === key.split(':')[0] && v.page !== 'work' && v.page !== 'pref') return
    const target = $('.butterHost .content') || $('.butterHost .narrow')
    if (v.page === 'work' && origin && target && !setup) {
      const box = target.getBoundingClientRect(),
        start = origin
      tween(
        target,
        [
          {
            opacity: 0,
            transform: `translate(${(start.left + start.width / 2 - box.left - box.width / 2) * 0.22}px,${(start.top - box.top) * 0.4}px) scale(.89)`,
            borderRadius: '28px',
          },
          { opacity: 1, transform: 'none', borderRadius: '0' },
        ],
        430,
      )
    } else
      tween(
        target,
        [
          { opacity: 0.25, transform: 'translate3d(0,12px,0)' },
          { opacity: 1, transform: 'none' },
        ],
        345,
      )
    origin = undefined
    tween(
      $('.butterHost .deskentry'),
      [
        { opacity: 0, transform: 'translateY(18px)' },
        { opacity: 1, transform: 'none' },
      ],
      560,
      80,
    )
    tween($('.butterHost .metricFill'), [{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], 620, 120)
    $$('.butterHost .facts section, .butterHost .projCard, .butterHost .entries .storyRow')
      .slice(0, 10)
      .forEach((el, i) =>
        tween(
          el,
          [
            { opacity: 0, transform: 'translateY(9px)' },
            { opacity: 1, transform: 'none' },
          ],
          360,
          65 + i * 34,
        ),
      )
  }
}
export function chapter(n: number) {
  if (!$('.vista') || $('dialog[open]')) return
  const next = (n + 3) % 3,
    el = $('.vista .world'),
    text = $('.vista .welcomeText')
  if (!el || !text || next === welcome.scene) return
  const direction = n > welcome.scene ? 1 : -1
  welcome.scene = next
  el.dataset.scene = String(next)
  el.style.cssText = worldStyle(next)
  text.innerHTML = chapterText(next)
  tween(
    text,
    [
      { opacity: 0.15, transform: `translateX(${direction * 20}px)` },
      { opacity: 1, transform: 'none' },
    ],
    390,
  )
  $$('.indicator').forEach((el, i) => el.setAttribute('aria-pressed', String(i === next)))
}
export function bounce() {
  tween(
    $('.vista .spring'),
    [
      { transform: 'none' },
      { transform: 'translateY(6%) scale(1.13,.83)', offset: 0.15 },
      { transform: 'translateY(-48%) rotate(18deg) scale(.96,1.09)', offset: 0.46 },
      { transform: 'translateY(3%) scale(1.07,.91)', offset: 0.78 },
      { transform: 'none' },
    ],
    650,
  )
}
export function bindMotion(route: (cmd: string) => void) {
  let drag: { start: number; y: number; id: number; el: HTMLElement } | null = null
  document.addEventListener('pointerdown', (e) => {
    const el = (e.target as Element)?.closest<HTMLElement>('.vista,.workRead')
    origin = (e.target as Element)
      ?.closest<HTMLElement>('.bigStory,.storyRow,.goProject')
      ?.getBoundingClientRect()
    if (!el || !e.isPrimary || e.button !== 0) return
    drag = { start: e.clientX, y: e.clientY, id: e.pointerId, el }
  })
  document.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id || quiet()) return
    const el = $('.world', drag.el)
    el?.classList.add('dragging')
    el?.style.setProperty('--pan', Math.min(130, Math.max(-130, e.clientX - drag.start)) + 'px')
  })
  const end = (e: PointerEvent) => {
    if (!drag || drag.id !== e.pointerId) return
    const { start, y, el } = drag
    drag = null
    const scene = $('.world', el)
    scene?.classList.remove('dragging')
    scene?.style.removeProperty('--pan')
    const dx = e.clientX - start
    if (e.type === 'pointercancel' || Math.abs(dx) < 48 || Math.abs(dx) < Math.abs(e.clientY - y) * 1.5)
      return
    const dir = dx < 0 ? 1 : -1
    if (scene) chapter(welcome.scene + dir)
    else if (!getSelection()?.toString()) route('roll:' + dir)
    const block = (ev: MouseEvent) => {
      ev.stopImmediatePropagation()
      ev.preventDefault()
    }
    document.addEventListener('click', block, { capture: true, once: true })
    setTimeout(() => document.removeEventListener('click', block, true), 200)
  }
  document.addEventListener('pointerup', end)
  document.addEventListener('pointercancel', end)
  document.addEventListener('keydown', (e) => {
    if (
      $('dialog[open]') ||
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      e.isComposing ||
      !['ArrowLeft', 'ArrowRight'].includes(e.key)
    )
      return
    const dir = e.key === 'ArrowRight' ? 1 : -1
    if ($('.vista')) chapter(welcome.scene + dir)
    else if ($('.workRead')) route('roll:' + dir)
  })
}
