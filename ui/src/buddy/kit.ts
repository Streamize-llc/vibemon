import { I, mark, avatar } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S, when } from '../kit'
import type { Project, Event } from '../types'
import { proj, projects } from '../views'
import { sprite, world } from './world'

export const mac = () => S.R.platform === 'macos'
export const device = () => (S.R.live.sample ? tr('Sample data') : mac() ? tr('This Mac') : tr('This PC'))
export const ink = (p: Project) => Math.max(0, (p.id - 1) % 3)
export const badge = (p: Pick<Project, 'name'>, i = 0) =>
  `<i aria-hidden="true" class="badge b${i % 3}">${E(Array.from(p.name.trim())[0]?.toUpperCase() || '·')}</i>`
export const chip = (title: string, cl = '') => `<span class="chip ${cl}">${title}</span>`
export const notice = (title: string, ic = 'info') =>
  `<div class="notice">${I(ic)}<span>${title}</span></div>`
export const link = (act: string, text: string, ic = '') => B((ic ? I(ic) : '') + text, act, 'text')
export const icon = (act: string, ic: string, label: string, cls = '') =>
  B(I(ic), act, 'iconbtn ' + cls, label)
export const cta = (act: string, text: string, off = false, style = 'gold') =>
  B(text, act, 'btn ' + style, '', off)
export const group = (title: string, body: string) =>
  `<section class="group"><h3>${title}</h3><div class="box">${body}</div></section>`
export const pane = (body: string, cl = '') =>
  `<main class="plane ${cl}"><div class="content">${body}</div></main>`
export const heading = (title: string, extra = '') =>
  `<div class="between caption"><h1>${title}</h1>${extra}</div>`
export const titleLine = (title: string, act = '', label = tr('View all')) =>
  `<div class="between titleline"><h2>${title}</h2>${act ? link(act, label + I('right')) : ''}</div>`
export const innerBar = (title: string, extra = '', prev = 'back') =>
  `<div class="innerBar">${icon(prev, 'left', tr('Back'))}<h1>${title}</h1><div>${extra}</div></div>`
export const blank = (title: string, desc: string, extra = '') =>
  `<div class="blank"><div class="emptyBuddy">${sprite()}</div><h2>${title}</h2><p>${desc}</p>${extra}</div>`
export const pressed = (button: string, on: boolean) =>
  button.replace('<button', `<button aria-pressed="${on}"`)
const iconStart = (ic: string) => (!ic ? '' : ic.startsWith('<') ? ic : `<i class="square">${I(ic)}</i>`)
const rowContents = (ic: string, title: string, desc: string, end: string) =>
  iconStart(ic) + `<span class="grow"><b>${title}</b>${desc ? `<small>${desc}</small>` : ''}</span>` + end
export const row = (act: string, ic: string, title: string, desc = '', end = act ? I('right') : '') => {
  const html = rowContents(ic, title, desc, end)
  return act ? B(html, act, 'row') : `<div class="row">${html}</div>`
}
export const toggle = (
  act: string,
  ic: string,
  title: string,
  desc: string,
  on: boolean,
  check = false,
  disabled = false,
) =>
  B(
    rowContents(
      ic,
      title,
      desc,
      check ? `<i class="check">${on ? I('check') : ''}</i>` : '<i class="toggle"></i>',
    ),
    act,
    'row',
    '',
    disabled,
  ).replace('<button', `<button role="${check ? 'checkbox' : 'switch'}" aria-checked="${on}"`)
export const seg = (id: string, labels: string[], v: number) =>
  `<div class="seg">${labels.map((l, i) => pressed(B(l, id + ':' + i), i === v)).join('')}</div>`
export const bySource = (p: Project) => p.events.find((e) => e.id === p.source)
export const time = (n: number) => (n ? when(n) : tr('No records'))
export const byId = (id: number) => proj(id) ?? projects()[0]
export const profile = (size: number) =>
  S.social.account.signedIn
    ? avatar(size)
    : `<span class="localIcon" style="width:${size}px;height:${size}px">${mark()}</span>`
export const profileName = () =>
  E(
    S.social.account.signedIn
      ? S.social.account.name || S.social.account.email || tr('Personal space')
      : tr('Local workspace'),
  )
export const projectCount = (n: number) => trn(n, '{n} project', '{n} projects')
export const next = (p: Project) => p.next || p.suggestion || tr('No next step was recorded.')
export const unverified = () => tr('No additional checks were recorded.')
export const hasCommand = (e?: Event) => !!e?.handoff
export const workTitle = (p: Project) => p.title || bySource(p)?.title || p.name
export const heroData = (p: Project, story = false) => {
  // A result can lead the feed only when it belongs to the exact record being read.
  const m = story ? p.story.metric : p.metric
  return {
    subject: E((story ? p.story.title : workTitle(p)) || p.name),
    num: m ? E(m.before + ' → ' + m.after) : E(story ? p.story.reason || p.state : p.state),
    proof: E(m?.quote || (story ? p.story.observed : p.observed) || time(story ? p.story.at : p.at)),
  }
}
export function hero(p: Project, portrait = false) {
  const i = ink(p),
    d = heroData(p, portrait),
    art = world([0, 2, 1][i], true)
  if (portrait)
    return `<div class="journalPic p${i}">${art}<div class="coverType"><span>${d.subject}</span><strong>${d.num}</strong><small>${d.proof}</small></div></div>`
  return B(
    `<div class="storyArt">${art}</div><span class="storyMeta">${badge(p, i)}<span>${E(p.name)}</span>${I('right')}</span><span class="storyStat"><span>${d.subject}</span><strong>${d.num}</strong></span><span class="storyProof">${I('ok')}<span>${d.proof}</span></span>`,
    'readWork:' + p.id,
    'bigStory p' + i,
  )
}
export const startLogo = () => mark()
