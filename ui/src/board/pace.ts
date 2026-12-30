// When a plugin reads the records again: the words for it, and the choice of a
// day and an hour. The app itself decides when one is due, in Rust.
import { lang, tr } from '../i18n'
import type { Fresh, FreshKind } from '../types'
import { E } from '../kit'
import { clock, longDays } from './facts'
import { options } from './shell'

export type Pace = { kind: FreshKind; /** 1 is Monday. */ day: number; time: string }
const FIRST: Record<string, [number, string]> = { night: [5, '21:00'], week: [5, '18:00'] }

export function paceOf(fresh: Fresh): Pace {
  const [kind, ...rest] = fresh.split('@')
  const at = rest.pop()
  const time = at?.length === 4 ? `${at.slice(0, 2)}:${at.slice(2)}` : ''
  const day = Number(time ? rest.pop() : at)
  const [d, t] = FIRST[kind] ?? [5, '21:00']
  return { kind: kind as FreshKind, day: day || d, time: time || t }
}
const freshOf = ({ kind, day, time }: Pace): Fresh => {
  const [d, t] = FIRST[kind] ?? []
  const at = time.replace(':', '')
  if (!t || (time === t && (kind !== 'week' || day === d))) return kind
  return (kind === 'week' ? `week@${day}@${at}` : `night@${at}`) as Fresh
}
/** The name of a rhythm, as one of the choices. */
const kindWord = (kind: FreshKind) =>
  ({
    now: tr('The moment it changes'),
    turn: tr('Each time work ends'),
    open: tr('When I open the board'),
    night: tr('Every day'),
    week: tr('Every week'),
    month: tr('Every month'),
  })[kind]
/** The rhythm in full, with its day and hour. */
export function freshWord(fresh: Fresh): string {
  const p = paceOf(fresh)
  return p.kind === 'night'
    ? tr('Every day, {time}', { time: clock(p.time) })
    : p.kind === 'week'
      ? tr('Every {day}, {time}', { day: longDays()[p.day % 7], time: clock(p.time) })
      : kindWord(p.kind)
}
export const freshHow = (fresh: Fresh) =>
  ({
    now: tr('It reads again the moment the value changes.'),
    turn: tr('It reads again each time an agent finishes something.'),
    open: tr('It reads again only when you look at the board, and rests when you do not.'),
    night: tr('It reads again once a day. If this computer is off then, it reads as soon as it is on.'),
    week: tr('It reads again once a week. If this computer is off then, it reads as soon as it is on.'),
    month: tr('It reads again once a month.'),
  })[paceOf(fresh).kind]

const pick = (label: string, cmd: string, part: 'day' | 'time', fresh: Fresh, rows: [string, string][], on: string) =>
  `<select aria-label="${label}" data-pace="${cmd}" data-part="${part}" data-now="${fresh}">${rows.map(([v, t]) => `<option value="${v}"${v === on ? ' selected' : ''}>${E(t)}</option>`).join('')}</select>`
/** The choice of a rhythm. Each press or pick runs `cmd` with the new one. */
export function pacePicker(cmd: string, kinds: FreshKind[], fresh: Fresh): string {
  const p = paceOf(fresh)
  const label = tr('When to read again')
  const rows = kinds.map((k): [string, string, boolean] => [kindWord(k), `${cmd}:${k === p.kind ? fresh : k}`, k === p.kind])
  const times = Array.from({ length: 48 }, (_, i) => `${String(i >> 1).padStart(2, '0')}:${i % 2 ? '30' : '00'}`)
  if (!times.includes(p.time)) times.push(p.time)
  const time = pick(tr('Time'), cmd, 'time', fresh, times.sort().map((t) => [t, clock(t)]), p.time)
  const days = [1, 2, 3, 4, 5, 6, 7].map((d): [string, string] => [String(d), longDays()[d % 7]])
  const day = pick(tr('Day'), cmd, 'day', fresh, days, String(p.day))
  const when = p.kind === 'night' ? time : p.kind === 'week' ? day + time : ''
  return `${options(label, rows)}${when ? `<div class="paceAt" lang="${lang()}">${when}</div>` : ''}`
}
/** The command a changed day or hour stands for. */
export function picked(t: HTMLSelectElement): string {
  const p = paceOf(t.dataset.now as Fresh)
  const next = t.dataset.part === 'day' ? { ...p, day: Number(t.value) } : { ...p, time: t.value }
  return `${t.dataset.pace}:${freshOf(next)}`
}
