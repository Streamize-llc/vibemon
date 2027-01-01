// The Vibemon account, social accounts, review-before-posting and post history
// screens. Everything here is drawn from what the native side reports; no
// token reaches a screen.
import { I, avatar } from './art'
import { tr } from './i18n'
import {
  E,
  S,
  block,
  btn,
  byProject,
  channels,
  empty,
  line,
  logoNet,
  machine,
  note,
  seg,
  toggle,
} from './kit'
import type { View } from './kit'
import type { Project, SnsAccount, SnsPost, SnsReading } from './types'

type Page = { body: string; foot?: string; action?: string; right?: string }

/** Draft slot to server name: 0 is X, 1 Threads. 2, Instagram, has no drafts. */
export const net = ['x', 'threads', 'instagram'] as const
export const signedIn = () => S.social.account.signedIn
export const accountOf = (ch: number): SnsAccount | undefined =>
  S.social.accounts.find((a) => a.channel === net[ch])
export const linked = (ch: number) => signedIn() && accountOf(ch)?.state === 'linked'
/** The title picture the person put on this post goes up with it. */
export const withPicture = (p: Project, ch: number) => p.drafts[ch].media && linked(ch) && !!accountOf(ch)?.media
export const sendingNow = (id: number, ch: number) => S.social.sending === `${id}:${ch}`

export const secretNote = () =>
  tr(
    'Tokens stay with Tellscene; Vibemon never receives them. Disconnecting also cancels your scheduled posts.',
  )

/** One short label per account state, as the screens show it. */
export function accountLabel(ch: number) {
  const s = S.social
  if (!s.account.available) return tr('Not available in this build')
  if (!s.account.signedIn) return tr('Not signed in')
  if (s.linking === net[ch]) return tr('Finish connecting in your browser')
  if (s.server === 'offline') return tr('Server not connected yet')
  if (s.server === 'closed') return tr("This account isn't open yet")
  const a = accountOf(ch)
  switch (a?.state) {
    case 'linked':
      return a.handle ? tr('Connected as @{handle}', { handle: E(a.handle) }) : tr('Connected')
    case 'needs_reconnect':
      return tr('Reconnect needed')
    case 'testers_only':
      return tr('Testers only for now')
    case 'unavailable':
      return tr("Can't be connected yet")
    default:
      return tr('Not linked')
  }
}
export const usage = (a?: SnsAccount) =>
  a && a.state === 'linked' && a.dailyLimit
    ? ' · ' + tr('{used} / {limit} today', { used: a.usedToday, limit: a.dailyLimit })
    : ''

/** The Vibemon account row: settings and the SNS page share it. */
export function accountRow() {
  const a = S.social.account
  if (!a.available)
    return line(tr('Vibemon account'), tr("Sign-in isn't available in this build"), 'channels', 'person')
  if (a.waiting)
    return (
      line(tr('Vibemon account'), tr('Finish signing in from your browser'), 'loginStop', 'person', I('x')) +
      `<small class="hint">${tr("If you don't finish within 5 minutes, you'll need to try again.")}</small>`
    )
  if (a.signedIn)
    return line(
      E(a.name || tr('Vibemon account')),
      E(a.email) + ' · ' + tr('Signed in'),
      'logoutAsk',
      'person',
      `<span class="jumplink">${tr('Sign out')}</span>`,
    )
  return (
    line(tr('Vibemon account'), tr('Not signed in'), 'channels', 'person') +
    // GitHub login stays hidden until it is turned on in the Vibemon Supabase
    // project (it answers "provider is not enabled" today). The app side
    // (Provider::Github, login:github) is kept for that day.
    btn(tr('Sign in with Google'), 'login:google', 'globe', 'pale')
  )
}
export const accountSub = () =>
  !S.social.account.available
    ? tr('Unavailable')
    : S.social.account.signedIn
      ? E(S.social.account.name || tr('Signed in'))
      : tr('Not signed in')

/** What to do when the browser shows something else than Threads' own page. */
export const linkHelp = () =>
  S.social.linking === 'threads'
    ? tr(
        'If Instagram opens instead of Threads, clear the cookies of threads.com in that browser, sign in there again and connect once more.',
      )
    : ''
function networkRow(ch: number) {
  const s = S.social
  const a = accountOf(ch)
  const name = channels[ch]
  const ready = s.account.available && s.account.signedIn && s.server !== 'closed'
  const action =
    s.linking === net[ch]
      ? btn(tr('Stop'), 'snsLinkStop', '', 'pale')
      : !ready
        ? ''
        : a?.state === 'linked'
          ? btn(tr('Disconnect'), 'snsUnlinkAsk:' + net[ch], '', 'pale')
          : a?.state === 'unavailable'
            ? ''
            : btn(
                a?.state === 'needs_reconnect' ? tr('Reconnect') : tr('Connect'),
                'snsLink:' + net[ch],
                'link',
              )
  return `<div class="line snsRow" data-net="${net[ch]}">${logoNet(ch)}<span class="grow"><strong>${name}</strong><small>${accountLabel(ch)}${usage(a)}</small></span>${action}</div>`
}

/** Instagram shows once the service offers it. */
export const shownNets = () => (accountOf(2) ? [1, 2, 0] : [1, 0])

function channelsPage(): Page {
  const s = S.social
  const status =
    s.server === 'offline'
      ? note(tr("The server isn't connected yet. Connecting and posting work once it's up."), 'cloud')
      : s.server === 'closed'
        ? note(tr("This account isn't open yet."), 'lock')
        : ''
  return {
    body:
      block(tr('Vibemon account'), accountRow()) +
      block(tr('Social media'), shownNets().map(networkRow).join('')) +
      (linkHelp() ? note(linkHelp(), 'globe') : '') +
      status +
      note(secretNote(), 'shield') +
      (s.account.signedIn
        ? line(
            tr('Link to Tellscene'),
            tr('Use the social accounts you connected here in Tellscene too'),
            'snsClaim',
            'link',
          )
        : '') +
      `<small class="hint">${tr('Without signing in, you can still post yourself with “Open in Threads” under a draft.')}</small>` +
      line(tr('Product settings'), '', 'finding', 'edit') +
      line(tr('What went out'), '', 'queue', 'calendar'),
  }
}

/** Numbers and customer words that are easy to post by mistake, in the
 * languages a post may be written in. */
export const caution = (text: string) =>
  // i18n-ok: words to look for in a post, not words to show
  /\d[\d,.]{2,}|매출|구독자?|고객|연봉|수익|계약|이메일|전화|\b(?:revenue|subscribers?|customers?|salary|profits?|contracts?|e-?mail|phone)\b|[\w.-]+@[\w-]+\.[\w.]+/i.test(
    text,
  )

export const zone = () =>
  S.R.offset === 540 ? tr('Korea time') : tr('Time on this {machine}', { machine: machine() })
/** A datetime-local value read in the zone the native side reports. */
export function epochOf(local: string) {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(local || '')
  if (!m) return 0
  const [y, mo, d, h, mi] = m.slice(1).map(Number)
  return Math.floor(Date.UTC(y, mo - 1, d, h, mi) / 1000) - S.R.offset * 60
}
export const localOf = (epoch: number) => {
  const t = new Date((epoch + S.R.offset * 60) * 1000)
  const z = (n: number) => String(n).padStart(2, '0')
  return `${t.getUTCFullYear()}-${z(t.getUTCMonth() + 1)}-${z(t.getUTCDate())}T${z(t.getUTCHours())}:${z(t.getUTCMinutes())}`
}

function approvalPage(v: View, p?: Project): Page {
  if (!p) return { body: empty(tr('No draft to review'), tr('Choose a draft in Write a post.')) }
  const ch = v.ch
  const channel = channels[ch]
  const d = p.drafts[ch]
  const a = accountOf(ch)
  const ready = linked(ch) && !d.problem && !!d.text.trim()
  const busy = sendingNow(p.id, ch)
  const when0 = v.text || localOf(S.R.now + 3600)
  const size = { count: [...d.text].length, limit: d.limit }
  return {
    body:
      `<div class="postTop">${byProject(p, 22)}<small>${tr('Draft v{rev}', { rev: d.rev })}</small></div>` +
      `<div class="signature">${avatar(38)}<div><b>${a?.handle ? '@' + E(a.handle) : tr('You')}</b><small>${linked(ch) ? tr('{channel} connected', { channel }) : tr('Not connected')}</small></div>${logoNet(ch)}</div><div class="postBody">${E(d.text)}</div>` +
      `<small class="scopePublic">${I('globe')} ${withPicture(p, ch) ? tr('Public · Text and picture · {count} / {limit}', size) : tr('Public · Text only · {count} / {limit}', size)}</small>` +
      (d.media
        ? note(
            withPicture(p, ch)
              ? tr('The title picture goes up with the text.')
              : tr("This account doesn't take a picture yet. Only the text goes up."),
            'photo',
          )
        : '') +
      (caution(d.text)
        ? note(
            tr(
              "This mentions numbers, revenue, subscribers or customers. Check that it's OK to make public.",
            ),
            'shield',
          )
        : '') +
      (d.problem ? note(E(d.problem), 'info') : '') +
      seg([tr('Post now'), tr('Schedule post')], 'filter', v.filter) +
      (v.filter
        ? `<label class="field"><span>${tr('Date and time · {zone}', { zone: zone() })}</span><input type="datetime-local" data-bind="text" value="${E(when0)}" min="${localOf(S.R.now + 120)}"></label>`
        : '') +
      (ready
        ? toggle(
            tr("I'm ready to post this."),
            v.filter
              ? tr('It goes up on {channel} at the scheduled time. You can delete it on {channel} later.', {
                  channel,
                })
              : tr('It goes up on {channel} right away. You can delete it on {channel} later.', {
                  channel,
                }),
            'pubOk',
            !!v.show,
          )
        : linked(ch)
          ? note(tr('Check the post again.'))
          : line(
              tr('Connect your {channel} account first.', { channel }),
              accountLabel(ch),
              'channels',
              'link',
            )),
    foot: ready
      ? btn(
          busy ? tr('Posting…') : v.filter ? tr('Approve and schedule') : tr('Approve and post'),
          'publish',
          'check',
          '',
          !v.show || busy,
        )
      : btn(tr('Review post'), `edit:${p.id}:${ch}`, 'edit', 'pale'),
  }
}

export const stateNames = (): Record<SnsPost['state'], [string, string]> => ({
  queued: [tr('Queued'), 'gold'],
  scheduled: [tr('Scheduled'), 'gold'],
  publishing: [tr('Posting'), 'gold'],
  published: [tr('Posted'), 'green'],
  failed: [tr('Failed'), 'red'],
  cancelled: [tr('Canceled'), ''],
})

/** What a refusal means for the person, in one line. */
export function postWhy(code: string) {
  switch (code) {
    case 'provider_failed':
      return tr('The network did not accept the post')
    case 'not_delivered':
      return tr('Tellscene could not be reached')
    case 'over_limit':
      return tr('Over the posting limit')
    case 'unlinked':
    case 'connection_changed':
    case 'not_authorized':
      return tr('The account needs to be connected again')
    case 'rejected':
      return tr('Tellscene did not accept this post')
    case 'picture_missing':
      return tr('The picture was no longer there, so nothing was posted')
    case 'file_missing':
      return tr('The file was no longer there, so nothing was posted')
    default:
      return tr('The reason is not known')
  }
}
/** The last word from the service about one post for one network. */
export const lastPost = (project: number, ch: number, idea: string): SnsPost | undefined =>
  S.social.posts.find((x) => x.draftRef === `${project}:${ch}:${idea}`)
const metricNames = (): [keyof SnsReading['values'], string][] => [
  ['views', tr('Views')],
  ['likes', tr('Likes')],
  ['replies', tr('Replies')],
  ['reposts', tr('Reposts')],
  ['quotes', tr('Quotes')],
  ['shares', tr('Shares')],
]
/** The newest numbers of a post in one line, or nothing when none came yet.
 * The same post may also have been booked and called off since it went up. */
export function readingLine(project: number, ch: number, idea: string) {
  const ref = `${project}:${ch}:${idea}`
  const r = S.social.posts.find((x) => x.draftRef === ref && x.state === 'published')?.results?.at(-1)
  if (!r) return ''
  const said = metricNames()
    .filter(([key]) => r.values[key] !== undefined)
    .slice(0, 4)
    .map(([key, name]) => `${name} ${r.values[key]!.toLocaleString('en-US')}`)
  return said.length
    ? `${r.day === 7 ? tr('After 7 days') : tr('After a day')} · ${said.join(' · ')}`
    : ''
}
/** A piece shows what became of its posts itself, not the list of texts. */
export const ofPiece = (x: SnsPost) => !!x.draftRef?.startsWith('piece:')
/** Refused, and nothing newer was sent for the same post. */
export const refusedPosts = () =>
  S.social.posts.filter(
    (x, i, all) => !ofPiece(x) && x.state === 'failed' && !all.slice(0, i).some((y) => !!x.draftRef && y.draftRef === x.draftRef),
  )

/** The pages this module owns, or null. */
export function socialPage(v: View, p?: Project): Page | null {
  if (v.page === 'channels') return channelsPage()
  if (v.page === 'approval') return approvalPage(v, p)
  return null
}
