// What each social account is for and who writes on it. A product's own post
// settings live on its sheet; this is only what differs by account. The AI that
// looks for ideas reads it, and nothing is posted from here.
import { B, E, S, channels } from '../kit'
import { I } from '../art'
import { tr } from '../i18n'
import { signedIn, linked, accountOf, net } from '../social'
import { badge, cta, heading, icon, link, notice, pane, profile } from './kit'
import type { Controller } from './controls'
import { fresh, infer, revise, type Memory, type Rules } from './channelEngine'
import './channels.css'

let chosen = '',
  busy = false
const sample: Record<string, { rev: number; data: Memory }> = {}

const titles = () => [tr('Why I changed course'), tr('What I tested'), tr('Available to customers')]
const hints = () => [
  tr('Look for decisions and the reasons behind them. Skip minor changes.'),
  tr('Share experiments with a comparison and a recorded result.'),
  tr('Introduce features customers can already use.'),
]
export function forgetChannels() {
  chosen = ''
  for (const k of Object.keys(sample)) delete sample[k]
}
function accounts() {
  const list = [1, 0].flatMap((ch) => {
    const a = accountOf(ch)
    if (!linked(ch) || !a) return []
    const generation = a.binding || (a.linkedAt && a.handle ? a.linkedAt + '-' + a.handle : '')
    return generation
      ? [{ ch, key: net[ch] + '-' + generation, name: a.handle ? '@' + a.handle : channels[ch] }]
      : []
  })
  return [...list, { ch: -1, key: 'local', name: tr('Private drafts') }]
}
function context() {
  const all = accounts()
  const a = all.find((x) => x.key === chosen) ?? all[0]
  const saved = (S.R.live.sample ? sample : S.social.studio)?.[a.key]
  return { a, m: saved?.data || fresh(), rev: saved?.rev || 0 }
}
type Ctx = ReturnType<typeof context>
const who = (a: Ctx['a']) =>
  `<span class="cm-identity">${profile(34)}<span><b>${E(a.name)}</b><small>${a.ch < 0 ? tr('No publishing') : I(a.ch ? 'threads' : 'twitter') + channels[a.ch]}</small></span></span>`
const accountRows = (now: string) =>
  accounts()
    .map((a) => B(who(a), 'cmSwitch:' + a.ch, 'cm-acc ' + (a.key === now ? 'is-active' : '')))
    .join('')
const field = (id: string, title: string, value: string, lines = 1) =>
  `<label class="cm-field">${title}<textarea id="cm-${id}" rows="${lines}" maxlength="320">${E(value)}</textarea></label>`

export function channelSettings() {
  const { a, m, rev } = context()
  const r = m.rules
  return pane(
    `<div class="cm-settings">${heading(tr('Direction by account'), link('finding', tr('Product settings') + I('right')))}
 <p class="cm-why">${tr('Product settings are for each product. Set this only when an account needs its own direction.')}</p>
 <div class="between cm-top">${B(who(a) + I('down'), 'cmAccounts', 'cm-switch')}${link('channels', tr('Social accounts'), 'link')}</div>
 <div class="cm-columns" data-scope="${E(a.key)}" data-rev="${rev}"><section class="cm-paper">${field('goal', tr('What do you want to write about?'), r.goal, 3)}
 <div class="cm-chips">${titles()
   .map((t, i) => B(t, 'cmExample:' + i))
   .join('')}</div>${field('audience', tr('Who should read it?'), r.audience)}
 <h3>${tr('Projects this account is for')}</h3><div class="cm-checks">${
   S.R.projects
     .map(
       (p) =>
         `<label><input type="checkbox" name="cm-project" value="${p.id}" ${r.projects.includes(String(p.id)) ? 'checked' : ''}>${badge(p, 0)}${E(p.name)}</label>`,
     )
     .join('') || link('pref:projects', tr('Manage projects'), 'folder')
 }</div></section>
 <section class="cm-paper">${field('bio', tr('What experience shapes your perspective?'), m.voice.bio, 3)}<small class="cm-why">${tr('It goes to the AI with your work, for the point of view only.')}</small>
 ${field('prefer', tr('Prioritize'), r.prefer)}${field('exclude', tr('Exclude'), r.exclude)}${field('privateTerms', tr('Never share'), r.privateTerms)}
 ${notice(tr('Separate words with commas. Records and posts with a word under Never share are left out.'))}
 <div class="between">${m.previous ? link('cmRestore', tr('Previous rules'), 'undo') : '<span></span>'}${cta('cmSave', tr('Save'))}</div></section></div></div>`,
    'cm-page',
  )
}

const value = (key: string) => document.querySelector<HTMLTextAreaElement>('#cm-' + key)?.value.trim() ?? ''
const readForm = (r: Rules): Rules => ({
  ...r,
  goal: value('goal'),
  audience: value('audience'),
  angle: infer(value('goal')) || r.angle,
  projects: Array.from(
    document.querySelectorAll<HTMLInputElement>('input[name="cm-project"]:checked'),
    (e) => e.value,
  ),
  prefer: value('prefer'),
  exclude: value('exclude'),
  privateTerms: value('privateTerms'),
})
export function channelAction(cmd: string, ctrl: Controller) {
  const [action, arg] = cmd.split(':')
  const { a, m, rev } = context()
  if (busy) return
  async function save(data: Memory) {
    const form = document.querySelector<HTMLElement>('.cm-columns[data-scope]')
    if (form && (form.dataset.scope !== a.key || Number(form.dataset.rev) !== rev))
      return ctrl.toast(tr('This changed in another window. Open it again.'))
    busy = true
    try {
      const next = S.R.live.sample
        ? { data, rev: rev + 1 }
        : ((await ctrl.native('studioSave', JSON.stringify({ scope: a.key, rev, data }))) as {
            rev: number
            data: Memory
          } | null)
      if (!next || next.rev !== rev + 1 || a.key !== context().a.key) return
      if (!S.R.live.sample && !signedIn()) return
      const cache = S.R.live.sample ? sample : (S.social.studio ??= {})
      cache[a.key] = next
      ctrl.paint(true)
      ctrl.toast(tr('Saved. The next look for ideas follows it.'))
    } finally {
      busy = false
    }
  }
  switch (action) {
    case 'cmAccounts':
      return ctrl.show(
        `<section class="butterHost sheetBody"><header><h2>${tr('Switch account')}</h2>${icon('close', 'x', tr('Close'))}</header><div class="dialogBody cm-dialog">${accountRows(a.key)}</div><footer>${cta('channels', tr('Social accounts'))}</footer></section>`,
      )
    case 'cmSwitch':
      chosen = accounts().find((x) => x.ch === Number(arg))?.key ?? ''
      return ctrl.go(S.pane.cur.page)
    case 'cmExample': {
      const el = document.querySelector<HTMLTextAreaElement>('#cm-goal')
      if (el) el.value = hints()[Number(arg)] ?? el.value
      return
    }
    case 'cmSave': {
      const rules = readForm(m.rules)
      const bio = value('bio')
      if (!rules.goal && !bio) return ctrl.toast(tr('Add a direction or select an example.'))
      const same = JSON.stringify(rules) === JSON.stringify(m.rules)
      return void save({ ...(same ? m : revise(m, rules)), voice: { ...m.voice, bio } })
    }
    case 'cmRestore':
      return m.previous ? void save(revise(m, m.previous)) : undefined
  }
}
