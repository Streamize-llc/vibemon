// Every command the marketing pages send, in both windows.
import { shell } from '../bridge'
import type { Controller } from '../buddy/controls'
import { tr } from '../i18n'
import { S, channels } from '../kit'
import type { Project } from '../types'
import { net } from '../social'
import { proj } from '../views'
import { U, products } from './state'
import { channelOf, choosing, joining, placeOf, productAt } from './week'

type Change = { do: string } & Record<string, unknown>
const reason = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : '')
const failed = (c: Controller, e: unknown) => c.toast(reason(e) || tr("You can't do that right now."))
const promo = (c: Controller, id: number, change: Change, msg = '') =>
  c.send({ op: 'promo', id, change }, { keep: true, msg })
const pause = (ms: number) => new Promise((done) => window.setTimeout(done, ms))

/** Opens a composer with the post in it, and remembers that it was opened.
 * Whether it went up is for the person to say. */
export async function openComposer(c: Controller, p: Project, ch: number, text = p.drafts[ch].text) {
  const idea = p.idea
  try {
    await shell('intent', JSON.stringify({ channel: net[ch], text }))
  } catch (e) {
    return failed(c, e)
  }
  if (S.win === 'pop') c.go('menu', {}, 'reset')
  else S.pane.cur.idx = ''
  if (await promo(c, p.id, { do: 'open', idea, place: placeOf(ch) }))
    c.toast(tr('Opened the {channel} composer in your browser.', { channel: channels[ch] }))
}
/** Lets AI write what a product is from its notes. `keep` saves it at once. */
async function introduce(c: Controller, ids: number[], keep: boolean) {
  let done = 0
  for (const id of ids) {
    U.intro = id
    c.paint(true)
    try {
      const out = (await shell('introduce', String(id))) as { about: string; site: string | null }
      const site = proj(id)?.week.site ? '' : (out.site ?? '')
      if (keep) {
        if (await c.send({ op: 'about', id, text: out.about }, { quiet: true })) done++
        if (site) await c.send({ op: 'promo', id, change: { do: 'site', text: site } }, { quiet: true })
      } else {
        U.about[id] = out.about
        if (site) U.site[id] = site.replace(/^https:\/\//, '')
        done++
      }
    } catch (e) {
      failed(c, e)
    }
  }
  U.intro = 0
  c.paint(true)
  return done
}
/** One press after choosing: what each product is, then the first reading. */
async function start(c: Controller) {
  const ids = choosing() ?? []
  const agreed = S.R.picks.on
  if (!(await c.send({ op: 'products', ids }, { quiet: true }))) return
  const blank = products().filter((p) => !p.about.trim())
  U.intro = blank[0]?.id ?? 0
  U.choose = null
  U.every = false
  S.selected = blank[0]?.id ?? products()[0]?.id ?? S.selected
  c.go('content', { idx: '' })
  if (blank.length) await introduce(c, blank.map((p) => p.id), true)
  // A folder that was just added is still being read.
  for (let i = 0; i < 120 && S.R.live.scanning; i++) await pause(500)
  if (!products().some((p) => p.about.trim())) return
  if (!agreed || blank.length) await c.send({ op: 'picks', on: true, join: agreed ? [] : joining() }, { keep: true })
}

export function weekAction(cmd: string, c: Controller): boolean {
  const [k, arg, b, d] = cmd.split(':')
  if (k === 'introduce') {
    if (!S.R.settings.engine) c.toast(tr('Choose an AI first.'))
    else
      void introduce(c, [Number(arg)], false).then((n) => {
        if (n) c.toast(tr('Written. Read it and change what’s off.'))
      })
    return true
  }
  if (!/^wk[A-Z]/.test(k)) return false
  const v = S.pane.cur
  const n = Number(arg)
  const p = productAt(['wkOpen', 'wkSent', 'wkNotYet', 'wkLook'].includes(k) && arg ? n : v.p)
  if (k === 'wkStart') return void start(c), true
  if (k === 'wkOwnOnly') {
    const ids = choosing() ?? []
    if (!ids.length) c.toast(tr('Choose a product first.'))
    else
      void c.send({ op: 'products', ids }, { quiet: true }).then((ok) => {
        if (!ok) return
        U.choose = null
        c.route('blankPost')
      })
    return true
  }
  if (!p) return true
  const id = p.id
  const w = p.week
  const back = () => ((v.idx = ''), c.paint(true))
  switch (k) {
    case 'wkStep':
      v.idx = arg
      c.paint()
      break
    case 'wkGo':
      v.idx = ''
      c.paint()
      break
    case 'wkSkip':
    case 'wkResume':
      v.idx = ''
      void promo(c, id, { do: 'skip', on: k === 'wkSkip' })
      break
    case 'wkPlain':
      void promo(c, id, { do: 'plain', on: true })
      break
    case 'wkOpen':
      void openComposer(c, p, Number(b))
      break
    case 'wkSent':
      if (w.opened) {
        const { idea, place } = w.opened
        v.idx = ''
        void promo(c, id, { do: 'sent', idea, place })
      }
      break
    case 'wkNotYet':
      v.idx = ''
      void promo(c, id, { do: 'notYet' })
      break
    case 'wkUnsent':
      void promo(c, n, { do: 'unsent', idea: b, place: d })
      break
    case 'wkNext': {
      const rows = p.ideas.filter((i) => !i.posted && i.texts.some((t) => t.trim()))
      const next = rows[(rows.findIndex((i) => i.id === p.idea) + 1) % rows.length]
      if (next) void c.send({ op: 'idea', id, idea: next.id }, { keep: false })
      break
    }
    case 'wkWish': {
      const wish = (U.wish[id] ?? '').trim()
      if (!wish) c.toast(tr('Write how it should change.'))
      else
        void shell('write', JSON.stringify({ id, wish }))
          .then(() => {
            delete U.wish[id]
            // A redraw leaves the box someone is in alone, so it is emptied here.
            const box = document.querySelector<HTMLInputElement>('[data-bind=wish]')
            if (box) box.value = ''
            c.paint(true)
          })
          .catch((e) => failed(c, e))
      break
    }
    case 'wkSeek': {
      const words = w.search[Number(b)] ?? (U.words[id] ?? '').trim()
      void c.native('seek', JSON.stringify({ place: arg, to: 'search', words }))
      break
    }
    case 'wkReplies':
      void c.native('seek', JSON.stringify({ place: arg, to: 'replies', words: '' }))
      break
    case 'wkAnswer': {
      const post = (U.asked[id] ?? '').trim()
      const before = arg === 'again' ? (U.answer[id] ?? '') : ''
      U.answering = id
      U.copied = 0
      c.paint(true)
      void shell('answer', JSON.stringify({ id, post, before }))
        .then((out) => (U.answer[id] = String(out)))
        .catch((e) => failed(c, e))
        .finally(() => {
          U.answering = 0
          c.paint(true)
        })
      break
    }
    case 'wkAnswerCopy':
      c.copy(U.answer[id])
      U.copied = id
      c.paint(true)
      break
    case 'wkReplied':
      delete U.asked[id]
      delete U.answer[id]
      U.copied = 0
      v.idx = ''
      void promo(c, id, { do: 'replied', on: true })
      break
    case 'wkChecked':
      v.idx = ''
      void promo(c, id, { do: 'checked', on: true })
      break
    case 'wkLook':
      void shell('look', JSON.stringify({ id }))
        .then(() => {
          c.go('content', { idx: '' })
          c.toast(tr('Looking for ideas for this product. It takes one or two minutes.'))
        })
        .catch((e) => failed(c, e))
      break
    case 'wkAt': {
      const ch = channelOf(arg)
      if (ch >= 0) v.ch = S.ch = ch
      v.idx = ch >= 0 ? 'post' : 'at-' + arg
      c.paint()
      break
    }
    case 'wkPiece':
      U.piecing = `${id}:${arg}`
      v.idx = 'at-' + arg
      c.paint()
      void shell('piece', JSON.stringify({ id, idea: p.idea, place: arg }))
        .catch((e) => failed(c, e))
        .finally(() => {
          U.piecing = ''
          c.paint(true)
        })
      break
    case 'wkPieceCopy':
    case 'wkPieceOpen': {
      const x = p.ideas.find((i) => i.id === p.idea)?.pieces[arg]
      if (!x) break
      if (k === 'wkPieceCopy') {
        c.copy(b === 'title' ? x.title : x.body)
        break
      }
      c.copy(`${x.title}\n\n${x.body}`)
      const idea = p.idea
      void shell('seek', JSON.stringify({ place: arg, to: 'write', words: '' }))
        .then(() => {
          v.idx = ''
          return promo(c, id, { do: 'open', idea, place: arg }, tr('Copied. Paste it on the page that opened.'))
        })
        .catch((e) => failed(c, e))
      break
    }
    case 'wkPlace':
      void promo(c, n, { do: 'place', place: b, on: d !== 'off' })
      break
    case 'wkAdding':
      U.adding = true
      c.paint(true)
      break
    case 'wkGoal':
      void promo(c, n, { do: 'goal', goal: Number(b) })
      break
    case 'wkTone':
      void promo(c, n, { do: 'tone', tone: Number(b) })
      break
    case 'wkSiteCopy':
      c.copy(w.site)
      break
    case 'wkSite':
      void promo(c, n, { do: 'site', text: U.site[n] ?? w.site }, tr('Saved.')).then((ok) => {
        if (ok) delete U.site[n]
        c.paint(true)
      })
      break
    case 'wkAvoid':
      void promo(c, n, { do: 'avoid', text: U.avoid[n] ?? w.avoid }, tr('Saved.')).then((ok) => {
        if (ok) delete U.avoid[n]
        c.paint(true)
      })
      break
    case 'wkPassed':
      U.passed = !U.passed
      c.paint(true)
      break
    case 'wkForgive':
      void promo(c, n, { do: 'forgive', title: proj(n)?.week.passed[Number(b)] ?? '' })
      break
    default:
      back()
  }
  return true
}
/** Text boxes on these pages are as tall as what is in them. Webviews that
 * don't do it by themselves are measured. */
const measured = !CSS.supports('field-sizing', 'content')
export function fitText(only?: Element) {
  if (!measured) return
  for (const t of only ? [only] : document.querySelectorAll('.weekly textarea'))
    if (t instanceof HTMLTextAreaElement) {
      t.style.height = 'auto'
      t.style.height = t.scrollHeight + 'px'
    }
}
/** What was typed on these pages, kept until it is used. */
export function weekTyped(t: HTMLInputElement | HTMLTextAreaElement): boolean {
  const key = t.dataset.bind as string
  if (!['wish', 'asked', 'answer', 'words', 'site', 'avoid'].includes(key)) return false
  ;(U as unknown as Record<string, Record<number, string>>)[key][Number(t.dataset.id)] = t.value
  const gate = (sel: string, open: boolean) =>
    document.querySelectorAll<HTMLButtonElement>(sel).forEach((x) => (x.disabled = !open))
  if (key === 'asked') gate('.gateAsk', t.value.trim().length >= 10 && !!S.R.settings.engine && !S.R.live.writing && !S.R.live.picking)
  if (key === 'words') gate('.wkSpots button', !!t.value.trim())
  if (key === 'answer') {
    const count = t.closest('.ink')?.querySelector('[data-count]')
    if (count) count.textContent = `${t.value.length} / 500`
  }
  return true
}
