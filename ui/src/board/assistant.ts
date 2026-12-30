// The connection to Claude: what the person can ask there, who is connected,
// which projects it may know about and what it was told.
import { I } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S, dayOf, hhmm, stamp, type View } from '../kit'
import { signedIn } from '../social'
import type { Assistant, Project } from '../types'
import { projects } from '../views'
import { critter } from './art'
import { boardShell, gold, pale, pressed, small, switchRow, tint, top } from './shell'
import { U, products } from './state'

const nothing: Assistant = { state: '', links: [], projects: [], week: 0, told: [], waiting: false }
export const assistant = (): Assistant => S.social.assistant ?? nothing
export const assistantOn = () => signedIn() && assistant().links.length > 0

/** What a person can ask, in the words they would use. */
export const questions = () => [
  tr('Is anything waiting for me?'),
  tr('Is there a post for this week?'),
  tr('How far did I get today?'),
]

// ---- before anything is connected --------------------------------------------

const from = () => `<div class="from">${critter()}${tr('Read from Vibemon')}</div>`
/** Invented answers. The phone says so. */
const answers = () => [
  `<b>${tr('One framekit session has been waiting for 3 minutes.')}</b> ${tr('It needs your OK for “Measure 3 more videos”.')}`,
  `${tr('A framekit post is ready.')}<div class="post">${tr('The worst part of making short videos is watching the progress bar.')}</div>`,
  `<b>${tr('Two things are done in framekit today.')}</b> ${tr('Next is “Measure 3 more videos”.')}`,
]
function phone() {
  const says = answers()
  const turn = (i: number) =>
    `<div class="say">${questions()[i]}</div><div class="re">${from()}${says[i]}</div>`
  const next = (U.ask + 1) % says.length
  return `<div class="mxPhone"><div><div class="top"><b>${tr('Ask in the Claude app')}</b>${tint(tr('Example'), 'still')}</div>${turn(U.ask)}${turn(next)}<div class="type" aria-hidden="true">${tr('Ask anything')}</div></div></div>`
}
/** The one thing to do next, whatever is in the way. */
function start(a: Assistant) {
  const row = (act: string, line: string) => `<div class="mxGo">${act}<small>${line}</small></div>`
  if (!signedIn())
    return row(
      gold(tr('Sign in to Vibemon'), 'pref:account'),
      tr('Claude reads what is in your Vibemon account.'),
    )
  if (a.waiting)
    return `<div class="noticeBox"><div><b>${tr('Finish in the browser')}</b><small>${tr('Add Vibemon in Claude, then sign in with your Vibemon account. This page changes by itself when you are done.')}</small></div><div class="pair">${small(tr('Open it again'), 'aLink')}${small(tr('Stop waiting'), 'aStop')}</div></div>`
  if (a.state === 'none')
    return row(gold(tr('Connect to Claude'), 'aLink', true), tr("Connecting Claude isn't open yet."))
  if (a.state === 'offline')
    return row(pale(tr('Ask the server again'), 'aLoad'), tr("Couldn't reach the server, so nothing here is up to date."))
  if (!a.state) return row(gold(tr('Connect to Claude'), 'aLink', true), tr('Checking the connection'))
  return row(
    gold(tr('Connect to Claude'), 'aLink'),
    `${tr('You sign in with your Vibemon account in Claude.')}<br>${tr('Personal ChatGPT accounts can’t be connected yet.')}`,
  )
}
const tools = () =>
  B(tr('Connect a coding tool on this computer'), 'pref:extensions', 'under')

function before(a: Assistant) {
  const lines = [
    tr('Tells you which sessions need your OK or an answer'),
    tr('Reads you the post that is ready. You post it yourself'),
    tr('Tells you what was done in each project and what is next'),
  ]
  return `<div class="mxFirst"><div class="mxAsk"><div><h1>${tr('Not at your computer?')}<br>${tr('Ask about your work')}</h1><p class="lead">${tr('Connect Claude, and it knows your projects on your phone too.')}</p></div>
 <div class="mxQs" role="group" aria-label="${tr('Questions you can ask')}">${questions()
   .map((q, i) => pressed(B(`<b>${q}</b><span>${lines[i]}</span>`, 'aAsk:' + i), U.ask === i))
   .join('')}</div>${start(a)}${tools()}</div>${phone()}</div>`
}

// ---- once it is connected ------------------------------------------------------

type Line = { key: string; name: string; sub: string; on: boolean; off: boolean }
const shares = (posts: boolean) =>
  posts
    ? tr('Waiting sessions, this week’s post, work done and next steps')
    : tr('Waiting sessions, work done and next steps')
/** What this computer has, and then what only the other computers have. */
function lines(a: Assistant): Line[] {
  const posts = new Set(products().map((p) => p.id))
  const known = (p: Project) => a.projects.find((x) => x.here && x.local === p.identity)
  const here = projects()
    .filter((p) => p.count > 0 || known(p)?.on)
    .map((p) => {
      const on = p.sync && !!known(p)?.on
      return {
        key: `${p.id}`,
        name: p.name,
        sub: on ? shares(posts.has(p.id)) : tr('Claude isn’t told its name either'),
        on,
        off: U.allowing === `${p.id}`,
      }
    })
  const away = a.projects.flatMap((p, i) =>
    p.here
      ? []
      : [
          {
            key: `@${i}`,
            name: p.name,
            sub: `${E(p.computer)} · ${p.on ? shares(true) : tr('Claude isn’t told its name either')}`,
            on: p.on,
            off: U.allowing === `@${i}`,
          },
        ],
  )
  return [...here, ...away]
}
const FEW = 8
function known(a: Assistant) {
  // A row stays where it is when it is switched, so nothing moves away from
  // the pointer.
  const all = lines(a)
  const some = U.known ? all : all.filter((x, i) => x.on || i < FEW)
  const syncs = projects().some((p) => p.count > 0 && !p.sync)
  return `<div class="mxKnown"><h2>${tr('Projects Claude may know about')}</h2><div>${
    some.map((x) => switchRow(E(x.name), `aAllow:${x.key}:${x.on ? 0 : 1}`, x.on, x.sub, x.off)).join('') ||
    `<p class="infoBox">${tr('No projects chosen')}</p>`
  }</div>${some.length < all.length ? B(trn(all.length - some.length, 'See {n} more', 'See {n} more'), 'aEvery', 'under') : ''}${
    syncs
      ? `<small>${tr('A project you turn on also starts syncing its summary to your account. Conversations and code are never sent.')}</small>`
      : ''
  }</div>`
}
const at = (time: number) => {
  const gap = dayOf(S.R.now) - dayOf(time)
  return gap <= 0
    ? tr('Today, {time}', { time: hhmm(time) })
    : gap === 1
      ? tr('Yesterday, {time}', { time: hhmm(time) })
      : stamp(time)
}
function told(x: Assistant['told'][number]) {
  const name = E(x.project)
  if (x.n < 0) return tr('The computer was off or paused')
  if (x.what === 'waiting')
    return !x.n
      ? tr('No sessions waiting')
      : name
        ? trn(x.n, '{n} waiting session in {name}', '{n} waiting sessions in {name}', { name })
        : trn(x.n, '{n} waiting session', '{n} waiting sessions')
  if (x.what === 'posts')
    return !x.n
      ? tr('No post to put up this week')
      : name
        ? tr('This week’s post for {name}', { name })
        : trn(x.n, '{n} post for this week', '{n} posts for this week')
  return !x.n
    ? tr('No work done that day')
    : name
      ? tr('What was done in {name}', { name })
      : trn(x.n, 'What was done in {n} project', 'What was done in {n} projects')
}
function record(a: Assistant) {
  const rows = a.told
    .map(
      (x) =>
        `<div class="lrow"><div class="grow"><b>${told(x)}</b><small>${at(x.at)}${x.app === 'claude_code' ? ' · Claude Code' : ''}</small></div></div>`,
    )
    .join('')
  const count = rows
    ? `<p>${trn(a.week, '<strong>{n}</strong> answer given', '<strong>{n}</strong> answers given')}</p><span>${tr('This week')}</span>`
    : `<p>${tr('Nothing asked yet')}</p><span>${tr('What Claude was told shows up here.')}</span>`
  return `<div class="mxTold"><div class="mxCount">${count}${critter()}</div>${rows ? `<div>${rows}</div>` : ''}<small>${tr('Only what was told is kept. Your questions are not saved.')}</small></div>`
}
function connected(a: Assistant) {
  const app = a.links.some((x) => x.app === 'claude')
  const code = a.links.some((x) => x.app === 'claude_code')
  const any = lines(a).some((x) => x.on)
  return `${top(
    app && code
      ? tr('Connected to Claude and Claude Code')
      : code
        ? tr('Connected to Claude Code')
        : tr('Connected to Claude'),
    app ? tr('Ask in Claude, on your phone or your computer.') : tr('Ask in Claude Code. Connect the Claude app to ask on your phone.'),
    `${app ? '' : small(tr('Connect the Claude app'), 'aLink')}${small(tr('Disconnect Claude'), 'aLeave')}`,
  )}${a.waiting ? start(a) : ''}${
    a.state === 'offline'
      ? `<div class="noticeBox slim"><div><b>${tr("Couldn't reach the server, so nothing here is up to date.")}</b></div>${small(tr('Ask the server again'), 'aLoad')}</div>`
      : ''
  }<div class="mxOn"><div>${
    any
      ? `<div class="mxCopy"><p>${questions()[0]}</p>${gold(I('copy') + tr('Copy'), 'aCopy')}</div>`
      : `<div class="noticeBox"><div><b>${tr('Turn on a project first')}</b><small>${tr('Claude can’t answer until it may know about at least one.')}</small></div></div>`
  }${known(a)}${tools()}</div>${record(a)}</div>`
}

export const mcpPage = (v: View) => {
  const a = assistant()
  return boardShell(v, `<section class="page mx">${assistantOn() ? connected(a) : before(a)}</section>`)
}
