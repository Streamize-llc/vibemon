// What the page about people does: greeting, talking, hiding, choosing where
// to appear, and asking the service again while someone looks at it.
import { shell } from '../bridge'
import type { Controller } from '../buddy/controls'
import { cta, icon as closeIcon, notice } from '../buddy/kit'
import { tr } from '../i18n'
import { $, B, E, S } from '../kit'
import { signedIn } from '../social'
import type { Social, Talk } from '../types'
import { join, picked, picker, shownId } from './near'
import { everyone, myPlace, nameOf, near } from './people'
import { small } from './shell'
import { MINE, U, tilesOn } from './state'

type C = Pick<Controller, 'native' | 'paint'>
const ask = (c: C, body: Record<string, unknown>) => c.native('near', JSON.stringify(body))
/** Reads what the native side now knows. True when people changed. */
async function fresh(): Promise<boolean> {
  const was = JSON.stringify(near())
  S.social = ((await shell('account').catch(() => null)) as Social | null) || S.social
  return JSON.stringify(near()) !== was
}
const here = () => S.win === 'main' && S.pane.cur.page === 'near'
const mine = (id: string) => near().talks.find((t) => t.id === id)
const known = (id: string) => everyone().find((w) => w.id === id) ?? (U.near.talk?.who.id === id ? U.near.talk.who : undefined)
const named = (id: string) => nameOf(known(id) ?? { name: '' })

function forget() {
  Object.assign(U.near, { talk: null, items: [], menu: false, side: false, older: false })
}
async function people(c: C) {
  await ask(c, { do: 'list' })
  if (await fresh()) c.paint(true)
}
/** Reads the talk on the page. Nothing is drawn when nothing is new. */
async function read(c: C) {
  const id = shownId()
  if (!id) return
  const out = (await ask(c, { do: 'talk', id, quiet: true })) as (Omit<Talk, 'state'> & { state: Talk['state'] | 'gone' }) | null
  // Someone else may be on the page by now.
  if (!out || shownId() !== id) return
  if (out.state === 'gone') {
    U.near.who = ''
    forget()
    return people(c)
  }
  const t = out as Talk
  const n = U.near
  const old = n.talk?.who.id === id ? n.talk : null
  const was = old && JSON.stringify([old, n.items])
  const items = join(old ? n.items : [], t.items)
  // Whether there is more is known from the earliest words read so far.
  if (old && items.length > t.items.length) t.more = old.more
  Object.assign(n, { talk: t, items })
  if (JSON.stringify([t, items]) !== was) c.paint(true)
  if (mine(id)?.unread && document.hasFocus()) {
    await ask(c, { do: 'read', id, quiet: true })
    if (await fresh()) c.paint(true)
  }
}
export async function openNear(c: C) {
  U.near.menu = false
  await people(c)
  if (here()) await read(c)
}

// ---- asking again ----------------------------------------------------------------

const STEP = 5000
let steps = 0
let busy = false
/** The talk every few seconds, everyone now and then, and off the page only
 * enough to notice a hello: that takes the card on the board or being seen by
 * others, and whether I am seen is asked once after the start. */
async function step(c: C, now = false) {
  if (busy || document.hidden || S.R.live.sample || !signedIn() || S.social.locked) return
  steps++
  const calm = near().state === 'none'
  const onPage = here() && !calm
  const used = tilesOn(MINE).some((t) => t.plugin === 'near')
  if (!here() && !used && !near().me.on && ['ok', 'none'].includes(near().state)) return
  busy = true
  try {
    if (now || steps % (onPage ? 4 : 12) === 0) await people(c)
    if (onPage && near().me.shown) await read(c)
  } finally {
    busy = false
  }
}
export function watchNear(c: C) {
  window.setInterval(() => void step(c), STEP)
  window.addEventListener('focus', () => void step(c, true))
  let shift = false
  document.addEventListener('keydown', (e) => (shift = e.shiftKey), true)
  // A new line is asked for only once the keyboard has put a syllable
  // together, so Enter never sends half of one.
  document.addEventListener('beforeinput', (e) => {
    const t = e.target as HTMLElement
    if (!t.matches?.('textarea[data-near]') || shift || e.isComposing) return
    if (!['insertLineBreak', 'insertParagraph'].includes(e.inputType)) return
    e.preventDefault()
    void send(c)
  })
  document.addEventListener('click', (e) => {
    if (U.near.menu && !(e.target as Element).closest('.nMenu')) window.setTimeout(() => {
        if (!U.near.menu) return
        U.near.menu = false
        c.paint(true)
      }, 0)
  })
  // The first page is not there yet while the app starts.
  window.setTimeout(() => void step(c, true), 0)
}

// ---- words -------------------------------------------------------------------------

export function typedNear(t: HTMLInputElement | HTMLTextAreaElement) {
  const id = t.dataset.near
  if (!id) return
  U.near.words[id] = t.value
  if (t.parentElement) t.parentElement.dataset.value = t.value
  const go = $<HTMLButtonElement>('.nGo')
  if (go) go.disabled = !t.value.trim()
}
let sent = Promise.resolve()
let keys = 0
async function send(c: C) {
  const id = shownId()
  const text = (U.near.words[id] ?? '').trim()
  if (!text || U.near.talk?.state !== 'talk') return
  const one = { key: ++keys, to: id, text }
  U.near.out.push(one)
  words(id, '')
  c.paint(true)
  // One after another, so they arrive in the order they were written.
  sent = sent.then(async () => {
    const ok = await ask(c, { do: 'send', id, text })
    if (ok && shownId() === id) await read(c)
    U.near.out = U.near.out.filter((x) => x !== one)
    // What did not go out is back where it was typed.
    if (!ok) words(id, [text, U.near.words[id]].filter(Boolean).join('\n'))
    await fresh()
    c.paint(true)
  })
  await sent
}
function words(id: string, text: string) {
  U.near.words[id] = text
  const box = $<HTMLTextAreaElement>(`textarea[data-near="${id}"]`)
  if (box) box.value = text
}

// ---- commands -----------------------------------------------------------------------

const modal = (c: Controller, title: string, body: string, footer = '') =>
  c.show(
    `<section class="butterHost sheetBody nSheet"><header><h2>${title}</h2>${closeIcon('close', 'x', tr('Close'))}</header><div class="dialogBody boardHost">${body}</div>${footer ? `<footer>${footer}</footer>` : ''}</section>`,
  )
const cancel = () => cta('close', tr('Cancel'), false, 'pale')
const reasons = (): [string, string][] => [
  ['spam', tr('Spam or ads')],
  ['harassment', tr('Insults or bullying')],
  ['sexual', tr('Sexual words')],
  ['scam', tr('A scam')],
  ['other', tr('Something else')],
]
function reporting(c: Controller, id: string) {
  modal(
    c,
    tr('Report {name}', { name: E(named(id)) }),
    `<div class="nReasons" role="group" aria-label="${tr('Why')}">${reasons()
      .map(([k, t]) => B(t, `nReason:${id}:${k}`).replace('<button', `<button aria-pressed="${U.near.reason === k}"`))
      .join('')}</div>${notice(tr('The last 20 things they wrote to you go along, so we can look into it. You won’t see each other any more, and they aren’t told.'), 'shield')}`,
    cancel() + cta('nReportNow:' + id, tr('Report them'), !U.near.reason),
  )
}
const placing = (c: Controller) => modal(c, tr('Where do you want to appear?'), picker(), cancel() + cta('nPlaceNow', tr('Save')))
function hiddenOnes(c: Controller) {
  const rows = near().hidden.map((h) => `<div class="lrow"><div class="grow"><b>${E(nameOf(h))}</b></div>${small(tr('Show again'), 'nBack:' + h.id)}</div>`)
  modal(c, tr('People you hid'), rows.join('') || `<p>${tr('Nobody is hidden.')}</p>`, cta('close', tr('Done')))
}
/** One change, and then the page as it is after it. */
async function change(c: Controller, body: Record<string, unknown>) {
  const ok = await ask(c, body)
  await fresh()
  return !!ok
}
async function show(c: Controller, shown: 'city' | 'country' | 'off') {
  const at = myPlace()
  const ok = await change(c, {
    do: 'show',
    shown,
    // Only what others are going to see is sent.
    zone: shown === 'city' ? at.zone : '',
    country: shown === 'off' ? '' : at.country,
  })
  if (ok) U.near.shown = ''
  c.paint(true)
  return ok
}
async function greet(c: Controller, id: string, line: string) {
  if (U.near.greeting) return
  U.near.greeting = id
  c.paint(true)
  const ok = await change(c, { do: 'greet', id, line: line || 'hello' })
  U.near.greeting = ''
  if (ok && shownId() === id) await read(c)
  else if (ok) c.toast(tr('You said hi to {name}', { name: named(id) }))
  c.paint(true)
}
/** Someone is off the page for good, or until they are greeted again. */
async function part(c: Controller, body: { do: string; id: string; reason?: string }, word: string) {
  c.route('close')
  if (!(await change(c, body))) return
  U.near.who = ''
  forget()
  c.paint(true)
  c.toast(word)
  void read(c)
}
async function older(c: C) {
  const n = U.near
  const id = shownId()
  if (n.older || !n.items.length) return
  n.older = true
  c.paint(true)
  const out = (await ask(c, { do: 'talk', id, before: n.items[0].at })) as Talk | null
  n.older = false
  if (out?.items && n.talk && shownId() === id && n.talk.who.id === id) {
    n.items = join(out.items, n.items)
    n.talk.more = out.more
  }
  c.paint(true)
}

export function nearAction(k: string, arg: string, b: string, c: Controller): boolean {
  const n = U.near
  // Any press outside the small list closes it.
  const open = n.menu
  n.menu = false
  switch (k) {
    case 'nOpen':
      if (shownId() !== arg || n.who !== arg) {
        n.who = arg
        if (n.talk?.who.id !== arg) forget()
        c.paint(true)
      }
      void read(c).then(() => $<HTMLTextAreaElement>(`textarea[data-near="${arg}"]`)?.focus())
      return true
    case 'nHi':
      // Greeting shows my name, so the page that says so comes first.
      if (!near().me.on && shownId() !== arg) return nearAction('nOpen', arg, '', c)
      void greet(c, arg, b)
      return true
    case 'nSend':
      void send(c).then(() => $<HTMLTextAreaElement>('textarea[data-near]')?.focus())
      return true
    case 'nOlder':
      void older(c)
      return true
    case 'nLoad':
      void openNear(c).then(() => c.paint(true))
      return true
    case 'nMenu':
      n.menu = !open
      break
    case 'nSide':
      n.side = !n.side
      break
    case 'nShown':
      n.shown = arg as typeof n.shown
      if (near().me.shown) {
        placing(c)
        return true
      }
      break
    case 'nStart':
      void show(c, picked()).then((ok) => (ok ? read(c) : undefined))
      return true
    case 'nPlace':
      placing(c)
      return true
    case 'nPlaceNow':
      c.route('close')
      void show(c, picked())
      return true
    case 'nHideMe':
      void show(c, 'off').then((ok) => ok && c.toast(tr('Others don’t see you any more.')))
      return true
    case 'nLeave':
      modal(
        c,
        tr('Leave this talk?'),
        notice(tr('What you both wrote goes away on your side. {name} isn’t told. To talk again, you both say hi.', { name: E(named(arg)) }), 'alert'),
        cancel() + cta('nLeaveNow:' + arg, tr('Leave')),
      )
      break
    case 'nLeaveNow':
      void part(c, { do: 'leave', id: arg }, tr('Left the talk.'))
      return true
    case 'nHide':
      modal(
        c,
        tr('Hide {name}?', { name: E(named(arg)) }),
        notice(tr('You won’t see each other any more, and they aren’t told. You can show them again at the bottom of the list.'), 'alert'),
        cancel() + cta('nHideNow:' + arg, tr('Hide them')),
      )
      break
    case 'nHideNow':
      void part(c, { do: 'hide', id: arg }, tr('Hidden. You don’t see each other any more.'))
      return true
    case 'nReport':
      n.reason = ''
      reporting(c, arg)
      break
    case 'nReason':
      n.reason = b
      reporting(c, arg)
      return true
    case 'nReportNow':
      void part(c, { do: 'report', id: arg, reason: n.reason }, tr('Thank you. We will look into it.'))
      return true
    case 'nHidden':
      hiddenOnes(c)
      return true
    case 'nBack':
      void change(c, { do: 'unhide', id: arg }).then((ok) => {
        if (ok) hiddenOnes(c)
        c.paint(true)
      })
      return true
    default:
      return false
  }
  c.paint(true)
  return true
}
/** Escape closes what is open on the page before it goes back. */
export function closeNear(c: C): boolean {
  if (!here() || !(U.near.menu || U.near.side)) return false
  U.near.menu = U.near.side = false
  c.paint(true)
  return true
}
