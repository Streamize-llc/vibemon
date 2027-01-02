// Every command the content pages send.
import { shell } from '../bridge'
import type { Controller } from '../buddy/controls'
import { tr } from '../i18n'
import { S } from '../kit'
import type { Out } from '../types'
import { epochOf, localOf } from '../social'
import { booked, dropDialog, marked, pieceAt, taking } from './content'
import { U } from './state'

type Change = { do: string } & Record<string, unknown>
const reason = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : '')
const failed = (c: Controller, e: unknown) => c.toast(reason(e) || tr("You can't do that right now."))
const change = (c: Controller, id: number, what: Change, msg = '') =>
  c.send({ op: 'content', id, change: what }, { keep: true, msg })

/** The words typed over a piece are kept a moment after the last key. */
const late: Record<string, number> = {}
async function keepWords(c: Controller, id: string) {
  clearTimeout(late[id])
  const one = pieceAt(id)
  const text = U.ct.caption[id]
  if (!one || text === undefined) return true
  if (text.trim() !== one.x.caption && !(await c.send({ op: 'content', id: one.p.id, change: { do: 'caption', piece: id, text } }, { quiet: true })))
    return false
  if (U.ct.caption[id] === text) delete U.ct.caption[id]
  return true
}
/** Hands a piece to the coding tool, and shows it at work. */
async function make(c: Controller, ask: Record<string, unknown>, busy: string) {
  if (U.ct.busy) return
  U.ct.busy = busy
  c.paint(true)
  try {
    const id = await shell('contentMake', JSON.stringify(ask))
    await c.reload()
    // A text needs nothing made: it goes straight to the editor.
    if (typeof id === 'string' && id) c.go('content', { idx: id })
    else if (ask.offer) {
      const p = S.R.projects.find((x) => x.id === ask.id)
      if (p) c.go('home', { p: p.id })
    }
  } catch (e) {
    await c.reload()
    failed(c, e)
  } finally {
    U.ct.busy = ''
    c.paint(true)
  }
}
/** Gives the person the file once, and the same file is not asked for again. */
async function saved(c: Controller, id: string, again = false) {
  const one = pieceAt(id)
  if (!one) return false
  const key = `${id}.${one.x.made.version}`
  if (!again && U.ct.saved.includes(key)) return true
  try {
    if (!(await shell('contentSave', JSON.stringify({ id: one.p.id, piece: id })))) return false
  } catch (e) {
    failed(c, e)
    return false
  }
  U.ct.saved.push(key)
  return true
}
/** The opening scene is over, watched or skipped. It does not come back by
 * itself, even when that could not be written down right now. */
async function met(c: Controller, next: string) {
  const first = !S.R.picks.met
  U.ct.intro = false
  S.R.picks.met = true
  if (first) await c.send({ op: 'contentMet' }, { quiet: true, keep: true })
  c.go('content', { idx: next })
}
const counted = (text: string) => Number(text.replace(/[^\d]/g, '') || 0)

export function contentAction(cmd: string, c: Controller): boolean {
  const [k, a, b] = cmd.split(':')
  if (k === 'content') {
    U.ct.posting = U.ct.opened = ''
    U.ct.intro = false
    c.go('content', { idx: a ?? '' })
    return true
  }
  if (!/^ct[A-Z]/.test(k)) return false
  const product = Number(a)
  const one = pieceAt(a)
  switch (k) {
    case 'ctIntro':
      U.ct.intro = true
      c.go('content', { idx: '' })
      return true
    case 'ctMet':
      void met(c, a ?? '')
      return true
    case 'ctLook':
      void shell('look', JSON.stringify({ id: 0 }))
        .then(() => c.toast(tr('Looking for three other ideas. It takes one or two minutes.')))
        .catch((e) => failed(c, e))
      return true
    case 'ctMake':
      void make(c, { id: product, offer: b }, b)
      return true
    case 'ctPass':
      void change(c, product, { do: 'pass', offer: b }, tr('Left out. Ideas like this won’t come back.'))
      return true
    case 'ctBack':
      void change(c, product, { do: 'back', offer: b })
      return true
    case 'ctNotYet':
      U.ct.opened = U.ct.at = ''
      c.paint(true)
      return true
    case 'ctNum':
    case 'ctEdit':
    case 'ctOut':
    case 'ctNotOut':
    case 'ctTo':
      break
  }
  if (!one) {
    c.toast(tr('That piece is no longer here.'))
    return true
  }
  const { p, x } = one
  const key = `${x.id}:${b}`
  /** What was approved for later goes out as it was approved. */
  const stays = () => {
    if (!booked(x)) return false
    c.toast(tr('It’s scheduled to go out. Cancel that first.'))
    return true
  }
  switch (k) {
    case 'ctOpen':
      U.ct.posting = U.ct.opened = ''
      c.go('content', { idx: x.id })
      break
    case 'ctAgain':
      void make(c, { id: p.id, piece: x.id }, x.id)
      break
    case 'ctStop':
      void shell('contentStop', JSON.stringify({ id: p.id, piece: x.id }))
        .then(() => c.reload())
        .catch((e) => failed(c, e))
      break
    case 'ctDropAsk':
      if (stays()) break
      c.show(dropDialog(one))
      break
    case 'ctDrop':
      void shell('contentDrop', JSON.stringify({ id: p.id, piece: x.id }))
        .then(async () => {
          await c.reload()
          c.go('content', { idx: '' })
          c.toast(tr('Deleted.'))
        })
        .catch((e) => failed(c, e))
      break
    case 'ctWish': {
      if (stays()) break
      const text = (U.ct.wish[x.id] ?? '').trim()
      if (!text) {
        c.toast(tr('Write how it should change.'))
        document.querySelector<HTMLInputElement>('[data-bind=ctWish]')?.focus()
        break
      }
      void keepWords(c, x.id).then((ok) => {
        if (!ok) return
        return shell('contentWish', JSON.stringify({ id: p.id, piece: x.id, text })).then(
          async () => {
            delete U.ct.wish[x.id]
            await c.reload()
          },
          (e) => failed(c, e),
        )
      })
      break
    }
    case 'ctPost':
      void keepWords(c, x.id).then((ok) => {
        if (!ok) return
        U.ct.posting = U.ct.posting === x.id ? '' : x.id
        U.ct.opened = ''
        c.go('content', { idx: x.id })
      })
      break
    case 'ctSave':
      void saved(c, x.id, true).then((ok) => ok && c.toast(tr('Saved.')))
      break
    case 'ctCopy':
      c.copy(x.caption)
      break
    case 'ctAttach':
      c.copy('claude attach ' + x.job)
      break
    case 'ctTo':
      c.copy(x.caption)
      void saved(c, x.id).then(async (ok) => {
        if (!ok) return
        try {
          if (b === 'threads' || b === 'x') await shell('intent', JSON.stringify({ channel: b, text: x.caption }))
          else await shell('seek', JSON.stringify({ place: b, to: 'write', words: '' }))
        } catch (e) {
          return failed(c, e)
        }
        U.ct.opened = key
        c.paint(true)
      })
      break
    case 'ctAsk':
      if (!x.caption.trim()) {
        U.ct.posting = ''
        c.paint(true)
        c.toast(tr('Write the words that go with it first.'))
        break
      }
      U.ct.opened = key
      U.ct.at = ''
      c.paint(true)
      break
    case 'ctWhen':
      U.ct.at = b ? localOf(S.R.now + 3600) : ''
      c.paint(true)
      break
    case 'ctYes': {
      const at = U.ct.at ? epochOf(U.ct.at) : 0
      if (U.ct.at && at < S.R.now + 120) {
        c.toast(tr('Pick a time at least 2 minutes from now.'))
        break
      }
      // The same words, file and account that are on the screen, or nothing.
      const ask = { piece: x.id, place: b, version: x.made.version, text: x.caption, handle: taking(b)?.handle ?? '', approved: true, at }
      U.ct.opened = U.ct.at = ''
      void shell('contentPost', JSON.stringify(ask)).then(
        () => c.paint(true),
        (e) => {
          c.paint(true)
          failed(c, e)
        },
      )
      break
    }
    case 'ctOut':
      void change(c, p.id, { do: 'out', piece: x.id, place: b, url: (U.ct.link[x.id] ?? '').trim() }, tr('Noted. Write the numbers here in two days.')).then((ok) => {
        if (!ok) return
        U.ct.opened = ''
        delete U.ct.link[x.id]
        c.paint(true)
      })
      break
    case 'ctNotOut':
      void change(c, p.id, { do: 'notOut', piece: x.id, place: b })
      break
    case 'ctSee':
      void shell('contentSee', JSON.stringify({ piece: x.id, place: b })).catch((e) => failed(c, e))
      break
    case 'ctHeard':
      void change(c, p.id, { do: 'heard', piece: x.id, place: b }, tr('Good. You hear when somebody writes again.'))
      break
    case 'ctAddress':
      c.copy(marked(p, x))
      break
    case 'ctCameEdit':
      U.ct.came[x.id] = String(x.came.people)
      c.paint(true)
      break
    case 'ctCame': {
      const text = (U.ct.came[x.id] ?? '').trim()
      // Nobody is a number too, and an honest one.
      if (!/\d/.test(text)) {
        c.toast(tr('Write how many people came first.'))
        break
      }
      void change(c, p.id, { do: 'came', piece: x.id, people: counted(text) }, tr('Saved.')).then((ok) => {
        if (ok) delete U.ct.came[x.id]
        c.paint(true)
      })
      break
    }
    case 'ctEdit':
      U.ct.count[key] = {}
      c.paint(true)
      break
    case 'ctNum': {
      const before = x.out.find((o) => o.place === b)?.numbers
      const typed = U.ct.count[key] ?? {}
      const of = (name: keyof Out['numbers']) => (typed[name] === undefined ? (before?.[name] ?? 0) : counted(typed[name]))
      if (!of('views')) {
        c.toast(tr('Write how often it was seen first.'))
        break
      }
      void change(c, p.id, { do: 'numbers', piece: x.id, place: b, views: of('views'), likes: of('likes'), replies: of('replies'), shares: of('shares') }, tr('Saved.')).then((ok) => {
        if (ok) delete U.ct.count[key]
        c.paint(true)
      })
      break
    }
  }
  return true
}
/** What was typed on these pages, kept until it is used. */
export function contentTyped(t: HTMLInputElement | HTMLTextAreaElement, c: Controller): boolean {
  const key = t.dataset.bind as string
  const id = t.dataset.id as string
  if (key === 'ctWish') U.ct.wish[id] = t.value
  else if (key === 'ctLink') U.ct.link[id] = t.value
  else if (key === 'ctCame') U.ct.came[id] = t.value
  else if (key === 'ctAt') U.ct.at = t.value
  else if (key === 'ctCaption') {
    U.ct.caption[id] = t.value
    clearTimeout(late[id])
    late[id] = window.setTimeout(() => void keepWords(c, id), 600)
  } else if (key === 'ctNum') {
    const [piece, place, name] = id.split(':')
    ;(U.ct.count[`${piece}:${place}`] ??= {})[name] = t.value
  } else return false
  return true
}
