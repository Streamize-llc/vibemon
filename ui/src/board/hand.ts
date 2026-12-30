// Work a page wants a coding tool to do. The person reads who gets it and the
// exact words first, unless they told this one plugin not to ask again.
import { act, shell } from '../bridge'
import { tr } from '../i18n'
import { B, E, S } from '../kit'
import type { Controller } from '../buddy/controls'
import { projects } from '../views'
import { mascot } from './art'
import { mine, owned, plugin } from './catalog'
import type { Wish } from './runner'
import { U } from './state'

type Seat = { session: string; project: number; name: string; tool: string; title: string; stand: string; at: number }
const stands = (status: string) =>
  status === 'working' || status === 'background'
    ? tr('Working now')
    : ['approval', 'question', 'waiting'].includes(status)
      ? tr('Waits for you')
      : tr('Resting')
/** Sessions it could go to: the open ones first, then the newest records. */
function seats(name: string): Seat[] {
  const open = S.R.live.now.rows.map((r) => ({
    session: r.session,
    project: r.project,
    name: r.name,
    tool: r.tool,
    title: r.title,
    stand: stands(r.status),
    at: r.since,
  }))
  const past = projects().flatMap((p) =>
    p.sessions.map((s) => ({
      session: s.id,
      project: p.id,
      name: p.name,
      tool: s.tool,
      title: s.title,
      stand: tr('Closed'),
      at: s.ended || s.started,
    })),
  )
  const known = new Set(open.map((s) => s.session))
  const all = [
    ...open.sort((a, b) => b.at - a.at),
    ...past.filter((s) => !known.has(s.session)).sort((a, b) => b.at - a.at),
  ].filter((s) => s.session)
  const here = name ? all.filter((s) => s.name === name) : all
  return here.slice(0, 8)
}
/** The list on screen, so a later look at the sessions moves nothing. */
let listed: Seat[] = []
const line = (s: Seat) => [s.name, s.tool, s.stand].map(E).join(' · ')

export function askWork(c: Controller, wish: Wish) {
  const o = owned(wish.own)
  if (!o) return
  const list = (listed = seats(wish.project))
  picked = 0
  U.work = wish
  if (o.trusted && list.length) return void send(c, false)
  const pick =
    list.length > 1
      ? `<select data-seat aria-label="${tr('Which session')}">${list.map((s, i) => `<option value="${i}">${line(s)}${s.title ? ' · ' + E(s.title.slice(0, 40)) : ''}</option>`).join('')}</select>`
      : list.length
        ? `<small>${line(list[0])}</small>`
        : ''
  c.show(
    `<section class="butterHost sheetBody askSheet"><div class="who">${mascot(plugin(o.id) ?? mine(o), 46)}<h2>${tr('This app wants to send work to a session')}</h2></div>
 <div class="askQuote">${pick}<b>“${E(wish.text)}”</b></div>
 ${
   list.length
     ? `<p>${tr('The AI starts right after you send it. What was sent stays in your work records.')}</p>${B(tr('Send this once'), 'bWork:once', 'gold')}<div class="pair">${B(tr('Don’t ask for this app again'), 'bWork:always', 'pale')}${B(tr('Don’t send'), 'close', 'pale')}</div>`
     : `<p>${wish.project ? tr('There is no session for {project} yet. Open Claude Code or Codex there once, then send it.', { project: E(wish.project) }) : tr('There is no session yet. Open Claude Code or Codex once, then send it.')}</p>${B(tr('OK'), 'close', 'pale')}`
 }</section>`,
  )
}
/** Which of the sessions was picked, read before the sheet goes away. */
let picked = 0
document.addEventListener('change', (e) => {
  const t = e.target as HTMLSelectElement
  if (t.matches?.('select[data-seat]')) picked = Number(t.value)
})
export async function send(c: Controller, always: boolean) {
  const wish = U.work
  const to = listed[picked]
  U.work = null
  if (!wish || !to) return
  if (always) S.R = await act({ op: 'board', change: { do: 'trust', id: wish.own, on: true } }).catch(() => S.R)
  const quiet = owned(wish.own)?.trusted && !always
  const { own, id, text } = wish
  const work = { own, id, text, project: to.project, session: to.session, title: to.title }
  try {
    await shell('pluginWork', JSON.stringify(work))
  } catch (why) {
    return c.toast(typeof why === 'string' ? why : tr("Couldn't send it"))
  }
  if (quiet) c.toast(tr('Sent to {project}: “{text}”', { project: to.name, text: text.length > 60 ? text.slice(0, 60) + '…' : text }))
  else c.toast(tr('Sent. You can follow it in the app.'))
  c.reload()
}
