// Small builders that return markup, and the shared screen state. A builder
// never escapes its arguments: callers escape anything that came from a file.
import { I, bug, mark } from './art'
import { lang, tr, trn } from './i18n'
import type { Project, Report, Social } from './types'

export type View = {
  page: string
  p: number
  ch: number
  filter: number
  idx: string
  key: string
  range: number
  choice: number
  text?: string
  show?: boolean
  correcting?: boolean
  commentary?: string
}
export type Pane = { cur: View; stack: View[]; fwd: View[] }
export const S = {
  R: null as unknown as Report,
  win: 'main',
  pane: null as unknown as Pane,
  overlay: false,
  sheet: -1,
  collapsed: false,
  selected: 0,
  ch: 1,
  diag: false,
  social: {
    account: { available: false, signedIn: false, name: '', email: '', provider: '', waiting: false },
    server: '',
    accounts: [],
    posts: [],
    linking: '',
    sending: '',
    message: '',
  } as Social,
}

export const $ = <T extends Element = HTMLElement>(sel: string, el: ParentNode = document) =>
  el.querySelector<T>(sel)
export const $$ = <T extends Element = HTMLElement>(sel: string, el: ParentNode = document) =>
  Array.from(el.querySelectorAll<T>(sel))
const escapes: Record<string, string> = {
  '<': '&lt;',
  '>': '&gt;',
  '&': '&amp;',
  '"': '&quot;',
  "'": '&#39;',
}
export const E = (t: unknown) => String(t ?? '').replace(/[<>&"']/g, (k) => escapes[k])

export const B = (t: string, a: string, cl = '', label = '', disabled = false) =>
  `<button type="button" data-do="${E(a)}" class="${cl}" ${label ? `aria-label="${E(label)}" title="${E(label)}"` : ''} ${disabled ? 'disabled' : ''}>${t}</button>`
export const ic = (name: string, a: string, label: string, extra = '') =>
  B(I(name), a, 'icon ' + extra, label)
export const btn = (t: string, a: string, icon = '', cl = '', blocked = false) =>
  B((icon ? I(icon) : '') + t, a, 'btn ' + cl, '', blocked)
export const navbtn = (t: string, a: string) => B(t + I('right'), a, 'jumplink')
export const tag = (t: string, cl = '') => `<span class="tag ${cl}">${t}</span>`
export const block = (t: string, b: string, a = '') =>
  `<section><div class="between section"><h3>${t}</h3>${a}</div>${b}</section>`
export const note = (txt: string, i = 'info') => `<div class="note">${I(i)}<div>${txt}</div></div>`
export const group = (x: string) => `<div class="group">${x}</div>`
export const area = (txt: string, k: string, val: string, ph = '', r = 3, n = 600) =>
  `<label class="field"><span>${txt}</span><textarea data-bind="${k}" rows="${r}" placeholder="${E(ph)}" maxlength="${n}">${E(val)}</textarea></label>`
const optNames = (): Record<string, string> => ({
  jumpProject: tr('Choose a project'),
  engine: tr('How summaries are written'),
  retention: tr('Keep summaries for'),
  range: tr('Period'),
  expiry: tr('Access expires'),
  ask: tr('Question'),
  choice: tr('Project'),
  language: tr('Language'),
})
export const opt = (key: string, ls: [number, string][], value: number) =>
  `<label class="select"><select aria-label="${optNames()[key] || tr('Choose')}" data-opt="${key}">${ls.map(([i, t]) => `<option value="${i}" ${value === i ? 'selected' : ''}>${E(t)}</option>`).join('')}</select>${I('down')}</label>`
export const options = (key: string, labels: string[], value: number) =>
  opt(
    key,
    labels.map((x, i) => [i, x]),
    value || 0,
  )
/** Each language in its own words, so it can be found from any other. */
export const spokenHere = ['English', '한국어'] // i18n-ok
export const languageNames = () => [tr('System default'), ...spokenHere]
export const seg = (ls: string[], k: string, i: number, cl = '') =>
  `<div class="seg ${cl}">${ls.map((t, j) => B(t, k + ':' + j, i === j ? 'sel' : '').replace('<button', `<button aria-pressed="${i === j}"`)).join('')}</div>`
export const line = (t: string, sub: string, action: string, start = '', end = I('right'), cl = '') =>
  B(
    `${start ? (start[0] === '<' ? start : I(start)) : ''}<span class="grow"><strong>${t}</strong>${sub ? `<small>${sub}</small>` : ''}</span>${end}`,
    action,
    'line ' + cl,
  )
export const toggle = (t: string, sub: string, cmd: string, on: boolean, blocked = false) =>
  B(
    `<span class="grow"><strong>${t}</strong>${sub ? `<small>${sub}</small>` : ''}</span><i class="switch ${on ? 'on' : ''}"></i>`,
    cmd,
    'line',
    '',
    blocked,
  ).replace('<button', '<button role="switch" aria-checked="' + !!on + '"')
export const empty = (t: string, s: string, action = '') =>
  `<div class="empty">${bug('sleep')}<b>${t}</b><p>${s}</p>${action}</div>`
export const duo = (a: string, b: string) => `<div class="duo">${a + b}</div>`
export const mini = (icon: string, cl = '') => `<span class="square ${cl}">${I(icon)}</span>`
export const strip = (t: string, x: string) =>
  `<div class="between strip"><span>${t}</span><b>${x}</b></div>`
export const divider = '<hr>'
export const softButton = (l: string, cmd: string, icon: string) =>
  B((icon ? I(icon) : '') + l, cmd, 'softbtn')
export const signal = (text: string, status = 'green') =>
  `<span class="state ${status}"><i></i>${text}</span>`
export const heading = (s: string, tail = '') =>
  `<div class="between heading"><h3>${s}</h3>${tail}</div>`
export const catLinks = (h: string, rows: (false | [string, string, string, string?])[]) =>
  block(
    h,
    rows
      .filter((r): r is [string, string, string, string?] => !!r)
      .map(([title, key, icon, sub]) => line(title, sub || '', key, icon))
      .join(''),
  )
export const searchBox = (v: View, txt: string) =>
  `<label class="search">${I('search')}<input data-bind="key" type="search" autocomplete="off" aria-label="${txt}" placeholder="${txt}" value="${E(v.key)}"></label>`

const glyphArt = [
  '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M3 4h18v4H3zm0 6h10v4H3zm0 6h7v4H3zm12-6 6 5-6 5z"/></svg>',
  mark(),
  I('spark'),
  I('activity'),
  I('code'),
]
export const glyph = (p: Project, size = 31) =>
  `<span class="glyph g${p.id % 5}" style="--sz:${size}px">${glyphArt[p.id % 5]}</span>`
export const byProject = (p: Project, n = 22) =>
  `<span class="byproj">${glyph(p, n)} ${E(p.name)}</span>`
export const xChannel = I('twitter') + '<span class="srOnly">X</span>'
/** Instagram takes finished pieces only, so it has no drafts of its own. */
export const logoNet = (ch: number) => I(['twitter', 'threads', 'instagram'][ch] ?? 'threads')
export const channels = ['X', 'Threads', 'Instagram']
export const styles = () => [tr('As usual'), tr('Concise'), tr('Log style')]
export const toneOptions = () => [tr('Everyday'), tr('Short'), tr('Dev log')]
export const machine = () => (S.R.platform === 'macos' ? 'Mac' : 'PC')

// Times arrive as epoch seconds. They are shown in the zone the native side
// reported, so both windows and the native notification agree. The shifted
// Date is read through its UTC fields.
const local = (at: number) => new Date((at + S.R.offset * 60) * 1000)
export const dayOf = (at: number) => Math.floor((at + S.R.offset * 60) / 86400)
const two = (n: number) => String(n).padStart(2, '0')
const ko = () => lang() === 'ko'
const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
export const hhmm = (at: number) => {
  const d = local(at)
  const h = d.getUTCHours()
  const m = two(d.getUTCMinutes())
  return ko() ? `${two(h)}:${m}` : `${h % 12 || 12}:${m} ${h < 12 ? 'AM' : 'PM'}`
}
export const monthDay = (at: number) => {
  const d = local(at)
  return ko()
    ? `${d.getUTCMonth() + 1}월 ${d.getUTCDate()}일` // i18n-ok
    : `${months[d.getUTCMonth()]} ${d.getUTCDate()}`
}
export const when = (at: number) => {
  if (!at) return tr('No record')
  const gap = dayOf(S.R.now) - dayOf(at)
  return gap <= 0
    ? hhmm(at)
    : gap === 1
      ? tr('Yesterday')
      : gap < 7
        ? trn(gap, '{n} day ago', '{n} days ago')
        : monthDay(at)
}
export const stamp = (at: number) =>
  !at ? tr('No record') : ko() ? `${monthDay(at)} ${hhmm(at)}` : `${monthDay(at)}, ${hhmm(at)}`
export const dotted = (at: number) => {
  const d = local(at)
  return ko()
    ? `${two(d.getUTCMonth() + 1)}.${two(d.getUTCDate())}`
    : `${d.getUTCMonth() + 1}/${d.getUTCDate()}`
}
/** A length of time in the units people say: hours and minutes. */
export const span = (seconds: number) => {
  const m = Math.round(seconds / 60)
  return m < 1
    ? tr('under a minute')
    : m < 60
      ? tr('{m} min', { m })
      : m % 60
        ? tr('{h} hr {m} min', { h: Math.floor(m / 60), m: m % 60 })
        : tr('{h} hr', { h: m / 60 })
}
const weekdays = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
export const weekday = (at: number) => {
  const i = local(at).getUTCDay()
  return ko() ? '일월화수목금토'[i] : weekdays[i] // i18n-ok
}
export const range = (days: number) => {
  const from = S.R.now - (days - 1) * 86400
  return ko() ? `${dotted(from)} – ${dotted(S.R.now)}` : `${monthDay(from)} – ${monthDay(S.R.now)}`
}
