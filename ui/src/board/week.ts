// Marketing: one product, one week. A post, an answer to one person and a
// look at the replies. Each product has one page for the week and one sheet
// with what its posts are for.
import { I, avatar, bugPath } from '../art'
import { hiddenCandidate } from '../buddy/start'
import { postUnits } from '../buddy/postUnits'
import { lang, tr, trn } from '../i18n'
import { B, E, S, channels, dayOf, logoNet, machine, stamp, toneOptions, weekday, when, type View } from '../kit'
import { accountOf, lastPost, linked, postWhy, readingLine, refusedPosts, signedIn, stateNames } from '../social'
import type { Idea, Project, Stand } from '../types'
import { coverSVG, handOf, proj, ringState } from '../views'
import { critter, icon } from './art'
import { boardShell, gold, info, pale, pressed, segment, small, switchRow, tint } from './shell'
import { U, products } from './state'

// ---- places ----------------------------------------------------------------

/** Every place a post can go. Threads and X open with the text filled in; the
 * others have a form of their own. */
export const placeNames = (): Record<string, string> => ({
  threads: 'Threads',
  x: 'X',
  naver: tr('Naver blog'),
  disquiet: tr('Disquiet'),
  geeknews: 'GeekNews',
  showhn: 'Show HN',
  producthunt: 'Product Hunt',
  indiehackers: 'Indie Hackers',
})
const placeForm = (): Record<string, string> => ({
  threads: tr('A post, with one picture'),
  x: tr('A short post, with one picture'),
  naver: tr('A how-to post people find by searching'),
  disquiet: tr('The story of making it, for other makers'),
  geeknews: tr('One line on what it does, for developers'),
  showhn: tr('What it is, in plain words, for developers'),
  producthunt: tr('A tagline and a first comment'),
  indiehackers: tr('What happened and what you learned'),
})
/** Places with their own form, the ones for this language first. */
const others = () =>
  lang() === 'ko'
    ? ['naver', 'disquiet', 'geeknews', 'showhn', 'producthunt', 'indiehackers']
    : ['showhn', 'producthunt', 'indiehackers', 'naver', 'disquiet', 'geeknews']
export const channelOf = (place: string) => (place === 'x' ? 0 : place === 'threads' ? 1 : -1)
export const placeOf = (ch: number) => (ch ? 'threads' : 'x')
const placeArt = (place: string) => {
  const ch = channelOf(place)
  return `<span class="placeArt">${ch < 0 ? I(place === 'naver' ? 'pen' : place === 'disquiet' ? 'flag' : 'code') : logoNet(ch)}</span>`
}

// ---- which page a product is on ---------------------------------------------

export type Step = 'post' | 'reply' | 'check'
export const goalNames = () => [
  '',
  tr('Before launch'),
  tr('First users'),
  tr('A new version'),
]
const goalLine = (goal: number) =>
  ['', tr('Letting people know before launch'), tr('Meeting the first users'), tr('Telling about a new version')][goal]

/** The projects ticked while products are being chosen, or null when a page of
 * the week can be shown. Nothing is ticked for the person. */
export function choosing(): string[] | null {
  if (U.choose) return U.choose
  const list = products()
  const begun =
    S.R.picks.on || S.R.picks.agreed > 0 || !!U.intro || list.some((p) => p.ideas.length || p.week.sent.length)
  return list.length && begun ? null : S.R.found.filter((f) => f.posts).map((f) => f.id)
}
/** The product a page is about: the one asked for, or one with something left. */
export const productAt = (id: number) => {
  const list = products()
  const asked = proj(id)
  return (
    list.find((p) => p.id === (asked?.partOf || id)) ?? list.find((p) => p.week.left) ?? list[0]
  )
}
/** What a product is, as typed here or as saved. */
export const aboutOf = (p: Project) => U.about[p.id] ?? p.about
const written = (i?: Idea) => !!i && i.texts.some((t) => t.trim())
/** Ideas of one product nobody used yet, without the one on the editor. */
export const spare = (p: Project) => p.ideas.filter((i) => !i.posted && i.id !== p.idea && written(i))
/** The first thing that is not done yet, or nothing when the week is over. */
export function stepOf(p: Project): Step | 'done' {
  const w = p.week
  if (w.skipped) return 'done'
  if (!w.posted) return 'post'
  return !w.replied ? 'reply' : !w.checked ? 'check' : 'done'
}
/** Where a product stands, in the order the week page asks for things. */
export function standOf(p: Project): Stand {
  const w = p.week
  if (S.R.live.picking && !w.posted && !written(handOf(p))) return 'reading'
  if (w.opened) return 'asked'
  if (w.skipped) return 'rest'
  if (!w.posted) return w.left ? 'ready' : 'quiet'
  if (w.launch) return 'launch'
  return !w.replied ? 'reply' : !w.checked ? 'check' : 'done'
}
export const standWord = (stand: Stand): string =>
  ({
    reading: tr('Reading this week’s work'),
    asked: tr('Did it go up?'),
    rest: tr('Resting this week'),
    ready: tr('A post is ready'),
    quiet: tr('Nothing to post this week'),
    launch: tr('Posted this week'),
    reply: tr('One answer left'),
    check: tr('Replies to read'),
    done: tr('Done for this week'),
  })[stand] ?? ''
/** One line on where a product stands, for the board and the menu bar. */
export const standing = (p: Project): string => standWord(standOf(p))
const dayWord = (at: number) => {
  const gap = dayOf(S.R.now) - dayOf(at)
  return gap <= 0
    ? tr('Posted today')
    : gap === 1
      ? tr('Posted yesterday')
      : tr('Posted on {day}', { day: weekday(at) })
}

// ---- pieces of a page --------------------------------------------------------

const h2 = (text: string, tail = '') => `<div class="h2"><h2>${text}</h2>${tail}</div>`
const lead = (title: string, line = '') =>
  `<div class="wkLead"><h2>${title}</h2>${line ? `<p>${line}</p>` : ''}</div>`
const cols = (main: string, side: string) =>
  `<div class="cols week"><div class="wide">${main}</div><div class="thin">${side}</div></div>`
const text = (words: string, cmd: string, label = '') => B(words, cmd, 'textBtn', label)
const row = (art: string, title: string, sub: string, tail: string) =>
  `<div class="wkRow">${art}<div class="grow"><b>${title}</b><small>${sub}</small></div>${tail}</div>`
type Page = { title?: string; line?: string; body: string; side: string; left?: string; right?: string }
function frame(v: View, p: Project, x: Page) {
  const name = E(p.name)
  const goal = x.line ?? (p.week.goal ? goalLine(p.week.goal) : '')
  return boardShell(
    v,
    `<section class="page tab weekly"><div class="bTop"><div class="bName"><h1>${x.title ?? tr('{name} this week', { name })}</h1>${
      goal ? `<span>${goal}</span>` : text(tr('Say what these posts are for'), 'finding:' + p.id)
    }</div>${pale(I('sliders') + tr('{name} settings', { name }), 'finding:' + p.id, false, 'md')}</div>${cols(x.body, x.side)}</section>`,
    {
      name,
      foot:
        x.left || x.right
          ? `<div>${x.left ?? ''}</div><div class="ends">${x.right ?? ''}</div>`
          : '',
    },
  )
}
/** The three things of a week. The one on screen is lit. */
function steps(p: Project, on: Step | 'done', say: Partial<Record<Step, string>> = {}) {
  const w = p.week
  const last = w.sent[0]
  const rows: [Step, string, string, boolean][] = [
    [
      'post',
      tr('Post one thing'),
      w.posted && last
        ? dayWord(last.at)
        : w.skipped
          ? tr('Resting this week')
          : (say.post ?? (written(handOf(p)) ? tr('One post is ready') : tr('Nothing to post yet'))),
      w.posted,
    ],
    ['reply', tr('Answer one person'), w.replied ? tr('Answered one person') : (say.reply ?? tr('Someone who is asking')), w.replied],
    ['check', tr('Read the replies'), w.checked ? tr('Read them all') : tr('Answer people who wrote back'), w.checked],
  ]
  return `<section class="wkSteps">${h2(tr('To do this week'))}<ol>${rows
    .map(
      ([k, t, s, done], i) =>
        `<li>${B(
          `<i>${done ? icon('yes', 14, 2.6) : i + 1}</i><span><b>${t}</b><small>${s}</small></span>`,
          'wkStep:' + k,
          `${done ? 'done' : ''} ${k === on ? 'on' : ''}`,
        ).replace('<button', `<button ${k === on ? 'aria-current="step"' : ''}`)}</li>`,
    )
    .join('')}</ol></section>`
}
const sentRow = (p: Project, s: Project['week']['sent'][number], undo = false) =>
  row(
    placeArt(s.place),
    E(s.title || tr('Untitled')),
    [`${when(s.at)} · ${placeNames()[s.place] ?? E(s.place)}`, readingLine(p.id, channelOf(s.place), s.idea)]
      .filter(Boolean)
      .join('<br>'),
    undo ? small(tr('Not posted'), `wkUnsent:${p.id}:${s.idea}:${s.place}`, tr('Take back “I posted it”')) : '',
  )
const soFar = (p: Project) =>
  p.week.sent.length
    ? `<section>${h2(tr('So far'), p.week.sent.length > 2 ? small(tr('See all'), 'queue:' + p.id) : '')}<div>${p.week.sent
        .slice(0, 2)
        .map((s) => sentRow(p, s))
        .join('')}</div></section>`
    : ''
const basis = (p: Project, i?: Idea) =>
  i?.basis.length
    ? `<section>${h2(tr('Written from this work'))}<div class="wkBasis">${i.basis
        .map((b) =>
          B(
            `<b class="oneLine">${E(b.asked)}</b><small>${b.tool} · ${when(b.at)}</small>`,
            `evidence:${p.id}:${b.event}`,
          ),
        )
        .join('')}</div></section>`
    : ''
const thumb = (p: Project) => `<div class="wkThumb">${coverSVG(p)}</div>`
const skipIt = () => text(tr('Skip this week'), 'wkSkip')
const engine = () => ['', 'Claude Code', 'Codex'][S.R.settings.engine] ?? ''

// ---- the post ----------------------------------------------------------------

function composer(v: View, p: Project, idea: Idea) {
  const d = p.drafts[v.ch]
  const size = postUnits(d.text, v.ch)
  const ring = v.ch ? '' : ringState(size, d.limit).tone
  const handle = linked(v.ch) && accountOf(v.ch)?.handle
  return `<div class="ink"><div class="inkHead">${avatar(32)}<b>${handle ? '@' + E(handle) : tr('You')}</b><div role="group" aria-label="${tr('Where to post')}">${[1, 0]
    .map((i) => pressed(B(logoNet(i) + channels[i], 'networkTab:' + i), i === v.ch))
    .join('')}</div></div>
 <textarea class="postInput" aria-label="${tr('Post text')}" data-bind="draft" data-source="${E(p.story.source)}" data-rev="${d.rev}" maxlength="1500" placeholder="${tr('What do you want to share today?')}">${E(d.text)}</textarea>
 ${d.media ? `<div class="inkMedia">${coverSVG(p)}${B('', 'viewMedia:' + p.id, 'over', tr('View larger image'))}</div>` : ''}
 <div class="inkFoot">${idea.title ? B(I('photo') + (d.media ? tr('Remove picture') : tr('Add title picture')), 'toggleMedia') : ''}${d.media ? B(I('download') + tr('Save picture'), 'saveMedia:' + p.id) : ''}${B(I('copy') + tr('Copy'), 'copy:draft', 'gate', '', !!d.problem)}${d.undo ? B(I('undo') + tr('Undo'), 'restoreDraft') : ''}<span data-count class="${d.problem ? 'danger' : ''} ${ring}">${size} / ${d.limit}</span></div></div>
 <small class="inputWarning" data-warning>${d.text.trim() ? d.problem || '' : ''}</small>`
}
/** A measured change and a picture that would go well with the post. */
function extras(v: View, p: Project, idea: Idea) {
  const m = p.story.metric
  return `${
   m
     ? `<div class="infoBox line"><span>${E(m.quote)}</span>${small(p.comparison ? tr('Use title card') : tr('Confirm & use on card'), `compare:${p.story.source}:${m.id}`)}</div>`
     : ''
 }${idea.picture && !p.drafts[v.ch].media ? `<p class="wkHint">${I('photo')}<span>${tr('Goes well with it')}: ${E(idea.picture)}</span></p>` : ''}`
}
/** One line that says how the text should change. */
function ask(p: Project) {
  if (!p.drafts.some((d) => d.text.trim())) return ''
  if (!S.R.settings.engine)
    return `<p class="wkHint">${I('spark')}<span>${tr('Choose an AI and you can change the post by asking.')}</span>${small(tr('Choose'), 'finding:' + p.id)}</p>`
  const busy = S.R.live.writing === p.id
  const other = !!S.R.live.writing || S.R.live.picking
  return `<div class="wkAsk ${busy ? 'busy' : ''}">${I('spark')}${
    busy
      ? `<span role="status">${tr('{name} is changing it…', { name: engine() })}</span>`
      : `<input type="text" data-bind="wish" data-id="${p.id}" maxlength="300" autocomplete="off" aria-label="${tr('Change it by asking')}" placeholder="${tr('Shorter, and start with a question')}" value="${E(U.wish[p.id] ?? '')}">${B(icon('up', 16, 2), 'wkWish', 'send', tr('Change it'), other)}`
  }</div>`
}
function writing(v: View, p: Project, idea: Idea) {
  const d = p.drafts[v.ch]
  const own = idea.kind === 'own'
  const more = spare(p).length
  const place = placeOf(v.ch)
  const out = p.week.sent.some((s) => s.idea === idea.id && s.place === place)
  const direct = linked(v.ch)
  const last = lastPost(p.id, v.ch, idea.id)
  const booked = last?.state === 'scheduled'
  // Nobody was sent to the composer, so the address is offered here.
  const reply = out && !booked && !!last && !['failed', 'cancelled'].includes(last.state)
  const extra = p.week.places.filter((x) => channelOf(x) < 0)
  return frame(v, p, {
    body: `<div class="wkWhy">${tint(own ? tr('My own post') : E(idea.label), 'quiet')}${idea.why ? `<span>${E(idea.why)}</span>` : ''}</div>${composer(v, p, idea)}${
      !out && last?.state === 'failed'
        ? `<p class="wkHint bad" role="status">${I('info')}<span>${tr('It wasn’t posted')} · ${postWhy(last.error)}</span></p>`
        : ''
    }${reply ? address(p, false) : ''}${ask(p)}${extras(v, p, idea)}<div class="wkMore">${
      idea.posted ? '' : text(own ? tr('Delete') : tr('Not this story'), 'passIdea')
    }${more ? text(trn(more, 'See the other story', 'See the other stories'), 'wkNext') : ''}${own ? '' : text(tr('Write my own'), 'blankPost')}</div>`,
    side:
      steps(p, 'post') +
      basis(p, idea) +
      (extra.length ? `<section>${h2(tr('Other places'))}<div>${extra.map((x) => placeRow(p, idea, x, false)).join('')}</div></section>` : '') +
      soFar(p),
    left: p.week.posted ? '' : skipIt(),
    right: `${pale(v.ch ? tr('See the X version') : tr('See the Threads version'), 'networkTab:' + (1 - v.ch), false, 'md')}${
      out
        ? `<span class="wkOut">${icon('yes', 15, 2.4)}${booked ? tr('Scheduled') : tr('Posted')}</span>${v.idx === 'post' && stepOf(p) !== 'post' ? gold(tr('Next'), 'wkGo', false, 'md') : ''}`
        : direct
          ? B(tr('Post to {place}', { place: channels[v.ch] }), `review:${p.id}:${v.ch}`, 'gold gate', '', !!d.problem)
          : B(icon('out', 15) + tr('Open in {channel}', { channel: channels[v.ch] }), 'intent', 'gold gate', '', !!d.problem)
    }`,
  })
}
/** The composer was opened. Only the person knows whether it went up. */
function asking(v: View, p: Project) {
  const at = p.week.opened!
  const idea = p.ideas.find((i) => i.id === at.idea)
  const ch = channelOf(at.place)
  const said = ch < 0 ? (idea?.pieces[at.place]?.title ?? '') : (idea?.texts[ch as 0 | 1] ?? '')
  const name = placeNames()[at.place] ?? ''
  const media = ch >= 0 && p.idea === at.idea && p.drafts[ch as 0 | 1].media
  return frame(v, p, {
    body: `${lead(tr('Did it go up?'))}<div class="wkMini">${media ? thumb(p) : ''}<div><p>${E(said.trim().split('\n')[0] || tr('Untitled'))}</p><small>${tr('Opened in {place}, {when}', { place: name, when: when(at.at) })}</small></div></div>
 ${media ? `<p class="wkHint">${I('photo')}<span>${tr('The picture doesn’t go along by itself. Save it and add it there.')}</span>${small(tr('Save picture'), 'saveMedia:' + p.id)}</p>` : ''}
 <div class="ends start">${gold(icon('yes', 16, 2.2) + tr('I posted it'), 'wkSent')}${pale(tr('Not yet'), 'wkNotYet')}</div>${address(p, ch < 0)}`,
    side: steps(p, 'post', { post: tr('Checking whether it went up') }) + soFar(p),
  })
}
/** The product's address, to paste into the first reply. */
function address(p: Project, own: boolean) {
  const site = p.week.site
  const typed = U.site[p.id]
  return `<div class="wkBox"><b>${I('link')}${own ? tr('Add this address') : tr('Put this address in the first reply')}</b>${
    site
      ? `<div class="linkBox"><span class="oneLine">${E(site.replace(/^https:\/\//, ''))}</span>${B(I('copy') + tr('Copy'), 'wkSiteCopy', 'inkBtn')}</div><p>${own ? tr('Use the link field, or the end of the text.') : tr('A post with a link in it spreads less, so the link goes in a reply.')}</p>`
      : `<div class="linkBox"><input type="text" data-bind="site" data-id="${p.id}" maxlength="200" autocomplete="off" spellcheck="false" aria-label="${tr('Product address')}" placeholder="example.com" value="${E(typed ?? '')}">${B(tr('Save'), 'wkSite:' + p.id, 'inkBtn')}</div><p>${tr('Say where people can see your product, and you can copy it here every time.')}</p>`
  }</div>`
}

// ---- an answer to one person -------------------------------------------------

function answering(v: View, p: Project) {
  const words = p.week.search.length ? p.week.search : [(U.words[p.id] ?? '').trim()].filter(Boolean)
  const spots = ['threads', 'x', lang() === 'ko' ? 'naver' : 'reddit']
  const spotName: Record<string, string> = { threads: 'Threads', x: 'X', naver: tr('Naver cafes'), reddit: 'Reddit' }
  const post = U.asked[p.id] ?? ''
  const drafted = U.answer[p.id] ?? ''
  const busy = U.answering === p.id
  const other = !!S.R.live.writing || S.R.live.picking || !!U.answering
  const ready = post.trim().length >= 10
  const find = `<div class="wkSpots">${spots
    .map((s, i) =>
      B(
        `${s === 'threads' || s === 'x' ? logoNet(channelOf(s)) : I('search')}<span><b>${spotName[s]}</b><small class="oneLine">${E(words[i % Math.max(1, words.length)] ?? '')}</small></span>${icon('out', 15)}`,
        `wkSeek:${s}:${i % Math.max(1, words.length)}`,
        '',
        '',
        !words.length,
      ),
    )
    .join('')}</div>`
  return frame(v, p, {
    body: `${lead(
      tr('Find someone who is asking'),
      p.week.search.length
        ? tr('The words are filled in. A press opens the newest posts in your browser.')
        : tr('Write what someone with this problem would say, then open the newest posts.'),
    )}${
      p.week.search.length
        ? ''
        : `<input type="text" data-bind="words" data-id="${p.id}" maxlength="60" autocomplete="off" aria-label="${tr('Words to look for')}" placeholder="${tr('Words to look for')}" value="${E(U.words[p.id] ?? '')}">`
    }${find}
 <label class="wkPaste"><span>${tr('Paste the post you want to answer')}</span><textarea data-bind="asked" data-id="${p.id}" maxlength="2000" rows="3" placeholder="${tr('Copy what they wrote and paste it here.')}">${E(post)}</textarea></label>${
   drafted || busy
     ? `<div class="ink ${busy ? 'busy' : ''}">${busy ? `<p role="status">${tr('{name} is writing an answer…', { name: engine() })}</p>` : `<textarea class="postInput short" data-bind="answer" data-id="${p.id}" maxlength="500" aria-label="${tr('My answer')}">${E(drafted)}</textarea><div class="inkFoot"><span data-count>${drafted.length} / 500</span></div>`}</div><p class="wkNote">${tr('The first answer leaves out the product’s name and link. Tell them when they ask.')}</p>`
     : ''
 }`,
    side: steps(p, 'reply', { reply: tr('Doing this now') }) + basis(p),
    left: p.week.posted ? text(tr('That’s it for this week'), 'wkSkip') : skipIt(),
    right: p.week.replied
      ? `<span class="wkOut">${icon('yes', 15, 2.4)}${tr('Answered')}</span>${gold(tr('Next'), 'wkGo', false, 'md')}`
      : drafted
        ? `${pale(I('spark') + tr('Write it another way'), 'wkAnswer:again', busy || other, 'md')}${
            U.copied === p.id
              ? `${pale(I('copy') + tr('Copy again'), 'wkAnswerCopy', false, 'md')}${gold(icon('yes', 16, 2.2) + tr('I answered'), 'wkReplied', false, 'md')}`
              : gold(I('copy') + tr('Copy the answer'), 'wkAnswerCopy', busy, 'md')
          }`
        : `${pale(tr('I already answered someone'), 'wkReplied', false, 'md')}${gold(I('spark') + tr('Write an answer'), 'wkAnswer', !ready || other || !S.R.settings.engine, 'md gateAsk')}`,
  })
}

// ---- the replies ---------------------------------------------------------------

function checking(v: View, p: Project) {
  const lately = p.week.sent.slice(0, 3)
  return frame(v, p, {
    body: `${lead(
      tr('See who wrote back'),
      tr('Open the place you posted in. If someone replied, answer them there.'),
    )}<div>${
      lately
        .map((s) =>
          row(
            placeArt(s.place),
            E(s.title || tr('Untitled')),
            `${when(s.at)} · ${placeNames()[s.place] ?? ''}`,
            channelOf(s.place) >= 0 ? pale(icon('out', 15) + tr('Open replies'), 'wkReplies:' + s.place, false, 'sm') : '',
          ),
        )
        .join('') || `<div class="infoBox none">${tr('Nothing went out yet, so there are no replies to read.')}</div>`
    }</div>`,
    side: steps(p, 'check') + eight(p),
    left: p.week.checked ? '' : text(tr('That’s it for this week'), 'wkSkip'),
    right: p.week.checked
      ? gold(tr('Next'), 'wkGo', false, 'md')
      : gold(icon('yes', 16, 2.2) + tr('I read them'), 'wkChecked', !p.week.posted, 'md'),
  })
}

// ---- the end of a week, and a week with nothing -------------------------------

/** The bug on its way to a flag. */
const walk = `<svg viewBox="0 0 640 120" preserveAspectRatio="xMidYMax slice" shape-rendering="crispEdges" aria-hidden="true"><path d="M0 104h640v16H0z" fill="#f0bd2c"/><path d="M70 32h6v6h-6zM64 38h6v6h-6zM76 38h6v6h-6zM70 44h6v6h-6zM560 22h6v6h-6zM554 28h6v6h-6zM566 28h6v6h-6zM560 34h6v6h-6z" fill="#fffdf4"/><path d="M430 84h60v20h-60zM450 64h60v40h-60z" fill="#e3a91c"/><path d="M478 24h4v40h-4z" fill="#211e19"/><path d="M482 24h30v18h-30z" fill="#d8431f"/><g transform="translate(286 48) scale(2.8)"><path d="${bugPath}" fill="#211e19"/><path d="M6 8h5v5H6zM13 8h5v5h-5z" fill="#fffef5"/><path d="M9 9.5h2v2H9zM16 9.5h2v2h-2z" fill="#211e19"/></g></svg>`
function eight(p: Project) {
  const n = p.week.weeks.filter(Boolean).length
  return `<section>${h2(tr('The last 8 weeks'))}<div class="wkWeeks" aria-hidden="true">${p.week.weeks
    .map((on) => `<i class="${on ? 'on' : ''}"></i>`)
    .join('')}</div><p class="wkNote">${trn(n, 'You told people in {n} of 8 weeks. Missing some is fine.', 'You told people in {n} of 8 weeks. Missing some is fine.')}</p></section>`
}
const nextProduct = (p: Project) => products().find((x) => x.id !== p.id && x.week.left)
function finished(v: View, p: Project) {
  const w = p.week
  const rest = w.skipped && !w.posted
  const other = nextProduct(p)
  return frame(v, p, {
    body: `<div class="wkDone"><div><h2>${rest ? tr('{name} rests this week', { name: E(p.name) }) : tr('{name} is done for this week', { name: E(p.name) })}</h2><p>${S.R.picks.on ? tr('The next post is written next week. Until then, just build.') : tr('Until next week, just build.')}</p></div>${walk}</div>${
      w.sent.length
        ? `${h2(tr('What went out'), w.sent.length > 3 ? small(tr('See all'), 'queue:' + p.id) : '')}<div>${w.sent
            .slice(0, 3)
            .map((s) => sentRow(p, s))
            .join('')}</div>`
        : ''
    }`,
    side: steps(p, 'done') + eight(p),
    left: w.skipped ? text(rest ? tr('Post after all') : tr('Keep going this week'), 'wkResume') : '',
    right: other
      ? `<span class="wkNext">${tr('{name}: {left}', { name: E(other.name), left: standing(other) })}</span>${gold(tr('Go'), 'home:' + other.id, false, 'md')}`
      : '',
  })
}
/** No post to show, and why. */
function empty(v: View, p: Project) {
  const k = S.R.picks
  const reading = S.R.live.picking || S.R.live.writing === p.id
  // Read, and nothing in it was worth a post.
  const quiet = !reading && k.on && !k.error && p.week.read > 0
  const again = (word: string) => gold(word, 'wkLook', S.R.live.scanning || reading, 'md')
  const box = (title: string, line: string, act = '', cl = '') =>
    `<div class="wkQuiet ${cl}" role="status">${critter('#211e19', cl ? 0 : -1)}<div><h2>${title}</h2><p>${line}</p>${act ? `<div class="ends start">${act}</div>` : ''}</div></div>`
  const said = reading
    ? box(tr('Reading this week’s work'), tr('It takes about a minute. You can keep working.'), '', 'busy')
    : !k.on
      ? box(tr('Reading is off'), tr('Turn it on and AI looks once a day for something worth a post.'), gold(tr('Turn it on'), 'pickOn', !S.R.settings.engine, 'md'))
      : k.error
        ? box(tr('Couldn’t look for a post'), E(k.error), again(tr('Try again')))
        : !p.week.read
          ? box(tr('Not read yet'), tr('It reads the past week once a day, when there is new work.'), again(tr('Look now')))
          : box(
              tr('Better not to post this week’s work'),
              [E(p.week.none) || tr('There was nothing people outside would want to read.'), heldLine(k.held)].filter(Boolean).join(' '),
            )
  const rows: [string, string, string, string][] = [
    [I('bubble'), tr('Answer one person'), tr('Five minutes is enough'), pale(tr('Find someone'), 'wkStep:reply', false, 'sm')],
    [
      I('clock'),
      tr('Look at earlier work'),
      tr('There may be a story you never told'),
      pale(tr('Find one'), 'wkEarlier', reading || !k.on || S.R.live.scanning, 'sm'),
    ],
    [I('pen'), tr('Write my own'), tr('When there is something you want to say'), pale(tr('Write'), 'blankPost', false, 'sm')],
  ]
  return frame(v, p, {
    body: `${said}${reading ? '' : `${h2(tr('What you can do instead'))}<div>${rows.map(([a, t, s, b]) => row(a, t, s, b)).join('')}</div>`}`,
    side: steps(p, quiet ? 'reply' : 'post', {
      post: reading ? tr('Looking for one') : quiet ? tr('Resting this week') : tr('Nothing to post yet'),
      reply: quiet ? tr('Better than a post now') : undefined,
    }) + soFar(p),
    left: reading ? '' : skipIt(),
  })
}
const heldLine = (n: number) =>
  n
    ? trn(
        n,
        '{n} idea was left out because the record didn’t back it up.',
        '{n} ideas were left out because the record didn’t back them up.',
      )
    : ''

// ---- the week something came out ------------------------------------------------

/** One place for one story: written yet or not, posted yet or not. */
function placeRow(p: Project, i: Idea, place: string, big: boolean) {
  const out = p.week.sent.some((s) => s.idea === i.id && s.place === place)
  const ch = channelOf(place)
  const ready = ch >= 0 ? !!i.texts[ch as 0 | 1].trim() : !!i.pieces[place]
  const busy = U.piecing === `${p.id}:${place}`
  const act = out
    ? `<span class="wkOut">${icon('yes', 15, 2.4)}${tr('Posted')}</span>`
    : busy
      ? `<span class="wkOut busy" role="status">${tr('Writing…')}</span>`
      : ready
        ? (big ? gold : pale)(icon('out', 15) + tr('Read and open'), `wkAt:${place}`, false, 'sm')
        : pale(I('spark') + tr('Write for it'), `wkPiece:${place}`, !!U.piecing || !!S.R.live.writing || !S.R.settings.engine, 'sm')
  return row(placeArt(place), placeNames()[place], placeForm()[place], act)
}
function launch(v: View, p: Project, i: Idea) {
  const w = p.week
  const name = E(p.name)
  const extra = w.places.filter((x) => channelOf(x) < 0)
  const all = ['threads', 'x', ...extra]
  const n = all.filter((x) => (channelOf(x) >= 0 ? i.texts[channelOf(x) as 0 | 1].trim() : i.pieces[x])).length
  const first = all.find((x) => !w.sent.some((s) => s.idea === i.id && s.place === x))
  const rest = others().filter((x) => !extra.includes(x))
  return frame(v, p, {
    title: w.release ? tr('{name} {version} came out this week', { name, version: E(w.release) }) : undefined,
    line: w.release ? tr('Changed after your release') : undefined,
    body: `${lead(
      trn(n, 'Written for {n} place', 'Written for {n} places'),
      tr('A press opens the page to write on, with the text ready. One place a day is fine too.'),
    )}<div>${all.map((x) => placeRow(p, i, x, x === first)).join('')}</div>${
      rest.length
        ? `<div class="wkAdd"><span>${tr('Tell people in another place')}</span>${rest
            .slice(0, U.adding ? 9 : 3)
            .map((x) => small(icon('add', 13, 2) + placeNames()[x], `wkPlace:${p.id}:${x}`))
            .join('')}${!U.adding && rest.length > 3 ? text(tr('Other places'), 'wkAdding') : ''}</div>`
        : ''
    }${info(tr('Each place wants its own words. Threads starts with the problem, and places for developers with what it does.'))}`,
    side: `${
      w.changes.length
        ? `<section>${h2(tr('What changed'))}<ul class="wkList">${w.changes.map((x) => `<li>${E(x)}</li>`).join('')}</ul></section>`
        : ''
    }<section>${h2(tr('When this is over'))}<p class="wkNote">${tr('Next week goes back to one post and one answer.')}</p>${small(tr('This is no launch week'), 'wkPlain')}</section>${basis(p, i)}${soFar(p)}`,
    left: w.posted ? '' : skipIt(),
  })
}
/** What was written for a place with its own form. */
function piece(v: View, p: Project, i: Idea, place: string) {
  const x = i.pieces[place]
  const name = placeNames()[place]
  const busy = U.piecing === `${p.id}:${place}`
  return frame(v, p, {
    body: `${text(icon('prev', 14, 2) + tr('Back to this week'), 'wkGo')}${lead(name, placeForm()[place])}${
      busy || !x
        ? `<div class="ink busy"><p role="status">${busy ? tr('{name} is writing it for this place…', { name: engine() }) : tr('Nothing written for this place yet.')}</p></div>`
        : `<div class="ink piece"><div><small>${tr('Title')}</small>${B(I('copy') + tr('Copy'), `wkPieceCopy:${place}:title`)}</div><b>${E(x.title)}</b><div><small>${tr('Text')}</small>${B(I('copy') + tr('Copy'), `wkPieceCopy:${place}:body`)}</div><p>${E(x.body)}</p></div><p class="wkNote">${tr('Change what’s off over there, before you post it.')}</p>`
    }${address(p, true)}`,
    side: steps(p, 'post') + basis(p, i),
    right: `${pale(I('spark') + (x ? tr('Write it again') : tr('Write for it')), 'wkPiece:' + place, busy || !!U.piecing || !!S.R.live.writing || !S.R.settings.engine, 'md')}${x ? gold(icon('out', 15) + tr('Copy it and open {place}', { place: name }), 'wkPieceOpen:' + place, busy, 'md') : ''}`,
  })
}

// ---- choosing products, and what each one is -----------------------------------

/** Folders with work in them, the latest first. One that holds many others
 * is no product, so it comes last. */
function candidates() {
  const parts = new Set(S.R.projects.flatMap((p) => p.near.filter((n) => n.on).map((n) => n.id)))
  const rows = S.R.found.filter((f) => (f.on || !hiddenCandidate(f.path)) && !parts.has(f.id))
  const at = (f: { path: string }) => f.path.replaceAll('\\', '/') + '/'
  const rank = rows.map((f) => ({
    f,
    many: rows.filter((o) => o !== f && at(o).startsWith(at(f))).length > 12,
  }))
  return rank.sort((a, b) => Number(a.many) - Number(b.many) || b.f.last - a.f.last)
}
const engines = () =>
  segment(
    tr('Which AI reads and writes'),
    ['Claude Code', 'Codex'].map((n, i) => [
      n + (S.R.live.writers[i] ? '' : ' · ' + tr('not installed')),
      'engineOf:' + (i + 1),
      S.R.settings.engine === i + 1,
    ]),
  )
function chooser(v: View, ticked: string[]) {
  const all = candidates()
  const few = 8
  const shown = U.every ? all : all.filter(({ f }, i) => i < few || ticked.includes(f.id))
  const known = new Map(products().map((p) => [p.path, p.about]))
  const card = ({ f, many }: (typeof all)[number]) => {
    const on = ticked.includes(f.id)
    const ago = !f.last ? '' : dayOf(S.R.now) <= dayOf(f.last) ? tr('Worked on today') : tr('Worked on {when}', { when: when(f.last) })
    return B(
      `<i class="tick">${on ? icon('yes', 14, 2.8) : ''}</i><span class="grow"><b>${E(f.name)}</b><small>${ago}</small><em>${many ? tr('Holds many projects. Choose the ones inside it.') : E(known.get(f.path) || f.path)}</em></span>`,
      'postPick:' + f.id,
      'pickCard',
      E(f.name),
    ).replace('<button', `<button role="checkbox" aria-checked="${on}"`)
  }
  const n = ticked.length
  const agreed = S.R.picks.on
  const can = S.R.live.writers.some(Boolean)
  return boardShell(
    v,
    `<section class="page tab weekly"><div class="wkLead big"><h1>${tr('Which products do you want to tell people about?')}</h1><p>${tr('These are the projects worked on at this {machine}. AI reads the ones you choose and writes what each one is.', { machine: machine() })}</p></div><div class="pickCards">${
      shown.map(card).join('') ||
      `<div class="infoBox none">${S.R.live.scanning ? tr('Looking for session history…') : tr('No folders with recent work were found.')}</div>`
    }</div><div class="ends start">${shown.length < all.length ? pale(tr('Show all {n}', { n: all.length }), 'postEvery', false, 'md') : ''}${pale(I('folder') + tr('Find another project'), 'addFolder', false, 'md')}</div>${
      agreed
        ? ''
        : `<div class="wkAgree"><div><b>${tr('Which AI reads and writes')}</b>${engines()}${can ? '' : `<small>${tr('Install Claude Code or Codex and sign in once, then come back.')}</small>`}</div><p>${tr('When you start, the AI you chose gets the notes of these projects, such as README and CLAUDE.md, and what you asked for and what came of it in the last seven days, once a day when there is new work. Paths, e-mail addresses and keys are hidden first. It never gets code or raw sessions, it runs on your own account, and you can stop it any time.')}</p>${text(tr('Start without AI and write my own'), 'wkOwnOnly')}</div>`
    }</section>`,
    {
      name: tr('Choose products'),
      foot: `<div class="wkFootNote">${tr('Projects you don’t choose aren’t read for posts.')}</div><div class="ends">${
        U.choose && products().length ? pale(tr('Cancel'), 'postBack', false, 'md') : ''
      }${gold(!n ? (agreed ? tr('Save') : tr('Start')) : agreed ? trn(n, 'Save {n} product', 'Save {n} products') : trn(n, 'Start with {n} product', 'Start with {n} products'), 'wkStart', !n || (!agreed && !S.R.settings.engine), 'md')}</div>`,
    },
  )
}
/** Repositories to count to a product: what the person ticked, or before they
 * agree the ones that look like parts of it. */
const joins = (p: Project) => p.near.filter((n) => (S.R.picks.on ? n.on : (U.parts[p.id + ':' + n.id] ?? true)))
export const joining = () =>
  products().flatMap((p) =>
    joins(p)
      .filter((n) => !n.on)
      .map((n) => [p.id, n.id]),
  )
const line = (label: string, body: string, note = '') =>
  `<div class="setLine"><b>${label}</b><div>${body}${note ? `<small>${note}</small>` : ''}</div></div>`
const introBox = (p: Project) => {
  const words = aboutOf(p)
  const fresh = words.trim() !== p.about.trim()
  const reading = U.intro === p.id
  return `<label class="labeled"><span class="srOnly">${tr('What is it, and who is it for?')}</span><textarea data-bind="about" data-id="${p.id}" maxlength="600" rows="4" placeholder="${tr('A tool that turns a script into a short video, for people who don’t edit. Still being made.')}">${E(words)}</textarea></label><div class="ends start">${fresh || !p.about ? gold(tr('Save'), 'aboutSave:' + p.id, !words.trim(), 'sm') : ''}${pale(I('spark') + (reading ? tr('Looking at the project…') : words.trim() ? tr('Write it again with AI') : tr('Write it with AI')), 'introduce:' + p.id, !!U.intro || !S.R.settings.engine, 'sm')}</div>`
}
/** The one sheet of a product. */
function sheet(v: View, p: Project) {
  const w = p.week
  const set = S.R.settings
  const name = E(p.name)
  const tone = w.tone ?? set.style
  const tones = [...toneOptions(), tr('Like my posts')]
  const off = (x: string) => !w.places.includes(x)
  const avoid = U.avoid[p.id] ?? w.avoid
  const k = S.R.picks
  const state = S.R.live.picking
    ? tr('Reading this week’s work…')
    : k.error
      ? E(k.error)
      : w.read
        ? tr('Last read {when}', { when: when(w.read) })
        : tr('It reads once a day, and only when there is new work.')
  return boardShell(
    v,
    `<section class="page tab weekly">${text(icon('prev', 14, 2) + tr('Back to this week'), 'home:' + p.id)}<h1>${tr('{name} settings', { name })}</h1><div class="setSheet">${line(
      tr('What it is'),
      introBox(p),
      tr('Posts are written from this. Change what’s off.'),
    )}${line(
      tr('Address'),
      `<div class="linkBox"><input type="text" data-bind="site" data-id="${p.id}" maxlength="200" autocomplete="off" spellcheck="false" aria-label="${tr('Product address')}" placeholder="example.com" value="${E(U.site[p.id] ?? w.site.replace(/^https:\/\//, ''))}">${B(tr('Save'), 'wkSite:' + p.id, 'inkBtn')}</div>`,
      tr('You get it to copy each time you post.'),
    )}${line(
      tr('Goal now'),
      segment(
        tr('Goal now'),
        goalNames()
          .slice(1)
          .map((t, i) => [t, `wkGoal:${p.id}:${i + 1}`, w.goal === i + 1]),
      ),
      tr('When a new version is deployed, that week changes by itself.'),
    )}${line(
      tr('Tone'),
      `${segment(
        tr('Tone'),
        tones.map((t, i) => [t, `wkTone:${p.id}:${i}`, tone === i]),
      )}${
        tone === 3
          ? `<label class="labeled"><span class="srOnly">${tr('A post of mine to follow')}</span><textarea data-bind="voice" maxlength="600" rows="4" placeholder="${tr('Paste something you wrote in your usual voice')}">${E(set.voice)}</textarea></label>`
          : ''
      }`,
      tone === 3 ? tr('The sample goes only to the AI you chose, and every product shares it.') : '',
    )}${line(
      tr('Where to post'),
      `<div class="wkPlaces"><span>${logoNet(1)}Threads</span><span>${logoNet(0)}X</span>${w.places
        .filter((x) => channelOf(x) < 0)
        .map((x) => B(`${placeNames()[x]}${icon('no', 12, 2.2)}`, `wkPlace:${p.id}:${x}:off`, 'on', tr('Take {place} off', { place: placeNames()[x] })))
        .join('')}${
        U.adding
          ? others()
              .filter(off)
              .map((x) => small(icon('add', 13, 2) + placeNames()[x], `wkPlace:${p.id}:${x}`))
              .join('')
          : small(icon('add', 13, 2) + tr('Add'), 'wkAdding')
      }</div>`,
      tr('No sign-in needed. The page to write on opens with the text ready.'),
    )}${line(
      tr('Words to keep out'),
      `<div class="linkBox"><input type="text" data-bind="avoid" data-id="${p.id}" maxlength="200" autocomplete="off" aria-label="${tr('Words to keep out')}" placeholder="${tr('version numbers, client names')}" value="${E(avoid)}">${B(tr('Save'), 'wkAvoid:' + p.id, 'inkBtn')}</div>${
        w.passed.length ? pale(U.passed ? tr('Hide') : trn(w.passed.length, 'See {n} story I turned down', 'See {n} stories I turned down'), 'wkPassed', false, 'sm') : ''
      }${
        U.passed
          ? `<div>${w.passed.map((t, i) => row('', E(t), '', small(tr('Allow again'), `wkForgive:${p.id}:${i}`))).join('')}</div>`
          : ''
      }`,
      tr('Separate them with commas.'),
    )}${line(
      tr('AI that reads and writes'),
      `${engines()}${switchRow(tr('Look for a post once a day'), k.on ? 'pickOff' : 'pickOn', k.on, state, !k.on && (!set.engine || !p.about))}${k.on && p.about ? small(tr('Read it now'), 'wkLook:' + p.id) : ''}`,
      tr('It gets your requests of the last seven days, what the tool reported and what is on this sheet. Paths, e-mail addresses and keys are hidden first, and code and raw sessions are never sent.'),
    )}${line(
      tr('On my phone'),
      switchRow(
        tr('Show this product in the phone app'),
        `mark:${p.id}:sync`,
        p.sync,
        S.social.account.available && !signedIn()
          ? B(tr('Sign in to Vibemon first'), 'pref:account', 'link')
          : tr('The post, what is left this week and a summary of the work go to your phone.'),
        !p.sync && !signedIn(),
      ),
      tr('What you mark there comes back here within a few minutes.'),
    )}${
      p.near.length
        ? line(
            tr('Folders in it'),
            p.near.map((n) => switchRow(E(n.name), `partPick:${p.id}:${n.id}`, joins(p).includes(n), E(n.path))).join(''),
          )
        : ''
    }${line(
      tr('Also'),
      `<div class="ends start">${small(tr('Social accounts'), 'channels')}${small(tr('Direction by account'), 'direction')}${small(tr('Change products'), 'postProjects')}</div>`,
    )}</div></section>`,
    { name: tr('{name} settings', { name }) },
  )
}
/** Nothing can be written before it is known what the product is. */
function unknown(v: View, p: Project) {
  return frame(v, p, {
    line: '',
    body: U.intro
      ? `<div class="wkQuiet busy" role="status">${critter('#211e19')}<div><h2>${tr('Reading about {name}', { name: E(p.name) })}</h2><p>${tr('AI is writing what it is from the project’s notes. Then it looks at this week’s work.')}</p></div></div>`
      : `${lead(tr('What is {name}, and who is it for?', { name: E(p.name) }), tr('Posts are written from this, so say it in a line or two.'))}${introBox(p)}`,
    side: steps(p, 'post', { post: tr('After you say what it is') }),
  })
}

// ---- the pages -------------------------------------------------------------------

export function week(v: View): string {
  const ticked = choosing()
  if (ticked) return chooser(v, ticked)
  const p = productAt(v.p)
  if (!p) return chooser(v, [])
  v.p = p.id
  const i = handOf(p)
  const has = !!i && (written(i) || i.kind === 'own')
  if (!p.about.trim() && !has) return unknown(v, p)
  if (p.week.opened && !v.idx) return asking(v, p)
  if (v.idx.startsWith('at-') && has) return piece(v, p, i, v.idx.slice(3))
  if (p.week.launch && !p.week.skipped && has && written(i) && !v.idx) return launch(v, p, i)
  const at = v.idx || stepOf(p)
  if (at === 'reply') return answering(v, p)
  if (at === 'check') return checking(v, p)
  if (at === 'done') return finished(v, p)
  return has ? writing(v, p, i) : empty(v, p)
}
export function finding(v: View) {
  const ticked = choosing()
  const p = productAt(v.p)
  if (ticked || !p) return chooser(v, ticked ?? [])
  v.p = p.id
  return sheet(v, p)
}
/** Everything that went out, with what is still on its way. */
export function sentPage(v: View) {
  const p = productAt(v.p)
  const list = S.social.posts.filter((x) => ['queued', 'scheduled', 'publishing'].includes(x.state))
  const rows = (posts: typeof list) => posts
    .map((x) => {
      const ch = x.channel === 'x' ? 0 : 1
      const [name, tone] = stateNames()[x.state] || [tr('Needs a look'), '']
      const at = x.scheduledAt
      return `<div class="wkRow" data-post="${E(x.id)}">${placeArt(x.channel)}<div class="grow"><b>${channels[ch]}</b><small>${[at ? stamp(at) : '', x.state === 'failed' ? postWhy(x.error) : ''].filter(Boolean).join(' · ')}</small></div>${tint(name, tone === 'red' ? 'bad' : 'wait')}${x.state === 'scheduled' ? small(tr('Cancel'), 'snsCancel:' + x.id, tr('Cancel post')) : ''}</div>`
    })
    .join('')
  const coming = rows(list)
  const refused = rows(refusedPosts())
  const sent = p?.week.sent ?? []
  return boardShell(
    v,
    `<section class="page tab weekly">${p ? text(icon('prev', 14, 2) + tr('Back to this week'), 'home:' + p.id) : ''}<h1>${tr('What went out')}</h1><div class="setSheet">${refused ? h2(tr('Couldn’t be posted')) + `<div>${refused}</div>` : ''}${coming ? h2(tr('On its way')) + `<div>${coming}</div>` : ''}${
      sent.length
        ? `${h2(p ? E(p.name) : '')}<div>${sent.map((s) => sentRow(p!, s, true)).join('')}</div>`
        : `<div class="infoBox none">${tr('Nothing posted yet.')}</div>`
    }${info(tr('For posts sent from here to a connected account, views and likes are shown once after a day and once after 7 days.'))}</div></section>`,
    { name: tr('What went out') },
  )
}
