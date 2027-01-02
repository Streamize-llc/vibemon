// The first thing on the content tab: a scene that shows what it does by
// letting the person do it, and after it the place to connect a channel. The
// scene is seen once and can be opened again. Nothing is read, sent or turned
// on here.
import { I } from '../art'
import { B, E, S, channels, logoNet, type View } from '../kit'
import { quiet } from '../buddy/motion'
import { lang, tr } from '../i18n'
import { accountOf, linkHelp, linked, net, signedIn } from '../social'
import { icon } from './art'
import { boardShell, gold, pale } from './shell'
import { U } from './state'
import './intro.css'

/** What the scene is drawn into. It keeps its own content: `morph` leaves
 * whatever is inside `data-own` alone. */
export function introPage(v: View): string {
  const title = tr('Great at building.\nStuck on telling people?')
  return boardShell(
    v,
    `<section class="itStage" data-own data-key="intro-${lang()}"><div class="itUi"><div class="itSay" aria-live="polite"><h1 data-said="${E(title)}">${title
      .split('\n')
      .map((l) => `<span><b>${l}</b></span>`)
      .join(' ')}</h1><p></p></div><div class="itKeys"></div><div class="itActs"></div></div><p class="itNote">${tr('The products and posts here are examples.')}</p><div class="itTop"><button type="button" class="itSound" hidden>${tr('Turn sound on')}</button>${B(tr('Skip'), 'ctMet', 'itSkip')}</div></section>`,
    { flush: true, name: tr('Content') },
  )
}

let now: { at: HTMLElement; end: () => void } | null = null
/** Starts the scene when its place is on the page, and ends it once it is not.
 * Called after every drawing. */
export function playIntro(leave: () => void) {
  const at = document.querySelector<HTMLElement>('.itStage')
  if (now && now.at !== at) {
    now.end()
    now = null
  }
  if (!at || now) return
  const mine = { at, end: () => {} }
  now = mine
  const calm = quiet()
  const plain = async () => {
    mine.end()
    const { open } = await import('./intro/plain')
    if (now === mine) mine.end = open(at, { calm, done: leave })
  }
  void import('./intro/stage')
    .then(({ open }) => {
      if (now !== mine) return
      mine.end = open(at, { calm, done: leave, lost: () => void plain(), sound: [tr('Turn sound on'), tr('Turn sound off')] })
    })
    .catch(plain)
}

// ---- the channel ----------------------------------------------------------------

/** What an account does once it is connected, in the order people ask. */
const points = () =>
  [
    [icon('out', 18), tr('What you say yes to goes up from here')],
    [icon('yes', 18, 2), tr('Nothing goes up on its own')],
    [I('lock'), tr('You sign in at the channel itself. Vibemon never gets your password.')],
  ]
    .map(([art, text]) => `<li>${art}<span>${text}</span></li>`)
    .join('')
const open = (ch: number) => !!accountOf(ch) && accountOf(ch)?.state !== 'unavailable'
/** An account that can be connected right here. Threads stands first. */
function channel(ch: number) {
  const s = S.social
  const name = channels[ch]
  const busy = s.linking === net[ch]
  const ready = signedIn() && s.server !== 'closed'
  const words = accountOf(ch)?.state === 'needs_reconnect' ? tr('Reconnect {place}', { place: name }) : tr('Connect {place}', { place: name })
  const act = linked(ch)
    ? `<b class="itLinked">${icon('yes', 18, 2.4)}${tr('{account} is connected', { account: E(accountOf(ch)?.handle || name) })}</b>`
    : busy
      ? pale(tr('Stop'), 'snsLinkStop', false, 'md')
      : B(words, (ready ? 'snsLink:' + net[ch] : 'connect:' + ch), 'itGo', '', !s.account.available)
  const below = busy
    ? `${tr('Finish connecting the account in your browser.')} ${linkHelp()}`
    : s.server === 'offline' && signedIn()
      ? tr("The server isn't connected yet. Connecting and posting work once it's up.")
      : ''
  return `<article class="itChannel" data-net="${net[ch]}"><header><i>${logoNet(ch)}</i><div><h2>${name}</h2><p>${[tr('Words'), tr('Words, pictures and short videos'), tr('Pictures and reels')][ch]}</p></div></header><ul>${points()}</ul><div class="itAct">${act}${below ? `<p role="status">${below}</p>` : ''}</div></article>`
}
const notYet = () =>
  `<article class="itChannel later" data-net="instagram"><header><i>${logoNet(2)}</i><div><h2>Instagram</h2><p>${tr('Pictures and reels')}</p></div></header><p>${tr('Connecting isn’t open yet. Until then, take the finished file and post it yourself.')}</p><div class="itAct"><span class="itSoon">${tr('Coming soon')}</span></div></article>`
export function channelPage(v: View): string {
  const places = [1, 2, 0].filter((ch) => ch === 1 || open(ch))
  const mine = [tr('YouTube Shorts'), 'TikTok', ...(open(0) ? [] : ['X']), ...(lang() === 'ko' ? [tr('Naver blog')] : [])]
  return boardShell(
    v,
    `<section class="page tab ct"><div class="ctHead"><div><h1>${tr('Where do you want to post?')}</h1><p>${tr('One is enough to begin with. You can add more later.')}</p></div></div><div class="itChannels">${places.map(channel).join('')}${open(2) ? '' : notYet()}</div><div class="itMine"><h2>${tr('Places you post to yourself')}</h2><p>${tr('The file and the words are made ready. You only put them up.')}</p><ul>${mine.map((name) => `<li>${name}</li>`).join('')}</ul></div></section>`,
    {
      name: tr('Connect a channel'),
      foot: `<div>${introAgain()}</div><div class="ends">${places.some(linked) ? gold(tr('Next'), 'content', false, 'md') : pale(tr('Go on without a channel'), 'content', false, 'md')}</div>`,
    },
  )
}
export const introAgain = () => B(tr('See the intro again'), 'ctIntro', 'textBtn')
/** The scene opens the content tab once, for those who have not begun, and
 * whenever it is asked for. */
export const introOpen = (v: View) => !v.idx && (U.ct.intro || !(S.R.picks.met || S.R.picks.on || S.R.picks.agreed))
