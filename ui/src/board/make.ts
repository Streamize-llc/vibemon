// Making a plugin by talking. What was said, each look and the choices stay
// with the plugin, so the conversation can go on any day.
import { act, shell } from '../bridge'
import { I } from '../art'
import { tr } from '../i18n'
import { $, $$, B, E, S, type View } from '../kit'
import type { OwnPlugin } from '../types'
import type { Controller } from '../buddy/controls'
import { cta, icon as closeIcon } from '../buddy/kit'
import { account, accountName, aiButton, aiMenu, menuMask, withAi } from './ai'
import { bellView, bellWord, offerBells } from './alarm'
import { icon, mascot, critter } from './art'
import { sizes } from './arrange'
import { fitted, phoneStop, tellPhone, tellTeam } from './share'
import { catalog, copyOf, mine, owned, plugin, isMine, sized } from './catalog'
import { ALL, inScope, projects7, scopeName, spoken } from './facts'
import { boardName, colours, freshes, places } from './market'
import { freshHow, freshWord, pacePicker } from './pace'
import { check } from './runner'
import { boardShell, gold, options, pale, pressed, segment, switchRow } from './shell'
import { feels, firstWords, greet, samples, starting } from './start'
import { MINE, U, homes, onBoard } from './state'
import { teamOf } from './team'
import { described } from './tiles'
import { widget } from './widget'

export const canMake = () => S.R.live.sample || !!S.R.live.writers?.some(Boolean)
const busy = (o?: OwnPlugin) => !!o && S.R.live.making === o.id
const stamp = (o: OwnPlugin, n = o.cur) => `${o.id}:${o.versions[n]?.at ?? 0}`
const plainChips = () => [tr('Make the number bigger'), tr('Make it wider'), tr('Draw it in my own style')]
type Version = OwnPlugin['versions'][number]

export function making(v: View) {
  const o = owned(v.idx)
  if (!o || o.shelf) return starting(v)
  const ver = o.versions[o.cur]
  return boardShell(
    v,
    `<section class="workView"><div class="appStage" data-key="stage:${o.id}">${ver ? shown(o, ver) : waiting(o)}</div>${talk(o, ver)}${menuMask()}</section>`,
    { flush: true, head: bar(o, ver) },
  )
}

// ---- over the picture ----------------------------------------------------------

function bar(o: OwnPlugin, ver?: Version) {
  const placed = homes(o.id).length > 0
  const start = placed ? B(icon('prev', 15, 2) + tr('My board'), 'board', 'again') : B(icon('prev', 15, 2) + tr('Start over'), 'bAgain', 'again')
  const name = `<b class="oneLine">${E(o.name || tr('New app'))}</b>`
  if (!ver) return `${start}<i class="cut"></i>${name}`
  const vers =
    o.versions.length > 1
      ? `<span class="holder">${B(tr('Version {n}', { n: o.cur + 1 }) + icon('down', 12, 2.2), 'bMenu:vers', 'verPick', `${tr('Version {n}', { n: o.cur + 1 })}, ${tr('Earlier looks')}`).replace('<button', `<button aria-haspopup="dialog" aria-expanded="${U.menu === 'vers'}"`)}${
          U.menu === 'vers'
            ? `<div class="aiMenu vers" role="dialog" aria-label="${tr('Earlier looks')}">${o.versions.map((x, i) => pressed(B(`<b>${i + 1}</b><span class="oneLine">${E(x.label)}</span>`, 'bVer:' + i, 'aiRow'), i === o.cur)).join('')}</div>`
            : ''
        }</span>`
      : `<span class="ver">${tr('Version {n}', { n: 1 })}</span>`
  const at = U.bells ? '' : U.view
  const target = U.target
  const here = onBoard(target, o.id)
  const live = here && o.shown === o.cur
  const team = target !== MINE
  const go = live
    ? pale(icon('yes', 15, 2.4) + (team ? tr('On the team board') : tr('On my board')), 'bSee:' + target, false, 'done')
    : gold(
        here || onBoard(target, o.base)
          ? team
            ? tr('Apply to {team}', { team: E(boardName(target)) })
            : tr('Apply to my board')
          : team
            ? tr('Put on {team}', { team: E(boardName(target)) })
            : tr('Put on my board'),
        'bPlace:' + target,
        busy(o),
      )
  return `${start}<i class="cut"></i>${name}${vers}<span class="end">${pressed(B(icon('bell', 15) + bellWord(o), 'bBells', 'bellPick'), U.bells)}
 <span class="lab">${tr('Size')}</span>${segment(tr('Size'), [
   [tr('Card'), 'bView:card', at === 'card'],
   [tr('Big screen'), 'bView:full', at === 'full'],
   [tr('Phone'), 'bView:phone', at === 'phone'],
   [tr('Own window'), 'bView:window', at === 'window'],
 ])}<span class="lab">${tr('Style')}</span>${segment(tr('Style'), [
   ['Vibemon', 'bTone:0', !o.free],
   [tr('My style'), 'bTone:1', o.free],
 ])}${B(gear, 'bSets', 'tool', tr('Settings of this app'))}${go}</span>`
}
const gear = `<svg class="i" width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/></svg>`

// ---- the picture ----------------------------------------------------------------

function shown(o: OwnPlugin, ver: Version) {
  if (U.bells) return bellView(o)
  const state = U.checked[stamp(o)]
  const p = mine(o)
  const crew = teamOf(U.target)
  const scope = inScope(o.scope).length ? o.scope : ALL
  const kind = ver.plain ? catalog().find((x) => x.id === o.base)?.kind : ''
  const picks = !ver.plain || kind === 'fails'
  const draw = (full: boolean) =>
    widget(
      { p, span: o.span, scope, crew, key: (full ? 'y.' : 'x.') + o.id, full, phone: full && U.view === 'phone' },
      { h: full ? 0 : 168, fs: 14 },
      { version: o.cur, pick: full ? U.pointing : picks },
    )
  const over =
    busy(o) && !S.R.live.draft.fixing
      ? `<div class="redraw" role="status">${critter('#e3a91c', 3, 'bob')}<span>${tr('Drawing it again')}</span></div>`
      : ''
  const note =
    (busy(o) && S.R.live.draft.fixing) || state === 'fixing'
      ? tr('Some text was cut off, so it is being fixed')
      : state === 'bad'
        ? tr('Some text may be hard to read when a name is long. Say what to change')
        : ''
  const tail = note ? `<div class="stageNote" role="status">${note}</div>` : ''
  if (U.view === 'card')
    return `<div class="cardProof"><div class="proofCard ${o.span > 1 ? 'wide' : ''}">${draw(false)}<div class="label">${mascot(p, 24)}<b class="oneLine">${E(p.name)}</b></div></div><p>${ver.full ? tr('This card is on the board. Pressing it opens the big screen') : tr('This card is on the board')}${picks ? `<small>${tr('Press a part of the picture to talk about just that part')}</small>` : ''}</p></div>${tail}${over}`
  if (!ver.full)
    return `<div class="blankResult">${critter('#cfc8b7', 1)}<b>${tr('There is no big screen yet')}</b><span>${tr('It can show what the card has no room for, with things to press.')}</span>${gold(tr('Make the big screen'), 'bAddFull', busy(o))}</div>${tail}${over}`
  if (U.view === 'window')
    return `<div class="winStage"><div class="mockWin"><div class="winBar"><span aria-hidden="true"><i></i><i></i><i></i></span><b class="oneLine">${E(p.name)}</b></div>${draw(true)}</div>${pale(icon('out', 15, 2) + tr('Open in its own window'), 'bWindow:' + o.id)}</div>${tail}${over}`
  if (U.view === 'phone') return phoneStage(o, ver, E(p.name), draw(true), busy(o)) + tail + over
  return `<div class="fullStage">${draw(true)}</div>${tail}${over}`
}

/** The big screen as the phone opens it. One that does not fit there is drawn
 * wider and made smaller, as the phone does. */
function phoneStage(o: OwnPlugin, ver: Version, name: string, page: string, wait: boolean) {
  const small = ver.fit < 0
  return `<div class="phoneStage"><div class="mockPhone${small ? ' small' : ''}"><div class="phoneTop"><i aria-hidden="true"></i>${icon('prev', 17, 2.2)}<b class="oneLine">${name}</b></div>${page}</div><div class="phoneSay">${
    small
      ? `<p>${tr('This look was made for a computer, so the phone shows it smaller.')}</p>${gold(tr('Fit it to the phone'), 'bFit', wait || !canMake())}`
      : `<p>${phoneLine(o)}</p>`
  }</div></div>`
}
/** What the phone does with it, in words. */
export const phoneLine = (o: OwnPlugin) =>
  ({
    '': tr('It opens from your board, full screen. What you tick or type there is here too, and the other way round.'),
    stay: tr('Your phone shows only a picture of the card.'),
    quotes: tr('It shows your own words to a coding tool, so it opens only on this computer.'),
    full: tr('It needs a big screen first. Until then your phone shows a picture of the card.'),
    board: tr('Once it is on your board, it opens on your phone too.'),
    sync: tr('Choose at least one project to show on your phone, and it opens there too.'),
    soon: tr('Opening it on the phone is not switched on yet. Until then your phone shows a picture of the card.'),
  })[phoneStop(o)]

/** Before the first picture: what the tool understood, or that it stopped. */
function waiting(o: OwnPlugin) {
  if (!busy(o))
    return `<div class="blankResult">${critter('#cfc8b7', -1)}<b>${tr('Nothing drawn yet')}</b><span>${tr('Say it once more on the right, or try the same words again.')}</span>${o.says.some((s) => s.mine) ? gold(tr('Draw it again'), 'bRetry', !canMake()) : ''}</div>`
  const d = S.R.live.draft
  const feel = feels().find((f) => o.says.some((s) => s.mine && s.text.includes(f.say)))
  const rows: [string, string][] = [
    [tr('Made by'), E(accountName(account(d.account)))],
    [tr('Shows'), E(d.shows)],
    ...(d.shows ? ([[tr('When pressed'), d.press ? E(d.press) : tr('Nothing to press')]] as [string, string][]) : []),
    [tr('Style'), o.free ? tr('My own style') + (feel ? ', ' + feel.name : '') : tr('Vibemon look')],
    ...(d.shows ? ([[tr('Size'), d.press ? tr('A small card on the board, a big screen when pressed') : tr('A small card on the board')]] as [string, string][]) : []),
    ...(d.shows ? ([[tr('Reads again'), B(E(freshWord(o.fresh)) + icon('down', 13, 2.2), 'bPace', 'pick', tr('Reads again: {when}. Change it', { when: freshWord(o.fresh) }))]] as [string, string][]) : []),
    ...(d.keeps ? ([[tr('Keeps'), E(d.keeps)]] as [string, string][]) : []),
    ...(d.instead ? ([[tr('Not quite as you said'), E(d.instead)]] as [string, string][]) : []),
  ]
  const n = steps()
  return `<div class="heard"><div class="hears">${critter('#e3a91c', 3, 'bob')}<div><h2>${d.shows ? tr('This is what I understood') : tr('Reading what you said')}</h2><span>${tr('It is being drawn. This usually takes a minute or two.')}</span></div></div>
 <div class="blocks" role="progressbar" aria-label="${tr('Drawing')}" aria-valuemin="0" aria-valuemax="12" aria-valuenow="${n}">${Array.from({ length: 12 }, (_, i) => `<i class="${i < n ? 'on' : ''}"></i>`).join('')}</div>
 <dl>${rows
   .filter(([, value], i) => value || i === 1)
   .map(([k, value]) => `<div><dt>${k}</dt><dd>${value || '<i class="soft"></i>'}</dd></div>`)
   .join('')}</dl><p>${tr('If something is not what you meant, say it on the right now. You don’t have to wait.')}</p></div>`
}
/** How far the row of blocks is. It fills with time and waits at the end. */
function steps() {
  const since = S.R.live.draft.since
  if (!since) return 1
  if (U.began.since !== since) U.began = { since, at: Date.now() - Math.max(0, S.R.now - since) * 1000 }
  return Math.min(11, 1 + Math.floor((Date.now() - U.began.at) / 6000))
}
setInterval(() => {
  const row = $('.heard .blocks')
  if (!row) return
  const n = steps()
  row.setAttribute('aria-valuenow', String(n))
  $$('i', row).forEach((b, i) => b.classList.toggle('on', i < n))
}, 1000)

// ---- the talk --------------------------------------------------------------------

function talk(o: OwnPlugin, ver?: Version) {
  const work = busy(o)
  const log = o.says
    .map((s) => {
      const [, at, text] = s.text.match(/^\[([^\]]{1,60})\] (.+)$/s) ?? ['', '', s.text]
      if (s.mine) return `<div class="mineSay">${at ? `<span class="at">${E(at)}</span>` : ''}<span>${E(text)}</span></div>`
      const n = o.versions.findIndex((x) => x.at === s.at)
      return `<div class="botSay">${critter('#e3a91c', 1)}<div><span>${E(s.text)}</span>${n >= 0 && o.versions.length > 1 ? ` <b>${tr('(version {n})', { n: n + 1 })}</b>` : ''}</div></div>`
    })
    .join('')
  const chips = work || !ver ? [] : o.chips.length ? o.chips : ver.free || o.free ? feels().map((f) => f.say) : plainChips()
  const none = canMake()
    ? ''
    : `<div class="infoBox">${tr('Drawing something new needs Claude Code or Codex on this computer. Install one and sign in once.')}</div>`
  const aim =
    ver?.full && U.view !== 'card' && !U.bells
      ? pressed(B(icon('aim', 16), 'bAim', 'tool', tr('Point at a part of the picture')), U.pointing)
      : ''
  return `<aside class="talk" aria-label="${tr('Change it by talking')}"><div class="log" role="log" aria-label="${tr('Conversation')}" tabindex="0">${log}</div>
 ${none}${ver && !work ? B(`${I('refresh')}<span>${tr('Reads again')}</span> <b class="oneLine">${E(freshWord(o.fresh))}</b>${icon('down', 13, 2.2)}`, 'bPace', 'paceLine') : ''}${chips.length ? `<div class="chips">${chips.map((c, i) => B(E(c), 'bChip:' + i)).join('')}</div>` : ''}
 <div class="inputBox">${U.point ? B(E(U.point) + icon('no', 12, 2.4), 'bUnpoint', 'at', tr('Clear what you pointed at')) : U.pointing ? `<small class="aiming">${tr('Press the part you mean in the picture')}</small>` : ''}<textarea rows="2" data-say aria-label="${tr('Message')}" placeholder="${work ? tr('Say what is different') : ver ? tr('Say what to change') : tr('Say what you want to see')}" maxlength="600">${E(U.text)}</textarea><div class="row">${aiButton('talk')}<span class="end">${aim}${B(icon('up', 17, 2.2), 'bSay', 'gold send', tr('Send'), !canMake())}</span></div>${aiMenu('talk')}</div></aside>`
}

// ---- what does not fit over the picture --------------------------------------------

export function settings(c: Controller, id: string) {
  const o = owned(id)
  if (!o) return
  const p = mine(o)
  const fixed = plugin(o.base)?.fixed ?? ''
  const scope = inScope(o.scope).length ? o.scope : ALL
  const row = (name: string, body: string, why = '') => `<div class="setRow"><b>${name}</b>${body}${why ? `<small>${why}</small>` : ''}</div>`
  const boards = places(p).filter(([k]) => !(onBoard(k, o.id) && o.shown === o.cur))
  c.show(
    `<section class="butterHost sheetBody setSheet"><header><h2>${tr('Settings of this app')}</h2>${closeIcon('close', 'x', tr('Close'))}</header><div class="dialogBody">
 ${row(
   tr('What to read'),
   fixed
     ? `<span>${scopeName(ALL)}</span>`
     : options(tr('What to read'), [
         [tr('All sessions'), 'bMakeScope:' + ALL, scope === ALL],
         ...projects7().map((x): [string, string, boolean] => [E(x.name), 'bMakeScope:' + x.id, scope === String(x.id)]),
       ]),
   fixed,
 )}
 ${row(tr('When to read again'), pacePicker('bMakeFresh', freshes(p), o.fresh), freshHow(o.fresh))}
 ${o.versions[o.cur]?.past ? row(tr('Earlier days'), switchRow(tr('Keep a short line for each day'), 'bPast', !o.brief), o.brief ? tr('It shows days only as far back as the records are kept.') : tr('Project names, times and session titles stay on this computer for up to a year, also after the records themselves are gone.')) : ''}
 ${row(tr('Size on the board'), options(tr('Size on the board'), sizes(MINE).map(([t, n]) => [t, 'bMakeSpan:' + n, sized(o.span) === n])))}
 ${onBoard(MINE, id) ? row(tr('Colours on the board'), colours(onBoard(MINE, id)!, MINE)) : ''}
 ${row(tr('Phone'), switchRow(tr('Open it on my phone'), 'bCarry', !o.stay && !['quotes', 'full'].includes(phoneStop(o)), '', ['quotes', 'full'].includes(phoneStop(o))), phoneLine(o) + (phoneStop(o) === 'sync' ? ' ' + B(tr('Choose projects'), 'sync', 'link') : ''))}
 ${row(tr('Work it hands over'), switchRow(tr('Ask before it sends work to a session'), 'bTrust', !o.trusted))}
 ${boards.length ? row(tr('Put on a board'), `<div class="opts">${boards.map(([k, name]) => B(E(name), `bPlaceAt:${id}:${k}`)).join('')}</div>`) : ''}
 </div><footer>${cta('bDropAsk:' + id, tr('Delete'), false, 'pale')}${cta('bShareAsk', tr('Put on the market'), false, 'pale')}</footer></section>`,
  )
}

/** When this app reads again, on its own: from the lines that say it. */
export function paceSheet(c: Controller, id: string) {
  const o = owned(id)
  if (!o) return
  c.show(
    `<section class="butterHost sheetBody setSheet paceSheet"><header><h2>${tr('When should it read again?')}</h2>${closeIcon('close', 'x', tr('Close'))}</header><div class="dialogBody">
 <div class="setRow">${pacePicker('bMakeFresh', freshes(mine(o)), o.fresh)}<small>${freshHow(o.fresh)}</small></div>
 <p class="paceNote">${tr('The card, the big screen and your phone show the same reading until the next one. Reading again uses no AI.')}</p>
 </div><footer>${cta('close', tr('Done'))}</footer></section>`,
  )
}
/** The sheet a choice was made in, drawn again with it. */
export const resheet = (c: Controller, id: string) => ($('.paceSheet') ? paceSheet(c, id) : settings(c, id))

// ---- what the buttons do ----------------------------------------------------

/** Names carry the time, so teammates' copies of one plugin never collide. */
const fresh = (base = 'my') => base + '-' + Date.now().toString(36)
async function change(c: Controller, body: Record<string, unknown>, quiet = false) {
  return c.send({ op: 'board', change: body }, { quiet, keep: true })
}
/** Opens the conversation for a plugin on a board. One from the market is
 * copied first, so the original stays as it is. */
export async function fix(c: Controller, board: string, id: string) {
  U.target = board || MINE
  clean()
  if (isMine(id)) return open(c, id)
  const p = plugin(id)
  if (!p) return
  const had = copyOf(id)
  const copy = had?.id ?? fresh(id)
  if (!had) {
    const t = onBoard(U.target, id)
    const ok = await change(
      c,
      {
        do: 'new',
        id: copy,
        base: id,
        name: p.name,
        html: '',
        free: !p.kind,
        scope: t?.scope ?? ALL,
        fresh: t?.fresh ?? p.fresh,
        span: t?.span ?? p.span,
        say: tr('I opened “{name}”. Say what to change. The one on the board stays the same until you apply it.', { name: p.name }),
        chips: !p.kind ? feels().map((f) => f.say) : plainChips(),
      },
      true,
    )
    if (!ok) return c.paint(true)
  }
  open(c, copy)
}
const clean = () => {
  U.point = U.text = U.menu = U.peek = U.rang = ''
  U.bells = U.pointing = false
  U.after = null
}
export function open(c: Controller, id: string) {
  clean()
  const o = owned(id)
  U.view = o?.versions[o.cur]?.full ? 'full' : 'card'
  if (id) void act({ op: 'board', change: { do: 'open', id } }).catch(() => null)
  c.go('make', { idx: id })
  void prove(c, id)
}
/** The first screen. What is being drawn right now opens instead, unless the
 * person asked to choose again. */
export function begin(c: Controller, board: string, anew = false) {
  U.target = board || MINE
  if (!anew && owned(S.R.live.making)) return open(c, S.R.live.making)
  clean()
  U.look = ''
  U.feel = -1
  c.go('make', { idx: '' })
  greet(c)
}
/** What was said on the first screen, on its way to the tool. */
export function start(c: Controller) {
  if (!U.text.trim()) return
  if (blocked(c)) return
  withAi(c, 'start', () => void first(c, firstWords()))
}
async function first(c: Controller, text: string) {
  if (!text) return
  const id = fresh()
  const free = U.look === 'own'
  if (!(await change(c, { do: 'new', id, base: '', name: '', html: '', free, scope: ALL, fresh: 'open', span: 1, say: '', chips: [] }, true)))
    return
  clean()
  if (!(await change(c, { do: 'say', id, text }, true))) return c.paint(true)
  U.view = 'full'
  c.go('make', { idx: id })
  await ask(c, id, {})
}
export async function copySample(c: Controller, id: string) {
  const s = samples().find((x) => x.id === id)
  if (!s) return
  const copy = fresh(id)
  const say = tr('I copied “{name}”. The original stays as it is, so change anything you like.', { name: s.name })
  const body = { do: 'new', id: copy, base: id, name: s.mine, html: '', free: true, scope: ALL, fresh: 'open', span: 1, say, chips: s.chips }
  if (await change(c, body, true)) open(c, copy)
  else c.paint(true)
}
/** Another plugin on its way, or no tool here at all. */
function blocked(c: Controller, id = '') {
  if (!canMake()) c.toast(tr('Making plugins needs Claude Code or Codex on this computer.'))
  else if (S.R.live.making && S.R.live.making !== id) c.toast(tr("Another plugin is being made. Try again when it's done."))
  else return false
  return true
}
export function say(c: Controller, id: string, words: string) {
  const text = words.trim()
  const o = owned(id)
  if (!text || !o || blocked(c, id)) return
  // Saying a size or a rhythm changes that without drawing anything again.
  if (text === tr('Make it wider')) return void set(c, id, { span: o.span === 2 ? 1 : 2 })
  if (text === tr('Draw it in my own style')) return void set(c, id, { free: true })
  withAi(c, 'talk', () => void tell(c, id, text))
}
async function tell(c: Controller, id: string, text: string) {
  const point = U.point
  U.point = U.text = ''
  U.pointing = false
  const box = $<HTMLTextAreaElement>('textarea[data-say]')
  if (box) box.value = ''
  delete U.rounds[id]
  // Words said while it draws stop that and start again with both.
  if (!(await change(c, { do: 'say', id, text: point ? `[${point}] ${text}` : text }, true))) return c.paint(true)
  await ask(c, id, { point })
}
export const again = (c: Controller, id: string) => {
  if (!blocked(c, id)) withAi(c, 'talk', () => void ask(c, id, {}))
}
async function ask(c: Controller, id: string, more: { point?: string; faults?: string[] }) {
  const o = owned(id)
  const base = o?.versions[o.cur]?.plain ? catalog().find((p) => p.id === o.base) : undefined
  const look = base?.kind ? described(base.kind, o?.scope ?? ALL).slice(0, 600) : ''
  const full = U.view !== 'card' && !!o?.versions[o.cur]?.full
  const phone = full && U.view === 'phone'
  const body = { id, point: more.point ?? '', look, faults: more.faults ?? [], full, phone, account: more.faults ? '' : S.R.board.ai }
  await c.native('pluginMake', JSON.stringify(body))
  c.reload()
}
export async function set(
  c: Controller,
  id: string,
  next: Partial<Pick<OwnPlugin, 'name' | 'scope' | 'fresh' | 'span' | 'free'>>,
) {
  const o = owned(id)
  if (!o) return
  const { name, scope, fresh, span, free } = { ...o, ...next }
  await change(c, { do: 'set', id, name, scope, fresh, span, free })
}
export async function tone(c: Controller, id: string, free: boolean) {
  const o = owned(id)
  if (!o || o.free === free || blocked(c, id)) return
  withAi(c, 'talk', () => {
    void set(c, id, { free }).then(() => {
      if (o.versions.length) void tell(c, id, free ? tr('Change it to my own style') : tr('Change it to the Vibemon look'))
    })
  })
}
export async function place(c: Controller, id: string, board: string) {
  const o = owned(id)
  if (!o) return
  if (!(await change(c, { do: 'show', id, board }, true))) return c.paint(true)
  if (board === MINE) void tellPhone((x, v) => shell(x, v), true)
  else if (!(await tellTeam(c.native, board))) return see(c, board)
  U.just = board + '.' + id
  c.paint(true)
  c.toast(
    board === MINE
      ? tr('It’s on your board.')
      : o.versions[o.cur]?.quotes
        ? tr('This one shows your own words, so your team sees only its name.')
        : tr('It’s on the team board.'),
  )
  offer(c, id)
}
export function see(c: Controller, board: string) {
  const team = teamOf(board)
  if (team) U.team = team
  const just = U.just
  c.go(team ? 'teamboard' : 'board')
  U.just = just
}

/** Looks at the newest page before the person relies on it. What breaks goes
 * back to the tool, twice at most. What breaks only on a phone, or does not
 * look like the app, goes back when the page was just drawn: an older one is
 * changed when the person asks. */
export async function prove(c: Controller, id: string, fresh = false) {
  const o = owned(id)
  const ver = o?.versions[o.cur]
  if (!o || !ver || ver.plain || busy(o) || S.win !== 'main') return
  const key = stamp(o)
  if (U.checked[key]) return
  U.checked[key] = 'running'
  c.paint(true)
  const proof = await check(`/own/${id}/${o.cur}`, ver.at, spoken(ver), ver.full)
  if (proof.ran && ver.full) await fitted(o, ver, !proof.phone.length)
  const faults = [...proof.here, ...(fresh ? [...proof.look, ...proof.phone] : [])]
  if (!faults.length) U.checked[key] = 'ok'
  else if (canMake() && !S.R.live.sample && (U.rounds[id] ?? 0) < 2 && !S.R.live.making && o.says.length > 1) {
    U.rounds[id] = (U.rounds[id] ?? 0) + 1
    U.checked[key] = 'fixing'
    await ask(c, id, { faults })
    return
  } else U.checked[key] = proof.here.length ? 'bad' : 'ok'
  c.paint(true)
}
/** What the window found when the person's own coding tool drew it. */
export const settle = (id: string, at: number, fine: boolean) => {
  U.checked[`${id}:${at}`] = fine ? 'ok' : 'bad'
}
export const passed = (o: OwnPlugin) => o.versions[o.cur]?.plain || U.checked[stamp(o)] === 'ok'
/** A look with alerts asks once whether they may ring. */
export const offer = (c: Controller, id: string) => {
  const o = owned(id)
  if (o && !busy(o) && !o.asked && o.alerts.some((a) => a.on)) offerBells(c, id)
}
