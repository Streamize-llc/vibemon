import { I } from '../art'
import { B, E, S, channels, type View } from '../kit'
import { tr } from '../i18n'
import { accountLabel, accountOf, caution, linked, localOf, sendingNow, signedIn, withPicture, zone } from '../social'
import { character, kindOf } from '../persona'
import { coverSVG, handOf, proj } from '../views'
import {
  badge,
  blank,
  chip,
  cta,
  group,
  ink,
  innerBar,
  link,
  notice,
  pane,
  profile,
  profileName,
  row,
  seg,
  toggle,
} from './kit'

export const personaTile = () => {
  const p = S.R.persona,
    known = p.state === 'ready'
  return B(
    character(known ? p.kind : -1, 42, 'personaAvatar') +
      `<span class="grow"><b>${known ? kindOf(p).name : tr('My work type')}</b><small>${known ? kindOf(p).line : tr('Find it from the projects you chose')}</small></span>` +
      I('right'),
    'persona',
    'personaTile',
  )
}
export const channelGrid = () =>
  `<div class="channelGrid">${[1, 0].filter((c) => accountOf(c)?.state !== 'unavailable').map((c) => B(I(c ? 'threads' : 'twitter') + channels[c] + I(linked(c) ? 'ok' : 'plus'), 'connect:' + c, linked(c) ? 'linkedNet' : '')).join('')}</div>`
/** The last look at a post before it goes up or gets a time. */
export function review(v: View) {
  const p = proj(v.p)
  if (!p || !handOf(p))
    return (
      innerBar(tr('Review before posting')) +
      pane(
        blank(
          tr('No draft to review'),
          tr('Choose a post on This week.'),
          cta('home', tr('This week')),
        ),
      )
    )
  const ch = v.ch,
    d = p.drafts[ch],
    a = accountOf(ch),
    connected = linked(ch),
    valid = !d.problem && !!d.text.trim(),
    net = ch ? 'threads' : 'twitter',
    name = channels[ch]
  const handle = connected && a?.handle ? '@' + E(a.handle) : accountLabel(ch)
  const along = withPicture(p, ch)
  const author = `<div class="authorRow">${profile(38)}<span><b>${signedIn() ? profileName() : tr('You')}</b><small>${handle} · ${name}</small></span>${I(net)}</div>`
  const left = `<section class="editorLeft"><div class="between srcName"><div class="rowline">${badge(p, ink(p))}${E(p.name)}</div>${link('proof', tr('Work evidence'), 'code')}</div>
 <div class="writingCard">${author}<div class="finalCopy">${E(d.text)}</div>${along ? `<div class="finalPicture">${coverSVG(p)}</div>` : ''}</div><small class="problem" role="status" data-warning>${E(d.problem)}</small></section>`
  const disabled = !valid || !connected || sendingNow(p.id, ch)
  const schedule = v.filter
    ? `<label class="timePicker">${tr('Date and time · {zone}', { zone: zone() })}<input type="datetime-local" data-bind="text" value="${E(v.text || localOf(S.R.now + 3600))}" min="${localOf(S.R.now + 120)}"></label>`
    : ''
  const rights =
    group(
      tr('Visibility'),
      row('', net, name, handle + ' · Tellscene', chip(tr('Public'))) +
        row('', 'clock', tr('Publish time'), '', '') +
        seg('schedule', [tr('Post now'), tr('Schedule post')], v.filter) +
        schedule,
    ) +
    notice(
      along
        ? tr('The text and the picture shown here will be published.')
        : tr('Only the text shown here will be published. Save the cover separately to use it elsewhere.'),
      'lock',
    ) +
    (caution(d.text)
      ? notice(tr('Check the numbers and any private information before publishing.'), 'shield')
      : '') +
    toggle('pubOk', '', along ? tr('I reviewed the account, text, picture and time.') : tr('I reviewed the account, text and time.'), '', !!v.show, false, disabled)
  const foot =
    cta('back', tr('Edit'), false, 'pale') +
    cta('publish', v.filter ? tr('Approve schedule') : tr('Approve post'), disabled || !v.show)
  return (
    innerBar(tr('Review before posting'), link('home', tr('Close'))) +
    pane(
      `<div class="draftShell">${left}<section class="editorRight">${rights}</section></div>`,
      'editPane',
    ) +
    `<footer class="postFoot">${foot}</footer>`
  )
}
