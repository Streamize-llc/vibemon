// The pictures the app draws itself. Each takes the facts one plugin read
// and returns markup sized in em, so a tile, the details page and the menu bar
// window share one drawing.
import { avatar } from '../art'
import { tr, trn } from '../i18n'
import { E, S, span, weekday } from '../kit'
import { character } from '../persona'
import type { Tool } from '../types'
import { critter, crewColors } from './art'
import type { TeamKind } from './catalog'
import {
  clockHour,
  kindWord,
  lastDays,
  longDay,
  read,
  refill,
  times,
  waitFor,
  type Facts,
  type Kind,
} from './facts'
import { colour, slime, subject } from './people'
import { teamFacts, type TeamFacts } from './team'

export type Look = { span: number; pick?: boolean; big?: boolean }
const toolBody = (tool: string) => (tool === 'Codex' ? '#35568b' : '#cf704b')
const quiet = (text: string, body = '#211e19', sub = '') =>
  `<div class="vQuiet">${critter(body, -1)}<b>${text}</b>${sub ? `<span>${sub}</span>` : ''}</div>`
/** Room for the longest name in a list, within reason. */
const wideAs = (rows: { who: string }[]) =>
  Math.min(5.2, Math.max(2.6, ...rows.map((r) => [...r.who].reduce((n, c) => n + (c > '\u1100' ? 0.98 : 0.6), 0.2))))
const dot = (kind: string) => `<i class="dot ${kind === 'question' ? 'ask' : ''}"></i>`
const head = (big: string, text: string, cl = '') =>
  `<div class="vHead ${cl}"><b>${big}</b><span>${text}</span></div>`

const draw: { [K in Kind]: (f: Facts[K], o: Look) => string } = {
  wait: (f, o) => {
    if (!f.rows.length)
      return quiet(
        tr('Nothing is waiting for you'),
        '#8a5a12',
        f.working ? trn(f.working, '{n} session is working', '{n} sessions are working') : '',
      )
    const rows = f.rows.slice(0, o.span > 2 ? 4 : 2)
    return (
      head(String(f.rows.length), trn(f.rows.length, 'is waiting for you', 'are waiting for you')) +
      `<div class="vRows">${rows
        .map(
          (r) =>
            `<div class="vRow">${dot(r.kind)}<b>${E(r.title)}</b><small>${o.span > 1 ? `<span class="more">${E(r.name)} · </span>` : ''}${kindWord(r.kind)}</small><em>${waitFor(r.since)}</em></div>`,
        )
        .join('')}</div>`
    )
  },
  limit: (f, o) =>
    f.rows.length
      ? f.rows
          .slice(0, o.span > 2 ? 3 : 2)
          .map((g) => {
            const on = Math.round((g.left / 100) * 16)
            return `<div class="vGauge ${g.left < 30 ? 'low' : ''}"><div><span>${E(g.tool)}</span><b>${g.left}%</b><small>${refill(g)}</small></div><div class="cells">${Array.from({ length: 16 }, (_, i) => `<i class="${i < on ? 'on' : ''}"></i>`).join('')}</div></div>`
          })
          .join('')
      : quiet(tr('No allowance reported yet'), '#ffda61', tr('It shows up after the tool’s next run.')),
  hours: (f, o) => {
    if (!f.total) return quiet(tr('No work yet this week'))
    if (f.one) {
      const days = f.rows[0].days
      const most = Math.max(...days, 1)
      const names = lastDays()
      return (
        head(span(f.total), tr('{name} this week', { name: E(f.one) }), 'mid') +
        `<div class="vDays">${days.map((s, i) => `<div><i class="${!s ? 'none' : s === most ? 'top' : ''}" style="height:${s ? Math.max(6, (s / most) * 100) : 4}%"></i><span>${weekday(names[i])}</span></div>`).join('')}</div>`
      )
    }
    const top = f.rows[0].seconds
    return (
      head(
        span(f.total),
        trn(f.rows.length, 'this week, {n} project', 'this week, {n} projects'),
        'mid',
      ) +
      `<div class="vBars">${f.rows
        .slice(0, o.span > 2 ? 5 : 3)
        .map(
          (r, i) =>
            `<div class="${i ? '' : 'top'}"><span>${E(r.name)}</span><span><i style="width:${Math.max(2, (r.seconds / top) * 100)}%"></i></span><em>${span(r.seconds)}</em></div>`,
        )
        .join('')}</div>`
    )
  },
  launch: (f) => {
    if (!f.id) return quiet(tr('No project to show yet'), '#305b4c')
    const done = f.steps.lastIndexOf(true) * 2 + 1
    const open = f.steps.filter((x) => !x).length
    return (
      head(
        open ? trn(open, '{n} step to launch', '{n} steps to launch') : tr('It’s out'),
        E(f.name),
        'mid',
      ) +
      `<div class="vStairs">${Array.from({ length: 10 }, (_, i) => {
        const on = f.steps[Math.floor(i / 2)]
        return `<div>${i === done ? critter('#211e19', 1) : i === 9 ? flag : ''}<i class="${on ? 'on' : ''}" style="height:${(0.7 + i * 0.5).toFixed(1)}em"></i></div>`
      }).join('')}</div>`
    )
  },
  undone: (f, o) =>
    f.rows.length
      ? `<b class="vTitle">${trn(f.rows.length, 'It said done, {n} thing left', 'It said done, {n} things left')}</b>` +
        f.rows
          .slice(0, o.span > 2 ? 5 : 3)
          .map(
            (r) =>
              `<div class="vUndone">${half}<b>${E(r.title)}</b><span>${E(r.left)}</span></div>`,
          )
          .join('')
      : quiet(tr('Everything it called done is done'), '#603cab'),
  agree: (f) =>
    f.n
      ? `<div class="vAgree"><div><b>${tr('You’re right')}</b><span>${f.wrong ? trn(f.wrong, 'wrong again right after, {n} time', 'wrong again right after, {n} times') : tr('and never wrong right after')}</span></div><div><strong>${f.n.toLocaleString()}</strong><span>${trn(f.n, 'time', 'times')}</span></div></div>`
      : quiet(tr('No empty agreement this week')),
  chat: (f, o) =>
    f.rows.length
      ? f.rows
          .slice(0, o.span > 2 ? 5 : 3)
          .map(
            (r, i) =>
              `<div class="vSay ${i % 2 ? 'right' : ''} ${r.tool === 'Codex' ? 'blue' : ''}">${critter(toolBody(r.tool))}<span>${E(r.text)}</span></div>`,
          )
          .join('')
      : quiet(tr('The agents were quiet today'), '#35568b'),
  loop: (f) => {
    const top = f.rows[0]
    if (!top) return quiet(tr('Nothing is going in circles'), '#a93a1e')
    const n = Math.min(top.rounds, 6)
    const from = top.rounds - n
    const tint = ['#f7bfa9', '#f0a187', '#e58063', '#cf5535', '#a93a1e', '#7d2712'].slice(6 - Math.max(5, n))
    return `<div class="vLoop"><b>${tr('Fixing the same place, round {n}', { n: top.rounds })}</b><span>${E(top.file.split('/').pop())} · ${E(f.name)}</span></div><div class="vSquares">${Array.from(
      { length: n },
      (_, i) => `<span style="background:${tint[i]};color:${i < 3 ? '#211e19' : '#fff'}">${from + i + 1}</span>`,
    ).join('')}</div>`
  },
  type: (f) =>
    f.ready
      ? `<div class="vType">${character(f.kind, 104)}<div><span>${tr('My work type')}</span><b>${E(f.name)}</b><p>${E(f.line)}</p></div></div>`
      : quiet(tr('Your type isn’t known yet'), '#211e19', tr('Open it to find out.')),
  tell: (f, o) =>
    f.chosen
      ? `<div class="vTell"><div><b>${f.left ? trn(f.left, '{n} left this week', '{n} left this week') : f.posted ? tr('All done for this week') : tr('Nothing to post this week, and that’s fine')}</b>${f.rows
          .slice(0, o.span > 2 ? 5 : 3)
          .map((r) => `<div><i class="${r.left ? 'on' : ''}"></i><strong>${E(r.name)}</strong><span>${E(r.state)}</span></div>`)
          .join('')}</div>${critter('#211e19', f.left ? 0 : f.posted ? 1 : -1)}</div>`
      : quiet(tr('Which products do you want to tell people about?'), '#211e19', tr('Choose them and three ideas for content arrive every Monday.')),
  post: (f, o) =>
    f.id
      ? `<div class="vPost">${avatar(34)}<div><div><b>${tr('You')}</b><span>${tr('Draft')}</span></div><p>${E(f.text)}</p><small>${E(f.name)} · ${E(f.why)}</small></div>${o.span > 1 ? `<div class="vCover"><span>${E(f.name)}</span><b>${E(f.title)}</b>${coverSteps}${critter('#211e19')}</div>` : ''}</div>`
      : f.on
        ? quiet(tr('Nothing to post today'), '#f3f5f7', tr('New ideas come every Monday.'))
        : quiet(tr('Let AI look for something worth showing'), '#f3f5f7', tr('Open it to set it up.')),
  weekly: (f) =>
    `<div class="vPaper"><div class="tabs"><span>${tr('Work report')}</span><span>${tr('Client mail')}</span><span>${tr('Post')}</span></div>${
      f.rows.length
        ? f.rows
            .map(
              (r) =>
                `<div><b>${r.tag === 'done' ? tr('Done') : r.tag === 'going' ? tr('Doing') : tr('Next')}</b><span>${E(r.name)} · ${E(r.text)}</span></div>`,
            )
            .join('')
        : `<div><span>${tr('Nothing to report this week yet.')}</span></div>`
    }</div>`,
  fails: (f, o) => {
    if (!f.total) return quiet(tr('No test failed this week'), '#305b4c')
    const top = Math.max(...f.days)
    // A cell is one failure until a day has more than seven.
    const unit = Math.max(1, Math.ceil(top / 7))
    const names = Array.from({ length: 7 }, (_, i) => weekday(f.at - (6 - i) * 86400))
    const day = (n: number, i: number) => {
      const cells = Array.from({ length: Math.ceil(n / unit) }, () => '<i></i>').join('')
      const inner = `${cells}<span>${names[i]}</span>`
      const cl = n === top ? 'top' : ''
      return o.pick
        ? `<button type="button" class="${cl}" data-point="${longDay(f.at - (6 - i) * 86400)}" aria-label="${longDay(f.at - (6 - i) * 86400)}, ${times(n)}">${inner}</button>`
        : `<div class="${cl}">${inner}</div>`
    }
    return (
      head(times(f.total), tr('failed test runs this week'), o.big ? 'huge' : 'mid') +
      `<div class="vFails"><div class="days">${f.days.map(day).join('')}</div>${
        o.span > 1 && !f.one && f.rows.length > 1
          ? `<div class="files">${f.rows
              .slice(0, 3)
              .map((r) => `<div><span>${E(r.name)}</span><b>${times(r.n)}</b></div>`)
              .join('')}</div>`
          : ''
      }</div>`
    )
  },
  night: (f) => {
    if (!f.seconds) return quiet(tr('No work yet this week'), '#ffda61')
    const step = f.seconds / 3
    const cells = Array.from(
      { length: 7 },
      (_, d) =>
        `<div>${Array.from({ length: 12 }, (_, h) => {
          const n = f.heat[d * 24 + h * 2] + f.heat[d * 24 + h * 2 + 1]
          return `<i class="n${n ? Math.min(3, Math.ceil(n / 2 / step)) : 0}"></i>`
        }).join('')}</div>`,
    ).join('')
    return `<div class="vNight"><div><span>${tr('Busiest hour')}</span><b>${clockHour(f.hour)}</b><span>${longDay(mondayPlus(f.day))}</span></div><div class="grid">${cells}</div></div>`
  },
  overlap: (f) => {
    const o = f.rows[0]
    if (!o) return quiet(tr('No overlapping work'), '#a93a1e')
    return `<div class="vOverlap"><div>${critter(toolBody(o.tools[0]), 1)}<span>${E(o.file.split('/').pop())}</span>${critter(toolBody(o.tools[1]), 2)}</div><b>${tr('Two agents change the same file')}</b><small>${E(o.tools.join(' · '))}${o.name ? ' · ' + E(o.name) : ''}</small></div>`
  },
  near: (f, o) => {
    if (!f.open || !f.asked)
      return quiet(tr('Who else is coding right now?'), '#35568b', f.open ? tr('Pick where you appear, then look around.') : tr('Say hi and talk with them.'))
    const news = f.hello
      ? f.more
        ? trn(f.more, '{name} and {n} more said hi', '{name} and {n} more said hi', { name: E(f.hello) })
        : tr('{name} said hi', { name: E(subject(f.hello)) })
      : f.wrote
        ? tr('{name} wrote to you', { name: E(subject(f.wrote)) })
        : ''
    if (!f.faces.length) return quiet(tr('Nobody is around yet'), '#35568b')
    return (
      head(String(f.now), trn(f.now, 'person is coding too', 'people are coding too')) +
      `<div class="vFaces">${f.faces
        .slice(0, o.span > 2 ? 7 : 5)
        .map((w, i) => `<i class="nTile">${slime(colour(w.id), 0, { walks: w.now, sleeps: !w.now, late: i * 0.17 })}</i>`)
        .join('')}</div>${news ? `<b class="vNews">${dot('question')}<span>${news}</span></b>` : ''}`
    )
  },
}
// Epoch day 4 was a Monday.
const mondayPlus = (d: number) => (4 + d) * 86400 - S.R.offset * 60
const flag =
  '<svg class="flag" viewBox="0 0 9 12" shape-rendering="crispEdges" aria-hidden="true"><path d="M1 0h1v12H1z" fill="#211e19"/><path d="M2 0h7v2H7v2h2v2H2z" fill="#ec5b38"/></svg>'
const half =
  '<svg class="half" viewBox="0 0 8 8" shape-rendering="crispEdges" aria-hidden="true"><path d="M0 0h8v8H0z" fill="#603cab"/><path d="M1 1h6v6H1z" fill="#f3eefe"/><path d="M1 4h6v3H1z" fill="#a98ce0"/></svg>'
const coverSteps =
  '<svg class="coverSteps" viewBox="0 0 120 40" preserveAspectRatio="none" shape-rendering="crispEdges" aria-hidden="true"><path d="M30 40v-5h12v-5h12v-6h14v-6h14v-7h12v-6h12v-5h14v40z" fill="#8cc7ad"/><path d="M62 40v-5h14v-5h14v-6h14v-6h16v22z" fill="#305b4c"/></svg>'

const team: { [K in TeamKind]: (f: TeamFacts[K], o: Look) => string } = {
  twait: (f) =>
    f.rows.length
      ? head(
          String(f.rows.length),
          trn(f.rows.length, 'is waiting for a person', 'are waiting for a person'),
          'team',
        ) +
        `<div class="vRows">${f.rows
          .slice(0, 3)
          .map(
            (r) =>
              `<div class="vRow crew" style="--who:${wideAs(f.rows)}em">${critter(r.color)}<strong>${E(r.who)}</strong><span>${E(r.title)}</span><em>${waitFor(r.since)}</em></div>`,
          )
          .join('')}</div>`
      : quiet(tr('Nobody is stuck'), '#603cab', f.sub),
  tnow: (f) =>
    f.rows
      .slice(0, 4)
      .map(
        (r) =>
          `<div class="vCrew ${r.live ? 'live' : ''}" style="--who:${wideAs(f.rows)}em">${critter(r.color, r.live ? r.look : -1)}<strong>${E(r.who)}</strong><span>${E(r.what)}</span><em>${E(r.state)}</em></div>`,
      )
      .join(''),
}
export { crewColors }

/** Which facts a kind reads. Team kinds read a team, the others the records. */
export const factsOf = (kind: Kind | TeamKind, scope: string, crew = '') =>
  kind === 'twait' || kind === 'tnow' ? teamFacts[kind](crew) : read[kind](scope)

export function picture(
  kind: Kind | TeamKind,
  facts: unknown,
  o: Look,
  size: { h: number; fs: number },
  cl = '',
): string {
  const body =
    kind === 'twait' || kind === 'tnow'
      ? (team[kind] as (f: unknown, o: Look) => string)(facts, o)
      : (draw[kind] as (f: unknown, o: Look) => string)(facts, o)
  return `<div class="viz v-${kind} ${cl}"${sized(size)}>${body}</div>`
}
export const sized = ({ h, fs }: { h: number; fs: number }) =>
  h || fs ? ` style="${h ? `height:${h}px;` : ''}${fs ? `font-size:${fs}px` : ''}"` : ''
/** What a picture says, for the tool that is asked to redraw it. */
export function described(kind: Kind | TeamKind, scope: string): string {
  const box = document.createElement('div')
  box.innerHTML = picture(kind, factsOf(kind, scope), { span: 1 }, { h: 168, fs: 13 })
  for (const el of box.querySelectorAll('div,p,small,b,span,em')) el.append(' ')
  return (box.textContent || '').replace(/\s+/g, ' ').trim()
}
/** Lines a writing tool made for the group chat. */
export function chatFacts(data: unknown): Facts['chat'] | null {
  const rows = (data as { chat?: { who: string; text: string }[] } | null)?.chat
  return Array.isArray(rows) && rows.length
    ? {
        written: true,
        rows: rows.map((r) => ({
          name: '',
          tool: (r.who === 'codex' ? 'Codex' : 'Claude Code') as Tool,
          text: r.text,
        })),
      }
    : null
}
