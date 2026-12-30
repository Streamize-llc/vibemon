import { channelSettings } from './channels'
import { I, inlineMark } from '../art'
import { tr } from '../i18n'
import { B, E, S, dayOf, monthDay, hhmm, type View } from '../kit'
import type { Event, Project } from '../types'
import { projects, proj, handOf, openIdeas } from '../views'
import {
  badge,
  blank,
  bySource,
  chip,
  cta,
  group,
  hasCommand,
  heading,
  hero,
  icon,
  ink,
  innerBar,
  link,
  next,
  notice,
  pane,
  pressed,
  row,
  time,
  titleLine,
  toggle,
  unverified,
  workTitle,
} from './kit'
import { review } from './studio'
import { sprite, world } from './world'

/** The desk pages, drawn without their old frame. The board's shell holds them. */
export function desk(v: View) {
  switch (v.page) {
    case 'direction':
      return channelSettings()
    case 'library':
    case 'saved':
      return library(v)
    case 'crew':
      return crew(v)
    case 'work':
      return handoff(v)
    case 'review':
      return review(v)
    default:
      return today()
  }
}
export const primaryPages = [
  'direction',
  'progress',
  'library',
  'crew',
  'saved',
  'work',
  'review',
]
export const emptyWork = () =>
  blank(
    tr('No work to show yet'),
    S.R.live.scanning ? tr('Reading your selected folders…') : tr('Select the projects you want to follow.'),
    cta('pref:projects', tr('Project settings')),
  )
export function storyRow(p: Project, e?: Event) {
  const event = e || bySource(p)
  const name = e && e.id !== p.source ? e.title : workTitle(p)
  return B(
    badge(p, ink(p)) +
      `<span class="grow"><b>${E(name)}</b><small>${E(p.name)}${event ? '　·　' + E(event.tool) : ''}</small></span><time>${time(event?.at || p.at)}</time>`,
    `readWork:${p.id}:${e?.id || ''}`,
    'storyRow',
  )
}
export function waitingRows(limit = 2) {
  const waiting = S.R.settings.paused
    ? []
    : S.R.live.now.rows.filter((r) => r.waits && r.project > 0 && proj(r.project))
  return (
    waiting
      .slice(0, limit)
      .map((r) =>
        B(
          inlineMark(r.tool) +
            `<span class="grow"><b>${E(r.title || r.name)}</b><small>${E(r.name)} · ${tr('Reply in {tool}', { tool: E(r.tool) })}</small></span>` +
            chip(r.status === 'approval' ? tr('Approval needed') : tr('Reply needed'), 'amber'),
          'waitFor:' + r.id,
          'waitRow',
        ),
      )
      .join('') +
    (waiting.length > limit ? link('waits', tr('View all {n} requests', { n: waiting.length })) : '')
  )
}
function today() {
  const all = projects(),
    recent = all.filter((p) => !!p.source)
  if (!recent.length) return pane(heading(tr('Today')) + waitingRows() + emptyWork())
  const fresh = recent.filter((p) => dayOf(p.at) === dayOf(S.R.now)),
    list = fresh.length ? fresh : recent
  const a = list[0],
    post = openIdeas()[0]
  const title = list.every((p) => hasCommand(bySource(p)))
    ? fresh.length
      ? tr('Today’s handoffs')
      : tr('Recent handoffs')
    : fresh.length
      ? tr('Today’s progress')
      : tr('Recent progress')
  const lead = heading(tr('Today'), link('pref:projects', tr('Manage projects'), 'folder'))
  const left = `<section class="feed">${lead}${hero(a)}${waitingRows()}
 ${titleLine(title + ` <span>${list.length}</span>`, 'library', tr('Projects'))}
 <div class="entries">${list.map((p) => storyRow(p)).join('')}</div></section>`
  const right = `<section class="shortStudio">${heading(tr('Suggested post'), link('home', tr('This week') + I('right')))}
 ${post ? row(`idea:${post[0].id}:${post[1].id}:edit`, 'pen', E(post[1].title || tr('Untitled')), E(post[1].why || post[1].label)) : notice(tr('Nothing to post today'), 'pen')}
 ${titleLine(tr('Next step'), 'readWork:' + a.id, tr('View record'))}
 <div class="nextLine">${I('flag')}<div><b>${E(a.name)}</b><p>${!a.next && a.suggestion ? tr('Vibemon suggests') + ' · ' : ''}${E(next(a))}</p></div></div></section>`
  return pane(`<div class="todayGrid">${left}${right}</div>`, 'feedPane')
}
const bookmarks = () =>
  projects()
    .flatMap((p) => p.events.filter((e) => p.bookmarks.includes(e.id)).map((e) => ({ p, e })))
    .sort((a, b) => b.e.at - a.e.at)
function library(v: View) {
  const saved = v.page === 'saved',
    list = projects(),
    marks = bookmarks()
  const filters = `<div class="hFilters">${[tr('All {n}', { n: list.length }), tr('Starred'), tr('Saved records')].map((t, i) => pressed(B(t, 'filter:' + i), v.filter === i)).join('')}</div>`
  const grid = list
    .filter((p) => v.filter !== 1 || p.star)
    .map(
      (
        p,
      ) => `<article class="projCard"><div class="between">${B(badge(p, ink(p)) + E(p.name), 'readWork:' + p.id, 'nameKey')}${pressed(icon('mark:' + p.id + ':star', 'star', p.name + ' ' + tr('Starred'), 'favorite'), p.star)}</div>
 ${B(`<b>${E(workTitle(p))}</b><span>${E(next(p))}</span><span class="between"><span>${E(bySource(p)?.tool || p.state)} · ${time(p.at)}</span>${I('right')}</span>`, 'readWork:' + p.id, 'goProject')}</article>`,
    )
    .join('')
  const content =
    saved || v.filter === 2
      ? marks.map(({ p, e }) => storyRow(p, e)).join('') ||
        blank(
          tr('No saved handoffs'),
          tr('Tap the bookmark on a record to read it again.'),
          cta('library', tr('Projects')),
        )
      : grid
        ? `<div class="projGrid">${grid}</div>`
        : v.filter
          ? notice(tr('Star a project to keep it here.'), 'star')
          : emptyWork()
  return pane(
    `<section class="browse">${heading(saved ? tr('Saved handoffs') : tr('Projects'), icon('find', 'search', tr('Search')))}${saved ? '' : filters}${content}${!saved ? B(I('folder') + tr('Manage projects'), 'pref:projects', 'text editProjects') : ''}</section>`,
  )
}
export function record(v: View) {
  const p = proj(v.p)
  if (!p) return
  const prior = !!v.idx && v.idx !== p.source
  const e = prior ? p.events.find((x) => x.id === v.idx) : bySource(p)
  if (prior && !e) return
  const tested =
    e?.tests === 'passed'
      ? tr('Tests passed')
      : e?.tests === 'failed'
        ? tr('Tests failed')
        : e?.tests === 'ran'
          ? tr('Tests ran')
          : ''
  const proof = prior
    ? [
        tested,
        e?.committed ? tr('Committed') : '',
        e?.pushed ? tr('Pushed') : '',
        e?.deployed ? tr('Deploy command ran') : '',
      ]
        .filter(Boolean)
        .join(' · ')
    : p.observed
  const data =
    prior && e
      ? {
          title: e.title,
          body: e.body,
          unknown: e.unknown,
          next: e.next,
          suggestion: e.suggestion,
          metric: e.metric,
          at: e.at,
        }
      : {
          title: workTitle(p),
          body: p.summary,
          unknown: p.unknown,
          next: p.next,
          suggestion: p.suggestion,
          metric: p.metric,
          at: p.at,
        }
  return { p, e, proof, ...data }
}
export const context = (v: View) => {
  const r = record(v)
  if (!r) return ''
  return [
    r.p.name + ' · ' + r.title,
    r.body,
    r.proof,
    r.unknown,
    r.next || (r.suggestion ? tr('Vibemon suggests') + ' · ' + r.suggestion : ''),
  ]
    .filter(Boolean)
    .join('\n\n')
}
export function impact(m: Project['metric'], subject: string) {
  if (!m) return ''
  const nums = [parseFloat(m.before), parseFloat(m.after)]
  if (!nums.every(Number.isFinite) || Math.max(...nums) <= 0) return ''
  const delta = Number((nums[1] - nums[0]).toFixed(3))
  return `<div class="impact"><div class="between"><b>${E(subject)}</b><span>${delta > 0 ? '+' : ''}${delta}${E(m.before.replace(/^[\d.]+/, ''))}</span></div>
 ${[m.before, m.after].map((n, i) => `<div class="measure"><span>${i ? tr('After') : tr('Before')}</span><div><i class="${i ? 'metricFill' : ''}" style="width:${(100 * nums[i]) / Math.max(...nums)}%"></i></div><b>${E(n)}</b></div>`).join('')}
 <small>${E(m.quote)}</small></div>`
}
function handoff(v: View) {
  const r = record(v)
  if (!r) return innerBar(tr('Handoff')) + pane(emptyWork())
  const { p, e } = r,
    list = projects(),
    idx = list.findIndex((x) => x.id === p.id)
  const isHand = hasCommand(e)
  const bar = innerBar(
    isHand ? tr('Handoff') : tr('Work summary'),
    e
      ? pressed(icon('bookmark', 'book', tr('Save this record'), 'bookmark'), p.bookmarks.includes(e.id))
      : '',
  )
  const meta = `<div class="between owner"><span class="rowline">${badge(p, ink(p))}${E(p.name)}</span>${p.events.length ? link('history', tr('{n} records', { n: p.events.length }) + I('down'), 'history') : ''}</div>
 <div class="rowline origin">${e ? inlineMark(e.tool) + E(e.tool) + ' · ' : ''}${r.at ? monthDay(r.at) + ' ' + hhmm(r.at) : tr('No record')}</div><h2>${E(r.title)}</h2>`
  const proof =
    B(I('code') + tr('Work evidence') + I(v.show ? 'up' : 'down'), 'facts', 'evidence').replace(
      '<button',
      `<button aria-expanded="${!!v.show}"`,
    ) +
    (v.show
      ? `<div class="proofOpen"><b>${E(r.proof || tr('No record'))}</b><p>${E(e?.asked || '')}</p><small>${E(e?.body || r.body)}</small></div>`
      : '')
  const facts = `<div class="facts">${[
    ['ok', tr('What changed'), r.body || r.proof || tr('No record')],
    ['clock', tr('Not yet verified'), r.unknown || unverified()],
    [
      'flag',
      !r.next && r.suggestion ? tr('Vibemon suggests') : tr('Next step'),
      r.next || r.suggestion || tr('No next step was recorded.'),
    ],
  ]
    .map(([ic, label, text]) => `<section><b>${I(ic)}${label}</b><p>${E(text)}</p></section>`)
    .join('')}</div>`
  const fromHere = e && handOf(p)?.basis.some((b) => b.event === e.id)
  const action = fromHere ? 'edit:' + p.id : e ? `writeFrom:${p.id}:${e.id}` : ''
  const call = `<div class="actionsLine">${cta('copyWork', I('copy') + tr('Copy context'), false, 'pale')}${action ? cta(action, I('pen') + tr('Turn into a post'), false, 'pale') : ''}</div>`
  const hand = `<div class="cmdLink">${row('extension:0', 'terminal', tr('Handoff command'), '/vibemon handoff') + row('project:' + p.id, 'folder', tr('Project tools'), tr('Notes, corrections and details'))}</div>`
  const nav =
    list.length > 1
      ? `<footer class="rollNav">${cta('roll:-1', I('left') + tr('Previous project'), idx <= 0, 'pale')}<span>${idx + 1} / ${list.length}</span>${cta('roll:1', tr('Next project') + I('right'), idx === list.length - 1)}</footer>`
      : `<footer class="rollNav">${cta('library', tr('Projects'), false, 'pale')}${cta('copyWork', tr('Copy context'))}</footer>`
  return (
    bar +
    pane(
      `<div class="workRead"><section>${meta}${impact(r.metric, r.title)}${proof + call + hand}</section><section>${facts}</section></div>`,
      'readPane',
    ) +
    nav
  )
}
function crew(v: View) {
  const list = projects(),
    p = proj(v.p) || list[0]
  return pane(`<div class="teamScene">${heading(tr('Team'), chip(tr('Personal space')))}
 <div class="teamPic">${world(2, true)}<div class="plusBuddy">${sprite('rosy')}</div></div>
 <h2>${tr('See how far you’ve come together')}</h2><p>${tr('Preview a project summary. Only you can see it on this device.')}</p>
 ${list.length ? group(tr('Project to share'), list.map((x) => toggle('previewTeam:' + x.id, badge(x, ink(x)), E(x.name), E(workTitle(x)), x === p, true)).join('')) + cta('previewText:' + p.id, tr('Preview handoff')) : emptyWork()}</div>`)
}
export function workSearch(query: string) {
  const q = query.trim().toLocaleLowerCase()
  return (
    projects()
      .filter((p) =>
        [p.name, p.title, p.next, p.summary, bySource(p)?.tool].join(' ').toLocaleLowerCase().includes(q),
      )
      .map((p) => storyRow(p))
      .join('') || notice(tr('No matching projects. Try a different word.'), 'search')
  )
}
