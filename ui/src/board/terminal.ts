/** Plugins in a real terminal: the switch, the command to type, and the
 * records a terminal asks this window for. */
import { load, reportError, shell } from '../bridge'
import { lang, tr } from '../i18n'
import { B, E, S } from '../kit'
import type { Controller } from '../buddy/controls'
import { group, notice, row, toggle } from '../buddy/kit'
import type { Report } from '../types'
import { catalog, plugin, type Plugin } from './catalog'
import { ALL, payload } from './facts'
import { MINE, onBoard } from './state'

const COMMAND = 'vibemon'
/** The command is being made or removed. */
let busy = false

export const terminalGroup = () => {
  const t = S.R.settings.terminal
  const wait = busy ? tr('Setting up the command…') : ''
  const again = (title: string, desc: string) => row('terminal:on', 'refresh', title, wait || desc, tr('Check again'))
  const line = t.line
    ? again(tr('One more step'), tr('Terminals do not look in that folder yet. After the line is in, open a new terminal.')) +
      row(
        'copyTerminal:line',
        'copy',
        `<code>${E(t.line)}</code>`,
        t.file ? tr('Add this line to {file}', { file: `<code>${E(t.file)}</code>` }) : tr('Run this line once in a terminal'),
        tr('Copy'),
      )
    : ''
  const made = t.link
    ? row('copyTerminal:command', 'copy', `<code>${COMMAND}</code>`, tr('Type this in a terminal'), tr('Copy')) +
      row('', 'folder', tr('The command is here'), `<code>${E(t.link)}</code>`) +
      line
    : again(tr('The command could not be made'), tr('Another program may have its name.'))
  return (
    group(
      tr('Terminal'),
      toggle(
        'terminal:' + (t.on ? 'off' : 'on'),
        'terminal',
        tr('Use Vibemon in the terminal'),
        wait || tr('Your plugins show there, drawn with dots. Type a wish behind it and your coding tool draws a new one.'),
        t.on,
        false,
        busy,
      ) + (t.on ? made : ''),
    ) +
    (t.on
      ? notice(tr('This app has to be open for it. What the terminal shows stays on this computer. Switched off, the command is removed.'))
      : '')
  )
}

// ---- on a plugin's page --------------------------------------------------------

/** Drawn with dots, so it can be looked at in a terminal as well. */
export const inTerminal = (p: Plugin) => {
  const own = p.own && !p.own.shelf ? p.own : undefined
  return own ? !!own.versions[own.shown ?? own.cur]?.dots : p.goal === 'term'
}
const called = (p: Plugin) => (p.own && !p.own.shelf && p.own.name ? p.own.name : p.name).replace(/\s+/g, '')
/** Of several with one name a terminal shows the one on the board, and those of
 * the market first. An id comes before any name. */
const meant = (p: Plugin, name: string) => {
  const own = S.R.board.own.flatMap((o) => (o.shelf ? [] : (plugin(o.id) ?? [])))
  const same = [...catalog(), ...own].filter((x) => inTerminal(x) && [x.id, called(x).toLowerCase()].includes(name.toLowerCase()))
  return (same.find((x) => x.id === name) ?? same.find((x) => onBoard(MINE, x.id)) ?? same[0])?.id === p.id
}
/** What to type for it there. Spaces in a name make no difference. A name
 * that would mean something else to a shell, to the command or to the person's
 * other plugins goes by its id. */
const typed = (p: Plugin) => {
  const name = called(p)
  return `${COMMAND} ${/^[\p{L}\p{N}][\p{L}\p{N}_-]*$/u.test(name) && !['list', 'new'].includes(name.toLowerCase()) && meant(p, name) ? name : p.id}`
}
export const terminalLine = (p: Plugin) => {
  const { on } = S.R.settings.terminal
  return `<div class="ask"><h2>${tr('In the terminal')}</h2>${
    on
      ? `<div class="typed"><code>${E(typed(p))}</code>${B(tr('Copy'), 'copyTerminal:' + p.id, 'pale sm', tr('Copy what to type for {name}', { name: E(p.name) }))}</div><p>${tr('Type this while the app is open. Without a name it shows all of them.')}</p>`
      : `<p>${tr('It shows in a terminal as well, drawn with dots.')} ${B(tr('Turn it on in the settings'), 'pref:extensions', 'link')}</p>`
  }</div>`
}

export async function terminalAct(c: Controller, k: string, arg: string) {
  if (k === 'copyTerminal') {
    const p = arg === 'line' || arg === 'command' ? undefined : plugin(arg)
    return c.copy(p ? typed(p) : arg === 'line' ? S.R.settings.terminal.line : COMMAND)
  }
  if (busy) return
  busy = true
  c.paint(true)
  await c.native('terminal', arg)
  busy = false
  await c.reload()
  c.paint(true)
}

// ---- the records ---------------------------------------------------------------

/** What a terminal gets of the records. The app checks it against the same
 * list, so nothing else can leave this window that way. */
const FIELDS = [
  'lang', 'today', 'at', 'totalText', 'days', 'projects', 'waiting', 'working', 'now', 'limits', 'hours', 'heat', 'race',
  'streak', 'money', 'lines', 'deploys', 'stars', 'fails', 'pastDays', 'asks', 'all', 'year',
]
type Wish = { ticket: string; days: boolean; asks: boolean }

/** The reading a full view gets here, from records read just now. What is on
 * the screen stays as it is: this window may be hidden, or in use. */
function told(fresh: Report, wish: Wish): Record<string, unknown> {
  const shown = S.R
  S.R = fresh
  try {
    const all: Record<string, unknown> = { ...payload(ALL, lang(), 'full', true) }
    const left = { pastDays: wish.days, asks: wish.asks } as Record<string, boolean>
    return Object.fromEntries(FIELDS.filter((k) => all[k] !== undefined && left[k] !== false).map((k) => [k, all[k]]))
  } finally {
    S.R = shown
  }
}
/** The last question that was answered. It is asked again when an answer takes
 * long, because this window may have been starting. */
let done = ''
/** Nothing here waits for a clock or for a picture to be painted: a hidden
 * window gets neither in time. */
export async function tell(text: string) {
  let wish: Wish = { ticket: '', days: false, asks: false }
  const send = (payload: unknown) => shell('terminalFacts', JSON.stringify({ ticket: wish.ticket, payload }))
  try {
    wish = JSON.parse(text) as Wish
    if (wish.ticket === done) return
    const facts = told(await load(), wish)
    if (wish.ticket === done) return
    await send(facts)
    done = wish.ticket
  } catch (error) {
    reportError('action', error)
    // The terminal hears that at once instead of waiting.
    await send(null).catch(() => {})
  }
}
