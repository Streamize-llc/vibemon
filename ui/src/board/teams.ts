// Team pages: the list, one team's people and settings, and the page a person
// sees before joining. The service answers for all of it; until it does, the
// pages say so instead of showing made-up people.
import { tr, trn } from '../i18n'
import { B, E, S, when, type View } from '../kit'
import { signedIn } from '../social'
import type { Team } from '../types'
import { icon, person } from './art'
import { boardShell, flip, gold, options, pale, small, top } from './shell'
import { products, U } from './state'
import {
  canRun,
  memberColor,
  members,
  memberState,
  myShares,
  roleWord,
  shareId,
  shares,
  showable,
  teamAt,
  teamColor,
  teamMark,
  teamWaits,
  teams,
} from './team'
import { factsOf, picture } from './tiles'
import { standWord } from './week'

const big = (name: string, id: string, size: number) =>
  `<span class="teamMark" aria-hidden="true" style="--sz:${size}px;background:${teamColor(id)}">${E(teamMark(name))}</span>`

/** Why there is nothing to show yet, or nothing when teams work. */
function offline(): string {
  const box = (title: string, text: string, act: string) =>
    `<div class="noticeBox"><div><b>${title}</b><small>${text}</small></div>${act}</div>`
  if (!signedIn())
    return box(
      tr('Sign in to use teams'),
      tr('Teams live in your Vibemon account, so everyone sees the same board.'),
      B(tr('Go to my account'), 'pref:account', 'gold md'),
    )
  if (teams().state === 'none')
    return box(
      tr('Teams aren’t connected yet'),
      tr('The team service isn’t open yet. Everything on your own board works as it is.'),
      '',
    )
  if (teams().state === 'offline')
    return box(
      tr('Couldn’t reach the team service'),
      tr('Check your internet connection and try again.'),
      B(tr('Try again'), 'tLoad', 'gold md'),
    )
  return ''
}
const picks = (chosen: (id: number) => boolean, cmd: string) =>
  `<div class="flips wide">${
    showable()
      .map((p) => flip(E(p.name), `${cmd}:${p.id}`, chosen(p.id), E(p.branch)))
      .join('') || `<small>${tr('No projects chosen')}</small>`
  }</div>${syncNote()}`
/** Said wherever a project can be turned on while its sync is still off. */
export const syncNote = () =>
  showable().every((p) => p.sync)
    ? ''
    : `<small>${tr('A project you turn on also starts syncing to your account, so the team can see it.')}</small>`

export function teamList(v: View) {
  const all = teams()
  const off = offline()
  const block = off || all.state !== 'ok'
  const tools =
    B(tr('Enter an invite code'), 'tForm:code', 'pale md', '', !!block) +
    B(icon('add', 15, 2.2) + tr('Create a team'), 'tForm:new', 'gold md', '', !!block)
  const guest = all.guest
    ? `<div class="noticeBox">${big(all.guest.name, all.guest.code, 36)}<div><b>${tr('{from} invited you to {team}', { from: E(all.guest.from), team: E(all.guest.name) })}</b><small>${tr('See what the team would see before you decide.')}</small></div>${B(tr('See the invite'), 'join', 'gold md')}</div>`
    : ''
  const form =
    block || !U.form
      ? ''
      : U.form === 'new'
        ? `<div class="formBox"><label>${tr('Team name')}<input type="text" data-team="name" value="${E(U.name)}" maxlength="40" placeholder="${tr('A name the people you work with will recognise')}"></label>
 <div class="ask"><b>${tr('My projects this team can see')}</b><small>${tr('All of them start off. You can change this later.')}</small>${picks((id) => U.shares.has(id), 'tPick')}</div>
 <div class="pair">${gold(tr('Create a team'), 'tMake', all.busy)}${pale(tr('Cancel'), 'tForm:')}</div><small>${tr('Creating a team is free. Only inviting people needs Pro.')}</small></div>`
        : `<div class="formBox line"><label>${tr('The code you got')}<input type="text" data-team="code" value="${E(U.code)}" maxlength="80" autocomplete="off" placeholder="${tr('For example: H3W 6ND')}"></label>${gold(tr('Check'), 'tCheck', all.busy)}${pale(tr('Cancel'), 'tForm:')}</div>`
  const cards = all.list.map(card).join('')
  return boardShell(
    v,
    `<section class="page">${top(tr('Team space'), tr('Each team has its own board and its own shared projects'), tools)}${off}${guest}${form}${cards ? `<div class="crews">${cards}</div>` : ''}${
      !off && all.state === 'ok' && !cards
        ? `<p class="plain">${tr('You have no team yet. Create one, or join with a code you got.')}</p>`
        : !off && !all.state
          ? `<p class="plain">${tr('Looking for your teams…')}</p>`
          : ''
    }</section>`,
  )
}
const card = (t: Team) => {
  const n = teamWaits(t).length
  return `<article class="tile" data-key="${t.id}"><div class="crewHead">${big(t.name, t.id, 38)}<div class="grow"><h2 class="oneLine">${E(t.name)}</h2><span>${roleWord(t.role)}</span></div>${small(tr('Go in'), 'tOpen:' + t.id, tr('Go into {team}', { team: E(t.name) }))}</div>${picture('tnow', factsOf('tnow', 'all', t.id), { span: 1 }, { h: 150, fs: 13 })}
 <div class="crewFoot"><span>${tr('Waiting')} <b>${trn(n, '{n} thing', '{n} things')}</b></span><span>${tr('What I show')} <b>${
   myShares(t)
     .map((p) => E(p.name))
     .join(', ') || tr('Nothing')
 }</b></span></div></article>`
}

/** What each member's product still wants this week. A product belongs to whoever
 * shows it: only that person's computer holds the post, so only they get a button. */
export function telling(v: View) {
  const t = teamAt(U.team)
  if (!t) return gone(v, tr('This week’s marketing'))
  const all = members(t)
    .flatMap((m) => m.products.flatMap((p) => (p.stand ? [{ ...p, stand: p.stand, m }] : [])))
    .sort((a, b) => +b.m.me - +a.m.me)
  const plain = (name: string) => name.trim().toLowerCase()
  const rows = all
    .map(({ id, name, stand, m }) => {
      const mine = m.me ? products().find((p) => shareId(p) === id) : undefined
      const twin = all.find((x) => x.m.id !== m.id && plain(x.name) === plain(name))
      const word = stand === 'asked' && !m.me ? tr('Posting it now') : standWord(stand)
      const act =
        stand === 'ready' || stand === 'asked'
          ? tr('See the post')
          : stand === 'reply'
            ? tr('Answer')
            : stand === 'check'
              ? tr('Read replies')
              : tr('See')
      return `<div class="told"><div class="grow"><b class="oneLine">${E(name)}</b><small>${word}${
        twin
          ? ` · ${tr('{name} is telling about it too. Post from one account only.', { name: twin.m.me ? tr('You') : E(twin.m.name) })}`
          : ''
      }</small></div><span class="keeper">${person(memberColor(t, t.members.find((x) => x.id === m.id) ?? m), 30)}<span class="oneLine">${m.me ? tr('You') : E(m.name)}</span></span>${
        mine
          ? B(act, 'home:' + mine.id, stand === 'ready' || stand === 'asked' ? 'gold sm' : 'pale sm', `${E(name)}: ${act}`)
          : '<i></i>'
      }</div>`
    })
    .join('')
  return boardShell(
    v,
    `<section class="page">${top(tr('This week’s marketing'), tr('Only products turned on for this team are here'))}${
      rows
        ? `<div class="tellings">${rows}</div>`
        : `<div class="noticeBox"><div><b>${tr('No product to show yet')}</b><small>${tr('Turn a product on for this team, and where it stands this week shows up here.')}</small></div>${B(tr('Choose what to show'), 'tPage:teamsetup', 'gold md')}</div>`
    }<p class="tellNote"><b>${tr('One person looks after one product.')}</b> ${tr('Posts go out from that person’s account only, so the same post never goes out twice. The others see where it stands, not the post.')}</p></section>`,
  )
}

const gone = (v: View, name: string) =>
  boardShell(v, `<section class="page">${top(name)}<p class="plain">${tr('That team is gone.')}</p></section>`)

export function people(v: View) {
  const t = teamAt(U.team)
  if (!t) return gone(v, tr('Members'))
  const boss = t.members.find((m) => m.role === 'owner')
  const asks = canRun(t)
    ? t.asks
        .map(
          (a) =>
            `<div class="noticeBox slim">${person('#8a5a12', 38)}<div><b>${tr('{name} wants to join', { name: E(a.name) })}</b><small>${tr('Came with the invite link, {when}', { when: when(a.at) })}</small></div><div class="pair">${small(tr('Decline'), 'tAnswer:' + a.id + ':0', tr('Decline {name}', { name: E(a.name) }))}${B(tr('Accept'), 'tAnswer:' + a.id + ':1', 'gold sm', tr('Accept {name}', { name: E(a.name) }))}</div></div>`,
        )
        .join('')
    : ''
  const rows = members(t)
    .map((m) => {
      const may = t.role === 'owner' && !m.me && m.role !== 'owner'
      const opened = U.manage === m.id && may
      const shown = m.me ? myShares(t).map((p) => p.name) : m.shares
      return `<div class="man"><div>${person(memberColor(t, t.members.find((x) => x.id === m.id) ?? m), 38)}<div class="grow"><div><b>${m.me ? tr('You') : E(m.name)}</b><i>${roleWord(m.role)}</i></div><small>${tr('Shows: {what}', { what: E(shown.join(', ')) || tr('nothing') })}</small></div><span class="${m.waiting.length ? 'wait' : m.working ? 'on' : ''}">${memberState(m)}</span>${may ? small(tr('Manage'), 'tManage:' + m.id, tr('Manage {name}', { name: E(m.name) })) : ''}</div>${
        opened
          ? `<div class="more">${small(m.role === 'admin' ? tr('Make a member') : tr('Make an admin'), `tRole:${m.id}:${m.role === 'admin' ? 'member' : 'admin'}`)}${B(tr('Remove from the team'), 'tKick:' + m.id, 'sm danger')}<small>${tr('Their summary leaves the board right away.')}</small></div>`
          : ''
      }</div>`
    })
    .join('')
  const inv = t.invite
  const invite = !canRun(t)
    ? `<p>${tr('The owner and admins invite people. If someone should join, tell {name}.', { name: E(boss?.name || tr('the owner')) })}</p>`
    : !t.open
      ? locked()
      : inv
        ? `<div class="linkBox"><span class="oneLine">${E(inv.url.replace(/^https:\/\//, ''))}</span>${B(tr('Copy link'), 'tCopy:url', 'gold sm')}</div>
 <div class="codeLine"><span>${tr('To say it out loud')}</span><b>${E(inv.code)}</b>${B(tr('Copy code'), 'tCopy:code', 'under')}</div>
 <div class="ask"><b>${tr('How long the link works')}</b>${options(
   tr('How long the link works'),
   [1, 7, 30].map((d) => [trn(d, '{n} day', '{n} days'), 'tDays:' + d, inv.days === d]),
 )}</div>
 ${flip(tr('I check people before they join'), 'tApprove', inv.approve)}
 ${B(tr('Make a new link'), 'tInvite', 'under')}`
        : `<p>${tr('Make a link and send it to the people you work with. It works for 7 days, and nobody joins until you accept.')}</p>${gold(tr('Make an invite link'), 'tInvite', teams().busy)}`
  const line =
    t.members.length === 1
      ? tr('Just you for now')
      : trn(t.members.length, '{n} person, up to 20 can join', '{n} people, up to 20 can join')
  return boardShell(
    v,
    `<section class="page">${top(tr('Members'), line)}<div class="split people"><div class="stageCol">${asks}<div>${rows}</div></div><div class="soft"><h2>${tr('Invite people')}</h2>${invite}</div></div></section>`,
  )
}
const locked = () =>
  `<div class="ask"><b class="lead">${tr('Inviting people needs Pro')}</b><small>${tr('Creating a team is free. The people you invite don’t need to subscribe.')}</small></div>
 <ol><li>${tr('Install the VibeMon app on your phone')}</li><li>${tr('Sign in with the same account as this {machine}', { machine: S.R.platform === 'macos' ? 'Mac' : 'PC' })}</li><li>${tr('Subscribe to Pro under Me, then Plan')}</li></ol>
 ${gold(tr('I subscribed'), 'tLoad', teams().busy)}<small>${tr('Subscribing happens only in the phone app. Once you do, the invite link opens here.')}</small>`

export function setup(v: View) {
  const t = teamAt(U.team)
  if (!t) return gone(v, tr('Team settings'))
  const own = t.role === 'owner'
  const exit = own ? tr('Delete the team') : tr('Leave the team')
  const warn = own
    ? tr('The board and invites are gone for everyone. Each person’s records stay on their own computer.')
    : tr('Your summary leaves the board right away. Your records stay on this computer.')
  return boardShell(
    v,
    `<section class="page narrow">${top(tr('Team settings'))}
 ${
   canRun(t)
     ? `<div class="ask"><b>${tr('Team name')}</b><div class="nameRow">${big(t.name, t.id, 42)}<input type="text" data-team="rename" value="${E(t.name)}" maxlength="40" aria-label="${tr('Team name')}"></div></div>
 <div class="ask"><b>${tr('Who can change the board')}</b>${options(tr('Who can change the board'), [
   [tr('Everyone'), 'tEdit:all', t.edit === 'all'],
   [tr('The owner and admins'), 'tEdit:admins', t.edit === 'admins'],
 ])}</div>
 <div class="ask"><b>${tr('Who hears when work gets stuck')}</b>${options(tr('Who hears when work gets stuck'), [
   [tr('Only who has to answer'), 'tAlarm:asked', t.alarm === 'asked'],
   [tr('Everyone'), 'tAlarm:all', t.alarm === 'all'],
   [tr('Off'), 'tAlarm:none', t.alarm === 'none'],
 ])}</div>`
     : ''
 }
 <div class="ask"><b>${tr('What this team sees of my records')}</b><small>${tr('Only a summary of the projects you turn on goes up. Conversations and code never do.')}</small><div class="flips wide">${showable()
   .map((p) => flip(E(p.name), `tShow:${t.id}:${p.id}`, shares(t, p)))
   .join('')}</div>${syncNote()}</div>
 <div class="leave">${U.leaving ? `<span>${warn}</span>${pale(tr('Leave it as it is'), 'tLeave:0')}${B(exit, 'tLeave:2', 'gold bad')}` : pale(exit, 'tLeave:1')}</div></section>`,
  )
}
export function join(v: View) {
  const g = teams().guest
  if (!g) return gone(v, tr('Invite'))
  const list = (title: string, art: string, rows: string[]) =>
    `<div class="soft"><h2>${title}</h2><ul>${rows.map((r) => `<li>${art}<span>${r}</span></li>`).join('')}</ul></div>`
  const n = U.shares.size
  return boardShell(
    v,
    `<section class="page narrow"><div class="joinHead">${big(g.name, g.code, 58)}<div><h1>${tr('Join {team}?', { team: E(g.name) })}</h1><span>${tr('{from} invited you.', { from: E(g.from) })}${g.members.length ? ' ' + trn(g.members.length, '{n} person is in it now: {names}.', '{n} people are in it now: {names}.', { names: E(g.members.join(', ')) }) : ''}</span></div></div>
 <div class="twoBoxes">${list(tr('What the team sees'), `<i class="good">${icon('yes', 15, 2.2)}</i>`, [
   tr('Names and summaries of the projects you turn on'),
   tr('Whether an agent is working in them'),
   tr('Whose answer the work is waiting for'),
 ])}${list(tr('What the team never sees'), `<i class="bad">${icon('no', 15, 2.2)}</i>`, [
   tr('Your conversations with agents, and code'),
   tr('Projects you leave off'),
   tr('Your own board and other teams’ boards'),
 ])}</div>
 <div class="ask"><h2>${tr('Which projects will you show?')}</h2><small>${n ? trn(n, 'Shows {n} project. You can change it any time.', 'Shows {n} projects. You can change it any time.') : tr('You can join without showing any.')}</small>${picks((id) => U.shares.has(id), 'tPick')}</div>
 <div class="pair">${gold(g.approve ? tr('Ask to join') : tr('Join'), 'tJoin', teams().busy)}${pale(tr('Decline'), 'tDecline')}</div></section>`,
  )
}
