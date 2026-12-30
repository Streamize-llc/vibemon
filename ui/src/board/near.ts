// People who are coding now. On the left who is there, in the middle the talk
// with one of them, on the right that person. Before the first word both say
// hello, so a person met for the first time takes the whole page.
import { I } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S, dayOf, hhmm, monthDay, type View } from '../kit'
import { signedIn } from '../social'
import type { Near, Said, Talk, Who } from '../types'
import { icon } from './art'
import { mark, toolName } from './ai'
import {
  above,
  ago,
  colour,
  everyone,
  myMinutes,
  mySky,
  myPlace,
  nameOf,
  near,
  placeTime,
  ready,
  said,
  sceneAt,
  sceneOf,
  seconds,
  slime,
  slimeOf,
  strangers,
  subject,
  theirMinutes,
  theirSky,
  together,
  working,
  type Scene,
} from './people'
import { cityName, countryName, placeName } from './places'
import { boardShell, gold, pale, pressed } from './shell'
import { U } from './state'

/** Whose talk is on the page: the one chosen, or else whoever waits first. */
export function shownId(): string {
  const all = everyone()
  if (U.near.who && (all.some((w) => w.id === U.near.who) || U.near.talk?.who.id === U.near.who)) return U.near.who
  return (near().greetings[0] ?? near().talks[0] ?? strangers()[0])?.id ?? ''
}

// ---- who is there --------------------------------------------------------------

const tile = (w: Who) => `<span class="nTile">${slimeOf(w, 1.3)}</span>`
function row(w: Who, on: boolean, words: string, tail: string, o: { fresh?: boolean; act?: string } = {}) {
  const place = placeName(w)
  return `<div class="nRow ${on ? 'on' : ''}" data-key="${w.id}">${B(
    `${tile(w)}<span class="nWho"><span><span class="nName"><b class="oneLine">${E(nameOf(w))}</b>${place ? `<span class="where">${E(place)}</span>` : ''}</span><small>${tail}</small></span><span class="nLast ${o.fresh ? 'fresh' : ''}"><span class="oneLine">${words}</span>${o.fresh ? `<i class="nNew"></i><span class="srOnly">${tr('Not read yet')}</span>` : ''}</span></span>`,
    'nOpen:' + w.id,
    'nPick',
  ).replace('<button', on ? '<button aria-current="true"' : '<button')}${o.act ?? ''}</div>`
}
const part = (name: string, rows: string) => (rows ? `<h2>${name}</h2>${rows}` : '')
export const count = (n: Near) => [...n.greetings, ...n.talks, ...n.people].filter((w) => w.now).length

function visible(n: Near) {
  const on = n.me.on
  const place = n.me.shown === 'city' ? cityName(n.me.zone) : countryName(n.me.country)
  return `<div class="nMe">${B(`<span>${tr('Show me too')}</span><i class="flip"></i>`, on ? 'nHideMe' : 'nPlace').replace(
    '<button',
    `<button role="switch" aria-checked="${on}"`,
  )}${on && place ? B(`${E(place)}<span class="srOnly"> ${tr('Change where I appear')}</span>`, 'nPlace', 'under') : ''}</div>`
}
function list(n: Near, id: string) {
  const here = count(n)
  const waves = n.greetings
    .map((w) => row(w, w.id === id, w.id === id ? tr('First time you meet') : tr('Waved at you'), ago(w.at), { fresh: w.id !== id }))
    .join('')
  const talks = n.talks
    .map((w) => row(w, w.id === id, E(said(w)) || tr('You said hello to each other'), ago(w.at), { fresh: w.unread > 0 && w.id !== id }))
    .join('')
  const rest = strangers()
    .map((w) =>
      row(w, w.id === id, working(w), '', {
        act: w.greeted
          ? `<span class="nDone">${tr('Greeted')}</span>`
          : B(`${tr('Wave')}<span class="srOnly"> ${E(nameOf(w))}</span>`, 'nHi:' + w.id, 'nHi', '', U.near.greeting === w.id),
      }),
    )
    .join('')
  return `<div class="nList"><div class="nHead"><h1>${here ? trn(here, '{n} person is coding too', '{n} people are coding too') : tr('It’s quiet right now')}</h1>${visible(n)}</div>
 ${n.state === 'offline' ? `<p class="nOff">${tr('Can’t reach the server. This is what was here before.')} ${B(tr('Load again'), 'nLoad', 'under')}</p>` : ''}
 <div class="nPeople">${part(tr('New hellos'), waves)}${part(tr('Talks'), talks)}${part(tr('Not greeted yet'), rest)}${
   n.hidden.length ? B(trn(n.hidden.length, '{n} person hidden', '{n} people hidden'), 'nHidden', 'under nHiddenOnes') : ''
 }</div></div>`
}

// ---- the talk ------------------------------------------------------------------

const dayWord = (at: number) => {
  const gap = dayOf(seconds()) - dayOf(at)
  return gap <= 0 ? tr('Today') : gap === 1 ? tr('Yesterday') : monthDay(at)
}
const bubble = (text: string, mine: boolean, o: { going?: boolean; when?: string; key: string }) =>
  `<p class="nSay ${mine ? 'mine' : ''} ${o.going ? 'going' : ''}" data-key="${o.key}" ${o.when ? `title="${o.when}"` : ''}>${mine ? `<span class="srOnly">${tr('Me')}: </span>` : ''}${E(text)}</p>`
function words(t: Talk) {
  const rows: string[] = []
  let day = 0
  for (const x of U.near.items) {
    const d = dayOf(x.at)
    if (d !== day) rows.push(`<p class="nDay" data-key="d${d}">${dayWord(x.at)}</p>`)
    day = d
    rows.push(bubble(said(x), x.mine, { when: hhmm(x.at), key: x.id }))
  }
  for (const x of U.near.out.filter((o) => o.to === t.who.id)) rows.push(bubble(x.text, true, { going: true, key: 'out' + x.key }))
  const first = t.more
    ? B(U.near.older ? tr('Reading') : tr('See earlier words'), 'nOlder', 'under', '', U.near.older)
    : t.met
      ? `<p>${tr('You said hello to each other on {day}', { day: monthDay(t.met) })}</p>`
      : ''
  return `<div class="nSaid" tabindex="0" role="log" aria-label="${tr('Talk with {name}', { name: E(nameOf(t.who)) })}"><div><div class="nFirst">${first}</div>${rows.join('')}</div></div>`
}
/** Where words are typed, or what has to happen before that. */
function foot(t: Talk) {
  const w = t.who
  const name = E(nameOf(w))
  const text = U.near.words[w.id] ?? ''
  if (t.state === 'talk')
    return `<div class="nType" data-key="say-${w.id}"><div class="nGrow" data-value="${E(text)}"><textarea data-near="${w.id}" rows="1" maxlength="1000" aria-label="${tr('Message to {name}', { name })}" placeholder="${tr('Message to {name}', { name })}">${E(text)}</textarea></div>${B(icon('up', 18, 2.2), 'nSend', 'nGo', tr('Send'), !text.trim())}</div>`
  const [line, act] =
    t.state === 'greeting'
      ? [tr('{name} waved again', { name: E(subject(nameOf(w))) }), gold(tr('Say hi back'), 'nHi:' + w.id, !!U.near.greeting)]
      : t.state === 'greeted'
        ? [tr('You waved. You can go on once they wave back.'), '']
        : [tr('You can go on once you both wave again.'), gold(tr('Say hi'), 'nHi:' + w.id, !!U.near.greeting)]
  return `<div class="nAgain" data-key="again"><p>${line}</p>${act}</div>`
}
const menu = (w: Who) =>
  `<div class="nMenu">${B(I('dots'), 'nMenu', 'tool', tr('More choices'))
    .replace('<button', `<button aria-expanded="${U.near.menu}"`)}${
    U.near.menu
      ? `<div role="group" aria-label="${tr('More choices')}">${B(tr('Leave this talk'), 'nLeave:' + w.id)}${B(tr('Hide them'), 'nHide:' + w.id)}${B(tr('Report them'), 'nReport:' + w.id)}</div>`
      : ''
  }</div>`
function talk(t: Talk) {
  const w = t.who
  return `<section class="nTalk" data-key="talk-${w.id}"><header><div><b class="oneLine">${E(nameOf(w))}</b><small class="oneLine">${working(w) || E(placeName(w))}</small></div>${B(I('person'), 'nSide', 'tool nAside', tr('About {name}', { name: nameOf(w) }))
    .replace('<button', `<button aria-expanded="${U.near.side}"`)}${menu(w)}</header>${words(t)}<footer>${foot(t)}</footer></section>`
}

// ---- the person ------------------------------------------------------------------

const fact = (k: string, v: string) => (v ? `<div class="nFact"><span>${k}</span><b>${v}</b></div>` : '')
const tool = (w: Who) => (/codex/i.test(w.tool) ? 'codex' : /claude/i.test(w.tool) ? 'claude' : '')
/** The tool as people write its name. */
const toolWord = (w: Who) => {
  const known = tool(w)
  if (known) return `<i class="nTool">${mark(known, 14)}</i>${toolName(known)}`
  return /cursor/i.test(w.tool) ? 'Cursor' : /gemini/i.test(w.tool) ? 'Gemini CLI' : ''
}
const star = [
  [10, 14, 4],
  [25, 27, 3],
  [42, 12, 3],
  [48, 24, 4],
  [72, 9, 3],
  [13, 48, 3],
  [89, 43, 3],
]
const stars = `<svg class="nStars" shape-rendering="crispEdges" aria-hidden="true">${star.map(([x, y, w]) => `<rect x="${x}%" y="${y}%" width="${w}" height="${w}"/>`).join('')}</svg>`
const ground = (s: Scene, words: string, body: string, side: string, big: number) =>
  `<div class="nHalf ${side}" style="background:${s.bg};color:${s.text}">${big > 6 && !s.light ? stars : ''}${above(s, big)}<div class="nStand">${body}</div><span style="background:${s.soil}"><span class="oneLine">${words}</span></span></div>`
/** A long name leaves no room for the time of day under a small sky. */
const short = (w: Who) => ([...nameOf(w)].length > 7 ? '' : E(nameOf(w)))
/** Two people, each under their own sky. */
const skies = (w: Who) => {
  const theirs = sceneOf(w)
  const mine = sceneAt(myMinutes())
  return `<div class="nSkies" aria-hidden="true">${ground(theirs, theirSky(short(w), theirs.sky), slimeOf(w, 3, theirs.light), 'theirs', 6)}${ground(mine, mySky(mine.sky), slime(colour('', mine.light), 3, { walks: true, late: 0.3 }), 'ours', 6)}</div>`
}
const pad = (n: number) => String(n).padStart(2, '0')
/** The last three weeks, today last. */
function calendar(days: string[]) {
  const on = new Set(days)
  const cells = Array.from({ length: 21 }, (_, i) => {
    const d = new Date((seconds() + S.R.offset * 60 - (20 - i) * 86400) * 1000)
    return on.has(`${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}`)
  })
  return `<div class="nDays" aria-hidden="true">${cells.map((x) => `<i class="${x ? 'on' : ''}"></i>`).join('')}</div>`
}
const quiet = (w: Who) =>
  `<div class="nQuiet">${pale(tr('Hide them'), 'nHide:' + w.id)}${pale(tr('Report them'), 'nReport:' + w.id)}</div>`
function about(t: Talk) {
  const w = t.who
  const days = w.seen
    ? `<h2>${t.together ? trn(t.together, 'Coded together {n} day', 'Coded together {n} days') : tr('No shared days yet')}</h2><p>${tr('Days you both coded, the last three weeks')}</p>${calendar(t.days)}`
    : `<h2>${E(nameOf(w))}</h2><p>${tr('They don’t show when they code right now.')}</p>`
  return `<aside class="nAbout ${U.near.side ? 'open' : ''}" aria-label="${tr('About {name}', { name: E(nameOf(w)) })}">${skies(w)}<div class="nInfo">${days}<div class="nFacts">${fact(tr('Codes with'), toolWord(w))}${fact(theirMinutes(w) < 0 ? tr('Place') : tr('There'), placeTime(w))}${fact(tr('First hello'), t.met ? monthDay(t.met) : '')}</div>${quiet(w)}</div></aside>`
}

// ---- someone new -------------------------------------------------------------------

/** Whether the page shows a first hello instead of a talk. */
export const isNew = (t: Talk) => !t.met && !t.items.length
function first(t: Talk) {
  const w = t.who
  const waved = t.state === 'greeting'
  const sent = t.state === 'greeted'
  const theirs = sceneOf(w)
  const mine = sceneAt(myMinutes())
  const both = together(w)
  const lines = waved ? ['late_too', 'same_boat', 'go_go'] : []
  const busy = !!U.near.greeting
  const words = waved
    ? [tr('{name} said hi', { name: E(subject(nameOf(w))) }), tr('Say hi back and you can start talking.')]
    : sent
      ? [tr('You said hi to {name}', { name: E(nameOf(w)) }), tr('You can talk once they say hi back.')]
      : [w.now ? tr('{name} is coding too', { name: E(nameOf(w)) }) : E(nameOf(w)), tr('Once you both say hi, you can talk.')]
  const act = sent
    ? pale(tr('Waiting for their hello'), 'nHi:' + w.id, true)
    : gold(waved ? tr('Say hi back') : tr('Say hi'), 'nHi:' + w.id, busy)
  const known = !near().me.on && !sent ? `<small>${tr('Whoever you greet sees your name and country.')}</small>` : ''
  return `<section class="nMeet" data-key="meet-${w.id}"><div class="nScene ${both ? 'one' : ''}">${ground(theirs, both || theirSky(E(nameOf(w)), theirs.sky), slimeOf(w, 0, theirs.light, waved), 'theirs', 9)}${ground(mine, both ? '' : mySky(mine.sky), slime(colour('', mine.light), 0, { walks: !sent, waves: sent, late: 0.3 }), 'ours', 9)}</div>
 <div class="nHello"><div><h2>${words[0]}</h2><p>${words[1]}</p>${fact(tr('Codes with'), toolWord(w))}${fact(theirMinutes(w) < 0 ? tr('Place') : tr('There'), placeTime(w))}${fact(tr('Last worked'), working(w))}</div>
 <div>${lines.length ? `<div class="nLines" role="group" aria-label="${tr('Answer with')}">${lines.map((x) => B(ready(x), `nHi:${w.id}:${x}`, 'pale', '', busy)).join('')}</div>` : ''}${act}${known}${quiet(w)}</div></div></section>`
}

// ---- where I appear ------------------------------------------------------------------

export const choices = (): ['city' | 'country' | 'off', string, string][] => {
  const at = myPlace()
  const rows: ['city' | 'country' | 'off', string, string][] = []
  if (at.zone) {
    const city = E(cityName(at.zone))
    rows.push(['city', city, tr('People see your city and your time.')])
  }
  if (countryName(at.country)) rows.push(['country', E(countryName(at.country)), tr('Your city stays with you.')])
  rows.push(['off', tr('Don’t show me'), tr('You can still look. Whoever you greet sees your name and country.')])
  return rows
}
export const picked = () => {
  const all = choices().map(([k]) => k)
  const now = U.near.shown || (near().me.on ? near().me.shown : '')
  return now && all.includes(now) ? now : all[0]
}
export const picker = () =>
  `<div class="nPlaces" role="group" aria-label="${tr('Where do you want to appear?')}">${choices()
    .map(([k, name, sub]) => pressed(B(`<i></i><span><b>${name}</b><small>${sub}</small></span>`, 'nShown:' + k), picked() === k))
    .join('')}</div>`
function start(n: Near) {
  const mine = sceneAt(myMinutes())
  const at = myPlace()
  const kind = picked()
  // The time stands there only when the place chosen gives it away.
  const place = kind === 'off' ? '' : placeTime({ zone: kind === 'city' ? at.zone : '', country: at.country })
  const name = n.me.name.trim() || tr('Me')
  return `<section class="nStart"><div class="nCard" style="background:${mine.bg};color:${mine.text}"><p>${kind === 'off' ? tr('Others don’t see you') : tr('This is how others see you')}</p>${above(mine, 9)}<div class="nMine" style="background:${mine.soil}"><div class="${kind === 'off' ? 'gone' : ''}">${slime(colour('', mine.light), 0, { walks: kind !== 'off' })}</div><b class="oneLine">${kind === 'off' ? '&nbsp;' : E(name)}</b><small>${place || '&nbsp;'}</small></div></div>
 <div class="nAsk"><h1>${tr('Where do you want to appear?')}</h1><p>${tr('Only the place you pick is shown. Your location is never asked for.')}</p>${picker()}<div><p>${tr('People also see your tool and when it last worked. Project names, conversations and code are never shown.')}</p>${gold(tr('Start'), 'nStart')}</div></div></section>`
}

// ---- the page --------------------------------------------------------------------------

const plain = (title: string, sub: string, act = '') =>
  `<section class="nEmpty">${slime('#b3aa96', 5, { sleeps: true })}<h1>${title}</h1><p>${sub}</p>${act}</section>`
/** What the page knows of someone before their talk was read. */
function asked(id: string): Talk | null {
  if (U.near.talk?.who.id === id) return U.near.talk
  const n = near()
  const wave = n.greetings.find((w) => w.id === id)
  const old = n.talks.find((w) => w.id === id)
  const other = n.people.find((w) => w.id === id)
  const who = old ?? wave ?? other
  if (!who) return null
  const base = { who, met: 0, items: [], more: false, days: [], together: 0 }
  return wave && !old
    ? { ...base, state: 'greeting' }
    : old
      ? { ...base, met: old.at, state: old.open ? 'talk' : 'left' }
      : { ...base, state: other?.greeted ? 'greeted' : 'new' }
}
/** A talk that is still being read: its head, and an empty room. */
const loading = (t: Talk) =>
  `<section class="nTalk" data-key="talk-${t.who.id}"><header><div><b class="oneLine">${E(nameOf(t.who))}</b><small>${working(t.who) || E(placeName(t.who))}</small></div></header><div class="nSaid"><div><div class="nFirst"><p>${tr('Reading')}</p></div></div></div></section>`
function main(id: string) {
  const t = asked(id)
  if (!t)
    return plain(tr('Nobody is around yet'), tr('Whoever codes with an agent and wants to be seen shows up here.'))
  const read = U.near.talk?.who.id === id
  if (!read && t.met) return loading(t)
  return isNew(t) ? first(t) : talk(t) + about(t)
}
export function nearPage(v: View) {
  const n = near()
  const wrap = (body: string) => boardShell(v, body, { flush: true })
  if (!signedIn())
    return wrap(plain(tr('Meet people who are coding now'), tr('Sign in to Vibemon to say hi and talk.'), gold(tr('Sign in to Vibemon'), 'pref:account')))
  if (n.state === 'none') return wrap(plain(tr('Not open yet'), tr('Meeting other people isn’t open yet. It will show up here once it is.')))
  if (n.state === 'offline' && !n.me.name && !everyone().length)
    return wrap(plain(tr('Can’t reach the server'), tr('Check your internet connection.'), pale(tr('Load again'), 'nLoad')))
  if (!n.state) return wrap(`<section class="nEmpty"><p>${tr('Looking for people')}</p></section>`)
  if (!n.me.shown) return wrap(start(n))
  const id = shownId()
  return wrap(`<section class="near">${list(n, id)}${main(id)}</section>`)
}
/** The newest words of a talk joined with the ones read before. */
export function join(old: Said[], more: Said[]): Said[] {
  const all = new Map(old.map((x) => [x.id, x]))
  for (const x of more) all.set(x.id, x)
  return [...all.values()].sort((a, b) => a.at - b.at)
}
