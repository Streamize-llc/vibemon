// The teams a person belongs to, as the Vibemon service reports them, and what
// the team plugins read from them. Nothing here comes from a conversation.
import { tr, trn } from '../i18n'
import { S, span } from '../kit'
import type { Project, Team, TeamMember, Teams, Tile } from '../types'
import { projects } from '../views'
import { crewColors } from './art'
import { products } from './state'
import { standOf } from './week'

const none: Teams = { state: '', list: [], guest: null, busy: false }
export const teams = (): Teams => S.social.teams ?? none
export const teamAt = (id: string) => teams().list.find((t) => t.id === id)
/** A team's board is kept under its own name beside mine. */
export const boardOf = (id: string) => 't-' + id
export const teamOf = (board: string) => (board.startsWith('t-') ? board.slice(2) : '')
export const hash = (s: string) => [...s].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7)
export const teamColor = (id: string) => crewColors[hash(id) % crewColors.length]
export const teamMark = (name: string) => Array.from(name.trim())[0]?.toUpperCase() || '·'
export const memberColor = (t: Team, m: TeamMember) =>
  m.me ? '#211e19' : crewColors[Math.max(0, t.members.filter((x) => !x.me).indexOf(m)) % crewColors.length]
export const canRun = (t: Team) => t.role !== 'member'
export const canEditBoard = (t: Team) => t.edit === 'all' || canRun(t)
/** My project under the name the service knows it by. */
export const shareId = (p: Project) => p.identity || String(p.id)
export const shares = (t: Team, p: Project) => t.mine.includes(shareId(p))
export const myShares = (t: Team) => projects().filter((p) => shares(t, p))
export const showable = () => projects().filter((p) => p.count > 0)

export const roleWord = (r: Team['role']) =>
  r === 'owner' ? tr('Owner') : r === 'admin' ? tr('Admin') : tr('Member')
export const memberState = (m: TeamMember) =>
  m.waiting.length
    ? trn(m.waiting.length, '{n} waiting', '{n} waiting')
    : m.working
      ? trn(m.working, '{n} working', '{n} working')
      : m.seen
        ? tr('Quiet for {span}', { span: span(Math.max(60, S.R.now - m.seen)) })
        : tr('No record')
/** What I show this team right now, from the records on this computer. */
const self = (t: Team) => {
  const ids = new Set(myShares(t).map((p) => p.id))
  const rows = S.R.settings.paused ? [] : S.R.live.now.rows.filter((r) => ids.has(r.project))
  const busy = rows.filter((r) => r.status === 'working' || r.status === 'background')
  return {
    working: busy.length,
    doing: busy[0]?.title ?? '',
    waiting: rows
      .filter((r) => r.waits && r.status !== 'done')
      .map((r) => ({ title: r.title || r.name, project: r.name, since: r.since })),
    seen: Math.max(0, ...myShares(t).map((p) => p.at)),
    shares: myShares(t).map((p) => p.name),
    products: products()
      .filter((p) => ids.has(p.id))
      .map((p) => ({ id: shareId(p), name: p.name, stand: standOf(p) })),
  }
}
export const members = (t: Team): TeamMember[] =>
  t.members.map((m) => (m.me ? { ...m, ...self(t) } : m)).sort((a, b) => +a.me - +b.me)
export const teamWaits = (t: Team) =>
  members(t)
    .flatMap((m) => m.waiting.map((w) => ({ ...w, m })))
    .sort((a, b) => a.since - b.since)

export type TeamFacts = {
  twait: { rows: { who: string; color: string; title: string; since: number }[]; sub: string }
  tnow: { rows: { who: string; color: string; what: string; state: string; live: boolean; look: number }[] }
}
export const teamFacts: { [K in keyof TeamFacts]: (id: string) => TeamFacts[K] } = {
  twait: (id) => {
    const t = teamAt(id)
    return {
      rows: t
        ? teamWaits(t).map(({ m, title, since }) => ({
            who: m.me ? tr('You') : m.name,
            color: memberColor(t, t.members.find((x) => x.id === m.id) ?? m),
            title,
            since,
          }))
        : [],
      sub: t ? '' : tr('It fills in on a team’s board.'),
    }
  },
  tnow: (id) => {
    const t = teamAt(id)
    if (!t)
      return {
        rows: [
          { who: tr('You'), color: '#211e19', what: tr('It fills in on a team’s board.'), state: '', live: false, look: 0 },
        ],
      }
    return {
      rows: members(t).map((m, i) => ({
        who: m.me ? tr('You') : m.name,
        color: memberColor(t, t.members.find((x) => x.id === m.id) ?? m),
        what: m.shares.length ? m.doing || m.shares.join(', ') : tr('Shows nothing yet'),
        state: memberState(m),
        live: m.working > 0,
        look: i % 4,
      })),
    }
  },
}
/** What a new team's board starts with. */
export const firstTiles: Pick<Tile, 'plugin' | 'span' | 'scope' | 'fresh'>[] = [
  { plugin: 'tnow', span: 1, scope: 'all', fresh: 'open' },
  { plugin: 'twait', span: 1, scope: 'all', fresh: 'now' },
]
