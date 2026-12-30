// Which coding tool, signed in to which account, makes a plugin. Nothing is
// chosen for the person: the first press of "Make" opens this list.
import { tr } from '../i18n'
import { B, E, S, dayOf } from '../kit'
import type { Account } from '../types'
import type { Controller } from '../buddy/controls'
import { icon } from './art'
import { clockHour, longDay } from './facts'
import { U } from './state'

export const toolName = (tool: string) => (tool === 'codex' ? 'Codex' : 'Claude Code')
export const mark = (tool: string, size = 18) =>
  tool === 'codex'
    ? `<svg class="toolMark" width="${size}" height="${size}" viewBox="0 0 24 24" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" stroke-linecap="round" d="M6 4h12l4 8-4 8H6l-4-8L6 4Zm2 5 3 3-3 3m5 0h3"/></svg>`
    : `<svg class="toolMark claude" width="${size}" height="${size}" viewBox="0 0 24 24" aria-hidden="true"><path stroke="currentColor" stroke-linecap="round" stroke-width="2.6" d="M12 2v20M2 12h20M7 3l10 18M3 7l18 10M3 17 21 7M7 21 17 3"/></svg>`

const accounts = () => S.R.live.accounts
export const account = (id: string) => accounts().find((a) => a.id === id)
export const chosenAi = () => account(S.R.board.ai)
const works = (a?: Account) => !!a && a.state !== 'out' && a.left !== 0
/** Whether the chosen one can draw. One that is still being asked may. */
export const aiReady = () => works(chosenAi())
export const accountName = (a?: Account) => (a ? toolName(a.tool) + (a.who ? ', ' + a.who : '') : '')

/** "Back at 6 PM", in the words of the clock on the wall. */
const again = (at: number) => {
  if (at <= S.R.now) return tr('Used up')
  // A few minutes past the hour is still that hour to a person, half is not.
  const round = Math.ceil((at - 300) / 3600) * 3600
  const hour = new Date((round + S.R.offset * 60) * 1000).getUTCHours()
  return dayOf(round) === dayOf(S.R.now) || round - S.R.now < 43200
    ? tr('Back at {time}', { time: clockHour(hour) })
    : tr('Back on {day}', { day: longDay(round) })
}
const side = (a: Account) =>
  a.state === 'checking'
    ? tr('Checking')
    : a.state === 'out'
      ? tr('Sign in')
      : a.left === 0
        ? again(a.resets)
        : a.left == null
          ? ''
          : tr('{n}% left', { n: a.left })

export function aiButton(place: 'start' | 'talk') {
  const a = chosenAi()
  const text = a
    ? `${mark(a.tool, 17)}<span>${toolName(a.tool)}</span>${a.who ? ` <small class="oneLine">${E(a.who)}</small>` : ''}`
    : `<span>${tr('Choose the AI')}</span>`
  // The label starts with the question and goes on with what is on the button.
  const label = a ? `${tr('Which AI makes it')}: ${toolName(a.tool)}${a.who ? ' ' + E(a.who) : ''}` : ''
  return B(text + icon('down', 13, 2.2), 'bMenu:' + place, 'aiPick', label).replace(
    '<button',
    `<button aria-haspopup="dialog" aria-expanded="${U.menu === place}"`,
  )
}
export function aiMenu(place: 'start' | 'talk') {
  if (U.menu !== place) return ''
  const signing = S.R.live.signing
  const rows = accounts()
    .map((a) =>
      B(
        `${mark(a.tool, 20)}<span class="grow"><b>${toolName(a.tool)}</b><small class="oneLine">${a.who ? E(a.who) : a.state === 'out' ? tr('Signed out') : tr('This computer')}</small></span><span class="side">${side(a)}</span>`,
        (a.state === 'out' ? 'bAiIn:' : 'bAi:') + a.id,
        `aiRow ${a.left === 0 ? 'spent' : ''}`,
        '',
        a.left === 0 || (a.state === 'out' && !!signing),
      ).replace('<button', `<button aria-pressed="${a.id === S.R.board.ai}"`),
    )
    .join('')
  const none = `<p>${tr('Install Claude Code or Codex on this computer and sign in once. It shows up here.')}</p>`
  const { writers: have, sample } = S.R.live
  const more = signing
    ? `<p role="status">${tr('Finish signing in to {tool} in the browser.', { tool: toolName(signing) })}</p>${B(tr('Stop'), 'bAiStop', 'pale sm')}`
    : U.joinAi
      ? `<span>${tr('Which one?')}</span>${have[0] || sample ? B(mark('claude', 15) + 'Claude Code', 'bAiAdd:claude', 'pale sm') : ''}${have[1] || sample ? B(mark('codex', 15) + 'Codex', 'bAiAdd:codex', 'pale sm') : ''}`
      : have.some(Boolean) || sample
        ? B(icon('add', 14, 2) + tr('Connect another account'), 'bAiMore', 'under')
        : ''
  return `<div class="aiMenu ${place}" role="dialog" aria-label="${tr('Which AI should make it?')}"><b class="menuTitle">${tr('Which AI should make it?')}</b>${rows || none}${more ? `<div class="more">${more}</div>` : ''}</div>`
}
/** Pressing beside a small list closes it. */
export const menuMask = () => (U.menu ? B('', 'bMenu:', 'menuMask', tr('Close')) : '')

/** Runs what was asked for once someone is chosen to do it. */
export function withAi(c: Controller, place: 'start' | 'talk', run: () => void) {
  if (aiReady()) return run()
  U.after = run
  openMenu(c, place)
}
export function openMenu(c: Controller, place: typeof U.menu) {
  if (!place) U.after = null
  U.menu = place
  U.joinAi = false
  if (place === 'start' || place === 'talk') void c.native('accounts', '')
  c.paint(true)
}
export async function pickAi(c: Controller, id: string) {
  const run = U.after
  U.after = null
  U.menu = ''
  if (!(await c.send({ op: 'board', change: { do: 'ai', account: id } }, { quiet: true }))) return c.paint(true)
  c.paint(true)
  if (run && aiReady()) run()
}
