// The people who code now, as the Vibemon service reports them, and how they
// are drawn: a slime in a colour of their own under the sky they work under.
import { lang, tr } from '../i18n'
import { E, S, dayOf, hhmm, monthDay, weekday } from '../kit'
import type { Near, Who } from '../types'
import { hash } from './team'
import { cityName, countryName, countryOf, minutesAt, myZone, placeName, skyAt, type Place, type Sky } from './places'

const nobody: Near = {
  state: '',
  me: { shown: '', on: false, name: '', country: '', zone: '' },
  greetings: [],
  talks: [],
  people: [],
  hidden: [],
}
export const near = (): Near => S.social.near ?? nobody
export const seconds = () => Math.max(S.R.now, Math.floor(Date.now() / 1000))
/** Hellos to answer and talks with something new in them. */
export const newOnes = () => near().greetings.length + near().talks.filter((t) => t.unread > 0).length
export const everyone = (): Who[] => [...near().greetings, ...near().talks, ...near().people]
/** Whom I could greet, the ones closest to me first. */
export const strangers = () => {
  const zone = myZone()
  const country = countryOf(zone) || near().me.country
  const close = (w: Who) => (w.zone && w.zone === zone ? 0 : w.country && w.country === country ? 1 : 2)
  return [...near().people].sort((a, b) => close(a) - close(b) || +b.now - +a.now || b.seen - a.seen)
}
/** The place I would show: my time zone's city, or the country alone. */
export const myPlace = () => {
  const zone = myZone()
  return { zone, country: countryOf(zone) || near().me.country }
}

// ---- words -------------------------------------------------------------------

export const nameOf = (w: Pick<Who, 'name'>) => w.name.trim() || tr('Someone')
/** A name as the one who does something. Korean marks that with a particle
 * that depends on the last sound. */
export function subject(name: string): string {
  if (lang() !== 'ko') return name
  const last = Array.from(name.trim()).at(-1) ?? ''
  const code = last.codePointAt(0) ?? 0
  const closed =
    code >= 0xac00 && code <= 0xd7a3
      ? (code - 0xac00) % 28 > 0
      : /\d$/.test(name)
        ? /[013678]$/.test(name)
        : /([lmn]e?|ng|[aeiou](ck|[kpb]))$/i.test(name.trim())
  return name + (closed ? '이' : '가') // i18n-ok
}
/** Sentences everyone can send with one press, in the reader's language. */
export const ready = (line: string): string =>
  ({
    hello: tr('Hello!'),
    respect: tr('Impressive work'),
    same_boat: tr('Same boat here'),
    late_too: tr('I’m up late too'),
    go_go: tr('Let’s see it through'),
  })[line] ?? tr('Hello!')
export const said = (x: { text: string; line: string }) => (x.line ? ready(x.line) : x.text)
/** How long ago, short enough for the end of a row. */
export function ago(at: number): string {
  if (!at) return ''
  const now = seconds()
  const gone = now - at
  if (gone < 60) return tr('just now')
  if (gone < 3600) return tr('{m} min ago', { m: Math.floor(gone / 60) })
  const days = dayOf(now) - dayOf(at)
  return days <= 0 ? hhmm(at) : days === 1 ? tr('Yesterday') : days < 7 ? longWeekday(at) : monthDay(at)
}
const longWeekday = (at: number) => (lang() === 'ko' ? weekday(at) + '요일' : weekday(at)) // i18n-ok
/** When their agent last worked. Empty for someone who does not appear. */
export const working = (w: Who) =>
  w.now ? tr('Coding now') : w.seen ? tr('Coded {when}', { when: ago(w.seen) }) : ''
/** Minutes since midnight where they are, or -1. */
export const theirMinutes = (w: Place) => minutesAt(w, seconds() * 1000)
const clock = (minutes: number) => hhmm(minutes * 60 - S.R.offset * 60)
/** The place and the time there, as far as they are known. */
export const placeTime = (w: Place) => {
  const at = theirMinutes(w)
  return [E(placeName(w)), at < 0 ? '' : clock(at)].filter(Boolean).join(' ')
}

// ---- skies -------------------------------------------------------------------

const INK = '#211e19'
const PAPER = '#fffdf8'
export type Scene = { sky: Sky | ''; bg: string; soil: string; text: string; light: boolean }
const night = { bg: '#272c47', soil: '#1b1e30', text: PAPER, light: false }
const scenes: Record<Sky, Omit<Scene, 'sky'>> = {
  dawn: night,
  morning: { bg: '#fff0b3', soil: '#f3cf62', text: INK, light: true },
  day: { bg: '#ffd84f', soil: '#e9a900', text: INK, light: true },
  evening: { bg: '#ff9d74', soil: '#ec6f42', text: '#2b1006', light: true },
  night,
}
/** The sky over someone. A plain ground when their time is not known. */
export const sceneAt = (minutes: number): Scene =>
  minutes < 0
    ? { sky: '', bg: '#ece5d3', soil: '#d8cfb8', text: INK, light: true }
    : { sky: skyAt(minutes), ...scenes[skyAt(minutes)] }
export const myMinutes = () => Math.floor((((seconds() + S.R.offset * 60) % 86400) + 86400) / 60) % 1440
export const sceneOf = (w: Who) => sceneAt(theirMinutes(w))
export const theirSky = (name: string, sky: Sky | ''): string => {
  if (!name)
    return {
      '': tr('Over there'),
      dawn: tr('Early morning there'),
      morning: tr('Morning there'),
      day: tr('Afternoon there'),
      evening: tr('Evening there'),
      night: tr('Night there'),
    }[sky]
  return {
    '': name,
    dawn: tr('{name}’s early morning', { name }),
    morning: tr('{name}’s morning', { name }),
    day: tr('{name}’s afternoon', { name }),
    evening: tr('{name}’s evening', { name }),
    night: tr('{name}’s night', { name }),
  }[sky]
}
export const mySky = (sky: Sky | ''): string =>
  ({
    '': tr('Me'),
    dawn: tr('My early morning'),
    morning: tr('My morning'),
    day: tr('My afternoon'),
    evening: tr('My evening'),
    night: tr('My night'),
  })[sky]
const sameSky = (place: string, sky: Sky): string =>
  ({
    dawn: tr('It’s early morning in {place} for both of you', { place }),
    morning: tr('It’s morning in {place} for both of you', { place }),
    day: tr('It’s afternoon in {place} for both of you', { place }),
    evening: tr('It’s evening in {place} for both of you', { place }),
    night: tr('It’s night in {place} for both of you', { place }),
  })[sky]
/** What stands under one sky for two, when they are in the same place. */
export function together(w: Who): string {
  const mine = myPlace()
  const at = theirMinutes(w)
  const place = w.zone ? (w.zone === mine.zone ? cityName(w.zone) : '') : w.country === mine.country ? countryName(w.country) : ''
  return place && at >= 0 && skyAt(at) === skyAt(myMinutes()) ? sameSky(E(place), skyAt(at)) : ''
}

/** A round thing in the sky, made of square cells. `bite` makes it a moon. */
function disc(cells: number, u: number, fill: string, bite = 0) {
  const r = cells / 2
  let d = ''
  for (let y = 0; y < cells; y++)
    for (let x = 0; x < cells; x++) {
      const on = (x + 0.5 - r) ** 2 + (y + 0.5 - r) ** 2 <= r * r
      const off = bite && (x + 0.5 - r - bite) ** 2 + (y + 0.5 - r + bite * 0.6) ** 2 <= (r * 0.92) ** 2
      if (on && !off) d += `M${x} ${y}h1v1h-1z`
    }
  return `<svg class="nDisc" viewBox="0 0 ${cells} ${cells}" shape-rendering="crispEdges" aria-hidden="true" style="width:${cells * u}px;height:${cells * u}px"><path fill="${fill}" d="${d}"/></svg>`
}
export const above = (s: Scene, u: number) =>
  !s.sky
    ? ''
    : ['dawn', 'night'].includes(s.sky)
      ? disc(8, u, '#ffe9a3', 2.4)
      : disc(9, u, s.sky === 'morning' ? '#ffb62e' : s.sky === 'day' ? '#fff6d0' : '#ffcf9f')

// ---- slimes ------------------------------------------------------------------

/** Each colour on dark ground, and its darker self for a light sky. */
const bodies = [
  ['#f5a3c4', '#a83a6c'],
  ['#6fcba2', '#1f5f48'],
  ['#ff9468', '#8f2f12'],
  ['#efe6d2', '#6b6150'],
  ['#b79bf5', '#5a3fa3'],
  ['#7ea6f2', '#3f68b5'],
  ['#d98f5c', '#7a4a1e'],
]
export const colour = (id: string, light = false) =>
  id ? bodies[hash(id) % bodies.length][+light] : light ? INK : '#ffda61'
// The bug of the logo, with its legs apart from it so that they can walk.
const trunk = 'M5 0h2v1h2v3h5V2h2V0h3v3h-2v2h2v2h2v2h2v7h-2v2H2v-2H0V9h2V7h2V5h3V3H5z'
const hand = 'M22 9h1V4h-2V2h2V0h4v5h-1v4h-1v2h-1v1h-2z'
/** One slime, `u` pixels to a cell, or as large as its place when that is 0. It walks while its person codes, waves
 * for a hello, and sleeps when they are gone. */
export function slime(body: string, u: number, o: { walks?: boolean; waves?: boolean; sleeps?: boolean; late?: number } = {}) {
  const eyes = o.sleeps
    ? '<path fill="#fffef5" d="M6 11h5v1H6zM13 11h5v1h-5z"/>'
    : `<path fill="#fffef5" d="M6 8h5v5H6zM13 8h5v5h-5z"/><path fill="${INK}" d="M8 9.5h2v2H8zM15 9.5h2v2h-2z"/>`
  return `<svg class="nSlime ${o.walks ? 'walks' : ''}" viewBox="0 0 23 20" shape-rendering="crispEdges" aria-hidden="true" style="${u ? `width:${23 * u}px;height:${20 * u}px;` : ''}${o.walks ? `--late:-${(o.late ?? 0).toFixed(2)}s` : ''}"><g><path fill="${body}" d="${trunk}"/>${eyes}</g><path class="a" fill="${body}" d="M4 18h4v2H4z"/><path class="b" fill="${body}" d="M15 18h4v2h-4z"/>${o.waves ? `<path class="hand" fill="${body}" d="${hand}"/>` : ''}</svg>`
}
export const slimeOf = (w: Who, u: number, light = false, waves = false) =>
  slime(colour(w.id, light), u, { walks: w.now && !waves, waves, sleeps: !w.now && !waves && w.seen > 0 && seconds() - w.seen > 3 * 3600, late: (hash(w.id) % 90) / 100 })
