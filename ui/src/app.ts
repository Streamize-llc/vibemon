import { askNumber, watchNumber } from './buddy/number'
// Navigation, painting and every command a button can send.
import { postUnits } from './buddy/postUnits'
import { beforePaint, frame, bindMotion } from './buddy/motion'
import { channelAction, forgetChannels } from './buddy/channels'
import { login, onboarding, settings } from './buddy/start'
import { cover, meet, up, updateCover } from './buddy/update'
import { desk, primaryPages } from './buddy/work'
import { dispatch, inputs, reviewKey } from './buddy/controls'
import { tools, type Binding } from './buddy/tools'
import { palettes } from './art'
import { act, drag, label, load, on, reportError, shell } from './bridge'
import { tr } from './i18n'
import { $, $$, B, E, S, btn, channels, duo, ic, machine, note } from './kit'
import type { Pane, View } from './kit'
import { personaNew, personaPoster, personaText, unsaved } from './persona'
import { popContent } from './pop'
import { boardAction, boardIds, layKeys, loadAssistant, loadTeams, settle, typedBoard } from './board/actions'
import { bindArrange, holdPaint } from './board/arrange'
import { fullView, myBoard, ownWindow, teamBoard } from './board/board'
import { askWork } from './board/hand'
import { making, offer, prove } from './board/make'
import { tell } from './board/terminal'
import { drafted, greeted, look } from './board/workshop'
import { detail, market } from './board/market'
import { morph } from './board/morph'
import { toneVars } from './board/tones'
import { picked } from './board/pace'
import { boardPages, found } from './board/pages'
import { opened } from './board/facts'
import { flushKeeps, mount, onHand, onKeepFail, onPoint, onWant } from './board/runner'
import { boardShell } from './board/shell'
import { U, products } from './board/state'
import { nearPage } from './board/near'
import { closeNear, watchNear } from './board/nearActions'
import { join, people, setup, teamList, telling } from './board/teams'
import { carrySoon, redraw, tellPhone } from './board/share'
import { aboutOf, choosing, joining, productAt } from './board/week'
import { contentPage, placeNames } from './board/content'
import { playIntro } from './board/intro'
import { contentAction, contentTyped } from './board/contentActions'
import { fitText, openComposer, weekAction, weekTyped } from './board/weekActions'
import { readAgain, takeReadings } from './board/widget'
import type { Action, Project, Social } from './types'
import { epochOf, net, signedIn, withPicture } from './social'
import {
  alerts,
  cardText,
  colorDialog,
  coverAlt,
  coverSVG,
  diagnostic,
  openIdeas,
  poster,
  proj,
  projects,
  results,
  ringState,
  setupContent,
  showIdea,
  threadText,
  title,
  usable,
  weeklyText,
  workspaceView,
} from './views'

/** The plugin this window belongs to, when it is one's own window. */
const ownId = () => (S.win.startsWith('own-') ? S.win.slice(4) : '')
const popPages = ['menu', 'status', 'trace', 'handover', 'sleep', 'prefs', 'write']
const spec = (page: string, data: Partial<View> = {}): View => ({
  page,
  p: S.selected,
  ch: S.ch,
  filter: 0,
  idx: '',
  key: '',
  range: 0,
  choice: -1,
  ...data,
})
const pane = (v: View): Pane => ({ cur: v, stack: [], fwd: [] })
const current = () => S.pane.cur
const dialog = () => $('dialog') as unknown as HTMLDialogElement

let lastNotice = 0
let stale = false
let claimCode = ''
export function toast(msg: string) {
  const t = $('#toast') as HTMLElement
  t.textContent = msg
  t.hidden = false
  clearTimeout(lastNotice)
  lastNotice = window.setTimeout(() => (t.hidden = true), 2600)
}
const fall = (msg?: string) => toast(msg || tr("You can't do that right now."))
function show(html: string) {
  const d = dialog()
  const pos = $('.dialogBody', d)?.scrollTop || 0
  const same = d.open && d.querySelector('h2')?.innerText
  d.innerHTML = html
  const body = $('.dialogBody', d)
  if (body && same && same === d.querySelector('h2')?.textContent) body.scrollTop = pos
  if (!d.open) d.showModal()
}
const confirmAction = (title: string, body: string, cmd: string, labelText = tr('OK')) =>
  show(`<h2>${title}</h2><p>${body}</p>${duo(btn(tr('Go back'), 'close', '', 'pale'), btn(labelText, cmd))}`)
const postDialog = (title: string, body: string) =>
  show(
    `<div class="between"><h2>${title}</h2>${ic('x', 'close', tr('Close'))}</div><div class="dialogPost">${body}</div>`,
  )
function copy(s?: string) {
  if (!s) return fall(tr('Nothing to copy.'))
  const manual = () => {
    show(
      `<h2>${tr('Copy it yourself')}</h2><textarea readonly rows="7" aria-label="${tr('Text to copy')}">${E(s)}</textarea>${btn(tr('Close'), 'close')}`,
    )
    $<HTMLTextAreaElement>('textarea', dialog())?.select()
  }
  if (navigator.clipboard?.writeText)
    navigator.clipboard.writeText(s).then(() => toast(tr('Copied.')), manual)
  else manual()
}
export async function toPng(svg: string, w: number, h: number) {
  const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml;charset=utf-8' }))
  try {
    const img = new Image()
    await new Promise<void>((done, fail) => {
      img.onload = () => done()
      img.onerror = () => fail(Error(tr("Couldn't make the image.")))
      window.setTimeout(() => fail(Error(tr("Couldn't make the image."))), 8000)
      img.src = url
    })
    const c = document.createElement('canvas')
    c.width = w
    c.height = h
    c.getContext('2d')?.drawImage(img, 0, 0, w, h)
    return c.toDataURL('image/png').split(',')[1] || ''
  } finally {
    URL.revokeObjectURL(url)
  }
}
async function saveImage(svg: string, w: number, h: number) {
  try {
    if (await shell('savePng', await toPng(svg, w, h))) toast(tr('Saved the PNG.'))
  } catch (e) {
    if (e instanceof Error) reportError('export', e)
    fall(reason(e) || tr("Couldn't save. Try again."))
  }
}
const reason = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : '')

// ---- screens -------------------------------------------------------------

const boards: Record<string, (v: View) => string> = {
  content: contentPage,
  board: myBoard,
  market,
  plugin: detail,
  make: making,
  full: fullView,
  teams: teamList,
  teamboard: teamBoard,
  teamweek: telling,
  people,
  teamsetup: setup,
  join,
  near: nearPage,
  ...boardPages,
}
/** The work window: the board's frame around the page being looked at. */
function screen(v: View) {
  if (boards[v.page]) return boards[v.page](v)
  if (primaryPages.includes(v.page))
    return boardShell(v, `<div class="butterHost bOld">${desk(v)}</div>`, { flush: true })
  return boardShell(v, `<div class="bLegacy">${workspaceView(v)}</div>`, { flush: true })
}

function steady() {
  if (!proj(S.selected)) S.selected = openIdeas()[0]?.[0].id ?? projects()[0]?.id ?? 0
  const v = current()
  if (!proj(v.p)) v.p = S.selected
}
export function mustSignIn() {
  return !S.R.live.sample && !S.social.open && (!signedIn() || S.social.locked)
}
/** Board screens change in place, because a plugin's page that leaves the
 * document starts over. Every other screen is drawn anew. */
function draw(html: string) {
  const root = $('#root') as HTMLElement
  const next = root.cloneNode(false) as HTMLElement
  next.innerHTML = html
  const both = [root, next].every((x) => x.firstElementChild?.classList.contains('boardHost'))
  if (both) morph(root, next)
  else root.innerHTML = html
  mount()
  playIntro(() => route('ctMet:channel'))
}
function paint(keep = false) {
  if (holdPaint(() => paint(keep))) return
  steady()
  const t = palettes[S.R.theme] || palettes.butter
  document.documentElement.style.cssText = Object.entries(t.colors)
    .map(([k, v]) => `--${k}:${v}`)
    .concat(toneVars(S.R.theme))
    .join(';')
  document.body.dataset.tone = S.R.theme
  document.body.className = [
    t.dark ? 'night' : '',
    S.collapsed ? 'collapsed' : '',
    'win-' + (ownId() ? 'own' : S.win),
    'os-' + S.R.platform,
  ]
    .filter(Boolean)
    .join(' ')
  const tracked = [
    '.plane',
    '.sideWork',
    '.setnav',
    '.workspaceNav',
    '.bNav',
    '.mainCol .scroll',
    '.inspector',
    '.popover .scroll',
    '.setupPane .scroll',
  ]
  const offsets = tracked.map((k) => [k, $(k)?.scrollTop || 0] as [string, number])
  const after = beforePaint()
  const held = (document.activeElement as HTMLElement | null)?.dataset?.do
  const heldPane = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>('[data-pane]')
    ?.dataset.pane
  const v = current()
  // A version that must update shows nothing else until it does.
  const mustUpdate = S.win === 'main' && S.R.live.update.required
  const covered = S.win === 'main' ? cover() : ''
  const sheet = !mustUpdate && S.win === 'main' && S.overlay && (S.R.setup < S.R.done || S.sheet >= 0)
  const first = sheet && S.R.setup < S.R.done
  if (v.page === 'review' && v.key !== reviewKey(v.p, v.ch)) {
    v.show = false
    v.key = reviewKey(v.p, v.ch)
  }
  const under = ownId()
    ? ownWindow(ownId())
    : mustSignIn() && !mustUpdate
      ? S.win === 'pop'
        ? B(tr('Get started with Vibemon'), 'main:board', 'btn gold')
        : frame(login())
      : S.win === 'pop'
        ? popContent(v)
        : first
          ? frame(onboarding())
          : !sheet && !mustUpdate && v.page === 'pref'
            ? frame(settings(v))
            : (sheet ? screen(v).replace('<div ', '<div inert ') : screen(v)) +
              (sheet ? B('', 'dismiss', 'mask setup', tr('Close setup')) + setupContent(v) : '')
  // The screen underneath stays drawn, so what was being typed is still there.
  draw(
    covered
      ? under.replace(/<div (?!inert)/, '<div inert ') + `<div class="upHost">${frame(updateCover(covered))}</div>`
      : under,
  )
  if (covered && !document.activeElement?.closest('.upHost')) $<HTMLElement>('.upHost .up')?.focus()
  fitText()
  after(v, first, keep)
  for (const [k, n] of offsets) {
    const el = $(k)
    if (el && n && (keep || k === '.bNav')) el.scrollTop = n
  }
  if (held && keep) {
    const again = $$<HTMLElement>(`[data-pane="${heldPane ?? 0}"] [data-do]`).find(
      (b) => b.dataset.do === held,
    )
    again?.focus({ preventScroll: true })
  }
  if (v.page === 'search' && !keep) $<HTMLInputElement>('[data-bind=key]')?.focus()
  // Seeing an idea on the editor is seeing it, so the menu bar spark goes out.
  const editor = S.win === 'pop' ? v.page === 'write' : ['home', 'edit'].includes(v.page)
  if (editor && document.hasFocus() && showIdea(proj(v.p)))
    void send({ op: 'opened', id: v.p }, { quiet: true })
  // Proposals that were looked at are no longer new.
  if (S.win === 'main' && !sheet && v.page === 'content' && !v.idx && document.hasFocus() && !looked) {
    const fresh = S.R.projects.filter((p) => p.content.offers.some((o) => !o.seen && !o.no))
    if (fresh.length) {
      looked = true
      void Promise.all(fresh.map((p) => send({ op: 'content', id: p.id, change: { do: 'seen' } }, { quiet: true }))).finally(
        () => (looked = false),
      )
    }
  }
  // Looking at a new work type result is seeing it, so the sidebar badge goes.
  if (S.win === 'main' && !sheet && v.page.startsWith('persona') && personaNew() && !seeing) {
    seeing = true
    void send({ op: 'personaSeen' }).finally(() => (seeing = false))
  }
}
let seeing = false
let looked = false

function go(k: string, data: Partial<View> = {}, style = 'push') {
  void settle(controller)
  const a = S.pane
  if (!['board', 'teamboard'].includes(k)) U.just = ''
  if (style === 'reset') a.stack = []
  else if (a.cur.page !== k) a.stack.push(a.cur)
  a.fwd = []
  if (['content', 'home', 'finding', 'queue', 'menu', 'write'].includes(k)) {
    U.choose = null
    U.adding = U.passed = false
    data = { ch: S.ch, ...data, p: productAt(data.p ?? S.selected)?.id ?? data.p ?? S.selected }
  }
  a.cur = spec(k, data)
  if (
    a.cur.p !== undefined &&
    proj(a.cur.p) &&
    ['home', 'finding', 'queue', 'project', 'context', 'edit', 'evidence', 'review', 'work'].includes(k)
  )
    S.selected = a.cur.p
  paint()
}
function back() {
  const x = S.pane
  if (S.win === 'main' && S.overlay && S.R.setup >= S.R.done) return dismiss()
  if (S.overlay && S.R.setup < S.R.done) {
    const i = S.R.setup
    if (i) route('step:' + (i < 3 ? 0 : i === 3 ? 1 : i === 4 ? 3 : 4))
    return
  }
  void settle(controller)
  if (!x.stack.length) return S.win === 'pop' ? void shell('hide') : go('content', {}, 'reset')
  x.fwd.push(x.cur)
  x.cur = x.stack.pop() as View
  paint()
}
function dismiss() {
  S.overlay = false
  S.sheet = -1
  paint(true)
}

async function send(action: Action, o: { quiet?: boolean; msg?: string; keep?: boolean } = {}) {
  try {
    S.R = await act(action)
    if (!o.quiet) paint(o.keep ?? true)
    if (o.msg) toast(o.msg)
    // A tile put on a board, or given another hour, reads right away.
    const late = action.op === 'board' && Object.values(S.R.board.places).some((list) => list.some((t) => t.due))
    if (late && S.win === 'main') void readTiles()
    return true
  } catch (e) {
    if (e instanceof Error) reportError('action', e)
    fall(reason(e))
    if (!o.quiet) paint(true)
    return false
  }
}
async function native(operation: string, value?: string, done?: string) {
  try {
    const out = await shell(operation, value)
    if (done && out) toast(done)
    return out
  } catch (e) {
    if (e instanceof Error) reportError('action', e)
    fall(reason(e))
    return null
  }
}

// ---- commands ------------------------------------------------------------

const flags = (key: string) => {
  const s = S.R.settings
  return (
    {
      login: s.login,
      notify: s.notify,
      quiet: s.quiet,
      reducedMotion: s.reducedMotion,
      privateAlerts: s.privateAlerts,
      paused: s.paused,
      cardStats: s.card.stats,
      autoUpdate: s.autoUpdate,
      waiting: s.waiting,
      scripted: s.scripted,
      outside: s.outside,
      personaShift: !S.R.persona.quiet,
      personalize: s.personalize,
    } as Record<string, boolean>
  )[key]
}
const expand: Record<string, string> = {
  menu: 'content',
  trace: 'sessions',
  handover: 'context',
  status: 'projects',
  prefs: 'pref:general',
  sleep: 'sync',
}

const controller = {
  go,
  paint,
  copy,
  send,
  native,
  toast,
  show,
  route: (cmd: string) => route(cmd),
  reload: () =>
    load().then((r) => {
      S.R = r
      paint(true)
    }),
}
export function route(command: string): unknown {
  if (dialog().open) dialog().close()
  const [k, arg, arg2] = command.split(':')
  const v = current()
  const n = Number(arg)
  const p = proj(v.p)
  const ch = v.ch
  if (k === 'close') return
  if (
    mustSignIn() &&
    !S.R.live.update.required &&
    ![
      'login',
      'loginStop',
      'number',
      'noAuth',
      'logout',
      'chapter',
      'jump',
      'terms',
      'policy',
      'win',
      'main',
      'hide',
      // An update covers the sign-in page too.
      'updateInstall',
      'upOffer',
      'upLater',
      'upSeen',
      'upSite',
    ].includes(k)
  )
    return
  // Every window with a card on it can have that card read again.
  if (k === 'reread') return void readAgain(arg, arg2, controller, askChat)
  if (!S.R.live.update.required && (weekAction(command, controller) || contentAction(command, controller))) return
  if (S.win === 'main' && !S.R.live.update.required) {
    if (k.startsWith('cm')) return void channelAction(command, controller)
    if (boardAction(command, controller) || dispatch(command, controller)) return
  }
  // The small window sends work-window pages to the work window.
  if (S.win === 'pop') {
    if (
      ['waitFor', 'waits', 'readWork', 'plugin', 'liveSession'].includes(k) ||
      boardIds.includes(k) ||
      /^[bt][A-Z]/.test(k)
    )
      return void native('main', command)
    if (k === 'main') return void native('main', command.slice(5))
    if (k === 'pop' && popPages.includes(arg)) return go(arg, { p: v.p, ch })
    if (k === 'expandMac')
      return void native(
        'main',
        v.page === 'handover'
          ? 'readWork:' + v.p
          : v.page === 'menu' && p
            ? `edit:${v.p}:${ch}`
            : expand[v.page] || 'home',
      )
    if (k === 'pickProject') {
      S.selected = n
      return go(usable(proj(n)) ? 'menu' : 'trace', { p: n }, 'reset')
    }
    if (k === 'quit') return void native('quit')
    if (title(k) || ['folders', 'import'].includes(k)) return void native('main', command)
  }
  switch (k) {
    case 'reloadDraft':
      return void load().then((r) => {
        S.R = r
        paint(true)
      })
    case 'back':
      return back()
    case 'forwardNav': {
      const a = S.pane
      if (a.fwd.length) {
        a.stack.push(a.cur)
        a.cur = a.fwd.pop() as View
      }
      return paint()
    }
    case 'collapse':
      S.collapsed = !S.collapsed
      return paint(true)
    case 'win':
      return void native(arg === 'zoom' ? 'zoom' : arg === 'min' ? 'minimize' : 'hide')
    case 'openPop':
      return void native('pop')
    case 'dismiss':
      return dismiss()
    case 'palette':
      return show(colorDialog())
    case 'theme':
      return void send({ op: 'theme', name: arg })
    case 'filter':
      v.filter = n
      if (v.page === 'approval') v.show = false
      return paint()
    case 'net':
    case 'networkTab':
      v.ch = S.ch = n
      return paint(true)
    case 'style':
    case 'cardPeriod':
    case 'cardStyle':
      return void send({ op: 'level', key: k, value: n })
    case 'lookback':
      return void send({ op: 'level', key: 'period', value: n })
    case 'flag':
      return void send({ op: 'flag', key: arg, on: !flags(arg) })
    case 'pauseMac':
    case 'resume':
      void send(
        { op: 'flag', key: 'paused', on: k === 'pauseMac' },
        { msg: k === 'resume' ? tr('Reading new sessions again.') : '' },
      )
      if (S.win === 'pop') go(k === 'pauseMac' ? 'sleep' : 'menu', {}, 'reset')
      return
    case 'slot':
      return void send({
        op: 'slot',
        key: arg,
        index: Number(arg2),
        on: !(S.R.settings as unknown as Record<string, boolean[]>)[arg][Number(arg2)],
      })
    case 'mark': {
      const target = proj(n)
      if (!target) return fall()
      const on = !(target as unknown as Record<string, boolean>)[arg2]
      return void send(
        { op: 'mark', id: n, key: arg2, on },
        {
          msg: arg2 === 'star' ? (on ? tr('Added to Starred.') : tr('Removed from Starred.')) : '',
        },
      )
    }
    case 'pick':
      return void send({ op: 'pick', id: arg, on: arg2 === '1' })
    case 'step':
      return void send({ op: 'step', to: n }, { keep: false })
    case 'finish':
      S.overlay = false
      return void send(
        { op: 'finish' },
        {
          keep: false,
          msg: tr('Ready. Choose a product and the first ideas come right away.'),
        },
      ).then((ok) => {
        S.overlay = !ok
        U.openedAt = S.R.now
        go('content', {}, 'reset')
      })
    case 'restart':
      S.overlay = true
      S.sheet = -1
      return void send({ op: 'restart' }, { keep: false })
    case 'folders':
    case 'import':
      if (S.R.setup < S.R.done) {
        S.overlay = true
        return paint()
      }
      S.overlay = true
      S.sheet = k === 'folders' ? 1 : 2
      return paint()
    case 'addFolder':
      return void native('addFolder')
    case 'scan':
      void native('scan')
      return toast(tr('Reading your sessions again.'))
    case 'erase':
      return confirmAction(
        tr('Erase all data?'),
        tr(
          'This erases your chosen projects, summaries, drafts, notes and settings from this {machine}. Your original session files stay untouched.',
          { machine: machine() },
        ),
        'eraseNow',
        tr('Erase everything'),
      )
    case 'eraseNow':
      S.overlay = true
      S.sheet = -1
      S.pane = pane(spec('home'))
      return void native('erase').then(() => toast(tr('Erased Vibemon data.')))
    case 'exportLocal':
      return void native('export', undefined, tr('Exported summaries.'))
    case 'diag':
      S.diag = !S.diag
      return paint(true)
    case 'diagnose':
      return void native('diagnose', undefined, tr('Saved the diagnostic file.'))
    case 'updateCheck':
      return void native('updateCheck')
    case 'updateInstall':
      up.asked = true
      return void native('updateInstall').then(() => paint(true))
    case 'upOffer':
      up.offer = true
      return paint(true)
    case 'upLater':
      up.offer = up.asked = false
      return void native('updateLater').then(() => paint(true))
    case 'upSeen':
      return void native('updateSeen')
    case 'upSite':
      return void native('download')
    case 'markall':
      return void send({ op: 'seen', ids: alerts().map((a) => a[0]) }, { msg: tr('Marked all as read.') })
    case 'read': {
      const item = alerts().find((t) => t[0] === arg + (arg2 ? ':' + arg2 : ''))
      if (!item) return fall()
      return void send({ op: 'seen', ids: [item[0]] }, { quiet: true }).then(() => route(item[3]))
    }
    case 'saveMemo':
      if (!p) return fall()
      return void send({ op: 'note', id: p.id, text: v.text ?? p.note }, { quiet: true }).then((ok) => {
        if (ok) {
          back()
          toast(tr('Saved on this {machine}.', { machine: machine() }))
        }
      })
    case 'copy':
      return copy(
        (
          {
            weekly: weeklyText(),
            context: p ? threadText(p) : '',
            draft: p ? p.drafts[ch].text : '',
            card: cardText(),
            memo: S.R.persona.memo,
            persona: personaText(),
          } as Record<string, string>
        )[arg],
      )
    case 'resumeText':
      return void native('resumeText', arg).then((text) => {
        if (typeof text === 'string') copy(text)
      })
    case 'copySession': {
      const row = S.R.live.now.rows.find((x) => x.project === p?.id && x.id === arg)
      if (!row || !p) return fall()
      const last = p.events.find((e) => e.session === row.session && e.tool === row.tool)
      const step = last?.next
        ? tr("Next, from the tool's note") + '\n' + last.next
        : last?.suggestion
          ? tr('Vibemon suggests') + '\n' + last.suggestion
          : ''
      return copy([p.name, row.tool, row.title, last?.title, last?.body, step].filter(Boolean).join('\n'))
    }
    case 'idea':
      return void send({ op: 'idea', id: n, idea: arg2 }, { quiet: true }).then((ok) => {
        if (!ok) return
        S.selected = v.p = n
        const page = S.win === 'pop' ? 'write' : 'home'
        if (page === v.page || (v.page === 'edit' && page === 'home')) paint()
        else go(page, { p: n })
      })
    case 'passIdea': {
      const id = arg ? n : p?.id
      const idea = proj(id ?? 0)?.ideas.find((i) => i.id === (arg2 || p?.idea))
      if (!id || !idea) return fall()
      const mine = idea.kind === 'own' && idea.texts.some((t) => t.trim())
      if (mine && command.split(':')[3] !== 'yes')
        return confirmAction(
          tr('Delete this post?'),
          tr('What you wrote is erased and can’t be brought back.'),
          `passIdea:${id}:${idea.id}:yes`,
          tr('Delete'),
        )
      return void send({ op: 'pass', id, idea: idea.id }, { quiet: true }).then((ok) => {
        if (!ok) return
        toast(idea.kind === 'own' ? tr('Deleted.') : tr('Got it. Stories like this won’t come back.'))
        v.idx = ''
        if (S.win === 'pop' && !usable(proj(id))) go('menu', {}, 'reset')
        else paint()
      })
    }
    case 'blankPost': {
      const at = productAt(p?.id ?? 0)
      if (!at) return fall()
      return void send({ op: 'blank', id: at.id }, { quiet: true }).then((ok) => {
        if (!ok) return
        S.selected = at.id
        go('home', { p: at.id })
        v.idx = ''
        paint()
        $<HTMLTextAreaElement>('.postInput')?.focus()
      })
    }
    case 'speak':
      return void send({ op: 'level', key: 'language', value: n + 1 })
    case 'writeFrom': {
      if (!S.R.settings.engine) {
        go('finding')
        return toast(tr('Choose an AI first.'))
      }
      return void shell('writeFrom', JSON.stringify({ id: n, source: arg2 }))
        .then(() => toast(tr('Writing a post from this. It takes about 30 seconds.')))
        .catch((e) => fall(reason(e)))
    }
    case 'pickOn':
      return void (async () => {
        for (const x of products()) {
          const text = aboutOf(x).trim()
          if (text === x.about.trim()) continue
          if (!(await send({ op: 'about', id: x.id, text }, { quiet: true }))) return
          delete U.about[x.id]
        }
        await send({ op: 'picks', on: true, join: joining() }, { msg: tr('It’s on. The first three ideas take one or two minutes.') })
      })()
    case 'pickOff':
      return void send(
        { op: 'picks', on: false, join: [] },
        { msg: tr('Stopped. Nothing is sent to the AI any more.') },
      )
    case 'postPick': {
      const now = choosing() ?? []
      U.choose = now.includes(arg) ? now.filter((x) => x !== arg) : [...now, arg]
      return paint(true)
    }
    case 'postEvery':
      U.every = true
      return paint(true)
    case 'postProjects':
      go('content')
      U.choose = S.R.found.filter((f) => f.posts).map((f) => f.id)
      return paint()
    case 'postBack':
      U.choose = null
      return paint(true)
    case 'aboutSave':
      return void send({ op: 'about', id: n, text: aboutOf(proj(n) as Project) }, { msg: tr('Saved.') }).then(
        (ok) => {
          if (ok) delete U.about[n]
          paint(true)
          // Said for the first time, so this week can be read for it.
          if (ok && S.R.picks.on && !proj(n)?.content.offers.length) route('wkLook:' + n)
        },
      )
    case 'partPick': {
      const on = !S.R.projects.find((x) => x.id === n)?.near.find((f) => f.id === arg2)?.on
      if (S.R.picks.on) return void send({ op: 'group', id: n, folder: arg2, on })
      const key = n + ':' + arg2
      U.parts[key] = !(U.parts[key] ?? true)
      return paint(true)
    }
    case 'engineOf':
      if (!S.R.live.writers?.[n - 1])
        return toast(
          tr("Couldn't find {tool} on this computer. Install it, sign in once, then choose it again.", {
            tool: n === 1 ? 'Claude Code' : 'Codex',
          }),
        )
      return void send({ op: 'level', key: 'engine', value: n })
    case 'compare':
      if (!p) return fall()
      return void send({ op: 'compare', id: p.id, source: arg, metric: arg2, on: !p.comparison })
    case 'png':
      return void saveImage(poster(), 1080, 1350)
    case 'personaPng':
      return void saveImage(personaPoster(), 1080, 1350)
    case 'personaStart':
      // Started only by the person: from setup, or from My work type.
      return void send({ op: 'personaStart' }, { keep: false }).then((ok) => {
        if (!ok) return
        if (arg === 'next') return void send({ op: 'step', to: 5 }, { keep: false })
        toast(tr('Finding your work type. You can keep working.'))
      })
    case 'personaAnswer':
      return void send({ op: 'personaAnswer', axis: n, answer: Number(arg2) + 1 })
    case 'personaFocus':
      return void send({ op: 'personaFocus', id: n, on: !S.R.persona.focus.includes(n) })
    case 'personaConfirm':
      return void send(
        { op: 'personaConfirm' },
        { msg: tr('Saved. Only what you said yes or partly to is used.') },
      ).then((ok) => ok && go('persona', {}, 'reset'))
    case 'personaKeep':
      return void send({ op: 'personaKeep' }, { msg: tr('Kept. Vibemon compares again in a month.') })
    case 'personaForget':
      return confirmAction(
        tr('Forget your work type?'),
        tr(
          'Your answers, notes and chosen projects are erased, and nothing about your type is used. Session summaries stay.',
        ),
        'personaForgetNow',
        tr('Forget'),
      )
    case 'personaForgetNow':
      for (const key of Object.keys(unsaved)) delete unsaved[key]
      return void send({ op: 'personaForget' }, { msg: tr('Forgot your work type.') }).then(
        (ok) => ok && go('persona', {}, 'reset'),
      )
    case 'saveMedia': {
      const target = proj(n)
      if (!target) return fall()
      return void saveImage(coverSVG(target), 1200, 504)
    }
    case 'viewMedia': {
      const target = proj(n)
      return target
        ? postDialog(
            tr('Attached image'),
            coverSVG(target) + btn(tr('Save PNG'), 'saveMedia:' + n, 'download'),
          )
        : fall()
    }
    case 'inspect':
      v.show = !v.show
      return paint(true)
    case 'correct':
      v.correcting = !v.correcting
      return paint(true)
    case 'addCorrection':
      if (!p || !v.commentary?.trim()) return fall(tr('Write the correction first.'))
      return void send(
        {
          op: 'correct',
          id: p.id,
          event: v.idx || p.events[0]?.id || '',
          body: v.commentary,
        },
        { quiet: true },
      ).then((ok) => {
        if (ok) {
          v.commentary = ''
          v.correcting = false
          paint(true)
          toast(tr('Saved the correction.'))
        }
      })
    case 'channel':
      return go('channels')
    case 'number':
      return void askNumber(
        () => paint(),
        (e) => fall(reason(e)),
      )
    case 'login':
      return void shell('login', arg)
        .then((other) =>
          toast(
            typeof other === 'string'
              ? tr("Finish signing in from {browser}. Tor Browser can't complete it.", { browser: other })
              : tr('Finish signing in from your browser.'),
          ),
        )
        .catch((e) => fall(reason(e)))
    case 'loginStop':
    case 'snsLinkStop':
      return void shell(k).catch((e) => fall(reason(e)))
    case 'logoutAsk':
      return confirmAction(
        tr('Sign out?'),
        tr(
          'This removes your Vibemon account from this {machine} and stops sync. Posts you already scheduled still go out.',
          { machine: machine() },
        ),
        'logout',
        tr('Sign out'),
      )
    case 'logout':
      return void shell('logout')
        .then(() => toast(tr('Signed out.')))
        .catch((e) => fall(reason(e)))
    case 'snsLink':
      return void shell('snsLink', arg)
        .then(() => toast(tr('Finish connecting the account in your browser.')))
        .catch((e) => fall(reason(e)))
    case 'snsUnlinkAsk':
      return confirmAction(
        tr('Disconnect {channel}?', { channel: placeNames()[arg] ?? arg }),
        tr('Disconnecting also cancels your scheduled posts.'),
        'snsUnlink:' + arg,
        tr('Disconnect'),
      )
    case 'snsUnlink':
    case 'snsCancel':
      return void shell(k, arg).catch((e) => fall(reason(e)))
    case 'snsClaim':
      return void shell('snsClaim')
        .then((c) => {
          claimCode = String((c as { code?: string })?.code || '')
          postDialog(
            tr('Link to Tellscene'),
            `<div class="codebox"><pre>${E(claimCode)}</pre></div>` +
              note(
                tr(
                  'Sign in to Tellscene and enter this code to use the social accounts you connected here in Tellscene too. The code only works for a short time.',
                ),
                'link',
              ) +
              btn(tr('Copy code'), 'copyClaim', 'copy'),
          )
        })
        .catch((e) => fall(reason(e)))
    case 'copyClaim':
      return copy(claimCode)
    case 'pubOk':
      v.show = !v.show
      return paint()
  }
  if (p && usable(p)) {
    const d = p.drafts[ch]
    switch (k) {
      case 'intent': {
        const text = $<HTMLTextAreaElement>('.postInput')?.value || d.text
        return void openComposer(controller, p, ch, text)
      }
      case 'publish': {
        const at = v.filter
          ? epochOf($<HTMLInputElement>('input[type=datetime-local]')?.value || v.text || '')
          : 0
        if (!v.show || (v.page === 'review' && v.key !== reviewKey(p.id, ch)))
          return fall(tr('Check the post first.'))
        if (v.filter && at < S.R.now + 120) return fall(tr('Pick a time at least 2 minutes from now.'))
        // Without its picture an approved post is a different post, so it waits.
        const drawn = withPicture(p, ch)
          ? toPng(coverSVG(p), 1200, 504).then((png) => ({ png, alt: coverAlt(p) }))
          : Promise.resolve(undefined)
        return void drawn
          .then((picture) =>
            shell(
              'snsPublish',
              JSON.stringify({
                project: p.id,
                channel: net[ch],
                rev: d.rev,
                approved: true,
                at: at || undefined,
                picture,
              }),
            ),
          )
          .then(() => {
            v.show = false
            // The first reply with the address comes next, so the page stays on this post.
            go(v.filter ? 'queue' : 'home', { p: p.id, idx: v.filter ? '' : 'post' })
          })
          .catch((e) => fall(reason(e)))
      }
      case 'toggleMedia':
        return void send({ op: 'media', id: p.id, channel: ch })
      case 'aiWrite':
        return void shell('write', JSON.stringify({ id: p.id, wish: '' }))
          .then(() => toast(tr('Writing the post. It usually takes about 20 seconds.')))
          .catch((e) => toast(String(e)))
      case 'restoreDraft':
        return d.undo
          ? void send({ op: 'undo', id: p.id, channel: ch }, { msg: tr('Restored the previous wording.') })
          : undefined
    }
  }
  if ((k === 'channels' || k === 'queue') && signedIn()) void shell('snsRefresh').catch(() => null)
  if (title(k)) {
    let extra: Partial<View> = {}
    if (
      ['home', 'edit', 'finding', 'queue', 'tone', 'project', 'context', 'memo', 'evidence', 'liveSession', 'approval'].includes(
        k,
      ) &&
      arg !== undefined
    )
      extra =
        k === 'evidence' || k === 'liveSession'
          ? { p: n, idx: arg2 || '' }
          : {
              p: n,
              ch: arg2 === undefined || isNaN(Number(arg2)) ? S.ch : Number(arg2),
            }
    go(k, extra)
  }
}

// ---- input ---------------------------------------------------------------

const timers: Record<string, number> = {}
// Flush the current text before a tone change, copy, card or source switch.
let pendingDraft: (() => Promise<void>) | undefined
let saving: Promise<void> | undefined
async function flushDraft() {
  if (saving) await saving
  if (!pendingDraft) return
  const save = pendingDraft
  pendingDraft = undefined
  saving = save()
  try {
    await saving
  } finally {
    saving = undefined
  }
}
const later = (key: string, run: () => void) => {
  clearTimeout(timers[key])
  timers[key] = window.setTimeout(run, 320)
}
function typed(t: HTMLInputElement | HTMLTextAreaElement) {
  inputs(t as HTMLInputElement)
  typedBoard(t, controller)
  const key = t.dataset.bind
  if (!key) return
  const a = t.closest('[data-pane]') as HTMLElement
  const v = current()
  if (t.closest('.weekly')) fitText(t)
  if (weekTyped(t) || contentTyped(t, controller)) return
  if (key === 'draft') {
    const p = proj(v.p)
    if (!p) return
    const limit = p.drafts[v.ch].limit
    const size = postUnits(t.value, v.ch)
    const count = $('[data-count]', a)
    if (count) {
      count.textContent = `${size} / ${limit}`
      count.classList.toggle('danger', size > limit || !t.value.trim())
    }
    const ring = $('[data-ring]', a)
    if (ring) {
      const r = ringState(size, limit)
      ring.setAttribute('class', `netRing ${r.tone}`)
      ring.querySelector('.fill')?.setAttribute('stroke-dashoffset', r.offset)
    }
    const id = p.id
    const channel = v.ch
    pendingDraft = async () => {
      const text = t.value
      const ok = await send(
        {
          op: 'saveDraft',
          id,
          channel,
          text,
          source: t.dataset.source,
          rev: Number(t.dataset.rev),
        },
        { quiet: true },
      )
      if (!ok) {
        show(
          `<h2>${tr('Unsaved changes')}</h2><p>${tr('The source or draft changed in another window. Copy your text before reloading.')}</p><textarea readonly rows="6">${E(text)}</textarea>${btn(tr('Reload draft'), 'reloadDraft')}`,
        )
        return
      }
      const d = proj(id)?.drafts[channel]
      if (d) t.dataset.rev = String(d.rev)
      const warn = $('[data-warning]', a)
      if (d && warn && t.isConnected) {
        warn.textContent = d.problem || ''
        $$<HTMLButtonElement>(
          '[data-do="copy:draft"].btn, [data-do="intent"].btn, .gate, .postFoot [data-do^="review:"], .postFoot [data-do^="connect:"]',
          a,
        ).forEach((b) => (b.disabled = !!d.problem))
      }
    }
    later('draft', () => void flushDraft())
    return
  }
  if (key === 'about') {
    U.about[Number(t.dataset.id)] = t.value
    return later('about', () => !typing() && paint(true))
  }
  if (key === 'voice') return later('voice', () => void send({ op: 'voice', text: t.value }, { quiet: true }))
  if (key.startsWith('persona')) {
    const text = (unsaved[key] = t.value)
    const saved = () => unsaved[key] === text && delete unsaved[key]
    return later(
      key,
      () =>
        void send(
          key === 'personaIntro'
            ? { op: 'personaIntro', text }
            : { op: 'personaNote', axis: Number(key.slice(11)), text },
          { quiet: true },
        ).then(saved),
    )
  }
  if (key === 'text' && v.show && (v.page === 'review' || v.page === 'approval')) {
    v.show = false
    const ok = $('[data-do=pubOk]')
    ok?.setAttribute('aria-checked', 'false')
    const post = $<HTMLButtonElement>('[data-do=publish]')
    if (post) post.disabled = true
  }
  ;(v as unknown as Record<string, string>)[key] = t.value
  if (key === 'key') {
    const box = $('[data-results]', a)
    if (box) box.innerHTML = found(v) ?? results(v)
  }
}
function chosen(t: HTMLSelectElement) {
  const k = t.dataset.opt
  if (!k) return
  const n = Number(t.value)
  const v = current()
  if (k === 'jumpProject') return go('context', { p: n })
  if (k === 'engine' && n > 0 && !S.R.live.writers?.[n - 1]) {
    t.value = String(S.R.settings.engine)
    return toast(
      tr("Couldn't find {tool} on this computer. Install it, sign in once, then choose it again.", {
        tool: n === 1 ? 'Claude Code' : 'Codex',
      }),
    )
  }
  if (['engine', 'retention', 'language'].includes(k))
    return void send({ op: 'level', key: k, value: n })
  if (k === 'range') v.range = n
  if (k === 'choice') v.choice = n
  paint(true)
}
const typing = () => {
  if (document.querySelector('.cm-columns [data-scope]') || dialog().open) return true
  const el = document.activeElement
  return !!el && document.hasFocus() && el.matches('textarea,input') && !!(el as HTMLElement).dataset.bind
}

/** Someone pressed a part of the picture they are changing. */
function pointed(text: string) {
  if (current().page !== 'make' || !text) return
  U.point = text
  U.pointing = false
  paint(true)
  $<HTMLTextAreaElement>('textarea[data-say]')?.focus()
}
/** A look came back from the tool: check it, and say so if they moved on. */
async function made(id: string) {
  const own = S.R.board.own.find((o) => o.id === id)
  if (!own) return
  const here = () => current().page === 'make' && current().idx === id
  // The view they just asked for is the one to show.
  const [now, was] = own.versions.slice(-2).reverse()
  if (here() && now && own.cur === own.versions.length - 1) {
    if (!was || !was.full) U.view = now.full ? 'full' : 'card'
    paint(true)
  }
  const away = !here()
  await prove(controller, id, true)
  if (away && !here()) toast(tr('“{name}” is drawn. You can open it on the left.', { name: own.name || tr('New app') }))
  if (here() && !dialog().open) offer(controller, id)
}
const askChat = (board: string, facts: string[]) => void native('pluginChat', JSON.stringify({ board, facts }))
const readTiles = () =>
  takeReadings(askChat).then(
    (changed) => {
      if (changed) typing() ? (stale = true) : paint(true)
      void tellPhone(shell).then(() => redraw(shell))
    },
  )

export async function start() {
  S.win = label()
  S.R = await load()
  S.social = ((await shell('account').catch(() => null)) as Social | null) || S.social
  watchNumber(() => paint())
  if (S.win === 'main') {
    bindMotion(route)
    const status = await shell('tools').catch(() => null)
    if (Array.isArray(status)) tools.linked = status as Binding[]
  }
  if (S.win === 'main' && !S.R.live.sample && !mustSignIn()) void shell('snsRefresh').catch(() => null)
  if (S.win === 'main') {
    loadTeams(controller)
    loadAssistant(controller)
    bindArrange(controller)
    watchNear(controller)
    // Coming back from asking on the phone or in the browser.
    window.addEventListener('focus', () => {
      if (!typing() && meet()) paint(true)
      if (current().page === 'mcp') loadAssistant(controller)
    })
  }
  S.selected = openIdeas()[0]?.[0].id ?? projects()[0]?.id ?? 0
  U.openedAt = S.R.now
  S.pane = pane(spec(S.win === 'pop' ? 'menu' : 'content'))
  S.overlay = S.R.setup < S.R.done
  paint()
  document.addEventListener('click', (e) => {
    const day = (e.target as HTMLElement).closest<HTMLButtonElement>('button[data-point]')
    if (day) return pointed(day.dataset.point as string)
    const b = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-do]')
    if (!b || b.disabled) return
    const cmd = b.dataset.do as string
    if (pendingDraft || saving)
      void flushDraft().then(() => {
        if (!dialog().open) route(cmd)
      })
    else route(cmd)
  })
  // A picture whose file is gone leaves its words, not a torn page.
  document.addEventListener(
    'error',
    (e) => {
      const t = e.target
      if (t instanceof HTMLImageElement && t.closest('.ct')) t.classList.add('gone')
    },
    true,
  )
  onPoint(pointed)
  onWant((kind, value) => {
    if (kind === 'copy') return void (value.trim() && copy(value))
    const at = (current().page === 'full' || ownId()) && opened(value)
    if (!at) return
    if (ownId()) void native('main', `evidence:${at[0]}:${at[1]}`)
    else go('evidence', { p: at[0], idx: at[1] })
  })
  onHand((wish) => {
    if (!dialog().open) askWork(controller, wish)
  })
  onKeepFail((why) => toast(reason(why) || tr("Couldn't save. Try again.")))
  window.addEventListener('pagehide', () => {
    void flushKeeps()
    void settle(controller)
  })
  document.addEventListener('input', (e) => typed(e.target as HTMLInputElement))
  document.addEventListener('change', (e) => {
    const clock = e.target as HTMLInputElement
    if (clock.dataset.clock && clock.value) {
      const [hh, mm] = clock.value.split(':').map(Number),
        n = 60 * hh + mm
      const s = S.R.settings
      void send({
        op: 'quietHours',
        start: clock.dataset.clock === 'start' ? n : s.quietStart,
        end: clock.dataset.clock === 'end' ? n : s.quietEnd,
      })
    }
    const pick = e.target as HTMLSelectElement
    if (pick.dataset.pace) route(picked(pick))
    else if (pick.matches('select')) chosen(pick)
  })
  document.addEventListener('focusout', () => {
    if (stale) window.setTimeout(() => !typing() && stale && ((stale = false), paint(true)), 0)
  })
  document.addEventListener('keydown', (e) => {
    if (dialog().open || e.isComposing) return
    if (S.win === 'main' && cover()) {
      if (e.key === 'Escape' && cover() === 'offer') route('upLater')
      return
    }
    if (e.key === 'Enter' && !e.shiftKey && (e.target as HTMLElement)?.matches?.('textarea[data-say]')) {
      e.preventDefault()
      return route('bSay')
    }
    if (e.key === 'Enter' && (e.target as HTMLElement)?.matches?.('[data-bind=wish]')) {
      e.preventDefault()
      return void flushDraft().then(() => route('wkWish'))
    }
    if (e.key === 'Enter' && (e.target as HTMLElement)?.matches?.('[data-bind=ctWish]')) {
      e.preventDefault()
      return route('ctWish:' + (e.target as HTMLElement).dataset.id)
    }
    if (e.key === 'Enter' && (e.target as HTMLElement)?.matches?.('.formBox input'))
      return route(U.form === 'code' ? 'tCheck' : 'tMake')
    if (layKeys(e, controller)) return
    if (e.key === 'Escape' && U.menu) return route('bMenu:')
    if (e.key === 'Escape' && closeNear(controller)) return
    if (e.key === 'Escape' && !ownId()) back()
    if (S.win === 'main' && (e.metaKey || e.ctrlKey) && ['k', ','].includes(e.key.toLowerCase())) {
      e.preventDefault()
      if (!S.overlay) route(e.key === ',' ? 'pref:general' : 'find')
    }
  })
  document.addEventListener('mousedown', (e) => {
    const t = e.target as HTMLElement
    if (e.button === 0 && t.closest('[data-drag]') && !t.closest('button,input,select,textarea,a')) {
      if (e.detail === 2 && S.win === 'main') void native('zoom')
      else drag()
    }
  })
  await on('buddy-refresh', (why) => {
    // A coding tool waits for the photographs.
    if (why.startsWith('proof:')) return S.win === 'main' ? void look(why.slice('proof:'.length)) : undefined
    if (why.startsWith('terminal:')) return S.win === 'main' ? void tell(why.slice('terminal:'.length)) : undefined
    if (why === 'social')
      return void shell('account')
        .then(async (next) => {
          const signed = !mustSignIn()
          const prev = JSON.stringify(
            S.social.accounts.map((a) => [a.channel, a.handle, a.binding, a.linkedAt, a.state]),
          )
          S.social = next as Social
          watchNumber(() => paint())
          if (!S.R.live.sample && (mustSignIn() || !signed)) {
            forgetChannels()
            dialog().close()
            dialog().innerHTML = ''
            pendingDraft = undefined
            S.R = await load()
            S.overlay = S.R.setup < S.R.done
            S.pane = pane(spec(S.win === 'pop' ? 'menu' : 'content'))
            S.selected = projects()[0]?.id ?? 0
            if (S.win === 'main' && !mustSignIn() && S.R.setup === 0) route('step:1')
            paint()
          } else if (
            prev !==
            JSON.stringify(
              S.social.accounts.map((a) => [a.channel, a.handle, a.binding, a.linkedAt, a.state]),
            )
          ) {
            dialog().close()
            dialog().innerHTML = ''
            paint()
          }
          if (S.R.live.sample && S.win === 'main' && signedIn() && S.R.setup === 0) route('step:1')
          if (S.social.message) toast(S.social.message)
          if (typing()) stale = true
          else paint(true)
        })
        .catch(() => null)
    if (why === 'written') toast(tr('The post is ready. Read it once before it goes up.'))
    else if (why.startsWith('write-failed:')) toast(why.slice('write-failed:'.length))
    else if (why.startsWith('make-failed:')) toast(why.slice('make-failed:'.length))
    if (S.win === 'main' && (why === 'work' || why.startsWith('kept:'))) carrySoon(shell)
    // This window saved it and already shows it.
    if (why === 'kept:' + S.win) return
    // The small window reads everything when it opens. Until then a number
    // that moves every few seconds is not worth a whole report.
    if (why === 'now' && S.win === 'pop' && document.hidden) return
    const drawing = S.R.live.making
    void load().then((r) => {
      S.R = r
      if (ownId()) return paint(true)
      if (S.win === 'main' && (why === 'accounts' || why === 'draft' || why === 'making' || why === 'work' || why.startsWith('kept:'))) {
        // The words being typed stay: a board screen changes in place.
        const board = !dialog().open && !!boards[current().page]
        return board || !typing() ? paint(true) : void (stale = true)
      }
      if (S.win === 'main') {
        if (why === 'made') void made(drawing || S.R.board.open)
        if (why === 'greeted') greeted(controller)
        if (why.startsWith('draft:')) drafted(controller, why.slice('draft:'.length), typing())
        void readTiles()
      }
      if (S.win === 'pop' && why === 'open') {
        U.openedAt = S.R.now
        if (!usable(proj(S.selected))) S.selected = openIdeas()[0]?.[0].id ?? S.selected
        S.pane = pane(spec('menu', { p: S.selected }))
        return paint()
      }
      if (S.R.setup < S.R.done && S.win === 'main' && why === 'change' && !S.overlay && !S.R.projects.length)
        S.overlay = true
      // A rewrite replaces the text even while the cursor is still in it: the
      // app took it only because nothing had been typed since it was asked for.
      if (typing() && !(why === 'written' && !dialog().open)) stale = true
      else paint(true)
    })
  })
  await on('buddy-route', (cmd) => {
    S.overlay = S.R.setup < S.R.done
    S.sheet = -1
    void load().then((r) => {
      S.R = r
      route(cmd || 'content')
    })
  })
  await shell('ready').catch(() => null)
  if (S.win === 'main') void readTiles()
}
export { diagnostic, channels }
