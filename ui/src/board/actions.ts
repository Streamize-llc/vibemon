// Every command the board screens send: boards, plugins, making and teams.
import { act, shell } from '../bridge'
import type { Controller } from '../buddy/controls'
import { cta, notice, icon as closeIcon } from '../buddy/kit'
import { tr } from '../i18n'
import { $, S, type View } from '../kit'
import { signedIn } from '../social'
import type { Fresh, Social, Tile } from '../types'
import { proj } from '../views'
import { catalog, firstScope, isMine, owned, plugin, sized } from './catalog'
import { ALL } from './facts'
import { openMenu, pickAi } from './ai'
import { assistant, questions } from './assistant'
import { ringOnce } from './alarm'
import { finish, layAction, layKey } from './arrange'
import { send as sendWork } from './hand'
import { flushKeeps, takeAlong } from './runner'
import { again, begin, canMake, copySample, fix, offer, open, paceSheet, passed, place, prove, resheet, say, see, set, settings, start, tone } from './make'
import { chosen, places } from './market'
import { askTeam, redraw, tellPhone, tellTeam } from './share'
import { choose } from './start'
import { nearAction, openNear, typedNear } from './nearActions'
import { MINE, U, onBoard, tilesOn } from './state'
import { hasFull } from './widget'
import { boardOf, canEditBoard, firstTiles, shareId, shares, showable, teamAt, teams } from './team'

/** Pages the board frame owns itself. */
export const boardIds = ['board', 'market', 'make', 'teams', 'teamboard', 'teamweek', 'people', 'teamsetup', 'join', 'near']
const home: Record<string, string> = {
  team: 'teams',
  crew: 'teams',
  // Names an older window or notification may still send.
  draft: 'edit',
  compose: 'edit',
  today: 'content',
  topics: 'content',
  ideas: 'content',
  stats: 'queue',
  tone: 'finding',
}

/** Changes a board. One that belongs to a team goes to the team as well. */
const change = async (c: Controller, body: Record<string, unknown>, quiet = false) => {
  const ok = await c.send({ op: 'board', change: body }, { quiet, keep: true })
  const board = String(body.board ?? '')
  if (ok && board.startsWith('t-') && !holding) void tellTeam(c.native, board)
  if (ok && board === MINE) void tellPhone((o, v) => shell(o, v), true)
  return ok
}
/** A board being arranged is saved when the person leaves it as well. */
export const settle = (c: Controller, stay = false) => finish(c, change, stay)
export const layKeys = (e: KeyboardEvent, c: Controller) => layKey(e, c, change)
/** Several changes in a row go to the team once. */
let holding = false
const put = (c: Controller, board: string, t: Partial<Tile> & { plugin: string }, quiet = false) => {
  const p = plugin(t.plugin)
  const old = onBoard(board, t.plugin)
  return change(
    c,
    {
      do: 'put',
      board,
      plugin: t.plugin,
      span: Math.min(board === MINE ? 3 : 2, t.span ?? old?.span ?? p?.span ?? 1),
      scope: t.scope ?? old?.scope ?? (p?.fixed ? ALL : p ? firstScope(p) : ALL),
      fresh: t.fresh ?? old?.fresh ?? p?.fresh ?? 'open',
      raw: t.raw ?? null,
    },
    quiet,
  ).then(async (ok) => {
    // What was typed while trying it out in the market goes along.
    if (ok && (await takeAlong(t.plugin))) c.paint(true)
    return ok
  })
}
/** Where these choices are made: a sheet for an app the person made, and the
 * plugin's own page for one of the market. */
const sheet = (c: Controller, id: string) => (isMine(id) ? settings(c, id) : c.paint(true))
const modal = (c: Controller, title: string, body: string, footer = '') =>
  c.show(
    `<section class="butterHost sheetBody"><header><h2>${title}</h2>${closeIcon('close', 'x', tr('Close'))}</header><div class="dialogBody">${body}</div>${footer ? `<footer>${footer}</footer>` : ''}</section>`,
  )

/** Turning one on says yes to alerts for this app, if that was open. */
async function alarm(c: Controller, id: string, alert: string, on: boolean) {
  if (on && !owned(id)?.allowed && !(await change(c, { do: 'allow', id, on: true }, true))) return
  await change(c, { do: 'alert', id, alert, on })
}

// ---- a layout as text --------------------------------------------------------

const PREFIX = 'vibemon-board:'
/** The plugins, sizes and rhythms of a board. Never a reading, a project or a
 * page someone made. */
function layoutCode(board: string) {
  const rows = tilesOn(board)
    .filter((t) => !isMine(t.plugin))
    // Versions before the large size know two and skip what they do not know.
    .map((t) => [t.plugin, Math.min(2, t.span), t.fresh, ...(t.span > 2 ? [t.span] : [])])
  return PREFIX + btoa(JSON.stringify(rows))
}
function readLayout(text: string): [string, number, Fresh][] {
  const code = text.trim().replace(PREFIX, '')
  const rows: unknown = JSON.parse(atob(code))
  if (!Array.isArray(rows)) return []
  const known = new Set(catalog().map((p) => p.id))
  const fresh = /^(now|turn|open|month|night(@\d{4})?|week(@[1-7](@\d{4})?)?)$/
  return rows
    .filter(
      (r): r is [string, number, Fresh] =>
        Array.isArray(r) && known.has(r[0]) && [1, 2].includes(r[1]) && fresh.test(String(r[2])),
    )
    .map((r): [string, number, Fresh] => [r[0], (r as unknown[])[3] === 3 ? 3 : r[1], r[2]])
    .slice(0, 40)
}

// ---- teams -------------------------------------------------------------------

const team = (c: Controller, body: Record<string, unknown>) => askTeam(c.native, body)
export const loadTeams = (c: Pick<Controller, 'native'>) => {
  if (signedIn()) void c.native('team', JSON.stringify({ do: 'list' }))
}
/** One request about Claude, and what the service says about it now. */
const claude = async (c: Pick<Controller, 'native'>, body: Record<string, unknown>) => {
  const out = await c.native('assistant', JSON.stringify(body))
  if (out) S.social = ((await shell('account').catch(() => null)) as Social | null) || S.social
  return out
}
export const loadAssistant = (c: Pick<Controller, 'native'>) => {
  if (signedIn()) void c.native('assistant', JSON.stringify({ do: 'list' }))
}
/** Names typed in a field are sent once the person stops typing. */
let wait = 0
export function typedBoard(t: HTMLInputElement | HTMLTextAreaElement, c: Controller) {
  typedNear(t)
  if (t.hasAttribute('data-say')) {
    U.text = t.value
    // The button wakes up with the first letter, without drawing the page.
    const go = $<HTMLButtonElement>('.needsWords')
    if (go) go.disabled = !t.value.trim() || !canMake()
  }
  const k = t.dataset.team
  if (k === 'name') U.name = t.value
  if (k === 'code') U.code = t.value
  if (k === 'rename' && t.value.trim()) {
    const id = U.team
    const name = t.value.trim()
    clearTimeout(wait)
    wait = window.setTimeout(() => void team(c, { do: 'rename', team: id, name }), 700)
  }
}

/** Runs one board command. False means it belongs to another part of the app. */
export function boardAction(cmd: string, c: Controller): boolean {
  const [k, arg = '', b = '', d = ''] = cmd.split(':')
  const v: View = S.pane.cur
  const page = home[k] ?? k
  if (page === 'edit') {
    if (arg) c.go('edit', { p: Number(arg), ch: b === '' ? S.ch : Number(b) })
    else c.go('home')
    return true
  }
  if (boardIds.includes(page)) {
    if (S.R.setup < S.R.done) {
      S.overlay = true
      c.paint()
      return true
    }
    if (page === 'board' || page === 'teamboard') {
      U.openedAt = S.R.now
      if (page === 'board') U.target = MINE
    }
    if (page === 'teams') {
      U.form = ''
      loadTeams(c)
    }
    if (page === 'make') {
      if (isMine(arg)) open(c, arg)
      else begin(c, U.target)
      return true
    }
    if (page === 'near') {
      if (arg) U.near.who = arg
      void openNear(c)
    }
    c.go(page)
    return true
  }
  if (page === 'mcp') {
    U.known = false
    loadAssistant(c)
    return false
  }
  const id = v.idx
  switch (k) {
    case 'plugin':
      U.pick = null
      c.go('plugin', { idx: arg, key: b })
      return true
    case 'full': {
      const p = plugin(arg)
      if (!p) return true
      if (!hasFull(p)) c.go('plugin', { idx: arg, key: MINE })
      else {
        U.fullAt = S.R.now
        c.go('full', { idx: arg })
      }
      return true
    }
    case 'bView':
      U.view = arg === 'full' || arg === 'window' || arg === 'phone' ? arg : 'card'
      U.point = U.menu = ''
      U.bells = U.pointing = false
      c.paint(true)
      return true
    case 'bAddFull':
      say(c, id, tr('Add a big screen that shows what the card leaves out'))
      return true
    case 'bFit':
      say(c, id, tr('Make it fit a phone screen'))
      return true
    case 'bCarry':
      void change(c, { do: 'phone', id, on: !!owned(id)?.stay }).then(() => {
        sheet(c, id)
        void tellPhone((o, v) => shell(o, v), true)
      })
      return true
    case 'bTree':
      U.tree = !U.tree
      c.paint(true)
      return true
    case 'bGoal':
      U.goal = arg
      c.paint(true)
      return true
    case 'bNew':
      begin(c, arg)
      return true
    // The first screen, and who draws it.
    case 'bLook':
    case 'bFeel':
    case 'bQuick':
      choose(c, k, arg)
      return true
    case 'bStart':
      start(c)
      return true
    case 'bAgain':
      begin(c, U.target, true)
      return true
    case 'bCopy':
      void copySample(c, arg)
      return true
    case 'bMenu':
      openMenu(c, U.menu === arg ? '' : (arg as typeof U.menu))
      return true
    case 'bAi':
      void pickAi(c, arg)
      return true
    case 'bAiMore':
      U.joinAi = true
      c.paint(true)
      return true
    case 'bAiAdd':
      U.joinAi = false
      void c.native('accountAdd', JSON.stringify({ tool: arg })).then(() => c.reload())
      return true
    case 'bAiIn': {
      const a = S.R.live.accounts.find((x) => x.id === arg)
      if (a) void c.native('accountAdd', JSON.stringify({ tool: a.tool, id: a.id })).then(() => c.reload())
      return true
    }
    case 'bAiStop':
      void c.native('accountStop').then(() => c.reload())
      return true

    // Alerts, the window of its own, and work for a session.
    case 'bBells':
      U.bells = !U.bells
      U.peek = U.rang = U.menu = ''
      U.pointing = false
      c.paint(true)
      // The words on the phone name what the page kept a moment ago.
      if (U.bells)
        void flushKeeps()
          .then(() => c.reload())
          .finally(() => U.bells && S.pane.cur.idx === id && offer(c, id))
      return true
    case 'bPeek':
      U.peek = arg
      U.rang = ''
      c.paint(true)
      return true
    case 'bAlert':
      U.peek = arg
      U.rang = ''
      void alarm(c, id, arg, b === '1')
      return true
    case 'bAllow':
      void change(c, { do: 'allow', id, on: arg === '1' }, true).then((ok) => {
        if (ok && arg === '1') U.bells = true
        c.paint(true)
      })
      return true
    case 'bPhone':
    case 'bMac': {
      const o = owned(id)
      if (!o) return true
      U.rang = ''
      void change(c, { do: 'bell', id, phone: k === 'bPhone' ? !o.phone : o.phone, mac: k === 'bMac' ? !o.mac : o.mac })
      return true
    }
    case 'bRing':
      void ringOnce(c, id)
      return true
    case 'bWindow':
      void c.native('pluginWindow', arg + (isMine(arg) ? '' : '\t' + (plugin(arg)?.name ?? '')))
      return true
    case 'bWork':
      void sendWork(c, arg === 'always')
      return true
    case 'bAim':
      U.pointing = !U.pointing
      c.paint(true)
      return true
    case 'bRetry':
      again(c, id)
      return true
    case 'bSets':
      settings(c, id)
      return true
    case 'bTrust':
      void change(c, { do: 'trust', id, on: !owned(id)?.trusted }).then(() => sheet(c, id))
      return true
    case 'bFix':
      void fix(c, arg, b)
      return true
    case 'bSee':
      see(c, arg)
      return true
    case 'bJust':
      U.just = MINE + '.' + arg
      see(c, MINE)
      return true
    case 'bPin':
      void put(c, MINE, { plugin: arg }, true).then((ok) => {
        if (!ok) return
        U.just = MINE + '.' + arg
        see(c, MINE)
        c.toast(tr('It’s on your board.'))
      })
      return true
    // From its own full view, which stays open.
    case 'bKeepHere':
      void put(c, MINE, { plugin: arg }, true).then((ok) => ok && c.toast(tr('It’s on your board.')))
      return true
    case 'bInstall': {
      const p = plugin(arg)
      const board = p && places(p)[0]?.[0]
      if (!p || !board) {
        c.toast(tr('This one goes on a team board. Create a team first.'))
        c.go('teams')
        return true
      }
      void put(c, board, { plugin: arg }, true).then((ok) => {
        if (!ok) return
        U.just = board + '.' + arg
        see(c, board)
        c.toast(board === MINE ? tr('It’s on your board.') : tr('It’s on the team board.'))
      })
      return true
    }

    // A plugin's own page. On a board its choices apply at once.
    case 'bBoard':
    case 'bScope':
    case 'bFresh':
    case 'bSpan': {
      const p = plugin(id)
      if (!p) return true
      const now = chosen(p, v.key)
      const next = {
        ...now,
        ...(k === 'bBoard' ? { board: arg } : {}),
        ...(k === 'bScope' ? { scope: arg } : {}),
        ...(k === 'bFresh' ? { fresh: arg as Fresh } : {}),
        ...(k === 'bSpan' ? { span: sized(Number(arg)) } : {}),
      }
      // A team's board has no large boxes.
      if (next.board !== MINE && next.span > 2) next.span = 2
      U.pick = { id: p.id, ...next }
      if (k !== 'bBoard' && onBoard(next.board, p.id)) void put(c, next.board, { plugin: p.id, ...next })
      else c.paint(true)
      return true
    }
    case 'bPut': {
      const p = plugin(arg)
      if (!p) return true
      const x = chosen(p, v.key)
      void put(c, x.board, { plugin: p.id, scope: x.scope, fresh: x.fresh, span: x.span }).then((ok) => {
        if (!ok) return
        U.just = x.board + '.' + p.id
        c.toast(x.board === MINE ? tr('It’s on your board.') : tr('It’s on the team board.'))
      })
      return true
    }
    case 'bOff':
      U.pick = null
      void change(c, { do: 'off', board: arg, plugin: b }).then((ok) => {
        if (ok)
          c.toast(
            isMine(b)
              ? tr('Taken off the board. You can put it back with “Change the layout”.')
              : tr('Taken off the board. You can put it back from the market.'),
          )
      })
      return true
    case 'bDropAsk':
      modal(
        c,
        tr('Delete this plugin?'),
        notice(tr('The conversation and every look you made go with it. This cannot be undone.'), 'alert'),
        cta('close', tr('Cancel'), false, 'pale') + cta('bDrop:' + arg, tr('Delete')),
      )
      return true
    case 'bDrop':
      void change(c, { do: 'drop', id: arg }, true).then((ok) => {
        if (!ok) return
        see(c, MINE)
        c.toast(tr('Deleted the plugin.'))
      })
      return true

    // The conversation that makes one.
    case 'bSay':
      if (!id) start(c)
      else say(c, id, U.text)
      return true
    case 'bChip':
      say(c, id, document.querySelector(`[data-do="${cmd}"]`)?.textContent ?? '')
      return true
    case 'bUnpoint':
      U.point = ''
      c.paint(true)
      return true
    case 'bVer':
      U.menu = ''
      void change(c, { do: 'pick', id, version: Number(arg) }).then(() => prove(c, id))
      return true
    case 'bTone':
      void tone(c, id, arg === '1')
      return true
    case 'bMakeScope':
      void set(c, id, { scope: arg }).then(() => settings(c, id))
      return true
    case 'bMakeFresh':
      void set(c, id, { fresh: arg as Fresh }).then(() => resheet(c, id))
      return true
    case 'bPace':
      paceSheet(c, id)
      return true
    case 'bPast':
      void change(c, { do: 'past', id, on: !!owned(id)?.brief }).then(() => sheet(c, id))
      return true
    case 'bMakeSpan':
      void set(c, id, { span: sized(Number(arg)) }).then(() => settings(c, id))
      return true
    case 'bRaw':
      // The choice stands on the plugin's page and in the settings of one the
      // person made. Only the place it was made in is drawn again.
      void put(c, arg, { plugin: b, raw: d === '1' }).then(() => (document.querySelector('dialog[open]') ? sheet(c, b) : c.paint(true)))
      return true
    case 'bPlace':
      void place(c, id, arg)
      return true
    case 'bPlaceAt':
      void place(c, arg, b)
      return true
    case 'bShareAsk': {
      const o = owned(id)
      if (!o) return true
      modal(
        c,
        tr('Put on the market'),
        notice(
          passed(o)
            ? tr('It passed the check: the text is easy to read and nothing is cut off.')
            : tr('Some text may be hard to read when a name is long. Change it once more before sending it.'),
          passed(o) ? 'ok' : 'alert',
        ) +
          notice(
            tr('The market isn’t taking plugins from people yet. This one stays on this computer. When it opens, only the picture is sent, never your records.'),
            'shield',
          ),
        cta('close', tr('OK')),
      )
      return true
    }

    // Arranging a board.
    case 'bLay':
    case 'bLayDone':
    case 'bLayUndo':
    case 'bLaySpan':
    case 'bLayOff':
    case 'bLayAdd':
      layAction(c, change, k, arg, b)
      return true

    // Sharing how a board is laid out.
    case 'bLayout': {
      const mine = tilesOn(MINE).filter((t) => isMine(t.plugin)).length
      modal(
        c,
        tr('Share the layout'),
        `<p>${tr('This text holds only which plugins are on the board, their size and when they read. No records or project names are in it.')}</p>
 <textarea readonly rows="3" aria-label="${tr('Layout text')}">${layoutCode(MINE)}</textarea>${mine ? `<small>${tr('Plugins you made yourself are left out.')}</small>` : ''}
 <label class="pasteBox"><span>${tr('Got one from someone?')}</span><textarea data-layout rows="3" placeholder="${tr('Paste the text here')}"></textarea></label>`,
        cta('bPaste', tr('Use the pasted one'), false, 'pale') + cta('bCopyLayout', tr('Copy')),
      )
      return true
    }
    case 'bCopyLayout':
      c.copy(layoutCode(MINE))
      return true
    case 'bPaste': {
      const text = $<HTMLTextAreaElement>('textarea[data-layout]')?.value ?? ''
      let rows: [string, number, Fresh][] = []
      try {
        rows = readLayout(text)
      } catch {
        rows = []
      }
      const add = rows.filter(([x]) => !onBoard(MINE, x) && !plugin(x)?.team)
      if (!rows.length) c.toast(tr('That isn’t a board layout. Copy the whole text and try again.'))
      else if (!add.length) c.toast(tr('Everything in it is already on your board.'))
      else
        void (async () => {
          for (const [x, span, fresh] of add) if (!(await put(c, MINE, { plugin: x, span, fresh }, true))) break
          c.go('board')
          c.toast(tr('Added to your board.'))
        })()
      return true
    }

  }
  if (/^a[A-Z]/.test(k)) return claudeAction(k, arg, b, c)
  if (/^n[A-Z]/.test(k)) return nearAction(k, arg, b, c)
  return k.startsWith('t') && /^t[A-Z]/.test(k) ? teamAction(k, arg, b, d, c) : false
}

function claudeAction(k: string, arg: string, b: string, c: Controller): boolean {
  const ask = (body: Record<string, unknown>) =>
    claude(c, body).then((out) => {
      c.paint(true)
      return out
    })
  switch (k) {
    case 'aAsk':
      U.ask = Number(arg)
      break
    case 'aEvery':
      U.known = true
      break
    case 'aLoad':
      loadAssistant(c)
      return true
    case 'aLink':
      void ask({ do: 'open' }).then((out) => {
        const other = (out as { browser?: string } | null)?.browser
        if (other) c.toast(tr('Opened it in {browser}, because Claude does not open in Tor.', { browser: other }))
      })
      return true
    case 'aStop':
      void ask({ do: 'stop' })
      return true
    case 'aCopy':
      c.copy(questions()[0])
      return true
    case 'aAllow':
      void allow(c, arg, b === '1')
      return true
    case 'aLeave':
      modal(
        c,
        tr('Disconnect Claude?'),
        notice(tr('Claude can’t read your projects from then on. The ones you turned on stay chosen for the next time.'), 'alert'),
        cta('close', tr('Cancel'), false, 'pale') + cta('aLeaveNow', tr('Disconnect Claude')),
      )
      return true
    case 'aLeaveNow':
      void ask({ do: 'leave' }).then((ok) => ok && c.toast(tr('Disconnected from Claude.')))
      return true
    default:
      return false
  }
  c.paint(true)
  return true
}
/** Lets Claude know about a project, or stops it. `@2` is one that only
 * another computer has. */
async function allow(c: Controller, key: string, on: boolean) {
  const away = key.startsWith('@') ? assistant().projects[Number(key.slice(1))] : undefined
  const p = away ? undefined : proj(Number(key))
  const local = away?.local ?? p?.identity
  if (!local || U.allowing) return
  if (p && on && S.R.settings.paused)
    return c.toast(tr('Collecting is paused, so nothing goes to your account. Turn it back on first.'))
  const synced = !!p?.sync
  U.allowing = key
  c.paint(true)
  // Claude reads what is in the account, so the project has to go there first.
  if (p && on) await syncOn(c, [p.id])
  const ok = await claude(c, { do: 'allow', device: away?.device ?? '', local, on })
  if (p && on && !ok && !synced)
    await c.send({ op: 'mark', id: p.id, key: 'sync', on: false }, { quiet: true })
  U.allowing = ''
  c.paint(true)
}

function teamAction(k: string, arg: string, b: string, _d: string, c: Controller): boolean {
  const t = teamAt(U.team)
  switch (k) {
    case 'tOpen':
      U.team = arg
      U.openedAt = S.R.now
      U.manage = ''
      U.leaving = false
      U.target = boardOf(arg)
      void first(c, arg).then(() => c.go('teamboard'))
      return true
    case 'tPage':
      U.leaving = false
      U.manage = ''
      c.go(arg)
      return true
    case 'tForm':
      U.form = arg as '' | 'new' | 'code'
      U.name = U.code = ''
      U.shares = new Set()
      if (S.pane.cur.page === 'teams') c.paint(true)
      else {
        const form = U.form
        c.go('teams')
        U.form = form
        loadTeams(c)
        c.paint(true)
      }
      setTimeout(() => $<HTMLInputElement>('.formBox input')?.focus(), 0)
      return true
    case 'tLoad':
      loadTeams(c)
      return true
    case 'tPick': {
      const n = Number(arg)
      if (U.shares.has(n)) U.shares.delete(n)
      else U.shares.add(n)
      c.paint(true)
      return true
    }
    case 'tMake':
      if (!U.name.trim()) {
        c.toast(tr('Write a team name.'))
        return true
      }
      void team(c, { do: 'create', name: U.name.trim(), shares: sharing() }).then((made) => {
        const id = (made as { id?: string } | null)?.id
        if (!id) return
        void syncOn(c, U.shares)
        U.form = ''
        U.team = id
        void first(c, id).then(() => {
          c.go('people')
          c.toast(tr('Created the team. Invite the people you work with.'))
        })
      })
      return true
    case 'tCheck':
      if (!U.code.trim()) {
        c.toast(tr('Write the code you got.'))
        return true
      }
      void team(c, { do: 'look', code: U.code.trim() }).then((found) => {
        if (!found) return
        U.shares = new Set()
        U.form = ''
        c.go('join')
      })
      return true
    case 'tJoin':
      void team(c, { do: 'join', code: teams().guest?.code, shares: sharing() }).then((x) => {
        if (!x) return
        void syncOn(c, U.shares)
        const r = x as { id?: string; waiting?: boolean }
        c.go('teams')
        c.toast(
          r.waiting
            ? tr('Asked to join. You get in once someone accepts.')
            : tr('You joined the team.'),
        )
      })
      return true
    case 'tDecline':
      void team(c, { do: 'decline' }).then(() => c.go('teams'))
      return true
    case 'tShow': {
      const crew = teamAt(arg)
      const p = proj(Number(b))
      if (!crew || !p) return true
      const id = shareId(p)
      const mine = shares(crew, p) ? crew.mine.filter((x) => x !== id) : [...crew.mine, id]
      void syncOn(c, mine.length > crew.mine.length ? [p.id] : []).then(() =>
        team(c, { do: 'show', team: arg, projects: mine }).then((ok) => ok && void redraw(shell)),
      )
      return true
    }
    case 'tManage':
      U.manage = U.manage === arg ? '' : arg
      c.paint(true)
      return true
    case 'tRole':
      void team(c, { do: 'role', team: U.team, user: arg, role: b })
      return true
    case 'tKick':
      modal(
        c,
        tr('Remove from the team?'),
        notice(tr('Their summary leaves the board right away.'), 'alert'),
        cta('close', tr('Cancel'), false, 'pale') + cta('tKickNow:' + arg, tr('Remove')),
      )
      return true
    case 'tKickNow':
      U.manage = ''
      void team(c, { do: 'kick', team: U.team, user: arg })
      return true
    case 'tAnswer':
      void team(c, { do: 'answer', team: U.team, ask: arg, yes: b === '1' })
      return true
    case 'tInvite':
      void team(c, {
        do: 'invite',
        team: U.team,
        days: t?.invite?.days ?? 7,
        approve: t?.invite?.approve ?? true,
      })
      return true
    case 'tDays':
      void team(c, { do: 'invite', team: U.team, days: Number(arg), approve: t?.invite?.approve ?? true })
      return true
    case 'tApprove':
      void team(c, { do: 'invite', team: U.team, days: t?.invite?.days ?? 7, approve: !t?.invite?.approve })
      return true
    case 'tCopy':
      if (t?.invite) c.copy(arg === 'url' ? t.invite.url : t.invite.code)
      return true
    case 'tEdit':
      void team(c, { do: 'rules', team: U.team, edit: arg, alarm: t?.alarm })
      return true
    case 'tAlarm':
      void team(c, { do: 'rules', team: U.team, edit: t?.edit, alarm: arg })
      return true
    case 'tLeave':
      if (arg !== '2') {
        U.leaving = arg === '1'
        c.paint(true)
        return true
      }
      U.leaving = false
      void team(c, { do: t?.role === 'owner' ? 'delete' : 'leave', team: U.team }).then((ok) => {
        if (!ok) return
        void clear(U.team)
        U.team = ''
        c.go('teams')
      })
      return true
  }
  return false
}
/** A team reads what syncs, so a project shown to one starts syncing. */
async function syncOn(c: Controller, ids: Iterable<number>) {
  for (const id of ids) {
    const p = proj(id)
    if (p && !p.sync) await c.send({ op: 'mark', id, key: 'sync', on: true }, { quiet: true })
  }
}
const sharing = () =>
  showable()
    .filter((p) => U.shares.has(p.id))
    .map(shareId)
/** A team's board starts with who does what and what is stuck. */
async function first(c: Controller, id: string) {
  const board = boardOf(id)
  const t = teamAt(id)
  // Someone already arranged it, or only the people who run it may.
  if (!t || t.board?.rev || tilesOn(board).length || !canEditBoard(t)) return
  holding = true
  for (const x of [...firstTiles].reverse()) await put(c, board, x, true)
  holding = false
  await tellTeam(c.native, board)
}
async function clear(id: string) {
  const board = boardOf(id)
  for (const t of tilesOn(board))
    S.R = await act({ op: 'board', change: { do: 'off', board, plugin: t.plugin } }).catch(() => S.R)
}
