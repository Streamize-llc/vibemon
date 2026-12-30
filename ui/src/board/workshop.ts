/** Plugins made from inside the person's own coding tool: the switch, the
 * command to type, and a draft that arrives from there. */
import { I } from '../art'
import { tr } from '../i18n'
import { B, S } from '../kit'
import type { Controller } from '../buddy/controls'
import { group, notice, row, toggle } from '../buddy/kit'
import { owned } from './catalog'
import { open, settle } from './make'
import { judge } from './runner'
import { U } from './state'

/** Claude Code takes a command after a slash, Codex after a dollar sign. */
const typed = ['/vibemon-plugin', '$vibemon-plugin']
const names = ['Claude Code', 'Codex']
const ready = () => [0, 1].filter((i) => S.R.settings.workshop[i])
/** The tools on this computer, by the names a person knows. */
const here = () => {
  const both = names.filter((_, i) => S.R.live.writers?.[i])
  return both.length === 1 ? both[0] : tr('Claude Code or Codex')
}

export const workshopGroup = () => {
  const on = ready()
  const wait = S.R.live.fitting
  return (
    group(
      tr('Plugins'),
      toggle(
        'workshop:' + (on.length ? 'off' : 'on'),
        'code',
        tr('Make plugins in {tool}', { tool: here() }),
        wait ? tr('Setting up the command…') : tr('Type a command in the chat and the draft arrives in this app.'),
        !!on.length,
        false,
        wait,
      ) + on.map((i) => row('copyCommand:' + i, 'copy', `<code>${typed[i]}</code>`, names[i], tr('Copy'))).join(''),
    ) + (on.length ? notice(tr('Type what you want to see after the command. Conversations that were already open need to be started again.')) : '')
  )
}
/** The same offer where a plugin is started. */
export const workshopLine = () => {
  const on = ready()
  if (S.R.live.sample || (!on.length && !S.R.live.writers?.some(Boolean))) return ''
  const line = (text: string, end: string) => `<div class="infoBox line orTyped"><span>${text}</span>${end}</div>`
  if (S.R.live.fitting) return line(tr('Setting up the command…'), '')
  if (!on.length)
    return line(tr('You can also make one without leaving {tool}.', { tool: here() }), B(tr('Turn on'), 'workshop:on', 'pale sm'))
  return line(
    tr('You can also type {command} in {tool}.', { command: `<code>${typed[on[0]]}</code>`, tool: names[on[0]] }),
    B(I('copy') + tr('Copy'), 'copyCommand:' + on[0], 'pale sm'),
  )
}
export function workshopAct(c: Controller, k: string, arg: string) {
  if (k === 'copyCommand') c.copy((typed[Number(arg)] ?? typed[0]) + ' ')
  else void c.native('workshop', arg)
}

/** The tool waits for this one, so it runs whatever is on the screen. */
export const look = (wish: string) =>
  judge(wish)
    .then(({ id, at, fine }) => settle(id, at, fine))
    .catch(() => {})
/** A finished draft. Whoever is still in the coding tool finds it open when
 * they come over; whoever is busy here is only told. */
export function drafted(c: Controller, id: string, busy: boolean) {
  const o = owned(id)
  if (!o) return
  if (S.pane.cur.page === 'make' && S.pane.cur.idx === id) {
    U.view = o.versions[o.cur]?.full ? 'full' : 'card'
    c.paint(true)
  } else if (!busy && !document.hasFocus()) open(c, id)
  else c.toast(tr('“{name}” is drawn. You can open it on the left.', { name: o.name }))
}
