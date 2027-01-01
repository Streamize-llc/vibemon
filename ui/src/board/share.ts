// Still pictures of tiles: what my phone shows of my board, and what teammates
// see of a plugin I made. A picture holds markup and colours, never a script,
// an address or a record outside its scope.
import { act, shell } from '../bridge'
import { E, S } from '../kit'
import { kindOf, portrait, sides } from '../persona'
import { accountOf, linked, net, signedIn } from '../social'
import type { OwnPlugin, Social, Tile } from '../types'
import { projects } from '../views'
import { catalog, owned, plugin } from './catalog'
import { ALL, SYNCED, again, allowed, holds, idsOf, keeps, payload, scopeName, spoken, type Payload } from './facts'
import { check, look, still } from './runner'
import { MINE, U, tilesOn } from './state'
import { boardOf, canEditBoard, teamAt, teamOf, teams } from './team'
import { chatFacts, factsOf, picture } from './tiles'
import { pagePath } from './widget'

/** The most one picture may weigh. The service turns larger ones away. */
const PAGE = 60 * 1024
const wide = (span: number) => (span > 1 ? 650 : 317)

/** The rules of our own sheets that touch an element or anything in it. */
function rules(el: Element): string {
  const all = [el, ...el.querySelectorAll('*')]
  const hits = (selector: string) => {
    const plain = selector.replace(/::?(before|after|hover|focus-visible|focus|active)\b/g, '')
    try {
      return all.some((x) => x.matches(plain || '*'))
    } catch {
      return false
    }
  }
  const out: string[] = []
  const walk = (list: CSSRuleList) => {
    for (const r of list) {
      if (r instanceof CSSStyleRule) {
        const on = r.selectorText.split(/,(?![^(]*\))/).filter((s) => !/:(hover|focus|active)/.test(s) && hits(s))
        if (on.length && !/url\(|animation/.test(r.style.cssText)) out.push(`${on.join(',')}{${r.style.cssText}}`)
      } else if (r instanceof CSSMediaRule && matchMedia(r.conditionText).matches) walk(r.cssRules)
    }
  }
  for (const sheet of document.styleSheets) walk(sheet.cssRules)
  const css = out.join('')
  const root = getComputedStyle(el)
  const vars = [...new Set(css.match(/var\(--[\w-]+/g) ?? [])].map((v) => v.slice(4))
  const known = vars.map((v) => [v, root.getPropertyValue(v).trim()]).filter(([, v]) => v)
  return `:root{${known.map(([k, v]) => `${k}:${v}`).join(';')}}html,body{margin:0}body{font-family:${root.fontFamily.replace(/"/g, "'")}}${css}`
}
/** A picture the app draws, taken out of the app. */
function flat(html: string, width: number): string {
  const host = document.createElement('div')
  host.className = 'proving boardHost'
  host.style.width = width + 'px'
  host.innerHTML = html
  document.body.append(host)
  try {
    const el = host.firstElementChild
    if (!el) return ''
    const css = rules(el)
    for (const x of [el, ...el.querySelectorAll('*')])
      for (const { name } of [...x.attributes]) if (/^(on|data-)|^(title|tabindex)$/.test(name)) x.removeAttribute(name)
    return `<style>${css}</style><div class="boardHost">${el.outerHTML}</div>`
  } finally {
    host.remove()
  }
}
/** What a tile that reads at its own hour holds for this reader, unless the
 * projects they may see changed since. */
const heldFor = (t: Tile, scope: string): unknown =>
  keeps(t.fresh) && t.away && t.away.of === idsOf(scope) ? t.away.data : null
/** A team never sees the name of a file, whatever a page would do with it. */
export function forTeam<T>(facts: T, crew: string): T {
  if (!crew) return facts
  const f = facts as { repeats?: unknown; rows?: unknown }
  const named = (x: unknown) => Array.isArray(x) && x.some((r) => r && typeof r === 'object' && 'file' in r)
  return { ...facts, ...(named(f.repeats) && { repeats: [] }), ...(named(f.rows) && { rows: [] }) }
}
/** One tile as a picture, read in the scope the reader is allowed to see. */
async function draw(t: Tile, scope: string, crew: string): Promise<string> {
  const p = plugin(t.plugin)
  // What is about other people stays on this computer.
  if (!p || p.opens) return ''
  const own = p.own
  const v = own?.versions[own.shown ?? own.cur]
  // What the person typed to a coding tool is not for a phone or a team.
  if (own && (!v || v.quotes)) return ''
  const kind = own ? (v?.plain ? (catalog().find((x) => x.id === own.base)?.kind ?? '') : '') : p.kind
  const held = heldFor(t, scope)
  let html: string
  if (kind) {
    // The chat a coding tool wrote was made from every project. It goes along
    // only when every project may.
    const facts = kind === 'chat' && t.data && projects().every((x) => holds(scope, x.id)) ? t.data : (held ?? factsOf(kind, scope, crew))
    const chat = kind === 'chat' ? chatFacts(facts) : null
    html = flat(picture(kind, chat ?? forTeam(facts, crew), { span: t.span }, { h: 168, fs: 13 }), wide(t.span))
  } else {
    const [path, at] = pagePath(p)
    const facts = held ? again(held as Payload, scope, spoken(v), 'away', !!v?.past) : payload(scope, spoken(v), 'away', !!v?.past)
    html = await still(path, at, wide(t.span), forTeam(facts, crew), own?.id)
  }
  // The phone gives a picture the colours of its box, unless this is in it.
  if (t.raw && html) html = '<style>.own-colours{}</style>' + html
  return html.length <= PAGE ? html : ''
}
// ---- my phone ----------------------------------------------------------------

type Send = (operation: string, value: string) => Promise<unknown>
const GAP = 240
let busy = false
let sent = ''
let sentAt = 0
let sentFor = ''
let appsFor = ''
const reachable = () => signedIn() && !S.social.locked && !S.R.live.sample && !S.R.settings.paused
export const phoneReady = () => reachable() && S.R.projects.some((p) => p.sync)
const terms = (list: string) => list.split(/[,，\n]/).filter((x) => x.trim()).length
async function forPhone() {
  const tiles = []
  for (const t of tilesOn(MINE)) {
    const p = plugin(t.plugin)
    const scope = allowed(t.scope, SYNCED)
    // A phone is one place wide. A picture made for two would shrink to
    // letters nobody can read there.
    const page = p && scope && (await draw({ ...t, span: 1 }, scope, ''))
    if (p && page)
      tiles.push({ plugin: t.plugin, name: p.name.slice(0, 60), line: scopeName(t.scope), span: 1, dark: ['limit', 'post', 'night'].includes(p.kind), page })
  }
  const channels = [1, 0].flatMap((ch) => {
    const a = accountOf(ch)
    if (!linked(ch) || !a) return []
    const generation = a.binding || (a.linkedAt && a.handle ? a.linkedAt + '-' + a.handle : '')
    const rules = S.social.studio?.[net[ch] + '-' + generation]?.data.rules
    return rules
      ? [
          {
            key: net[ch],
            name: a.handle ? '@' + a.handle : net[ch],
            ch,
            about: rules.goal.slice(0, 400),
            who: rules.audience.slice(0, 200),
            first: rules.prefer.slice(0, 200),
            // Only how many: the words themselves are what must not leave.
            hide: terms(rules.exclude) + terms(rules.privateTerms),
            projects: rules.projects.length,
          },
        ]
      : []
  })
  const p = S.R.persona
  const k = p.state === 'ready' ? kindOf(p) : null
  return {
    tiles,
    channels,
    persona: k
      ? {
          code: p.code,
          name: k.name,
          line: k.line,
          said: portrait(p).slice(0, 800),
          axes: p.axes.map((a, i) => ({
            left: sides()[i][0],
            right: sides()[i][1],
            lean: Math.round(Math.min(100, Math.max(0, a.lean))),
            known: a.strength !== 'unknown',
          })),
          style: S.R.settings.voice.slice(0, 400),
          tone: String(S.R.settings.style),
        }
      : null,
  }
}
let waits = false
/** Sends my board to my phone when it changed, at most every few minutes. */
export async function tellPhone(send: Send, now = false): Promise<void> {
  if (!phoneReady()) return clear(send)
  cleared = false
  if (S.R.live.scanning) return
  // What was chosen for the phone changed: it hears of that at once, also
  // while an older picture is still on its way.
  const chosen = idsOf(SYNCED)
  void tellApps(send, now || chosen !== appsFor)
  appsFor = chosen
  // What the person changes while a picture is on its way follows right after.
  if (busy) return void (waits ||= now)
  if (!now && chosen === sentFor && S.R.now - sentAt < GAP) return
  busy = true
  sentFor = chosen
  try {
    const body = await forPhone()
    const key = JSON.stringify(body)
    sentAt = S.R.now
    if (key === sent) return
    const at = S.R.now
    const ok = await send('phoneBoard', JSON.stringify({ ...body, tiles: body.tiles.map((t) => ({ ...t, at })) }))
    if (ok === true) sent = key
  } catch {
    // Quiet: the phone says how old its picture is.
  } finally {
    busy = false
    const next = waits
    waits = false
    if (next || idsOf(SYNCED) !== sentFor) void tellPhone(send, next)
  }
}

/** With no project left for the phone, what it was given before goes away. */
let cleared = false
async function clear(send: Send) {
  if (cleared || !reachable() || S.R.live.scanning || !S.R.projects.length) return
  // What is still on its way would arrive after this. It ends with a call here.
  if (busy || carrying) return
  cleared = true
  sent = appsSent = sentFor = appsFor = ''
  try {
    const board = await send('phoneBoard', JSON.stringify({ tiles: [], channels: [], persona: null }))
    const apps = await send('phoneApps', '[]')
    cleared = board === true && apps !== ''
  } catch {
    cleared = false
  }
}

// ---- the apps themselves, on my phone --------------------------------------------

type Version = OwnPlugin['versions'][number]
/** The look the board shows, which is the one the phone opens. */
const shownOf = (o: OwnPlugin): Version | undefined => o.versions[o.shown ?? o.cur]
/** Why an app does not open on the phone. Empty when it does. */
export function phoneStop(o: OwnPlugin): '' | 'stay' | 'quotes' | 'full' | 'board' | 'sync' | 'soon' {
  const v = shownOf(o)
  if (v?.quotes) return 'quotes'
  if (!v?.full || v.plain) return 'full'
  if (o.stay) return 'stay'
  if (!tilesOn(MINE).some((t) => t.plugin === o.id)) return 'board'
  if (S.R.live.sample) return ''
  if (!S.R.projects.some((p) => p.sync)) return 'sync'
  return U.carried === 'soon' ? 'soon' : ''
}
/** Remembers whether a look works at the size of a phone. */
export async function fitted(o: OwnPlugin, v: Version, fits: boolean) {
  if (v.fit === (fits ? 1 : -1)) return
  v.fit = fits ? 1 : -1
  await act({ op: 'board', change: { do: 'fit', id: o.id, at: v.at, fits } }).catch(() => null)
}
/** A look from before phones were looked at is tried once, out of sight. */
async function fits(o: OwnPlugin, v: Version): Promise<boolean> {
  if (v.fit) return v.fit > 0
  const proof = await check(`/own/${o.id}/${o.versions.indexOf(v)}`, v.at, spoken(v), true, { only: 'phone' })
  if (proof.ran) await fitted(o, v, !proof.phone.length)
  return proof.ran && !proof.phone.length
}
const LATER = 600
const took = new Map<string, number>()
let carrying = false
let more = false
let appsSent = ''
let appsKept = ''
let appsAt = 0
/** Sends the apps I made to my phone: at once when one of them keeps
 * something new, and otherwise when what they show changed, now and then. */
export async function tellApps(send: Send, now = false): Promise<void> {
  if (!phoneReady() || S.R.live.scanning) return
  if (carrying) return void (more ||= now)
  const list = tilesOn(MINE).flatMap((t) => {
    const o = owned(t.plugin)
    const v = o && shownOf(o)
    const scope = allowed(t.scope, SYNCED)
    return o && v && scope && !o.stay && v.full && !v.plain && !v.quotes ? [{ t, o, v, scope }] : []
  })
  // The service drops a change from the phone once an upload says it is in.
  for (const { o } of list) if (o.took) took.set(o.id, o.took)
  const kept = JSON.stringify(list.map(({ o, v }) => [o.id, o.name, v.at, o.kept, o.errands, took.get(o.id)]))
  if (!now && kept === appsKept && S.R.now - appsAt < LATER) return
  carrying = true
  ;[appsKept, appsAt] = [kept, S.R.now]
  try {
    const sheets = []
    for (const { t, o, v, scope } of list) {
      const held = heldFor(t, scope)
      const past = v.past && (o.shelf ? 'long' : true)
      const facts = held ? again(held as Payload, scope, spoken(v), 'phone', past) : payload(scope, spoken(v), 'phone', past)
      sheets.push({ app: o.id, name: plugin(o.id)?.name ?? '', fit: await fits(o, v), look: look(), facts })
    }
    const key = kept + JSON.stringify(sheets)
    if (key !== appsSent) {
      const how = await send('phoneApps', JSON.stringify(sheets))
      if (how === 'sent') appsSent = key
      if (how) U.carried = how === 'sent' ? 'sent' : 'soon'
    }
  } catch {
    // Quiet: the phone says how old what it shows is.
  } finally {
    carrying = false
    if (more || !phoneReady()) {
      more = false
      void (phoneReady() ? tellApps(send, true) : clear(send))
    }
  }
}
let due = 0
/** A page kept something, or work it handed over moved on. */
export function carrySoon(send: Send) {
  clearTimeout(due)
  due = window.setTimeout(() => void tellApps(send, true), 2500)
}

// ---- a team's board ------------------------------------------------------------

const me = (id: string) => teamAt(id)?.members.find((m) => m.me)?.id ?? ''
/** A place on a team's board that someone else filled with their own plugin. */
export const theirs = (board: string, id: string) => {
  const t = teamAt(teamOf(board))
  const at = t?.board?.tiles.find((x) => x.plugin === id)
  return t && at?.page && at.by !== me(t.id) ? { ...at, who: t.members.find((m) => m.id === at.by)?.name ?? '' } : null
}
const drawn = new Map<string, string>()
/** One request about teams, and what the service says teams look like now. */
export async function askTeam(send: Send, body: Record<string, unknown>): Promise<unknown> {
  const out = await send('team', JSON.stringify(body))
  if (out) S.social = ((await shell('account').catch(() => null)) as Social | null) || S.social
  return out
}
/** Sends a board I arranged to the team it belongs to, one change at a time. */
let line: Promise<unknown> = Promise.resolve()
export function tellTeam(send: Send, board: string): Promise<boolean> {
  const next = line.then(() => arrange(send, board)).catch(() => false)
  line = next
  return next
}
async function arrange(send: Send, board: string): Promise<boolean> {
  const id = teamOf(board)
  const t = teamAt(id)
  if (!t || !canEditBoard(t)) return false
  const tiles = []
  for (const x of tilesOn(board)) {
    // The service knows a rhythm by its name alone. The hour stays here.
    const at = { plugin: x.plugin, span: x.span, scope: ALL, fresh: x.fresh.split('@')[0] }
    const other = theirs(board, x.plugin)
    const p = plugin(x.plugin)
    if (other) tiles.push({ ...at, name: other.name, by: other.by, page: other.page })
    else if (p?.own && !p.own.shelf) {
      const scope = allowed(x.scope, boardOf(id))
      const page = scope && (await draw(x, scope, id))
      drawn.set(board + x.plugin, page)
      tiles.push({ ...at, name: p.name.slice(0, 60), by: me(id), page: page || blank(p.name) })
    } else {
      // One that only a newer version knows stays there for the others.
      tiles.push(at)
    }
  }
  return !!(await askTeam(send, { do: 'board', team: id, rev: t.board?.rev ?? 0, tiles }))
}
const blank = (name: string) =>
  `<style>body{margin:0;height:168px;display:flex;align-items:center;justify-content:center;font:600 14px sans-serif;background:#f5f1e6;color:#211e19}</style>${E(name)}`
let drawing = false
/** Draws my own plugins on team boards again when what they show changed. */
export async function redraw(send: Send): Promise<void> {
  if (drawing || !signedIn() || S.R.live.sample || S.R.settings.paused || S.R.live.scanning) return
  drawing = true
  try {
    for (const t of teams().list)
      for (const x of tilesOn(boardOf(t.id))) {
        const p = plugin(x.plugin)
        const at = t.board?.tiles.find((y) => y.plugin === x.plugin)
        if (!p?.own || p.own.shelf || at?.by !== me(t.id)) continue
        const scope = allowed(x.scope, boardOf(t.id))
        const page = (scope && (await draw(x, scope, t.id))) || blank(p.name)
        const key = boardOf(t.id) + x.plugin
        if (page === at.page || page === drawn.get(key)) continue
        drawn.set(key, page)
        await send('team', JSON.stringify({ do: 'picture', team: t.id, plugin: x.plugin, name: p.name.slice(0, 60), page }))
      }
  } catch {
    // The next refresh tries again.
  } finally {
    drawing = false
  }
}
