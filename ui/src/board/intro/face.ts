// The words and buttons over the opening scene.
import { E } from '../../kit'

export type Act = [words: string, run: () => void, kind?: 'main']
export class Face {
  private title: HTMLElement
  private line: HTMLElement
  private acts: HTMLElement
  private keys: HTMLElement
  private last = ''
  constructor(private root: HTMLElement) {
    const part = (name: string) => root.querySelector(name) as HTMLElement
    this.title = part('h1')
    this.line = part('.itSay p')
    this.acts = part('.itActs')
    this.keys = part('.itKeys')
    this.last = this.title.dataset.said ?? ''
  }
  /** Where the scene is, for the styles and the checks. */
  at(step: string) {
    this.root.dataset.step = step
  }
  say(title: string, line = '') {
    // The same title stays where it is; only a new one rises.
    if (title !== this.last)
      this.title.innerHTML = title
        .split('\n')
        .map((l, i) => `<span><b style="animation-delay:${i * 0.07}s">${E(l)}</b></span>`)
        .join(' ')
    this.last = title
    // A sentence breaks between sentences first.
    this.line.innerHTML = line
      .split(/(?<=[.?!]) /)
      .map((s) => `<span>${E(s)}</span>`)
      .join(' ')
    this.line.style.animation = 'none'
    void this.line.offsetWidth
    this.line.style.animation = ''
  }
  private fill(box: HTMLElement, list: Act[]) {
    const held = box.contains(document.activeElement)
    box.replaceChildren(
      ...list.map(([words, run, kind = '']) => {
        const b = document.createElement('button')
        b.type = 'button'
        b.className = kind
        b.textContent = words
        b.onclick = run
        return b
      }),
    )
    return held
  }
  /** The buttons of this moment. Whoever presses them by key keeps their
   * place, on the button that leads on. */
  offer(list: Act[] = []) {
    if (this.fill(this.acts, list)) this.wants = true
    this.follow()
  }
  /** What a hand does in the picture, for those who use the keys: seen once
   * one of them is reached. */
  reach(list: Act[] = [], near: (i: number) => void = () => {}) {
    if (this.fill(this.keys, list)) this.wants = true
    Array.from(this.keys.children).forEach((b, i) => {
      b.addEventListener('focus', () => b.matches(':focus-visible') && near(i))
      b.addEventListener('blur', () => near(-1))
    })
    this.follow()
  }
  private wants = false
  private follow() {
    if (!this.wants) return
    const next = this.acts.querySelector<HTMLElement>('.main') ?? this.acts.querySelector<HTMLElement>('button') ?? this.keys.querySelector<HTMLElement>('button')
    if (!next) return
    this.wants = false
    next.focus({ preventScroll: true })
  }
}
