import { I, inlineMark, mark, palettes, paletteName } from '../art'
import { B, E, S, languageNames, machine, options, spokenHere, type View } from '../kit'
import { lang, tr, trn } from '../i18n'
import { signedIn } from '../social'
import { projects, updateStatus } from '../views'
import {
  badge,
  blank,
  chip,
  cta,
  device,
  workTitle,
  group,
  hero,
  icon,
  ink,
  link,
  next,
  notice,
  pressed,
  profile,
  profileName,
  row,
  seg,
  toggle,
  unverified,
} from './kit'
import { numberButton, numberPanel, numberShown } from './number'
import { google, logo, world } from './world'
import { channelGrid, personaTile } from './studio'
import { terminalGroup } from '../board/terminal'
import { comes, workshopGroup } from '../board/workshop'
import { extensions } from './tools'

const chapters = () => [
  [
    tr('What should I post today?'),
    tr('Find a story for your audience in your<br>Claude Code and Codex sessions.'),
  ],
  [
    tr('Pick it up tomorrow.'),
    tr('Use project handoffs to see what needs checking<br>and where to start next.'),
  ],
  [
    tr('Turn work into words.'),
    tr('Find stories in your work, write in your voice<br>and share on Threads or X.'),
  ],
]
export const chapterText = (n: number) => `<h1>${chapters()[n][0]}</h1><p>${chapters()[n][1]}</p>`
export const welcome = { scene: 0 }
export const terms = () => tr('Terms')
export const privacy = () => tr('Privacy policy')
/** `first`: on the page that also has room for the number. */
export function signButton(first = false) {
  const a = S.social.account
  return a.waiting
    ? cta('loginStop', tr('Finish signing in from your browser') + ' ' + I('x'), false, 'soft full')
    : B(google + tr('Continue with Google'), a.available ? 'login:google' : 'noAuth', 'btn full google') +
      (first ? numberButton() : '')
}
/** What a build without an account service can and cannot do. */
const onlyHere = () =>
  tr("This build can't sign in, so nothing is synced. Everything stays on this {machine}.", {
    machine: machine(),
  })
export function login() {
  const n = welcome.scene
  const waits = numberShown()
  return `<main class="startPC"><section class="vista" aria-label="${tr('Explore Vibemon')}">
 ${world(n)}<div class="mast" data-drag>${logo}</div>
 ${B('', 'jump', 'buddyTap', tr('Make Buddy jump'))}
 <div class="welcomeText" aria-live="polite">${
   waits
     ? `<h1>${tr('Your posts reach<br>your phone, too.')}</h1><p>${tr('Sign in with the account you use there.')}</p>`
     : chapterText(n)
 }</div></section>
 <section class="deskentry">${numberPanel() || `<div class="desktopIntro"><span class="appTile">${mark()}</span>
 <h1>${tr('Get started with Vibemon')}</h1><p>${tr('Turn your work into a post for the right audience.')}</p></div>
 <div class="stack">${S.social.locked ? cta('logout', tr('Sign in with the original account'), false, 'gold full') : signedIn() ? cta('step:1', profileName() + ' · ' + tr('Continue'), false, 'gold full') : S.social.open ? cta('step:1', tr('Start without an account'), false, 'gold full') : signButton(true) + (S.R.live.sample ? cta('step:1', tr('Sample data'), false, 'soft full') : '')}</div>
 <div class="privacyNote">${I('lock')}<span>${S.social.locked ? tr('This workspace belongs to a different account.') : S.R.live.sample ? tr('Sample data') : S.social.open ? onlyHere() : tr('Sign in to start. You choose which projects to read and when to publish.')}</span></div>
 <div class="termsRow">${link('terms', terms())}<i></i>${link('policy', privacy())}</div>`}<div class="speak">${seg('speak', spokenHere, lang() === 'ko' ? 1 : 0)}</div></section>
 ${
   waits
     ? ''
     : `<div class="indicators" role="group" aria-label="${tr('Explore Vibemon')}">${chapters()
         .map(([t], i) => pressed(B('<i></i>', 'chapter:' + i, 'indicator', t), i === n))
         .join('')}</div>`
 }</main>`
}
export function hiddenCandidate(path: string) {
  const p = path.replaceAll('\\', '/').replace(/\/+$/, '').toLowerCase()
  return (
    !p ||
    p === '~' ||
    /^[a-z]:$/.test(p) ||
    /^(?:\/private)?\/(?:tmp|var\/(?:folders|tmp))(?:\/|$)/.test(p) ||
    /(?:^|\/)(?:appdata\/local\/temp|windows\/temp|node_modules|\.cache|\.git|library\/caches|\.claude\/scratchpad)(?:\/|$)/.test(
      p,
    )
  )
}
const folders = () => {
  const r = S.R
  const labels = [tr('7 days'), tr('30 days'), tr('90 days')]
  const sources = ['Claude Code', 'Codex']
    .map((name, i) => {
      const count = i ? r.live.codex : r.live.claude
      return toggle(
        'source:' + i,
        inlineMark(name),
        name,
        r.live.scanning
          ? tr('Looking for session history…')
          : count
            ? trn(count, '{n} record found', '{n} records found')
            : tr('No records found'),
        r.settings.sources[i],
      )
    })
    .join('')
  const rows = r.found
    .filter((f) => f.on || !hiddenCandidate(f.path))
    .map((f, i) =>
      toggle(
        'choose:' + f.id + ':' + Number(!f.on),
        badge(f, i),
        E(f.name),
        E(f.path) +
          ' · ' +
          ([f.claude ? 'Claude Code' : '', f.codex ? 'Codex' : ''].filter(Boolean).join(' · ') ||
            tr('No record')),
        f.on,
        true,
      ),
    )
    .join('')
  return (
    group(tr('Coding tools to read'), sources) +
    group(
      tr('Projects on this computer'),
      (rows ||
        notice(
          r.live.scanning
            ? tr('Looking for session history…')
            : tr(
                "Couldn't find folders with recent history. Add a folder where you used Claude Code or Codex.",
              ),
          'folder',
        )) + row('addFolder', 'plus', tr('Add another folder')),
    ) +
    group(tr('History to import'), seg('lookback', labels, r.settings.period)) +
    group(tr('Keep summaries for'), seg('keepDays', labels, r.settings.retention)) +
    notice(
      tr('Only selected records are read. Masked summaries stay on this computer unless you enable sync.'),
      'shield',
    ) +
    link('scan', tr('Look for projects again'), 'refresh')
  )
}
/** What typing the command looks like. */
const terminal = () => {
  const claude = S.R.settings.sources[0]
  return `<div class="commandDemo"><div><small>${E(projects()[0]?.name || 'Vibemon')} / ${claude ? 'Claude Code' : 'Codex'}</small><code><b>❯</b><span>${claude ? '/' : '$'}vibemon ${tr('show me what I spent today')}</span><i></i></code></div></div>`
}
const chooseSync = () =>
  !signedIn()
    ? group(tr('Device sync'), `<div class="inset stack">${signButton()}</div>`) +
      notice(tr('Sign in on both devices with the same Vibemon account.'), 'lock')
    : group(
        tr('Projects to sync'),
        projects()
          .map((p) => toggle('syncPick:' + p.id, badge(p, ink(p)), E(p.name), E(workTitle(p)), p.sync))
          .join('') || row('pref:projects', 'plus', tr('Add another folder')),
      ) +
      notice(
        tr(
          'Sync sends project names, masked summaries, recent activity and drafts. Source files stay on this computer.',
        ),
        'shield',
      )
const voiceAndPlaces = () =>
  group(tr('Writing tone'), seg('style', [tr('Everyday'), tr('Short'), tr('Dev log')], S.R.settings.style)) +
  channelGrid() +
  notice(
    tr('Connecting a social account does not publish anything. Review each post before sending.'),
    'link',
  )
const progress = () => {
  const all = projects().filter((p) => !!p.source),
    p = all.find((x) => x.id === S.selected) || all[0]
  if (!p)
    return blank(
      S.R.live.scanning ? tr('Looking for session history…') : tr('No records to read yet'),
      tr('Check the selected tools, folders and time range.'),
      cta('scan', tr('Try again')),
    )
  return (
    (all.length > 1
      ? `<div class="strip">${all.map((x) => B(E(x.name), 'focus:' + x.id, p === x ? 'picked' : '')).join('')}</div>`
      : '') +
    hero(p).replace('data-do="readWork:', 'data-do="firstProof:') +
    `<dl>${[
      [tr('What changed'), p.summary],
      [tr('Not yet verified'), p.unknown || unverified()],
      [p.suggestion && !p.next ? tr('Vibemon suggests') : tr('Next step'), next(p)],
    ]
      .map(([l, d]) => `<div><dt>${l}</dt><dd>${E(d)}</dd></div>`)
      .join('')}</dl>` +
    row('firstProof:' + p.id, 'code', tr('Show source record'), E(p.observed))
  )
}
export function onboarding() {
  const r = S.R
  if (!r.setup) return login()
  // Keep setup values compatible with installations that used the six-step wizard.
  const step = r.setup < 3 ? 0 : r.setup === 3 ? 1 : r.setup === 4 ? 2 : 3
  const path = [1, 3, 4, 5]
  const info = [
    [
      tr('Which projects?'),
      tr('What work should we bring in?'),
      tr('Choose your tools and projects from Claude Code and Codex.'),
    ],
    [
      tr('Review records'),
      r.projects.some((p) => p.source) ? tr('Found your first work') : tr('No records to read yet'),
      tr('See the original evidence and what still needs checking.'),
    ],
    [
      tr('Coding tools'),
      tr('Add to your coding tools'),
      tr('You can add or remove these in Settings at any time.'),
    ],
    [
      tr('Posts and sync'),
      tr('What should be connected?'),
      tr('Choose what to sync and where to post separately.'),
    ],
  ]
  const n = r.found.filter((f) => f.on).length
  const content =
    step === 0
      ? folders()
      : step === 1
        ? progress()
        : step === 2
          ? comes() + terminal() + extensions()
          : voiceAndPlaces() + chooseSync()
  const label =
    step === 0
      ? n
        ? tr('Read {n} selected projects', { n })
        : tr('Select a project')
      : step === 1
        ? tr('Continue')
        : step === 2
          ? tr('Continue')
          : tr('Start Vibemon')
  const prev = 'step:' + (path[step - 1] || 0)
  return `<div class="shell"><aside class="assistant" data-drag>${logo}<div class="guide"><h2>${tr('Get started')}</h2>${info.map(([l], i) => B(`<i>${i < step ? I('check') : i + 1}</i>${l}`, 'step:' + path[i], i === step ? 'active' : '', '', i > step)).join('')}</div><div class="illustration">${world(Math.min(step, 2), true)}</div><small>${signedIn() ? profileName() : S.R.live.sample ? tr('Sample data') : device()}</small></aside>
 <section class="page"><div class="pageHead" data-drag>${icon(prev, 'left', tr('Back'))}<span>${tr('First setup')}</span><small>${step + 1} / 4</small></div>
 <main class="plane"><div class="narrow"><h1>${info[step][1]}</h1><p>${info[step][2]}</p>${content}</div></main>
 <footer>${step ? cta(prev, tr('Back'), false, '') : link('finish', tr('Set up later'))}${step === 1 ? cta('finish', tr('Start now'), false, 'pale') : ''}
 ${cta(step === 3 ? 'finish' : 'step:' + path[step + 1], label, step === 0 && (!n || !r.settings.sources.some(Boolean)))}</footer></section></div>`
}
export const preferences = () => [
  ['general', tr('General'), 'sliders'],
  ['account', tr('Account and sign-in'), 'person'],
  ['projects', tr('Projects and records'), 'folder'],
  ['extensions', tr('Coding tools'), 'code'],
  ['sync', tr('Device sync'), 'cloud'],
  ['notify', tr('Notifications and quiet hours'), 'bell'],
  ['social', tr('Posts and social accounts'), 'spark'],
  ['privacy', tr('Privacy and data'), 'shield'],
  ['support', tr('Help and updates'), 'info'],
]
const hh = (mins: number) => [Math.floor(mins / 60), mins % 60].map((n) => ('0' + n).slice(-2)).join(':')
function settingsBody(section: string) {
  const r = S.R,
    s = r.settings
  switch (section) {
    case 'account':
      return (
        (signedIn()
          ? group(
              tr('Personal space'),
              row('', profile(40), profileName(), E(S.social.account.email), chip(tr('Signed in'), 'ok')) +
                row('logoutAsk', 'person', tr('Sign out')) +
                row('accountHelp', 'alert', tr('Delete account')),
            )
          : S.social.open
            ? notice(onlyHere(), 'lock')
            : group(tr('Vibemon account'), `<div class="inset stack">${signButton()}</div>`)) +
        notice(tr('Social accounts and sign-in are managed separately.'), 'link')
      )
    case 'projects':
      return (
        group(
          tr('Record collection'),
          toggle(
            'flag:paused',
            'pause',
            tr('Pause new records'),
            tr('Existing summaries stay available.'),
            s.paused,
          ) +
            toggle(
              'flag:scripted',
              'code',
              tr('Include automated runs'),
              tr('Count scripts in the current activity.'),
              s.scripted,
            ) +
            toggle(
              'flag:outside',
              'activity',
              tr('Ask GitHub and Vercel'),
              tr('For plugins that show checks, deploys or stars, with the accounts you signed in to on this {machine}.', { machine: machine() }),
              s.outside,
            ),
        ) + folders()
      )
    case 'extensions':
      return (
        terminal() +
        workshopGroup() +
        terminalGroup() +
        extensions() +
        group(
          tr('Connection check'),
          row('toolStatus', 'activity', tr('Check installation')) +
            row('mcp', 'link', tr('MCP connection')),
        )
      )
    case 'sync':
      return (
        group(
          tr('Vibemon account'),
          row(
            'pref:account',
            profile(35),
            profileName(),
            signedIn() ? E(S.social.account.email) : tr('Not signed in'),
          ),
        ) +
        chooseSync() +
        row('sync', 'cloud', tr('Sync details'))
      )
    case 'notify':
      return (
        group(
          tr('Notifications'),
          toggle(
            'flag:notify',
            'bell',
            tr('Enable notifications'),
            tr('Also allow Vibemon in your system settings.'),
            s.notify,
          ) +
            toggle(
              'flag:waiting',
              'bubble',
              tr('Approvals and questions'),
              tr('Once after one minute of waiting.'),
              s.waiting,
              false,
              !s.notify,
            ) +
            toggle(
              'slot:topics:1',
              'pen',
              tr('New post ideas'),
              tr('When a new draft is ready.'),
              s.topics[1],
              false,
              !s.notify,
            ) +
            toggle('slot:topics:2', 'calendar', tr('Weekly report'), '', s.topics[2], false, !s.notify) +
            toggle(
              'flag:privateAlerts',
              'lock',
              tr('Hide previews'),
              tr('Hide project names in notifications.'),
              s.privateAlerts,
              false,
              !s.notify,
            ),
        ) +
        group(
          tr('Quiet hours'),
          toggle(
            'flag:quiet',
            'clock',
            tr('Pause notifications'),
            tr('Mute notifications during these hours.'),
            s.quiet,
          ) +
            (s.quiet
              ? `<div class="time"><label>${tr('Start')} <input type="time" data-clock="start" value="${hh(s.quietStart)}"></label><label>${tr('End')} <input type="time" data-clock="end" value="${hh(s.quietEnd)}"></label></div>`
              : ''),
        )
      )
    case 'social':
      return (
        personaTile() +
        voiceAndPlaces() +
        group(
          tr('Social accounts'),
          row('channels', 'link', tr('Manage connections'), 'Tellscene') +
            row('queue', 'calendar', tr('What went out')) +
            row('finding', 'pen', tr('Product settings')),
        )
      )
    case 'privacy':
      return group(
        tr('Storage and deletion'),
        row('localPolicy', 'shield', tr('What Vibemon reads')) +
          row('exportLocal', 'download', tr('Export summaries')) +
          row('privacy', 'folder', tr('Review project access')) +
          row('erase', 'alert', tr('Erase local data')),
      )
    case 'support':
      return (
        group(
          tr('Troubleshooting'),
          row('toolStatus', 'activity', tr('Connection diagnostics')) +
            row('diagnose', 'download', tr('Save diagnostic report')) +
            row('terms', 'draft', terms()) +
            row('policy', 'shield', privacy()),
        ) +
        group(
          'Vibemon',
          row('update', 'download', tr('Check for updates'), r.build + ' · ' + updateStatus()[0]),
        )
      )
    default:
      return (
        group(
          tr('App preferences'),
          row(
            '',
            'globe',
            tr('Language'),
            tr('Menus, summaries and the posts AI writes.'),
            options('language', languageNames(), s.language),
          ) +
            toggle('flag:login', 'play', tr('Open at login'), '', s.login) +
            toggle(
              'flag:reducedMotion',
              'spark',
              tr('Reduce motion'),
              tr('Reduce screen transitions and landscape motion.'),
              s.reducedMotion,
            ) +
            row('palette', 'palette', tr('App colors'), paletteName(palettes[r.theme] || palettes.butter)),
        ) +
        group(
          tr('Get started'),
          row('restart', 'layers', tr('Replay setup'), tr('Keep your choices while reviewing the setup.')) +
            row(
              'home',
              'grid',
              tr('More workspace tools'),
              tr('Detailed analytics, writing tools and reports'),
            ),
        )
      )
  }
}
export function settings(v: View) {
  const list = preferences(),
    [key, name, ic] = list.find(([k]) => k === v.idx) || list[0]
  const nav = list.map(([k, t, i]) => B(I(i) + t, 'pref:' + k, k === key ? 'active' : '')).join('')
  return `<div class="shell"><aside class="setnav" data-drag>${logo}<h2>${tr('Settings')}</h2><nav>${nav}</nav>${cta('content', I('left') + tr('Back to home'), false, 'pale')}</aside><section class="page"><div class="pageHead" data-drag>${icon('back', 'left', tr('Back'))}<span>${tr('Settings')}</span>${S.R.settings.paused ? chip(tr('Reading paused')) : ''}</div><main class="plane settingsPane"><div class="narrow"><div class="settTitle"><i class="prefIcon">${I(ic)}</i><h1>${name}</h1></div>${settingsBody(key)}</div></main></section></div>`
}
