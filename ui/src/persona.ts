// The work type screens: the offer, reading, the result, the person's own
// answers and the share card. The counting is done in Rust; this file only
// draws what the report says. Nothing here changes state.
import { I, bugPath, logoInner } from './art'
import { lang, tr, trn } from './i18n'
import {
  B,
  E,
  S,
  area,
  block,
  btn,
  mini,
  heading,
  line,
  machine,
  note,
  seg,
  signal,
  span,
  strip,
} from './kit'
import type { View } from './kit'
import type { Persona, PersonaAxis } from './types'

type Kind = { name: string; en: string; line: string }
/** The sixteen, by the bits start·width·finish·handoff (second letter = 1). */
const kinds = (): Kind[] => [
  {
    name: tr('The Editor'),
    en: 'The Editor',
    line: tr('Writes the plan, hands it over, and reads back every line.'),
  },
  {
    name: tr('The Watchmaker'),
    en: 'The Watchmaker',
    line: tr('Draws every part first, then tightens them together until they mesh.'),
  },
  {
    name: tr('The Foreman'),
    en: 'The Foreman',
    line: tr('Hands over the drawings and gets it up today.'),
  },
  {
    name: tr('The Carpenter'),
    en: 'The Carpenter',
    line: tr('Measures, cuts, and puts it up right away.'),
  },
  {
    name: tr('The Controller'),
    en: 'The Controller',
    line: tr('Keeps many in the air, and checks each landing one by one.'),
  },
  {
    name: tr('The Simul Player'),
    en: 'The Simul Player',
    line: tr('Plays many boards at once, and makes every move personally.'),
  },
  {
    name: tr('The Conductor'),
    en: 'The Conductor',
    line: tr('Hands out the score and has everyone play at once.'),
  },
  {
    name: tr('The Head Chef'),
    en: 'The Head Chef',
    line: tr('Every burner on, a hand on every plate.'),
  },
  {
    name: tr('The Detective'),
    en: 'The Detective',
    line: tr('Starts from one clue and digs until the proof turns up.'),
  },
  {
    name: tr('The Tinkerer'),
    en: 'The Tinkerer',
    line: tr('Touches it, measures it, touches it again.'),
  },
  {
    name: tr('The Surfer'),
    en: 'The Surfer',
    line: tr('Rides the wave when it comes. The agent is the wave.'),
  },
  {
    name: tr('The Blacksmith'),
    en: 'The Blacksmith',
    line: tr('Strikes while it is hot, and ships before it cools.'),
  },
  {
    name: tr('The Beekeeper'),
    en: 'The Beekeeper',
    line: tr('Keeps many hives open and walks round to see which are full.'),
  },
  {
    name: tr('The ER Doc'),
    en: 'The ER Doc',
    line: tr('Treats the most urgent first, and always checks the pulse.'),
  },
  {
    name: tr('The Captain'),
    en: 'The Captain',
    line: tr('Sends many ships out and sails where the wind blows.'),
  },
  {
    name: tr('The Juggler'),
    en: 'The Juggler',
    line: tr('However many balls there are, none hit the floor.'),
  },
]
const allRounder = (): Kind => ({
  name: tr('All-rounder'),
  en: 'All-rounder',
  line: tr('No one way stands out yet. You switch between them.'),
})
/** Families by width and handoff: one hue each. */
const families = () => [tr('Overseers'), tr('Artisans'), tr('Directors'), tr('Performers')]
const hues = [
  { bug: '#244DE5', ground: '#E6ECFF', card: '#E6ECFF' },
  { bug: '#0B573D', ground: '#DDF3E6', card: '#DDF3E6' },
  { bug: '#211E19', ground: '#FFE897', card: '#FFDC60' },
  { bug: '#F75330', ground: '#FFE4DC', card: '#FFE4DC' },
]
const gray = { bug: '#726C61', ground: '#F2EDE1', card: '#F2EDE1' }
const familyOf = (kind: number) => (kind < 0 ? -1 : ((kind >> 2) & 1) * 2 + (kind & 1))
export const hueOf = (kind: number) => (kind < 0 ? gray : hues[familyOf(kind)])
export const kindOf = (p: Persona) => (p.kind < 0 ? allRounder() : kinds()[p.kind])

// What each character holds, drawn in the bug's own grid. The surfboard goes
// under the bug; everything else on top.
const ink = '#211E19'
const props: [string, string][] = [
  [
    '',
    `<path d="M5.5 7.5h6v6h-6zM12.5 7.5h6v6h-6zM11.5 10h1" fill="none" stroke="${ink}" stroke-width=".9"/>`,
  ],
  [
    '',
    `<circle cx="15.5" cy="10.5" r="4.1" fill="none" stroke="${ink}" stroke-width="1.3"/><path d="M19 7.5l3.5-3" stroke="${ink}" stroke-width=".8"/>`,
  ],
  [
    '',
    `<path d="M4.5 .5Q4.5-5 11.5-5T18.5 .5z" fill="#F2B91F" stroke="${ink}" stroke-width=".7"/><path d="M2.5 0h18v1.5h-18z" fill="#F2B91F" stroke="${ink}" stroke-width=".7"/>`,
  ],
  [
    '',
    `<path d="M24.2 7.5v10" stroke="#8A5A2B" stroke-width="1.6" stroke-linecap="round"/><path d="M21.5 5.2h5.6v3h-5.6z" fill="${ink}"/>`,
  ],
  [
    '',
    `<path d="M2.5 8Q2-4 11.5-4T20.5 8" fill="none" stroke="#6C5311" stroke-width="1.4"/><path d="M0 7h3v5H0zM20 7h3v5h-3z" fill="#6C5311"/><path d="M21.5 12Q21 16.5 16 16.5" fill="none" stroke="#6C5311" stroke-width=".9"/>`,
  ],
  [
    '',
    `<circle cx="26" cy="8" r="1.7" fill="${ink}"/><path d="M24.6 9.6h2.8l.8 5h-4.4zM23.4 14.6h5.2v1.6h-5.2z" fill="${ink}"/>`,
  ],
  [
    '',
    `<path d="M22 13L29 3" stroke="${ink}" stroke-width="1.3" stroke-linecap="round"/><circle cx="29.2" cy="2.7" r="1.1" fill="#FFFEF5" stroke="${ink}" stroke-width=".6"/>`,
  ],
  [
    '',
    `<path d="M6.5-1.5v-1.2a3 3 0 0 1 2.6-4 3.2 3.2 0 0 1 5 0 3 3 0 0 1 2.6 4v1.2z" fill="#FFFEF5" stroke="${ink}" stroke-width=".7"/><path d="M6.5-1.5h10v2h-10z" fill="#FFFEF5" stroke="${ink}" stroke-width=".7"/>`,
  ],
  [
    '',
    `<circle cx="25" cy="11" r="3.4" fill="#FFFEF5" fill-opacity=".6" stroke="${ink}" stroke-width="1.2"/><path d="M27.4 13.4l2.6 2.8" stroke="${ink}" stroke-width="1.6" stroke-linecap="round"/>`,
  ],
  [
    '',
    `<path d="M23.4 6h3.6v1h-.7v3l2.6 6.2h-7.4l2.6-6.2v-3h-.7z" fill="#FFFEF5" stroke="${ink}" stroke-width=".7"/><path d="M22.4 13.6h5.6l1 2.6h-7.6z" fill="#8FD6AF"/>`,
  ],
  [
    `<path d="M-3 21.2Q11.5 18.6 27 21.2Q11.5 23.8-3 21.2z" fill="#FFDA61" stroke="${ink}" stroke-width=".7"/>`,
    '',
  ],
  [
    '',
    `<path d="M22 14l5-6" stroke="#8A5A2B" stroke-width="1.5" stroke-linecap="round"/><path d="M25.6 5.2l3 2.5-1.8 2.1-3-2.5z" fill="${ink}"/><path d="M28 1h1.4v1.4H28zM25-1h1.2v1.2H25zM29.8 4h1.2v1.2h-1.2z" fill="#F2B91F"/>`,
  ],
  [
    '',
    `<ellipse cx="26" cy="2" rx="2.6" ry="1.9" fill="#F2B91F" stroke="${ink}" stroke-width=".6"/><path d="M25.2 .2v3.6M26.8 .2v3.6" stroke="${ink}" stroke-width=".7"/><ellipse cx="25.4" cy="-.6" rx="1.4" ry="1" fill="#FFFEF5" stroke="${ink}" stroke-width=".4"/>`,
  ],
  [
    '',
    `<circle cx="11.5" cy="15.6" r="2.5" fill="#FFFEF5"/><path d="M10.8 13.8h1.4v3.6h-1.4zM9.7 14.9h3.6v1.4H9.7z" fill="#F75330"/>`,
  ],
  [
    '',
    `<path d="M4-4.5h15v4H4z" fill="#FFFEF5" stroke="${ink}" stroke-width=".7"/><path d="M3-1h17v1.6H3z" fill="${ink}"/><path d="M10.5-3.4h2v1.6h-2z" fill="#F2B91F"/>`,
  ],
  [
    '',
    `<circle cx="3" cy="-4" r="1.7" fill="#244DE5"/><circle cx="11.5" cy="-6.3" r="1.7" fill="#F2B91F"/><circle cx="20" cy="-4" r="1.7" fill="#0B573D"/>`,
  ],
]
/** The character as SVG markup, `w` pixels wide. -1 is the all-rounder, -2 a question mark. */
export function character(kind: number, w: number, cl = '') {
  const [under, over] = kind >= 0 ? props[kind] : ['', '']
  const hue = hueOf(kind)
  const open = kind === -2
  const question = open
    ? `<text x="23" y="4" font-size="10" font-weight="700" fill="${ink}" font-family="-apple-system,sans-serif">?</text>`
    : ''
  return `<svg class="character ${cl}" aria-hidden="true" viewBox="-5 -8 35 30" width="${w}" height="${Math.round((w * 30) / 35)}">${under}<path d="${bugPath}" fill="${hue.bug}" ${open ? 'fill-opacity=".18"' : ''}/><path d="M6 8h5v5H6zM13 8h5v5h-5z" fill="#FFFEF5"/><path d="M8 10h2v2H8zM15 10h2v2h-2z" fill="${ink}" ${open ? 'fill-opacity=".5"' : ''}/>${over}${question}</svg>`
}

const P = () => S.R.persona
/** What the person is typing and the app has not saved yet, by input. A
 * repaint before the save keeps it on screen. */
export const unsaved: Record<string, string> = {}
export const sides = () => [
  [tr('Plans first'), tr('Starts right in')],
  [tr('One at a time'), tr('Many at once')],
  [tr('Checks, then ships'), tr('Ships, then fixes')],
  [tr('Hands it over'), tr('Stays close')],
]
export const axisNames = () => [tr('Starting'), tr('Width'), tr('Finishing'), tr('Handing over')]
export const strengthWord = (a: PersonaAxis) =>
  ({
    unknown: tr('Not enough yet'),
    even: tr('Both'),
    slight: tr('A little'),
    clear: tr('Clearly'),
  })[a.strength]
export const peaks = () => [tr('mornings'), tr('afternoons'), tr('evenings'), tr('late nights')]
const chosenFolders = () => S.R.projects.length
const periodWord = () => [tr('7 days'), tr('30 days'), tr('90 days')][S.R.settings.period]

/** How each axis shows in the person's own record, one sentence each. */
export function portrait(p: Persona) {
  const m = p.metrics
  const shown = (i: number) => ['slight', 'clear'].includes(p.axes[i].strength)
  const out: string[] = []
  if (shown(1))
    out.push(
      p.axes[1].pole
        ? tr(
            'You rarely play one piece at a time: two sessions or more were running in {overlap}% of the time you worked, up to {most} at once.',
            { overlap: m.overlap, most: m.most },
          )
        : tr(
            'You stay with one thing: a second session was running in only {overlap}% of the time you worked.',
            {
              overlap: m.overlap,
            },
          ),
    )
  if (shown(3))
    out.push(
      p.axes[3].pole
        ? tr('You stay close: the agent works about {took} on a request before you step in again.', {
            took: span(m.took),
          })
        : tr(
            'You hand it over and let it run: the agent works about {took} on a request, and {short}% of your replies only say to carry on.',
            { took: span(m.took), short: m.short },
          ),
    )
  if (shown(2))
    out.push(
      p.axes[2].pole
        ? tr(
            'You ship, then fix: {fixed}% of commits, pushes and deploys had more edits after them in the same session.',
            {
              fixed: m.fixed,
            },
          )
        : tr(
            'You check before you ship: {tested}% of commits, pushes and deploys had a test run before them.',
            {
              tested: m.tested,
            },
          ),
    )
  if (shown(0))
    out.push(
      p.axes[0].pole
        ? tr('You start right in: a first request is usually about {first} characters.', {
            first: m.first,
          })
        : tr('You often open with a plan: {planned}% of sessions start with one.', {
            planned: m.planned,
          }),
    )
  out.push(tr('Most of your work happens in the {peak}.', { peak: peaks()[m.peak] }))
  return out.join(' ')
}

function axisRow(a: PersonaAxis, i: number) {
  const [left, right] = sides()[i]
  const known = a.strength !== 'unknown'
  const from = Math.min(50, a.lean)
  const width = Math.abs(a.lean - 50)
  const count =
    a.key === 'finish'
      ? trn(a.evidence, '{n} result', '{n} results')
      : a.key === 'handoff'
        ? trn(a.evidence, '{n} request', '{n} requests')
        : trn(a.evidence, '{n} session', '{n} sessions')
  return `<div class="axisRow ${known ? '' : 'unknown'}"><b class="${a.pole ? '' : 'on'}">${left}</b><span class="axisBar" role="img" aria-label="${E(`${axisNames()[i]}: ${known ? (a.pole ? right : left) : strengthWord(a)}`)}"><i style="left:${from}%;width:${known ? width : 0}%"></i><em></em></span><b class="${a.pole ? 'on' : ''}">${right}</b><small>${strengthWord(a)}${known ? ' · ' + count : ''}</small></div>`
}

export function typeCard(p: Persona, big = false) {
  const k = kindOf(p)
  const hue = hueOf(p.kind)
  return `<div class="typeCard ${big ? 'big' : ''}" style="--ground:${hue.card}">${character(p.kind, big ? 210 : 120)}<small>${tr('Your work type')}</small><span class="code">${E(p.code)}</span><b class="typeName">${E(k.name)}</b>${k.name !== k.en ? `<span class="typeEn">${k.en}</span>` : ''}<p>${E(k.line)}</p>${p.kind >= 0 ? `<span class="family">${families()[familyOf(p.kind)]}</span>` : ''}</div>`
}

export const effectRows = (p: Persona) => {
  const focus = p.projects.filter((x) => x.focus).map((x) => E(x.name))
  const rows: Record<string, [string, string]> = {
    careful: [tr('Post ideas'), tr('A deploy is offered only after a passing test.')],
    focus: [tr('Post ideas'), trn(focus.length, '{projects} comes first.', '{projects} come first.', { projects: focus.join(' · ') })],
    writer: [
      tr('Rewriting drafts'),
      tr('Claude Code or Codex gets your answers as hints about your voice, never as facts.'),
    ],
  }
  return p.effects.map((e) => rows[e]).filter(Boolean)
}

/** The work type step of the first-run sheet. */
export function personaStep() {
  return {
    title: tr('Find your work type too?'),
    content:
      `<div class="typeOffer">${character(-2, 150)}<div><b>?·?·?·?</b><small>${tr('Which of the sixteen are you?')}</small></div></div>` +
      `<p>${tr('From the sessions just read, Vibemon looks at how you start, how many you run at once, how you finish and how much you hand over. You decide whether it is right, and only what you confirm is used.')}</p>` +
      strip(
        tr('Reads'),
        trn(chosenFolders(), '{n} chosen folder', '{n} chosen folders') + ' · ' + periodWord(),
      ) +
      strip(tr('Takes'), tr('A moment, after the history is read')) +
      strip(tr('Not now?'), tr('Start any time from My work type')) +
      note(
        tr('Nothing is worked out until you press Start. Session text never leaves this {machine}.', {
          machine: machine(),
        }),
        'lock',
      ),
  }
}

function idle() {
  return {
    body:
      `<div class="typeIdle">${character(-2, 150)}<h1>${tr("You haven't found your work type yet")}</h1><p>${tr('Press Start and Vibemon reads the sessions in the folders you chose and tells you which of sixteen ways of working is yours. Nothing is worked out before you press it.')}</p>` +
      `<div class="typeGains">${[
        [tr('Your type card'), tr('A character and a few lines about how you work')],
        [tr('An app that fits'), tr('Post ideas and rewrites that follow your answers')],
        [tr('A share card'), tr('Your type only, no project names')],
      ]
        .map(([t, s]) => `<div><b>${t}</b><small>${s}</small></div>`)
        .join('')}</div>` +
      strip(
        tr('Reads'),
        trn(chosenFolders(), '{n} chosen folder', '{n} chosen folders') + ' · ' + periodWord(),
      ) +
      btn(tr('Start'), 'personaStart', 'spark', 'gold') +
      '</div>',
    right: privacySide(),
  }
}

function privacySide() {
  return (
    heading(tr('What is read and kept')) +
    block(
      tr('Read'),
      `<p class="small">${tr('The summaries already kept for the folders you chose: what you asked, how long the agent worked, and tests, commits, pushes and deploys.')}</p>`,
    ) +
    block(
      tr('Kept'),
      `<p class="small">${tr('Only your answers, notes, chosen projects and one line about you. The axes are worked out again each time.')}</p>`,
    ) +
    block(
      tr('Never'),
      `<p class="small">${tr('Code, file contents and command output. Sessions a script started are left out.')}</p>`,
    ) +
    note(tr('All of it is worked out on this {machine}.', { machine: machine() }), 'shield')
  )
}

function soFar(p: Persona) {
  const m = p.metrics
  const facts = [
    m.windows
      ? tr('Two sessions or more ran together in {overlap}% of the time you worked.', {
          overlap: m.overlap,
        })
      : '',
    m.took ? tr('The agent works about {took} on a request.', { took: span(m.took) }) : '',
    m.ships
      ? tr('{tested}% of commits, pushes and deploys had a test run before them.', { tested: m.tested })
      : '',
    m.sessions ? tr('{planned}% of sessions open with a plan.', { planned: m.planned }) : '',
  ].filter(Boolean)
  return facts.length ? block(tr('Seen so far'), facts.map((f) => `<p class="fact">${f}</p>`).join('')) : ''
}

function reading(p: Persona) {
  return {
    body:
      `<div class="typeHead">${character(8, 96, 'peek')}<div><h1>${tr('Finding your work type')}</h1><p>${tr('Reading the sessions in the folders you chose. You can close the window; it carries on.')}</p></div></div>` +
      signal(tr('Reading sessions'), 'blue') +
      soFar(p),
    right: privacySide(),
  }
}

function early(p: Persona) {
  return {
    body:
      `<div class="typeHead">${character(-2, 96)}<div><h1>${tr('Still getting to know you')}</h1><p>${
        p.need
          ? trn(
              p.need,
              'A type shows after {n} more session you start yourself, over at least a week.',
              'A type shows after {n} more sessions you start yourself, over at least a week.',
            )
          : tr('A type shows once your sessions cover at least a week.')
      }</p></div></div>` +
      block(tr('The four axes so far'), p.axes.map(axisRow).join('')) +
      soFar(p) +
      line(tr('Forget my work type'), '', 'personaForget', 'x'),
    right: privacySide(),
  }
}

/** Each axis that moved, in a sentence: where it leans now. */
const shiftLines = (p: Persona) =>
  p.shifts.map(
    (s) =>
      tr('Lately you lean toward “{side}”.', { side: sides()[s.axis][s.pole] }) +
      (s.answered ? ' ' + tr('Your answer to the old sentence is set aside until you answer again.') : ''),
  )
/** What moved since the person last checked. They decide what to do. */
export function shiftBlock(p: Persona) {
  if (!p.shifts.length) return ''
  return `<section class="typeShift">${I('refresh')}<div class="grow"><b>${tr('Your work type is moving')}</b>${shiftLines(
    p,
  )
    .map((t) => `<p>${E(t)}</p>`)
    .join(
      '',
    )}<small>${tr('Vibemon does not change your answers for you. You decide.')}</small><div class="row">${btn(tr('Got it'), 'personaKeep', '', 'pale')}${btn(tr('Answer again'), 'personaCheck', 'edit')}</div></div></section>`
}
/** The bell's item for a type that moved, unless the person turned it off. */
export function personaAlert(): [string, string, string, string, string] | undefined {
  const p = P()
  if (p.quiet || !p.shifts.length) return undefined
  return [
    `t${p.checked}.${p.shifts.map((s) => s.axis + '' + s.pole).join('')}`,
    tr('Your work type is moving'),
    E(p.shifts.map((s) => sides()[s.axis][s.pole]).join(' · ')),
    'persona',
    mini('person'),
  ]
}

/** The person's own answers: yes, partly or no to each sentence. */
function check(p: Persona) {
  const answers = [tr('Yes'), tr('Partly'), tr('No')]
  const rows = p.axes
    .map((a, i) => {
      if (a.strength === 'unknown') return ''
      const why =
        a.answer >= 2
          ? area(
              tr('How is it different?'),
              'personaNote' + i,
              unsaved['personaNote' + i] ?? a.note,
              tr('For example: I always test before a deploy'),
              1,
              120,
            )
          : ''
      const moved = p.shifts.some((s) => s.axis === i)
      return `<div class="claim ${moved ? 'moved' : ''}"><div class="between"><div><b>${E(a.claim)}</b><small>${axisNames()[i]} · ${strengthWord(a)}${moved ? ' · ' + tr('Moved lately') : ''}</small></div>${seg(answers, 'personaAnswer:' + i, a.answer - 1, 'answers')}</div>${why}</div>`
    })
    .join('')
  const focus = p.projects
    .slice(0, 8)
    .map((x) =>
      B(
        `${E(x.name)}${x.focus ? I('check') : ''}`,
        'personaFocus:' + x.id,
        'chip ' + (x.focus ? 'on' : ''),
      ).replace('<button', `<button aria-pressed="${x.focus}"`),
    )
    .join('')
  return {
    body:
      `<p class="lead">${tr('Vibemon only saw the records. Answer for yourself: only a yes or a partly is used.')}</p>` +
      `<div class="claims">${rows}</div>` +
      block(
        tr('What you are growing now'),
        `<div class="chips">${focus}</div><small>${tr('Up to three. Their post ideas come first.')}</small>`,
      ) +
      area(
        tr('You in one line'),
        'personaIntro',
        unsaved.personaIntro ?? p.intro,
        tr('For example: one person running several products at once'),
        2,
        160,
      ),
    foot: btn(tr('This is me'), 'personaConfirm', 'check'),
    right:
      heading(tr('What changes')) +
      (effectRows(p).length
        ? effectRows(p)
            .map(([w, t]) => `<div class="effect"><small>${w}</small><p>${t}</p></div>`)
            .join('')
        : note(tr('Say yes to a sentence or pick a project to see what changes.'), 'info')) +
      note(tr('A no leaves that axis out, and it shows as ?.'), 'info'),
  }
}

/** The share card. No project names, ever. */
export function personaPoster() {
  const p = P()
  const k = kindOf(p)
  const hue = hueOf(p.kind)
  const text = (x: number, y: number, t: string, size: number, w = 600, anchor = 'middle') =>
    `<text x="${x}" y="${y}" font-size="${size}" font-weight="${w}" text-anchor="${anchor}">${E(t)}</text>`
  const tiles = p.axes
    .map((a, i) => {
      const x = 72 + i * 240
      const label = a.letter === '?' ? tr('Open') : sides()[i][a.pole]
      return `<rect x="${x}" y="1010" width="216" height="150" rx="22" fill="#FFFDF8" stroke="${ink}" stroke-width="3" ${a.strength === 'slight' ? 'stroke-dasharray="10 8"' : ''}/>${text(x + 108, 1078, a.letter, 58, 800)}${text(x + 108, 1122, label, 25, 600)}${text(x + 108, 1150, strengthWord(a), 21, 500)}`
    })
    .join('')
  const month = new Date(S.R.now * 1000).toLocaleDateString(lang(), { year: 'numeric', month: 'long' })
  const inner = character(p.kind, 470)
    .replace(/^<svg[^>]*>/, '')
    .replace(/<\/svg>$/, '')
  return `<svg class="poster" xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350" fill="${ink}" font-family="Arial,Apple SD Gothic Neo,Noto Sans CJK KR,sans-serif"><rect width="1080" height="1350" fill="${hue.card}"/><g transform="translate(68 60)">${logoInner}</g><rect x="760" y="62" width="252" height="58" rx="29" fill="none" stroke="${ink}" stroke-width="3"/>${text(886, 101, tr('My work type'), 27, 600)}<g transform="translate(250 175) scale(16.5)"><g transform="translate(5 8)">${inner}</g></g>${text(540, 720, p.code, 40, 700)}${text(540, 860, k.name, 128, 800)}${k.name !== k.en ? text(540, 915, k.en, 34, 500) : ''}${text(540, 975, k.line, 32, 600)}${tiles}<rect x="72" y="1220" width="936" height="3"/>${text(72, 1290, tr('Found from {n} sessions · {month}', { n: p.metrics.sessions, month }), 27, 500, 'start')}${text(1008, 1290, 'vibemon.dev', 27, 700, 'end')}</svg>`
}
export const personaText = () => {
  const p = P()
  const k = kindOf(p)
  return tr('My work type is {name} ({code}): {line} Found with Vibemon from my own sessions.', {
    name: k.name,
    code: p.code,
    line: k.line,
  })
}

function card() {
  return {
    body: `<div class="posterBg"><div class="art">${personaPoster()}</div></div>`,
    right:
      heading(tr('Share card')) +
      note(tr('The card shows your type only: no project names, no counts per project.'), 'lock') +
      btn(tr('Save PNG'), 'personaPng', 'download') +
      btn(tr('Copy text'), 'copy:persona', 'copy', 'pale'),
  }
}

export const personaTitles = () => ({
  persona: tr('My work type'),
  personaCheck: tr('Check your type'),
  personaCard: tr('Share card'),
})

/** The work type pages, or undefined for any other page. */
export function personaPage(
  v: View,
): { body: string; right?: string; foot?: string; action?: string } | undefined {
  const p = P()
  if (!['persona', 'personaCheck', 'personaCard'].includes(v.page)) return undefined
  if (p.state === 'idle') return idle()
  if (p.state === 'reading') return reading(p)
  if (p.state === 'early') return early(p)
  if (v.page === 'personaCheck') return check(p)
  // The ready page itself is drawn by `board/pages`.
  return v.page === 'personaCard' ? card() : undefined
}

/** A result the person has not looked at yet. */
export const personaNew = () => P().state === 'ready' && !P().seen
/** Something on My work type the person has not dealt with yet. */
export const personaBadge = () => personaNew() || P().shifts.length > 0
