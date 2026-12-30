// When a plugin tells the person something: which reasons, where to, how it
// looks on the phone, and the question before the first one ever rings.
import { tr } from '../i18n'
import { B, E, S, hhmm, monthDay, weekday } from '../kit'
import type { Alert, OwnPlugin } from '../types'
import type { Controller } from '../buddy/controls'
import { mac } from '../buddy/kit'
import { critter, mascot } from './art'
import { mine, owned } from './catalog'
import { clock } from './facts'
import { phoneStop } from './share'
import { pressed } from './shell'
import { U } from './state'

const timeOf = (at: number) => {
  const d = new Date((at + S.R.offset * 60) * 1000)
  return `${d.getUTCHours()}:${d.getUTCMinutes()}`
}
const daysOf = (days: number[]) => {
  const list = [...days].sort()
  if (!list.length || list.length === 7) return tr('every day')
  if (list.join() === '1,2,3,4,5') return tr('on weekdays')
  if (list.join() === '6,7') return tr('at weekends')
  // Any Monday will do to name the days.
  return tr('on {days}', { days: list.map((d) => weekday(1_704_067_200 - S.R.offset * 60 + 43_200 + (d - 1) * 86_400)).join(', ') })
}
/** When it rings, written by the app wherever the app knows it. */
export const whenOf = (a: Alert) =>
  a.kind === 'date' && a.next
    ? tr('{day}, {time}', { day: monthDay(a.next), time: clock(timeOf(a.next)) })
    : a.kind === 'clock' && a.time
      ? tr('{time}, {days}', { days: daysOf(a.days), time: clock(a.time) })
      : a.how || a.title
export const bellWord = (o: OwnPlugin) => {
  const n = o.allowed ? o.alerts.filter((a) => a.on).length : 0
  return n ? tr('Alerts {n}', { n }) : tr('Alerts')
}
const machine = () => (mac() ? tr('This Mac') : tr('This PC'))
const flip = (cmd: string, label: string, on: boolean) =>
  B('<i class="flip"></i>', cmd, 'flipOnly', label).replace('<button', `<button role="switch" aria-checked="${on}"`)

function lock(o: OwnPlugin, a?: Alert) {
  const at = a?.next || S.R.now
  const p = mine(o)
  const note =
    a && o.phone
      ? `<div class="bubble">${mascot(p, 36)}<div><span><b class="oneLine">${E(o.name)}</b><small>${tr('now')}</small></span><p>${E(a.text)}</p></div></div>`
      : ''
  return `<div class="lock" role="img" aria-label="${tr('The alert on a locked phone')}" style="--g:${p.g};--b:${p.b}"><i class="notch"></i><span>${monthDay(at)} ${weekday(at)}</span><b class="hour">${hhmm(at).replace(/ [AP]M$/, '')}</b>${note}${critter(p.b, 1, 'hop')}</div>`
}
export function bellView(o: OwnPlugin) {
  const peek = o.alerts.find((a) => a.id === U.peek) ?? o.alerts.find((a) => a.on) ?? o.alerts[0]
  const rows = o.alerts
    .map(
      (a) =>
        `<li class="${a === peek ? 'seen' : ''}">${B(`<b>${E(a.title)}</b><small>${E(whenOf(a))}</small>`, 'bPeek:' + a.id, 'why')}${flip(`bAlert:${a.id}:${a.on ? 0 : 1}`, E(a.title), a.on && o.allowed)}</li>`,
    )
    .join('')
  const soon = S.R.live.bells === -1 && o.phone
  return `<div class="bells"><div class="grow"><h2>${tr('When should it tell you?')}</h2>
 ${rows ? `<ul>${rows}</ul><p>${tr('Say another moment on the right and it is added.')}</p>` : `<p class="first">${tr('Nothing yet. Say it on the right, for example “Tell me at 9 what is left today”.')}</p>`}
 <h3>${tr('Where should it go?')}</h3><div class="where">${pressed(B(tr('Phone'), 'bPhone'), o.phone)}${pressed(B(machine(), 'bMac'), o.mac)}</div>
 ${soon ? `<p class="soon">${tr('The phone side is not switched on yet. Until then it comes to {machine}.', { machine: machine() })}</p>` : ''}
 <p class="small">${tr('Alerts with a date come even while this computer is off. The rest are checked by Vibemon while it is on. Nothing rings from 11 PM to 8 AM, and one app sends at most five a day.')}</p></div>
 <div class="phoneSide">${lock(o, peek)}${B(U.rang || tr('Send one as a test'), 'bRing', 'pale', '', !peek)}<small>${phoneStop(o) ? tr('Pressing the alert opens your board on the phone') : tr('Pressing the alert opens this app on the phone')}</small></div></div>`
}

/** Asked once, before the first alert of a plugin may ring. */
export function offerBells(c: Controller, id: string) {
  const o = owned(id)
  const a = o?.alerts.find((x) => x.on) ?? o?.alerts[0]
  if (!o || !a) return
  c.show(
    `<section class="butterHost sheetBody askSheet"><div class="who">${mascot(mine(o), 46)}<h2>${tr('This app wants to send alerts to your phone')}</h2></div>
 <div class="askQuote"><small>${E(whenOf(a))}</small><b>“${E(a.text)}”</b></div>
 <p>${tr('They go only to your own phone, signed in to Vibemon. Each one can be turned off.')}</p>
 <div class="pair">${B(tr('No alerts'), 'bAllow:0', 'pale')}${B(tr('Get alerts'), 'bAllow:1', 'gold')}</div></section>`,
  )
}
export async function ringOnce(c: Controller, id: string) {
  const o = owned(id)
  const a = o?.alerts.find((x) => x.id === U.peek) ?? o?.alerts.find((x) => x.on) ?? o?.alerts[0]
  if (!o || !a) return
  const out = (await c.native('pluginRing', JSON.stringify({ id, alert: a.id }))) as { mac: boolean; phone: string } | null
  if (!out) return
  U.rang =
    out.phone === 'sent'
      ? tr('Sent')
      : out.mac
        ? tr('Sent to {machine}', { machine: machine() })
        : out.phone === 'soon'
          ? tr('The phone is not ready yet')
          : tr("Couldn't send it")
  c.paint(true)
}
