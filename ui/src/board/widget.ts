// One plugin's picture, read as often as its tile asks.
import { act, load, shell } from '../bridge'
import { tr } from '../i18n'
import { I } from '../art'
import { B, E, S, stamp } from '../kit'
import type { Controller } from '../buddy/controls'
import type { Tile } from '../types'
import { catalog, owned, plugin, type Plugin } from './catalog'
import { ALL, SYNCED, again, allowed, idsOf, inScope, keeps, lastTurn, payload, readAt, readWord, spoken, toKeep, type Past, type Payload, type Reader } from './facts'
import { slot, sources } from './runner'
import { MINE, U, onBoard } from './state'
import { teamOf, teams } from './team'
import { chatFacts, factsOf, picture, sized } from './tiles'

/** `version` is the look being drawn, when it is not the one on the board.
 * `phone` shows only what a phone is given. */
export type Shown = { p: Plugin; version?: number; span: number; scope: string; crew: string; key: string; tile?: Tile; board?: string; full?: boolean; phone?: boolean }
/** 0 leaves it to the box the picture is in. */
type Size = { h: number; fs: number }
/** Readings kept between repaints, by tile. */
const kept = new Map<string, { stamp: string; value: unknown }>()
export const forgetReadings = () => kept.clear()
/** Goes up with every report, also when two arrive within one second. */
let last: unknown
let turn = 0
const reportNo = () => {
  if (S.R !== last) (last = S.R), turn++
  return turn
}

/** The language the look on screen was written in. */
export const wordsOf = (p: Plugin, version?: number) =>
  spoken(p.own?.versions[version ?? p.own.shown ?? p.own.cur])
/** Whether the look on screen draws a full view of its own. */
export const hasFull = (p: Plugin, version?: number) =>
  p.own ? !!p.own.versions[version ?? p.own.shown ?? p.own.cur]?.full : p.full
/** Whether the look on screen shows days from before this week. */
const pastOf = (p: Plugin, version?: number): Past => {
  const past = p.own ? p.own.versions[version ?? p.own.shown ?? p.own.cur]?.past : p.past
  return !!past && (!p.own || p.own.shelf ? 'long' : true)
}
/** Whether a page still waits for the facts that are read only when one asks.
 * A reading taken now would say "reading" until its next hour. */
const waits = (p: Plugin, version?: number) => {
  const { money, lines, deploys, stars } = S.R.live.facts
  return !!p.own?.versions[version ?? p.own.shown ?? p.own.cur]?.asks && [money, lines, deploys, stars].some((f) => f.state === 'reading')
}
/** Whether a tile has to read again: its hour has come, its page speaks
 * another language now, or the ones who see it elsewhere may see other
 * projects than it was read for. */
function isDue(board: string, t: Tile, p: Plugin): boolean {
  if (p.opens || !keeps(t.fresh)) return false
  if (t.due || t.data == null) return true
  if (!p.own || p.kind) return false
  const scope = elsewhere(board, t)
  return (t.data as Payload).lang !== wordsOf(p) || (t.away?.of ?? '') !== idsOf(scope)
}
/** What my phone, or the team whose board it is, may see of a tile. */
const elsewhere = (board: string, t: Tile) => allowed(t.scope, board === MINE ? SYNCED : board)
/** The facts for one tile. One that reads at its own hour shows that reading
 * wherever it is seen, until the next. */
function reading(x: Shown): unknown {
  const words = wordsOf(x.p, x.version)
  const past = pastOf(x.p, x.version)
  const to: Reader = x.phone ? 'phone' : x.full ? 'full' : 'card'
  const make = () => (x.p.kind ? factsOf(x.p.kind, x.scope, x.crew) : payload(x.scope, words, to, past))
  // It comes from the service and is never kept with the board.
  if (x.p.opens) return make()
  const fresh = x.tile?.fresh ?? 'now'
  if (x.tile && keeps(fresh) && (x.p.own || !x.full)) {
    const { data, due } = x.tile
    if (due || data == null) return make()
    return x.p.kind ? data : again(data as Payload, x.scope, words, to, past)
  }
  const stamp = [
    x.scope,
    x.crew,
    !!x.phone,
    x.p.kind || x.p.id,
    words,
    S.R.settings.paused,
    S.R.settings.outside,
    U.again[cardOf(x.board ?? MINE, x.p.id)] ?? 0,
    // The first look at what it asks for ends after the board was opened.
    waits(x.p, x.version),
    fresh === 'turn' ? lastTurn() : fresh === 'open' ? U.openedAt : x.full && keeps(fresh) ? U.fullAt : reportNo(),
  ].join('|')
  const old = kept.get(x.key)
  if (old?.stamp === stamp) return old.value
  const value = make()
  kept.set(x.key, { stamp, value })
  return value
}
export const pagePath = (p: Plugin, version?: number): [string, number] => {
  if (p.page) return ['/sample/' + p.page, 1]
  const o = p.own
  if (!o) return ['', 0]
  const n = version ?? o.shown ?? o.cur
  return [`/own/${o.id}/${version === undefined ? 'shown' : n}`, o.versions[n]?.at ?? 0]
}
export function widget(x: Shown, size: Size, o: { version?: number; pick?: boolean; big?: boolean } = {}) {
  const own = x.p.own
  const n = own ? (o.version ?? own.shown ?? own.cur) : 0
  if (own && !own.versions[n])
    return `<div class="viz"${sized(size)}><div class="vQuiet"><b>${tr('Nothing drawn yet')}</b></div></div>`
  // A copy of a market plugin starts out as the picture the app draws.
  const kind = own ? (own.versions[n].plain ? (catalog().find((p) => p.id === own.base)?.kind ?? '') : '') : x.p.kind
  const p = { ...x.p, kind }
  if (kind) {
    const facts = reading({ ...x, p })
    const chat = kind === 'chat' ? chatFacts(facts) : null
    return picture(kind, chat ?? facts, { span: x.span, pick: o.pick, big: o.big }, size)
  }
  const [path, at] = pagePath(p, o.version)
  sources[x.key] = () => reading({ ...x, p, version: o.version })
  return `<div class="viz page"${size.h ? ` style="height:${size.h}px"` : ''}>${slot({ path, at, name: E(p.name), key: x.key, point: o.pick, full: x.full })}</div>`
}
export const shownTile = (board: string, t: Tile): Shown | null => {
  const p = plugin(t.plugin)
  const crew = teamOf(board)
  // On a team's board my own numbers come only from projects the team sees.
  const all = crew && !p?.team ? board : ALL
  return p
    ? {
        p,
        span: t.span,
        scope: t.scope !== ALL && inScope(t.scope).length ? t.scope : all,
        crew,
        key: board + '.' + t.plugin,
        tile: t,
        board,
      }
    : null
}

type Chat = (board: string, facts: string[]) => void
/** A team's two live tiles are never kept. */
const liveOnly = (p: Plugin) => ['twait', 'tnow'].includes(p.kind)
/** Reads the records for one tile and keeps that with the tile. */
async function take(board: string, t: Tile, x: Shown, chat: Chat) {
  const [words, past] = [wordsOf(x.p), pastOf(x.p)]
  const facts = x.p.kind ? factsOf(x.p.kind, x.scope, x.crew) : x.p.own ? toKeep(x.scope, words, 'full', past) : payload(x.scope, words)
  // What a phone or a team is shown is read in the same moment. The
  // chat is written later, from every project, and has its own rule.
  const scope = elsewhere(board, t)
  const of = idsOf(scope)
  const seen = !of || x.p.kind === 'chat' ? null : x.p.kind ? factsOf(x.p.kind, scope, x.crew) : toKeep(scope, words, board === MINE ? 'phone' : 'away', past)
  const away = seen && { of, data: seen }
  S.R = await act({ op: 'board', change: { do: 'read', board, plugin: t.plugin, data: facts, away } })
  if (x.p.kind === 'chat' && S.R.settings.engine > 0) {
    const rows = (facts as { rows: { tool: string; name: string; text: string }[] }).rows
    if (rows.length) chat(board, rows.map((r) => `${r.tool}, ${r.name}: ${r.text}`))
  }
}

const cardOf = (board: string, id: string) => board + '.' + id
type Read = Pick<Tile, 'fresh' | 'read' | 'plugin'>
const lastRead = (board: string, t: Read, openedAt: number) => readAt(t, openedAt, U.again[cardOf(board, t.plugin)])
/** When a card last read the records, in words. */
export const readLine = (board: string, t: Read, openedAt = U.openedAt, short = false) =>
  U.rereading.has(cardOf(board, t.plugin)) || (keeps(t.fresh) && !t.read)
    ? tr('Reading now')
    : readWord(lastRead(board, t, openedAt), short)
/** The button that has one card read the records again. It says the exact
 * moment of the last time, and when a press asks the AI to write. */
export function againButton(board: string, p: Plugin, t: Read, openedAt = U.openedAt) {
  const on = U.rereading.has(cardOf(board, p.id))
  const at = lastRead(board, t, openedAt)
  const label = [
    tr('Read {name} again', { name: p.name }) + '.',
    p.uses && S.R.settings.engine > 0 ? tr('AI writes it anew.') : '',
    at ? tr('Last read: {when}', { when: stamp(at) }) : '',
  ]
  return B(I('refresh'), `reread:${board}:${p.id}`, `reread${on ? ' on' : ''}`, label.filter(Boolean).join(' '), on)
}
const pause = (ms: number) => new Promise((done) => window.setTimeout(done, ms))
/** Reads the records again now, and then the card, whatever its rhythm. */
export async function readAgain(board: string, id: string, c: Controller, chat: Chat): Promise<void> {
  const key = cardOf(board, id)
  if (U.rereading.has(key)) return
  if (S.R.settings.paused) return c.toast(tr('Collecting is paused, so there is nothing new to read.'))
  U.rereading.add(key)
  c.paint(true)
  try {
    const shown = pause(600)
    if (teamOf(board)) void c.native('team', JSON.stringify({ do: 'list' }))
    await shell('scan')
    S.R = await load()
    // Looking through every session takes a moment on a full computer.
    for (let i = 0; i < 400 && S.R.live.scanning; i++) await pause(300)
    await shown
    if (S.R.live.scanning) return c.toast(tr('Still reading your sessions. The card changes when that is done.'))
    const t = onBoard(board, id)
    const x = t && shownTile(board, t)
    if (x && keeps(t.fresh) && !liveOnly(x.p)) await take(board, t, x, chat)
    U.fullAt = U.again[key] = S.R.now
  } catch {
    c.toast(tr('Could not read it again. Try once more in a moment.'))
  } finally {
    U.rereading.delete(key)
    c.paint(true)
  }
}

let saving = false
/** Takes the readings that are due and keeps them with their tiles. */
export async function takeReadings(chat: Chat): Promise<boolean> {
  if (saving || S.R.live.scanning || S.R.setup < S.R.done) return false
  saving = true
  let changed = false
  try {
    for (const [board, tiles] of Object.entries(S.R.board.places)) {
      // Which projects a team sees is not known until its service answered.
      if (board !== MINE && teams().state !== 'ok') continue
      for (const t of tiles) {
        const x = shownTile(board, t)
        if (!x || !isDue(board, t, x.p) || liveOnly(x.p) || waits(x.p)) continue
        await take(board, t, x, chat)
        changed = true
      }
    }
  } catch {
    // The next refresh tries again.
  } finally {
    saving = false
  }
  return changed
}
export { owned }
