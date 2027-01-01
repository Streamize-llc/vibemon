import { I, inlineMark } from '../art'
import { $, E, S, channels, type View } from '../kit'
import { tr } from '../i18n'
import { accountOf, linked, net, signedIn, withPicture } from '../social'
import { storyFacts, proj, projects } from '../views'
import type { Action } from '../types'
import { badge, cta, group, icon, ink, notice, profileName, row, time } from './kit'
import { context, record, storyRow, waitingRows, workSearch } from './work'
import { bounce, chapter } from './motion'
import { terminalAct } from '../board/terminal'
import { workshopAct } from '../board/workshop'
import { accessForm, begin, compareTools, request, tools, type Binding } from './tools'

export interface Controller {
  go: (page: string, args?: Partial<View>, style?: string) => void
  paint: (keep?: boolean) => void
  copy: (s: string) => void
  send: (action: Action, o?: { quiet?: boolean; msg?: string; keep?: boolean }) => Promise<boolean>
  native: (op: string, value?: string) => Promise<unknown>
  toast: (s: string) => void
  show: (html: string) => void
  route: (cmd: string) => void
  /** Reads everything again after something changed on the native side. */
  reload: () => Promise<void>
}
let busy = false
export function dispatch(cmd: string, c: Controller): boolean {
  const [k, arg, b] = cmd.split(':'),
    n = Number(arg),
    v = S.pane.cur,
    r = S.R,
    s = r.settings,
    p = proj(v.p)
  const { go, paint, copy, send, native, toast, show, route } = c
  const modal = (title: string, body: string, footer = '') =>
    show(
      `<section class="butterHost sheetBody"><header><h2>${title}</h2>${icon('close', 'x', tr('Close'))}</header><div class="dialogBody">${body}</div>${footer ? `<footer>${footer}</footer>` : ''}</section>`,
    )
  const ask = (title: string, body: string, act: string, label: string) =>
    modal(title, notice(body, 'shield'), cta('close', tr('Cancel'), false, 'pale') + cta(act, label))
  const abilities = (review = false) => {
    const x = accessForm(review)
    modal(x.name, x.body, x.footer)
  }
  switch (k) {
    case 'workshop':
    case 'copyCommand':
      workshopAct(c, k, arg)
      break
    case 'terminal':
    case 'copyTerminal':
      void terminalAct(c, k, arg)
      break
    case 'chapter':
      chapter(n)
      break
    case 'jump':
      bounce()
      break
    case 'terms':
    case 'policy':
      void native(k)
      break
    case 'noAuth':
      modal(
        tr('Vibemon account'),
        notice(
          S.R.live.sample
            ? tr('Preview with sample data. Choose the local option to explore.')
            : tr("Sign-in isn't available in this build"),
        ),
        cta('close', tr('OK')),
      )
      break
    case 'accountHelp':
      modal(
        tr('Delete account'),
        notice(
          tr('Open Vibemon on your phone, then select Settings → Delete account. This cannot be undone.'),
          'alert',
        ),
        cta('close', tr('OK')),
      )
      break
    case 'localPolicy':
      modal(
        tr('What Vibemon reads'),
        notice(
          tr(
            'Vibemon reads Claude Code and Codex records for the selected projects. Masked summaries, drafts and bookmarks are stored locally. Only projects with sync enabled are shared with your other devices.',
          ),
          'lock',
        ) +
          notice(
            tr(
              'Some plugins show what tokens would cost, lines changed, checks, deploys and stars. These are read only for the projects you chose, and only while such a plugin is in use. Checks, deploys and stars are asked from GitHub and Vercel through the programs you signed in to yourself.',
            ),
            'activity',
          ),
        cta('policy', tr('Privacy policy')),
      )
      break
    case 'library':
    case 'direction':
    case 'progress':
    case 'crew':
    case 'saved':
      if (S.R.setup < S.R.done) {
        S.overlay = true
        paint()
        break
      }
      go(k)
      break
    case 'readWork':
      go('work', { p: n, idx: b || '' })
      break
    case 'roll': {
      const list = projects(),
        i = list.findIndex((x) => x.id === v.p)
      if (i >= 0 && list[i + n]) go('work', { p: list[i + n].id })
      break
    }
    case 'facts':
      v.show = !v.show
      paint(true)
      break
    case 'bookmark': {
      const e = record(v)?.e
      if (p && e) void send({ op: 'bookmark', id: p.id, event: e.id, on: !p.bookmarks.includes(e.id) })
      break
    }
    case 'history':
      if (p) modal(E(p.name), p.events.map((e) => storyRow(p, e)).join('') || notice(tr('No record')))
      break
    case 'copyWork':
      copy(context(v))
      break
    case 'previewTeam':
      v.p = n
      paint(true)
      break
    case 'previewText':
    case 'firstProof': {
      const p = proj(n)
      if (p)
        modal(
          E(p.name),
          notice(E(p.observed || tr('No record')), 'code') +
            `<p class="context">${E(context({ ...v, p: n, idx: '' }))}</p>`,
          cta('close', tr('OK')),
        )
      break
    }
    case 'waitFor': {
      const wait = r.live.now.rows.find((x) => x.id === arg && x.waits)
      if (wait)
        modal(
          E(wait.name),
          row('', inlineMark(wait.tool), E(wait.title), E(wait.tool) + ' · ' + time(wait.since)) +
            notice(tr('Review and answer in the original coding tool.'), 'bubble'),
          cta('readWork:' + wait.project, tr('View record')),
        )
      break
    }
    case 'waits':
      modal(tr('Notifications'), waitingRows(500))
      break
    case 'projectShortcuts':
      modal(
        tr('Project list'),
        projects()
          .map((p) => row('readWork:' + p.id, badge(p, ink(p)), E(p.name)))
          .join('') || notice(tr('No projects chosen'), 'folder'),
        cta('pref:projects', tr('Manage projects')),
      )
      break
    case 'find':
      modal(
        tr('Quick search'),
        `<label class="search">${I('search')}<input data-find placeholder="${tr('Search')}" aria-label="${tr('Search')}" type="search" /></label><div data-found>${workSearch('')}</div>`,
      )
      $('[data-find]')?.focus()
      break
    case 'pref':
      if (S.R.setup < S.R.done) {
        if (arg === 'projects') route('step:1')
        else toast(tr('Finish setup to open settings.'))
        break
      }
      S.overlay = false
      go('pref', { idx: arg || 'general' })
      break
    case 'focus':
      S.selected = n
      paint(true)
      break
    case 'source':
      if (s.sources[n] && r.projects.length)
        ask(
          tr('Projects and records'),
          tr('Turning this off removes the local records from this tool.'),
          'slot:sources:' + n,
          tr('Continue'),
        )
      else route('slot:sources:' + n)
      break
    case 'choose':
      if (b === '0')
        ask(
          tr('Projects and records'),
          tr('Unchecking a project erases its summaries and stops reading it.'),
          'pick:' + arg + ':0',
          tr('Continue'),
        )
      else route('pick:' + arg + ':1')
      break
    case 'syncPick': {
      const p = proj(n)
      if (p?.sync) route('mark:' + n + ':sync')
      else if (p && signedIn())
        ask(
          E(p.name),
          tr(
            'Sync masked work summaries, recent records and both drafts with other devices on this account?',
          ),
          'mark:' + n + ':sync',
          tr('Continue'),
        )
      break
    }
    case 'keepDays':
      if (s.retention > n)
        ask(
          tr('Keep summaries for'),
          tr('Shortening this period removes older local records.'),
          'keepApply:' + n,
          tr('Continue'),
        )
      else route('keepApply:' + n)
      break
    case 'keepApply':
      void send({ op: 'level', key: 'retention', value: n })
      break
    case 'review': {
      const ch = Number(b),
        p = proj(n)
      if (p && linked(ch) && !p.drafts[ch].problem) go('review', { p: n, ch, key: reviewKey(n, ch) })
      else toast(tr('Check the post again.'))
      break
    }
    case 'schedule':
      v.show = false
      v.filter = n
      paint()
      break
    case 'proof':
      if (p) modal(tr('Work evidence'), storyFacts(p), cta('close', tr('OK')))
      break
    case 'connect':
      if (linked(n)) {
        go('channels')
        break
      }
      if (accountOf(n)?.state === 'unavailable') {
        toast(tr("{channel} can't be connected yet.", { channel: channels[n] }))
        break
      }
      modal(
        tr('Connect {channel}', { channel: channels[n] }),
        `<div class="connection">${I('link')} Vibemon ${I('forward')} Tellscene ${I('forward')} ${I(n ? 'threads' : 'twitter')}</div>` +
          notice(
            signedIn()
              ? tr(
                  'Check the account and posting access in Tellscene. Connecting does not publish your draft.',
                )
              : tr('Sign in to Vibemon to connect a social account through Tellscene.'),
            'lock',
          ),
        cta('close', tr('Cancel'), false, 'pale') +
          cta(
            signedIn() ? 'snsLink:' + net[n] : S.R.setup < S.R.done ? 'login:google' : 'pref:account',
            signedIn() ? tr('Start connection') : tr('Vibemon account'),
          ),
      )
      break
    case 'extension':
      begin(n)
      abilities()
      break
    case 'compareTools':
      modal(tr('Coding tools'), compareTools(), cta('close', tr('OK')))
      break
    case 'toolPick':
    case 'folderPick':
    case 'grantPick': {
      const values = k === 'toolPick' ? tools.targets : k === 'folderPick' ? tools.folders : tools.grants
      if (values.includes(n)) values.splice(values.indexOf(n), 1)
      else values.push(n)
      abilities()
      break
    }
    case 'toolLife':
      tools.lifetime = n
      abilities()
      break
    case 'toolEdit':
      tools.warning = ''
      abilities()
      break
    case 'toolCheck': {
      if (busy) break
      busy = true
      const spec = JSON.stringify(request())
      const panel = document.querySelector('[data-do="toolCheck"]')
      void native('previewTools', spec)
        .then((response) => {
          if (!response || !panel?.isConnected || spec !== JSON.stringify(request())) return
          const result = response as { binary?: string; error?: string }
          tools.binary = result.binary || ''
          tools.warning = result.error || ''
          abilities(true)
        })
        .finally(() => {
          busy = false
        })
      break
    }
    case 'toolRemove':
      ask(
        tr('Disconnect'),
        tr('Remove this connection from all previously selected tools and projects?'),
        'toolDelete',
        tr('Disconnect'),
      )
      break
    case 'toolStatus':
    case 'toolApply':
    case 'toolDelete': {
      if (busy) break
      busy = true
      const plan = request()
      void native(
        k === 'toolStatus' ? 'tools' : 'setTools',
        k === 'toolStatus' ? undefined : JSON.stringify(k === 'toolDelete' ? { ...plan, links: [] } : plan),
      )
        .then((data) => {
          if (!Array.isArray(data)) return
          tools.linked = data as Binding[]
          paint(true)
          modal(
            tr('Connection diagnostics'),
            (k === 'toolApply'
              ? notice(
                  tr('Open the project in your coding tool to finish setup. Review any trust prompts there.'),
                  'ok',
                )
              : '') +
              group(
                tr('Projects and records'),
                row(
                  '',
                  'display',
                  profileName(),
                  r.live.scanning ? tr('Looking for session history…') : time(s.scanned),
                ),
              ) +
              (tools.linked.length
                ? group(
                    tr('Coding tools'),
                    tools.linked
                      .map((b) =>
                        row(
                          '',
                          'code',
                          E(proj(b.project)?.name) + ' · ' + codingLabel(b),
                          b.status === 'linked'
                            ? tr('Connected') +
                                (b.kind === 1 ? ' · ' + E(new Date(b.expires * 1000).toLocaleString()) : '')
                            : b.status === 'expired'
                              ? tr('Expired')
                              : b.status === 'paused'
                                ? tr('Paused')
                                : tr('Review existing settings'),
                        ),
                      )
                      .join(''),
                  )
                : notice(tr('Only local reading is enabled.'))),
            cta('close', tr('OK')),
          )
        })
        .finally(() => {
          busy = false
        })
      break
    }
    default:
      return false
  }
  return true
}
const codingLabel = (b: Binding) =>
  [tr('Handoff command'), tr('MCP connection'), tr('Event hooks')][b.kind] +
  ' · ' +
  (b.tool ? 'Codex' : 'Claude Code')
export function reviewKey(id: number, ch: number) {
  const p = proj(id)
  return JSON.stringify([
    id,
    ch,
    p?.drafts[ch]?.rev,
    p ? withPicture(p, ch) : false,
    p?.story.source,
    accountOf(ch)?.binding,
    accountOf(ch)?.linkedAt,
    accountOf(ch)?.handle,
    S.social.account.email,
  ])
}
export function inputs(t: HTMLInputElement) {
  if (t.hasAttribute('data-find')) {
    const found = $('[data-found]')
    if (found) found.innerHTML = workSearch(t.value)
  }
}
