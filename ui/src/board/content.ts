// Content: three proposals a week over all products, the piece that is being
// made from one of them, the finished one to watch and hand over, and how far
// each of them went. Nothing here is posted by itself.
import { I } from '../art'
import { tr, trn } from '../i18n'
import { B, E, S, btn, duo, machine, stamp, weekday, when, type View } from '../kit'
import type { Offer, Out, Piece, Project, SnsAccount } from '../types'
import { caution, localOf, postWhy, signedIn, zone } from '../social'
import { critter, icon } from './art'
import { channelPage, introAgain, introOpen, introPage } from './intro'
import { boardShell, gold, pale, segment, small } from './shell'
import { U, products } from './state'
import { choosing, chooser, engines } from './week'

export type Made = { p: Project; x: Piece }
export type Proposal = { p: Project; o: Offer }

// ---- what there is -----------------------------------------------------------

const all = () => S.R.projects.filter((p) => !p.partOf)
export const pieces = (): Made[] =>
  all()
    .flatMap((p) => p.content.pieces.map((x) => ({ p, x })))
    .sort((a, b) => b.x.created - a.x.created)
export const pieceAt = (id: string) => pieces().find(({ x }) => x.id === id)
/** This week's proposals nobody decided about yet. */
export const proposals = (): Proposal[] =>
  all().flatMap((p) => p.content.offers.filter((o) => !o.no && !o.piece).map((o) => ({ p, o })))
const passed = (): Proposal[] => all().flatMap((p) => p.content.offers.filter((o) => o.no && !o.piece).map((o) => ({ p, o })))
const finishedOnes = () => pieces().filter(({ x }) => x.stage === 'ready')
/** Finished, and waiting for the person's yes. */
const ready = () => finishedOnes().filter(({ x }) => !booked(x))
const making = () => pieces().filter(({ x }) => x.stage === 'making' || x.stage === 'waiting')
const posted = () => pieces().filter(({ x }) => x.stage === 'posted')
/** Comments under the person's own pieces that nobody answered yet. */
export type Talk = Made & { o: Out; n: number }
export const talks = (): Talk[] =>
  posted().flatMap(({ p, x }) =>
    x.out.filter((o) => o.numbers.replies > o.heard).map((o) => ({ p, x, o, n: o.numbers.replies - o.heard })),
  )
/** What waits for a decision of the person's. */
export const deciding = () => proposals().length + ready().length
/** A piece whose tool asks the person something, or that came to a halt. */
export const stuck = () => making().filter(({ x }) => x.steps.asks || (x.stage === 'waiting' && !!x.error))

/** Files come from the app's own address, like the pages of plugins. */
const file = (path: string, stamp: number) =>
  `${/windows/i.test(S.R.platform) || (import.meta.env.DEV && window.crewTest) ? 'http://made.localhost' : 'made://localhost'}/${path}?v=${stamp}`
const number = (n: number) => n.toLocaleString(S.R.lang)
const tool = (n: number) => ['', 'Claude Code', 'Codex'][n] ?? ''

export const placeNames = (): Record<string, string> => ({
  threads: 'Threads',
  instagram: 'Instagram',
  youtube: tr('YouTube Shorts'),
  tiktok: 'TikTok',
  x: 'X',
  naver: tr('Naver blog'),
})
/** Who wrote under a piece is nearer to the product than any stranger. */
const talkRow = ({ x, o, n }: Talk, why: boolean) =>
  `<div class="ctAsks ctTalk" data-key="${x.id}.${o.place}">${icon('talk', 18)}<div><b>${trn(n, '{n} new comment on {place}', '{n} new comments on {place}', { place: placeNames()[o.place] ?? E(o.place) })}</b><p>${E(x.title)}${why ? ` · ${tr('They stopped for it, so answer them before anyone else.')}` : ''}</p></div><span class="ctTools">${small(icon('out', 14) + tr('Open comments'), `ctSee:${x.id}:${o.place}`)}${small(icon('yes', 14, 2.2) + tr('I answered'), `ctHeard:${x.id}:${o.place}`)}</span></div>`
/** `why` says it once, where nothing above the list did. */
export const talkList = (all: Talk[], why: boolean) =>
  all.length ? `<div class="ctTalks">${all
        .slice(0, 3)
        .map((t, i) => talkRow(t, why && !i))
        .join('')}</div>` : ''

// An address of its own for a piece, so that the statistics of the person's
// site can tell who came from it. Vibemon itself sees nobody.
const mark = (x: Piece) => 'vm-' + x.id.slice(-6)
/** Shops keep statistics of their own and take no such mark. */
const SHOP = /(^|\.)(apps\.apple\.com|testflight\.apple\.com|play\.google\.com)$/
export function marked(p: Project, x: Piece): string {
  try {
    const url = new URL(p.week.site)
    if (SHOP.test(url.hostname)) return ''
    url.searchParams.set('utm_source', 'social')
    url.searchParams.set('utm_campaign', mark(x))
    return url.href
  } catch {
    return ''
  }
}
/** Places that take this kind of file, the likeliest first. */
const placesFor = (x: Piece) =>
  x.medium === 'video'
    ? ['instagram', 'youtube', 'threads', 'tiktok', 'x', ...(S.R.lang === 'ko' ? ['naver'] : [])]
    : ['threads', 'instagram', 'x', ...(S.R.lang === 'ko' ? ['naver'] : [])]
const kindOf = (medium: Piece['medium'], seconds: number, files = 0) =>
  medium === 'video'
    ? seconds
      ? trn(seconds, '{n} second video', '{n} second video')
      : tr('Video')
    : medium === 'cards'
      ? files > 1
        ? trn(files, '{n} picture card', '{n} picture cards')
        : tr('Picture cards')
      : medium === 'picture'
        ? tr('One picture')
        : tr('A text post')

// ---- pieces of a page ----------------------------------------------------------

const head = (title: string, line = '', tail = '') =>
  `<div class="ctHead"><div><h1>${title}</h1>${line ? `<p>${line}</p>` : ''}</div>${tail ? `<div class="ctTools">${tail}</div>` : ''}</div>`
const link = (words: string, cmd: string) => B(words, cmd, 'textBtn')
const page = (v: View, body: string, o: { name?: string; foot?: string } = {}) =>
  boardShell(v, `<section class="page tab ct">${body}</section>`, { name: o.name ?? tr('Content'), foot: o.foot })
const quiet = (title: string, line: string, act = '', busy = false) =>
  `<div class="wkQuiet ${busy ? 'busy' : ''}" role="status">${critter('#211e19', busy ? 0 : -1)}<div><h2>${title}</h2><p>${line}</p>${act ? `<div class="ends start">${act}</div>` : ''}</div></div>`
const drawnByAi = () => `<small>${tr('Picture drawn by AI')}</small>`

/** The cover of a proposal: its words, over the picture when there is one. */
function cover(o: Offer, i: number) {
  // With nothing behind them the words are the picture, so they fill it.
  const big = o.cover ? '' : o.title.length < 20 ? 'huge' : o.title.length < 36 ? 'large' : ''
  const drawing = !o.cover && o.back !== 'words' && o.medium !== 'text' && S.R.live.able[0]
  return `<div class="ctCover ${o.cover ? '' : `blank g${i % 3} ${big}`} ${drawing ? 'drawing' : ''}">${
    o.cover ? `<img src="${file(o.id + '.jpg', o.cover)}" alt="" draggable="false">` : ''
  }<p>${E(o.title)}</p>${o.cover ? (o.back === 'drawing' ? drawnByAi() : '') : drawing ? `<small role="status">${tr('Making the cover…')}</small>` : ''}</div>`
}
/** A small still of what was made. */
const still = (x: Piece, cl = '') =>
  x.made.at
    ? `<img class="ctStill ${cl}" src="${file(`${x.id}/${x.medium === 'video' ? 'cover' : 1}.jpg`, x.made.version)}" alt="" draggable="false">`
    : `<span class="ctStill none ${cl}">${I('play')}</span>`
/** The thing itself, to watch to the end. */
function media(x: Piece) {
  const at = (name: string) => file(`${x.id}/${name}`, x.made.version)
  const size = `style="aspect-ratio:${x.made.width || 9}/${x.made.height || 16}"`
  if (x.medium === 'video')
    return `<video class="ctMedia" data-key="${x.id}.${x.made.version}" ${size} controls playsinline preload="metadata" poster="${at('cover.jpg')}" src="${at('video.mp4')}" aria-label="${E(x.alt || x.title)}"></video>`
  const list = Array.from({ length: Math.max(1, x.made.files) }, (_, i) => i + 1)
  if (list.length === 1) return `<img class="ctMedia" ${size} src="${at('1.jpg')}" alt="${E(x.alt || x.title)}">`
  return `<div class="ctDeck" tabindex="0" role="group" aria-label="${E(x.alt || x.title)}">${list
    .map((n) => `<figure><img ${size} src="${at(n + '.jpg')}" alt="${tr('Card {n} of {all}', { n, all: list.length })}"></figure>`)
    .join('')}</div>`
}
const wide = (x: Piece) => x.made.width >= x.made.height * 0.72

// ---- to decide: what is done, and three to choose from ---------------------------

function card({ p, o }: Proposal, i: number, first: boolean) {
  const text = o.medium === 'text'
  const act = text ? tr('Use this post') : first ? tr('Make it') : tr('Make this one')
  const off = (!text && !S.R.live.able[0]) || U.ct.busy === o.id
  return `<article class="ctCard" data-key="${o.id}">${cover(o, i)}<div class="ctBody"><small>${E(p.name)} · ${kindOf(o.medium, o.seconds)}</small><h2>${E(o.title)}</h2><dl><dt>${tr('Who sees it')}</dt><dd>${E(o.viewer)}</dd><dt>${tr('Why they’d send it on')}</dt><dd>${E(o.reason)}</dd></dl>${o.scene ? `<details><summary>${tr('What is in it')}${icon('down', 13, 2)}</summary><p>${E(o.scene)}</p></details>` : ''}<div class="ctActs">${B(act, `ctMake:${p.id}:${o.id}`, first ? 'gold' : 'pale', '', off)}${B(icon('no', 15, 2), `ctPass:${p.id}:${o.id}`, 'pale ctNo', tr('Not this one'))}</div></div></article>`
}
const laterRow = ({ p, x }: Made) => {
  const to = placesFor(x).find((to) => lastOf(x, to)?.state === 'scheduled') ?? ''
  return `<article class="ctDone" data-key="${x.id}">${still(x)}<div class="grow"><small>${E(p.name)} · ${kindOf(x.medium, x.made.seconds, x.made.files)}</small><h2>${E(x.title)}</h2><p>${placeNames()[to]} · ${tr('Goes out {when}', { when: stamp(lastOf(x, to)?.scheduledAt ?? 0) })}</p></div>${pale(tr('See'), 'ctPost:' + x.id, false, 'md')}</article>`
}
const doneRow = ({ p, x }: Made) =>
  `<article class="ctDone" data-key="${x.id}">${still(x)}<div class="grow"><small>${E(p.name)} · ${kindOf(x.medium, x.made.seconds, x.made.files)}</small><h2>${E(x.title)}</h2><p>${tr('It’s finished. Watch it to the end before it goes out.')}</p></div>${gold(tr('Watch it'), 'ctOpen:' + x.id, false, 'md')}</article>`

/** What is passed on, said once more where it is turned on. */
function agree() {
  const old = S.R.picks.old
  const can = S.R.live.writers.some(Boolean)
  const blank = products().filter((p) => !p.about.trim())
  return `${head(
    old ? tr('Proposals work in a new way now') : tr('Get three ideas every Monday'),
    tr('AI finds three things people would stop for and send on, with the cover already made. You pick one, and your own coding tool makes it.'),
  )}<div class="wkAgree"><div><b>${tr('Which AI looks for them and makes them')}</b>${engines()}${can ? '' : `<small>${tr('Install Claude Code or Codex and sign in once, then come back.')}</small>`}</div><p>${consent()}</p></div>${
    blank.length
      ? `<div class="infoBox line"><span>${tr('Say what {names} is first. Proposals start from that.', { names: blank.map((p) => E(p.name)).join(', ') })}</span>${small(tr('Write it'), 'finding:' + blank[0].id)}</div>`
      : ''
  }<div class="ends start">${gold(tr('Turn it on'), 'pickOn', !S.R.settings.engine || blank.length === products().length, 'md')}${pale(tr('Change products'), 'postProjects', false, 'md')}${introAgain()}</div>`
}
/** Everything that leaves this computer for a proposal. Also in PRIVACY.md. */
export const consent = () =>
  tr(
    'Once a week, and when you ask for other ideas, the AI you chose gets what you wrote about these products, what you asked your coding tools for and what came of it in the last seven days, the questions of people you answered here, how far your earlier pieces went, and how many people came to the product where you wrote it down. To draw a cover, Codex gets one sentence about the picture. Paths, e-mail addresses and keys are hidden first. It never gets code or raw sessions, it runs on your own account, and you can stop it any time.',
  ) +
  ' ' +
  tr('For a product you show on your phone, the proposals and the finished files also go to your own Vibemon account, so you can watch and decide there.')

/** Why there is nothing to choose from right now. */
function nothing() {
  const k = S.R.picks
  const look = (words: string) => gold(words, 'ctLook', !k.others || S.R.live.scanning, 'md')
  if (S.R.live.picking)
    return quiet(tr('Looking for this week’s three'), tr('It takes one or two minutes, and the covers a little longer. You can keep working.'), '', true)
  if (U.intro)
    return quiet(tr('Reading about your products'), tr('AI writes what each one is from its notes. Then it looks for three ideas.'), '', true)
  if (k.error) return quiet(tr('Couldn’t look for ideas'), E(k.error), look(tr('Try again')))
  const gone = all().some((p) => p.content.offers.length)
  if (gone)
    return quiet(
      tr('You decided about all of this week’s'),
      tr('The next three come on Monday. One or two good pieces a week are enough.'),
      k.others ? pale(tr('See other proposals'), 'ctLook', false, 'md') : '',
    )
  if (k.ran && k.none) return quiet(tr('Nothing worth showing this week'), E(k.none), look(tr('Look once more')))
  return quiet(tr('No proposals yet'), tr('They come every Monday morning. You can also have it look right now.'), look(tr('Look now')))
}
function decide(v: View) {
  const list = proposals()
  const done = ready()
  const later = finishedOnes().filter(({ x }) => booked(x))
  const out = passed()
  const at = list[0]?.o.made ?? 0
  const drawn = list.some(({ o }) => o.cover)
  const line = [
    at ? tr('Arrived on {day}', { day: weekday(at) }) : '',
    drawn ? tr('the covers are made already') : '',
  ]
    .filter(Boolean)
    .join(' · ')
  return page(
    v,
    `${done.length || later.length ? `<div class="ctDoneList">${done.map(doneRow).join('')}${later.map(laterRow).join('')}</div>` : ''}${
      list.length
        ? `${head(tr('How about making one of these this week?'), line, pale(S.R.live.picking ? tr('Looking for others…') : tr('See other proposals'), 'ctLook', S.R.live.picking || !S.R.picks.others, 'md'))}${needs()}<div class="ctCards">${list.map((x, i) => card(x, i, !i && !done.length)).join('')}</div>`
        : `${done.length ? '' : head(tr('This week’s content'))}${nothing()}`
    }${
      out.length && list.length
        ? `<div class="ctLeft"><span>${tr('Left out')}</span>${out.map(({ p, o }) => small(`${E(o.title)} · ${tr('Take back')}`, `ctBack:${p.id}:${o.id}`)).join('')}</div>`
        : ''
    }<div class="ctMore">${link(tr('Text posts and answers'), 'home')}${link(tr('Products and how they are told'), 'finding')}${signedIn() ? link(tr('Social accounts'), 'channels') : ''}${introAgain()}</div>`,
  )
}
/** Filming and drawing happen in a browser nobody sees. */
const needs = () =>
  S.R.live.able[0]
    ? ''
    : `<div class="infoBox">${tr('Videos and pictures are made with Chrome, Edge or Brave, without opening a window. None of them was found on this {machine}. Install one and open Vibemon again.', { machine: machine() })}</div>`

// ---- being made ---------------------------------------------------------------------

type Mark = 'ok' | 'now' | ''
function steps(x: Piece) {
  const s = x.steps
  const on = x.stage === 'making'
  const drawn = s.looks > 0
  const rows: [string, string, boolean][] = [
    [tr('Work out the story'), E(s.story) || tr('a question, a test, the answer, and a question back'), !!s.story || s.scenes > 0 || s.drawings > 0 || drawn],
  ]
  if (x.medium === 'video' || s.scenes)
    rows.push([
      tr('Film the product itself'),
      s.scenes ? trn(s.scenes, '{n} scene, without opening a window', '{n} scenes, without opening a window') : tr('without opening a window'),
      s.scenes > 0 || drawn,
    ])
  if (s.drawings) rows.push([tr('Have pictures drawn'), trn(s.drawings, '{n} picture drawn by AI', '{n} pictures drawn by AI'), true])
  rows.push([
    x.medium === 'video' ? tr('Captions, movement and sound') : tr('Set the words and the picture'),
    drawn ? '' : tr('comes next'),
    drawn,
  ])
  rows.push([
    tr('Look at it and put it right'),
    s.looks > 1 ? trn(s.looks - 1, 'looked through {n} time, until no word is cut off', 'looked through {n} times, until no word is cut off') : tr('until no word is cut off and it can be read in time'),
    s.joining,
  ])
  rows.push([tr('Put the file together'), '', false])
  const next = rows.findIndex((r) => !r[2])
  return `<ol class="ctSteps">${rows
    .map(([name, line, done], i) => {
      const mark: Mark = done ? 'ok' : on && i === next ? 'now' : ''
      return `<li class="${mark}"${mark === 'now' ? ' aria-current="step"' : ''}><i>${done ? icon('yes', 12, 3) : ''}</i><span><b>${name}</b>${line || mark === 'now' ? `<small>${mark === 'now' && (!line || drawn) ? tr('doing this now') : line}</small>` : ''}</span></li>`
    })
    .join('')}</ol>`
}
function beingMade(v: View, { p, x }: Made) {
  const on = x.stage === 'making'
  const name = tool(x.tool)
  const line = `${E(x.title)} · ${E(p.name)}`
  const change = x.wishes.length ? `<div class="ctWished"><b>${tr('What you asked for')}</b>${x.wishes.map((w) => `<p>${E(w)}</p>`).join('')}</div>` : ''
  const sheet = x.steps.looks
    ? `<img class="ctSheet" src="${file(x.id + '/look.jpg', x.steps.looks)}" alt="${tr('Moments of it as it was last drawn')}">`
    : ''
  if (!on)
    return page(
      v,
      `${head(tr('It isn’t being made right now'), line)}${quiet(
        x.error ? tr('It stopped') : tr('You stopped it'),
        E(x.error) || tr('What was filmed so far is kept, and it goes on from there.'),
        `${gold(tr('Go on making it'), 'ctAgain:' + x.id, !S.R.live.able[0], 'md')}${pale(tr('Delete'), 'ctDropAsk:' + x.id, false, 'md')}`,
      )}${needs()}${change}${sheet}`,
      { name: E(x.title) },
    )
  return page(
    v,
    `${head(
      tr('Making it'),
      name ? `${line} · ${tr('{tool} on this {machine} is at work', { tool: name, machine: machine() })}` : line,
      pale(tr('Stop'), 'ctStop:' + x.id, false, 'md'),
    )}${
      x.steps.asks
        ? `<div class="ctAsks" role="status">${icon('talk', 18)}<div><b>${tr('{tool} is asking you something', { tool: name })}</b><p>${tr('Open its session in a terminal and answer. It goes on by itself after that.')}</p></div>${x.tool === 1 && x.job ? small(I('copy') + tr('Copy the command'), 'ctAttach:' + x.id) : ''}</div>`
        : ''
    }${sheet}${change}${steps(x)}<p class="wkNote">${tr('It works in the project’s folder and doesn’t change its files. You can close this window, and you hear when it’s done.')}</p>`,
    { name: E(x.title) },
  )
}
function making_(v: View) {
  const list = making()
  if (list.length === 1) return beingMade(v, list[0])
  return page(
    v,
    `${head(tr('Being made'))}${
      list.length
        ? `<div class="ctDoneList">${list
            .map(
              ({ p, x }) =>
                `<article class="ctDone" data-key="${x.id}">${still(x)}<div class="grow"><small>${E(p.name)} · ${kindOf(x.medium, x.made.seconds)}</small><h2>${E(x.title)}</h2><p>${
                  x.stage === 'waiting' ? E(x.error) || tr('Stopped') : x.steps.asks ? tr('It is asking you something') : x.steps.joining ? tr('The file is being put together') : tr('{tool} is at work', { tool: tool(x.tool) })
                }</p></div>${pale(tr('See'), 'ctOpen:' + x.id, false, 'md')}</article>`,
            )
            .join('')}</div>`
        : quiet(
            tr('Nothing is being made'),
            tr('Pick one of this week’s proposals. Or tell Claude Code or Codex in a project: /vibemon make a short video about this.'),
            pale(tr('See the proposals'), 'content', false, 'md'),
          )
    }`,
  )
}

// ---- finished: watch, change, hand over --------------------------------------------------

const part = (name: string, body: string) => `<section class="ctPart"><h2>${name}</h2>${body}</section>`
function checked(x: Piece) {
  const facts = [
    ...x.checks.map(E),
    ...x.proofs.filter((f) => f.from).map((f) => `<b>${E(f.number)}</b> ${E(f.from)}`),
  ]
  return facts.length
    ? `<ul class="ctChecks">${facts.map((f) => `<li>${icon('yes', 13, 2.6)}<span>${f}</span></li>`).join('')}</ul>`
    : `<p class="wkNote">${tr('The tool said nothing about what it checked, so look closely yourself.')}</p>`
}
/** The connected account that takes this from here, when there is one. */
export const taking = (place: string): SnsAccount | undefined =>
  signedIn() && place !== 'x' ? S.social.accounts.find((a) => a.channel === place && a.state === 'linked' && a.media) : undefined
/** The last word about a piece in one place, when it went from here. */
const lastOf = (x: Piece, place: string) =>
  S.social.posts.find((o) => o.draftRef === 'piece:' + x.id && o.channel === place && o.state !== 'cancelled')
/** One that goes out by itself later: the piece has to stay as it is. */
export const booked = (x: Piece) => placesFor(x).some((to) => lastOf(x, to)?.state === 'scheduled')
const handle = (a: SnsAccount) => (a.handle ? '@' + E(a.handle) : tr('the connected account'))

/** The account, the words and the time, for the person to say yes to. */
function approveRow(x: Piece, place: string, a: SnsAccount) {
  const name = placeNames()[place]
  const key = `${x.id}:${place}`
  const later = U.ct.at !== ''
  return `<div class="ctPlace on ctYes" data-place="${place}"><b>${tr('Post it on {place} as {who}?', { place: name, who: handle(a) })}</b><blockquote>${E(x.caption)}</blockquote>${segment(
    tr('When does it go out?'),
    [
      [tr('Right now'), 'ctWhen:' + x.id, !later],
      [tr('At a time'), `ctWhen:${x.id}:later`, later],
    ],
  )}${later ? `<label class="ctAt"><span>${tr('Date and time · {zone}', { zone: zone() })}</span><input type="datetime-local" data-bind="ctAt" data-id="${x.id}" value="${E(U.ct.at)}" min="${localOf(S.R.now + 120)}"></label>` : ''}<p class="wkNote">${
    caution(x.caption) ? tr('There are numbers or customers in the words. Check that they may be public.') + ' ' : ''
  }${tr('Everyone can see it. You can delete it on {place} later.', { place: name })}</p><div class="ends">${pale(tr('Cancel'), 'ctNotYet', false, 'sm')}${gold(later ? tr('Approve and schedule') : tr('Approve and post'), 'ctYes:' + key, !!S.social.sending, 'sm')}</div></div>`
}
/** One place: post it from here, or open it with everything ready and say
 * afterwards whether it went up. */
function placeRow(x: Piece, place: string) {
  const name = placeNames()[place]
  const key = `${x.id}:${place}`
  const row = (line: string, tail = '', tone = '') =>
    `<div class="ctPlace" data-place="${place}"><b>${name}</b><small class="${tone}">${line}</small>${tail}</div>`
  const out = x.out.find((o) => o.place === place)
  if (out)
    return row(
      `${tr('Posted')} · ${when(out.at)}`,
      out.post ? '' : small(tr('Not posted'), 'ctNotOut:' + key, tr('Not posted: {name}', { name })),
    )
  const last = lastOf(x, place)
  if (S.social.sending === 'piece:' + key) return row(`<span role="status">${tr('Handing over the file…')}</span>`)
  if (last && ['queued', 'publishing', 'published'].includes(last.state))
    return row(`<span role="status">${tr('On its way. It takes a minute or two.')}</span>`)
  if (last?.state === 'scheduled')
    return row(tr('Goes out {when}', { when: stamp(last.scheduledAt) }), small(tr('Cancel'), 'snsCancel:' + last.id, tr('Cancel post')))
  const by = taking(place)
  if (by && U.ct.opened === key) return approveRow(x, place, by)
  if (by)
    return row(
      last?.state === 'failed' ? `${tr('It wasn’t posted')} · ${postWhy(last.error)}` : tr('Goes up from here, as {who}', { who: handle(by) }),
      B(last?.state === 'failed' ? tr('Try again') : tr('Post'), 'ctAsk:' + key, 'gold sm', tr('Post: {name}', { name })),
      last?.state === 'failed' ? 'bad' : '',
    )
  if (U.ct.opened === key)
    return `<div class="ctPlace on" data-place="${place}"><b>${tr('Did it go up on {place}?', { place: name })}</b><input type="text" data-bind="ctLink" data-id="${x.id}" maxlength="400" autocomplete="off" spellcheck="false" aria-label="${tr('Address of the post')}" placeholder="${tr('Address of the post, if you have it')}" value="${E(U.ct.link[x.id] ?? '')}"><div class="ends">${pale(tr('Not yet'), 'ctNotYet', false, 'sm')}${gold(icon('yes', 15, 2.2) + tr('I posted it'), 'ctOut:' + key, false, 'sm')}</div></div>`
  return row(
    place === 'x' && x.caption.length > 130 ? tr('The words may be too long for X') : tr('Saves the file, copies the words and opens the page'),
    B(icon('out', 14) + tr('Open page'), 'ctTo:' + key, 'pale sm', tr('Open page: {name}', { name })),
  )
}
/** Said only when it is true: what goes up from here, and what doesn't. */
function whoPosts(x: Piece) {
  const mine = placesFor(x).filter(taking).map((to) => placeNames()[to])
  if (mine.length)
    return tr('{places} can go up from here once you say yes. For the rest Vibemon gets everything ready and opens the page.', {
      places: mine.join(', '),
    })
  return tr('No account that takes this is connected, so Vibemon gets everything ready and opens the page.')
}
/** Connecting an account is offered where it would save work, and starts right here. */
function joinLine(x: Piece) {
  const state = (net: string) => S.social.accounts.find((a) => a.channel === net)?.state ?? ''
  const to = placesFor(x).find((net) => net !== 'x' && ['none', 'needs_reconnect'].includes(state(net)))
  if (!signedIn() || !to) return ''
  const place = placeNames()[to]
  return S.social.linking === to
    ? `<div class="ctJoin" role="status"><p class="wkNote">${tr('Finish connecting the account in your browser.')}</p>${small(tr('Stop'), 'snsLinkStop')}</div>`
    : `<div class="ctJoin"><p class="wkNote">${tr('Connect an account and pieces go up from here.')}</p>${small(
        state(to) === 'none' ? tr('Connect {place}', { place }) : tr('Reconnect {place}', { place }),
        'snsLink:' + to,
      )}</div>`
}
const addressOf = (p: Project, x: Piece) => {
  const url = marked(p, x)
  return url
    ? `<div class="ctAddress"><b>${tr('Address that counts who comes from this')}</b><div class="linkBox"><span class="oneLine">${E(url.replace(/^https?:\/\//, ''))}</span>${B(I('copy') + tr('Copy'), 'ctAddress:' + x.id, 'inkBtn')}</div><p class="wkNote">${tr('Put it in your profile or the first comment. In your site’s own statistics it shows up as {mark}.', { mark: mark(x) })}</p></div>`
    : p.week.site
      ? ''
      : `<p class="wkNote">${tr('Say where your product is, and you see who came to it from a piece.')} ${link(tr('Product address'), 'finding:' + p.id)}</p>`
}
function finished(v: View, { p, x }: Made) {
  const posting = U.ct.posting === x.id
  const wish = U.ct.wish[x.id] ?? ''
  const words = U.ct.caption[x.id] ?? x.caption
  return page(
    v,
    `${head(
      posting ? tr('Where does it go?') : tr('It’s finished'),
      posting
        ? whoPosts(x)
        : tr('Watch it to the end before it goes out. Nothing goes up without you.'),
    )}<div class="ctSplit ${wide(x) ? 'wide' : ''}"><div class="ctShow">${media(x)}</div><div class="ctSide">${
      posting
        ? `<div class="ctPlaces">${placesFor(x).map((to) => placeRow(x, to)).join('')}</div>${joinLine(x)}${addressOf(p, x)}<div class="ends start">${pale(tr('Back'), 'ctPost:' + x.id, false, 'md')}${pale(I('download') + tr('Save the file'), 'ctSave:' + x.id, false, 'md')}${pale(I('copy') + tr('Copy the words'), 'ctCopy:' + x.id, false, 'md')}</div>`
        : `${part(tr('Words that go with it'), `<textarea class="ctWords" data-bind="ctCaption" data-id="${x.id}" maxlength="450" rows="3" aria-label="${tr('Words that go with it')}">${E(words)}</textarea>`)}${part(tr('What was checked'), checked(x))}${part(tr('Where it can go'), `<p>${placesFor(x).slice(0, 4).map((to) => placeNames()[to]).join(', ')}</p>`)}<div class="ctWish"><input type="text" data-bind="ctWish" data-id="${x.id}" maxlength="300" autocomplete="off" aria-label="${tr('What should be different?')}" placeholder="${tr('Start the first scene sooner')}" value="${E(wish)}"><div>${B(tr('Change it like that'), 'ctWish:' + x.id, 'pale', '', !S.R.live.able[0])}${B(tr('Post it'), 'ctPost:' + x.id, 'gold')}</div></div><div class="ctLinks">${link(tr('Save the file'), 'ctSave:' + x.id)}${link(tr('Delete'), 'ctDropAsk:' + x.id)}<span>${E(p.name)} · ${kindOf(x.medium, x.made.seconds, x.made.files)}${x.made.sound || x.medium !== 'video' ? '' : ' · ' + tr('no sound')}</span></div>`
    }</div></div>`,
    { name: E(x.title) },
  )
}

// ---- how far it went --------------------------------------------------------------------

const views = (o: Out) => Math.max(o.numbers.views, o.numbers.reach)
const far = (x: Piece) => x.out.reduce((sum, o) => sum + views(o), 0)
const known = (x: Piece) => x.out.some((o) => o.numbers.at > 0)
function bars(now: string) {
  const list = posted()
    .filter(({ x }) => known(x))
    .sort((a, b) => far(b.x) - far(a.x))
    .slice(0, 8)
  const most = Math.max(1, ...list.map(({ x }) => far(x)))
  return list.length > 1
    ? `<ul class="ctBars">${list
        .map(
          ({ x }) =>
            `<li>${B(`<span><b>${E(x.title)}</b><small>${x.label}</small></span><i style="--w:${((far(x) / most) * 100).toFixed(1)}%"></i><strong>${number(far(x))}</strong>`, 'ctOpen:' + x.id, x.id === now ? 'on' : '').replace('<button', `<button ${x.id === now ? 'aria-current="true"' : ''}`)}</li>`,
        )
        .join('')}</ul>`
    : ''
}
/** What the next proposals take from it: the same rule the reading uses. */
function learned(p: Project) {
  const forms = p.content.forms
  const best = forms.find((f) => f.far > 0 && !f.rests)
  const rest = forms.filter((f) => f.rests)
  const lines = [
    best ? tr('“{form}” went further than the rest, so there will be one more of it.', { form: best.label }) : '',
    ...rest.map((f) => tr('“{form}” fell short twice, so it rests for now.', { form: f.label })),
  ].filter(Boolean)
  const count = forms.reduce((n, f) => n + f.tried, 0)
  if (!lines.length)
    lines.push(
      count >= 3
        ? tr('No form stands out yet, so the next ones try different ones.')
        : tr('After three results it shows which form reaches people, and proposals follow that.'),
    )
  return `<div class="ctLearned">${critter('#211e19')}<div><b>${tr('What the next proposals take from it')}</b><p>${lines.join(' ')}</p></div></div>`
}
const counts = (): [keyof Out['numbers'], string][] => [
  ['views', tr('Views')],
  ['likes', tr('Likes')],
  ['replies', tr('Comments')],
  ['shares', tr('Shares')],
]
function outRow(x: Piece, o: Out) {
  const key = `${x.id}:${o.place}`
  const typed = U.ct.count[key]
  // The service reads what it posted after a day and after a week. An account
  // that gives no numbers leaves it to the person after that.
  const waits = !!o.post && !o.numbers.at && S.R.now < o.at + 2 * 86400
  const open = !!typed || (!o.numbers.at && !waits)
  const line = o.numbers.at
    ? [
        o.numbers.reach ? tr('reached {n} people', { n: number(o.numbers.reach) }) : '',
        ...counts().map(([k, name]) => `${name} ${number(o.numbers[k])}`),
      ]
        .filter(Boolean)
        .join(' · ')
    : waits
      ? tr('The numbers come in by themselves, after a day and after a week.')
      : tr('Write the numbers this place shows for it.')
  return `<div class="ctOut"><div><b>${placeNames()[o.place] ?? E(o.place)}</b><small>${when(o.at)} · ${line}</small></div>${
    open
      ? `<div class="ctCount">${counts()
          .map(
            ([k, name]) =>
              `<label><span>${name}</span><input type="text" inputmode="numeric" data-bind="ctNum" data-id="${key}:${k}" maxlength="12" autocomplete="off" value="${E(typed?.[k] ?? (o.numbers.at ? o.numbers[k] : ''))}"></label>`,
          )
          .join('')}${B(tr('Save'), 'ctNum:' + key, 'inkBtn')}</div>`
      : waits || (o.post && o.numbers.at)
        ? ''
        : small(tr('Change the numbers'), 'ctEdit:' + key)
  }</div>`
}
/** The one number that is the aim, and that only the person can look up. */
function cameRow(p: Project, x: Piece) {
  if (!known(x) || !p.week.site) return ''
  const typed = U.ct.came[x.id]
  const url = marked(p, x)
  const where = url
    ? tr('Look for {mark} in the statistics of your site.', { mark: mark(x) })
    : tr('Look at the days after it went out in the statistics of the shop.')
  return `<div class="ctOut ctCame"><div><b>${tr('Came to the product')}</b><small>${x.came.at ? `${trn(x.came.people, '{n} person', '{n} people')} · ${when(x.came.at)}` : where}</small></div>${
    x.came.at && typed === undefined
      ? small(tr('Change the number'), 'ctCameEdit:' + x.id)
      : `<div class="ctCount one"><label><span>${tr('People')}</span><input type="text" inputmode="numeric" data-bind="ctCame" data-id="${x.id}" maxlength="9" autocomplete="off" value="${E(typed ?? '')}"></label>${B(tr('Save'), 'ctCame:' + x.id, 'inkBtn')}</div>`
  }</div>`
}
function result(v: View, { p, x }: Made, one: boolean) {
  const n = far(x)
  const reach = x.out.reduce((sum, o) => sum + o.numbers.reach, 0)
  const first = Math.min(...x.out.map((o) => o.at))
  const missing = placesFor(x).filter((to) => !x.out.some((o) => o.place === to))
  return page(
    v,
    `${head(
      known(x) ? (x.medium === 'video' ? trn(n, 'Played {n} time', 'Played {n} times').replace(String(n), number(n)) : trn(n, 'Seen {n} time', 'Seen {n} times').replace(String(n), number(n))) : tr('How far did it go?'),
      [E(x.title), x.out.length ? tr('posted {when}', { when: when(first) }) : '', reach ? tr('reached {n} people', { n: number(reach) }) : '', x.came.at ? trn(x.came.people, '{n} came to the product', '{n} came to the product') : ''].filter(Boolean).join(' · '),
    )}${talkList(talks(), true)}<div class="ctSplit ${wide(x) ? 'wide' : ''}"><div class="ctShow">${media(x)}</div><div class="ctSide">${bars(x.id)}<div class="ctOuts">${x.out.map((o) => outRow(x, o)).join('')}${cameRow(p, x)}</div>${learned(p)}${
      one
        ? `<div class="ctLinks">${missing.length ? link(tr('Post it in another place'), 'ctPost:' + x.id) : ''}${link(tr('Save the file'), 'ctSave:' + x.id)}${link(tr('Delete'), 'ctDropAsk:' + x.id)}</div>`
        : ''
    }</div></div>`,
    { name: one ? E(x.title) : tr('Content') },
  )
}
function results(v: View) {
  const list = posted()
  const shown = list.find(({ x }) => known(x)) ?? list[0]
  if (shown) return result(v, shown, true)
  return page(
    v,
    `${head(tr('What went out'))}${quiet(
      tr('Nothing went out yet'),
      tr('Once a piece is posted, you see here how far it went, and the next proposals follow what reached people.'),
      pale(tr('See the proposals'), 'content', false, 'md'),
    )}`,
  )
}

// ---- the page, its tabs and the question before something is deleted --------------------------

export function contentPage(v: View): string {
  if (introOpen(v)) return introPage(v)
  if (v.idx === 'channel') return channelPage(v)
  const ticked = choosing()
  if (ticked) return chooser(v, ticked)
  if (!products().length) return chooser(v, [])
  const one = pieceAt(v.idx)
  if (one) {
    const at = one.x.stage
    if (at === 'ready' || (at === 'posted' && U.ct.posting === one.x.id)) return finished(v, one)
    return at === 'posted' ? result(v, one, true) : beingMade(v, one)
  }
  if (v.idx === 'making') return making_(v)
  if (v.idx === 'out') return results(v)
  // What is done already stays within reach while the proposals are off.
  if ((!S.R.picks.on || S.R.picks.old) && !proposals().length && !U.intro)
    return page(v, `${ready().length ? `<div class="ctDoneList">${ready().map(doneRow).join('')}</div>` : ''}${agree()}`)
  return decide(v)
}
export function contentTabs(v: View) {
  if (choosing() || introOpen(v) || v.idx === 'channel') return ''
  const one = pieceAt(v.idx)
  const at = one ? { ready: '', posted: 'out', making: 'making', waiting: 'making' }[one.x.stage] : v.idx
  const rows: [string, string, number, boolean][] = [
    ['', tr('To decide'), deciding(), deciding() > 0],
    ['making', tr('Being made'), making().length, stuck().length > 0],
    ['out', tr('Went out'), talks().length, talks().length > 0],
  ]
  return `<nav class="bTabs" aria-label="${tr('Content')}">${rows
    .map(([id, name, n, hot]) =>
      B(
        `${name}${n ? `<small>${n}</small>` : ''}${hot ? `<i class="left"></i>` : ''}`,
        'content:' + id,
      ).replace('<button', `<button ${id === at ? 'aria-current="page"' : ''}`),
    )
    .join('')}</nav>`
}
export const dropDialog = ({ x }: Made) =>
  `<h2>${tr('Delete this piece?')}</h2><p>${tr('The file and everything filmed for it are erased from this {machine} and can’t be brought back. A post that is out already stays out.', { machine: machine() })}</p>${duo(btn(tr('Go back'), 'close', '', 'pale'), btn(tr('Delete'), 'ctDrop:' + x.id))}`

/** The line other screens show: the board, the menu bar and the phone. */
export function contentLine(): { title: string; act: string; cmd: string; at: string } | null {
  const ask = stuck()[0]
  if (ask)
    return {
      title: ask.x.steps.asks ? tr('A piece is waiting for your answer') : tr('A piece stopped before it was done'),
      act: tr('See'),
      cmd: 'ctOpen:' + ask.x.id,
      at: ask.x.title,
    }
  const done = ready()[0]
  if (done) return { title: tr('A piece is finished'), act: tr('Watch it'), cmd: 'ctOpen:' + done.x.id, at: done.x.title }
  const list = proposals()
  if (list.length)
    return {
      title: trn(list.length, '{n} idea for this week', '{n} ideas for this week'),
      act: tr('Choose one'),
      cmd: 'content',
      at: list[0].o.title,
    }
  const talk = talks()[0]
  if (talk)
    return {
      title: trn(talk.n, '{n} new comment on {place}', '{n} new comments on {place}', { place: placeNames()[talk.o.place] ?? talk.o.place }),
      act: tr('Answer'),
      cmd: 'content:out',
      at: talk.x.title,
    }
  const now = making()[0]
  return now ? { title: tr('A piece is being made'), act: tr('See'), cmd: 'ctOpen:' + now.x.id, at: now.x.title } : null
}
