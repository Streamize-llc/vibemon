// The market: every plugin the app comes with. The ones without `page` are
// drawn by the app itself, the others are pages in a closed frame.
import { tr } from '../i18n'
import type { Fresh, OwnPlugin } from '../types'
import { S } from '../kit'
import { ALL, type Kind } from './facts'
import type { Size } from './boxes'
import { freshHow } from './pace'
import { pages } from './shelf'

export type TeamKind = 'twait' | 'tnow'
export type Plugin = {
  id: string
  /** What the app draws. Empty for a page. */
  kind: Kind | TeamKind | ''
  /** A page the app comes with, by its name. */
  page: string
  name: string
  line: string
  goal: Goal
  fresh: Fresh
  why: string
  span: Size
  /** Colours of its icon: ground, body, eyes. */
  g: string
  b: string
  e: string
  look: number
  reads: string[]
  /** A coding tool writes part of it. */
  ai: string
  /** Why it always reads everything, when it does. */
  fixed: string
  uses: boolean
  team: boolean
  /** A page the person made, or the record of a market page on a board. */
  own?: OwnPlugin
  /** For a market page: it draws a full view, and shows days before this week. */
  full: boolean
  past: boolean
  /** It repeats what the person typed, so it stays on this computer. */
  quotes: boolean
  /** It can hand work to a session, after asking. */
  sends: boolean
  /** A page of the app it opens. Such a card is about other people: it reads no
   * session, it cannot be redrawn, and no picture of it leaves this computer. */
  opens: string
  /** What it never gets, when that is not the usual list. */
  never: string[]
  /** Shown under the name for a page that came from an example. */
  by: string
}
export type Goal = 'all' | 'miss' | 'look' | 'save' | 'tell' | 'fun' | 'term' | 'team' | 'mine'
export const goals = (): [Goal, string][] => [
  ['all', tr('All')],
  ['miss', tr('Miss nothing')],
  ['tell', tr('Tell people')],
  ['look', tr('Look back')],
  ['save', tr('Use less')],
  ['team', tr('Team')],
  ['fun', tr('Fun')],
  ['term', tr('In the terminal too')],
]
/** Saved sizes are numbers. What is not one of the three is the usual one. */
export const sized = (n: number): Size => (n === 3 ? 3 : n === 2 ? 2 : 1)
export const counts = () => tr('None. It only counts what is in the records.')

const base = { page: '', g: '#ffda61', b: '#211e19', e: '#fffef5', fixed: '', uses: false, team: false, by: '', full: false, past: false, quotes: false, sends: false, opens: '', never: [] as string[], span: 1 as const }
export function catalog(): Plugin[] {
  const ai = counts()
  const later = tr('A few minutes late is fine, so it reads again only when you look.')
  const everything = tr('This plugin draws all your sessions together.')
  const rows: (Partial<Plugin> & Pick<Plugin, 'id' | 'kind' | 'name' | 'line' | 'goal' | 'fresh' | 'why' | 'reads'>)[] = [
    {
      id: 'wait',
      kind: 'wait',
      name: tr('Who is waiting for me'),
      line: tr('Shows sessions that wait for an approval or an answer, oldest first.'),
      goal: 'miss',
      fresh: 'now',
      why: tr('The later you know, the longer a session sits idle, so it changes the moment one starts waiting.'),
      span: 2,
      reads: [tr('Session and project names'), tr('Whether it waits for approval or an answer'), tr('How long it has waited')],
    },
    {
      id: 'hours',
      kind: 'hours',
      name: tr('Work time this week'),
      line: tr('Shows which project the time went to, as bars.'),
      goal: 'look',
      fresh: 'open',
      why: later,
      g: '#e9e3d2',
      reads: [tr('Project names'), tr('When sessions start and end'), tr('Dates')],
    },
    {
      id: 'limit',
      kind: 'limit',
      name: tr('Allowance left'),
      line: tr('Shows how much more you can use Claude Code and Codex.'),
      goal: 'save',
      fresh: 'turn',
      why: tr('The allowance goes down only while an agent works, so it reads again each time work ends.'),
      g: '#211e19',
      b: '#ffda61',
      e: '#211e19',
      reads: [tr('The allowance each tool reported'), tr('When it fills up again')],
      fixed: tr('There is one allowance per account, so it cannot be split by project.'),
    },
    {
      id: 'launch',
      kind: 'launch',
      name: tr('Until launch'),
      line: tr('Picks one project and shows what is left as stairs.'),
      goal: 'miss',
      fresh: 'turn',
      why: tr('What is left only shrinks when work ends, so it reads again each time.'),
      g: '#bfe6d3',
      b: '#305b4c',
      reads: [tr('Finished work in the project you pick'), tr('Whether it was tested and committed'), tr('Whether it was deployed')],
    },
    {
      id: 'tell',
      kind: 'tell',
      name: tr('Tell people this week'),
      line: tr('Shows what is left for each product: a post, an answer, the replies.'),
      goal: 'tell',
      fresh: 'now',
      why: tr('A press on “I posted it” has to show right away.'),
      span: 2,
      g: '#ffda61',
      b: '#211e19',
      reads: [tr('The products you chose'), tr('What you said went out this week')],
    },
    {
      id: 'post',
      kind: 'post',
      name: tr('Post to share'),
      line: tr('The text post on your editor, ready to read once more.'),
      goal: 'tell',
      fresh: 'now',
      why: tr('New ideas come every Monday. When you post one or turn it down, the next one shows right away.'),
      span: 2,
      g: '#181818',
      b: '#f3f5f7',
      e: '#181818',
      reads: [tr('Your requests and their results'), tr('What you said your product is'), tr('My tone')],
      ai: tr('Every Monday, after you turn it on.'),
    },
    {
      id: 'chat',
      kind: 'chat',
      name: tr('AI group chat'),
      line: tr('What the agents you worked with today say to each other behind your back.'),
      goal: 'fun',
      fresh: 'night',
      why: tr('It gathers the whole day and writes the chat once, at night.'),
      uses: true,
      g: '#d5e6fa',
      b: '#35568b',
      reads: [tr('A summary of what was done today'), tr('How often you gave the same instruction'), tr('How often a file was fixed')],
      ai: tr('Used to write the chat, only after you choose a writing tool in Settings. Until then it shows what the agents reported.'),
    },
    {
      id: 'undone',
      kind: 'undone',
      name: tr('Done, it said'),
      line: tr('Finds work an agent called finished that still has something left.'),
      goal: 'miss',
      fresh: 'turn',
      why: tr('This appears when an agent says it is done, so it reads again each time.'),
      g: '#e1d7ff',
      b: '#603cab',
      reads: [tr('Work an agent called finished'), tr('Test results'), tr('Whether it was committed')],
    },
    {
      id: 'weekly',
      kind: 'weekly',
      name: tr('Weekly roundup'),
      line: tr('Turns the week into a report for work, a mail for a client or a post.'),
      goal: 'tell',
      fresh: 'week',
      why: tr('It ties a week together, so once on Friday is enough.'),
      g: '#bfe6d3',
      b: '#305b4c',
      reads: [tr('Finished and ongoing work'), tr('Next steps'), tr('Project names')],
    },
    {
      id: 'loop',
      kind: 'loop',
      name: tr('Going in circles'),
      line: tr('Tells you when the same file has been fixed three times or more.'),
      goal: 'save',
      fresh: 'now',
      why: tr('The later you know, the longer it spins, so it changes at the third fix.'),
      g: '#ffdccf',
      b: '#a93a1e',
      reads: [tr('Names of edited files'), tr('How often they were fixed'), tr('Test results')],
    },
    {
      id: 'agree',
      kind: 'agree',
      name: tr('Agreement report card'),
      line: tr('Counts how often an agent said “You’re right”.'),
      goal: 'fun',
      fresh: 'open',
      why: tr('Nothing urgent here, so it reads again only when you look.'),
      g: '#ffe897',
      reads: [tr('How often it agreed'), tr('How often it was wrong right after')],
    },
    {
      id: 'type',
      kind: 'type',
      name: tr('My work type'),
      line: tr('Tells you which of 16 ways of working with agents is yours.'),
      goal: 'look',
      fresh: 'month',
      why: tr('Habits change slowly, so once a month is enough.'),
      reads: [tr('How many sessions were open at once'), tr('Length of your instructions'), tr('When you went back to fix')],
      fixed: tr('Your type needs all your sessions.'),
    },
    {
      id: 'fails',
      kind: 'fails',
      name: tr('Failures by day'),
      line: tr('Stacks failed test runs by day.'),
      goal: 'look',
      fresh: 'now',
      why: tr('A failure known late costs more, so it changes the moment one happens.'),
      g: '#ffdccf',
      b: '#a93a1e',
      reads: [tr('Test results'), tr('Dates'), tr('Project names')],
    },
    {
      id: 'night',
      kind: 'night',
      name: tr('Busy hours'),
      line: tr('Shows which day and hour the sessions pile up.'),
      goal: 'look',
      fresh: 'open',
      why: tr('A few hours late is fine, so it reads again only when you look.'),
      g: '#302e43',
      b: '#ffda61',
      e: '#302e43',
      reads: [tr('When sessions start and end'), tr('Day and hour')],
      fixed: tr('Overlapping sessions show only when all of them are read.'),
    },
    {
      id: 'overlap',
      kind: 'overlap',
      name: tr('Overlapping work'),
      line: tr('Tells you when two agents change the same file.'),
      goal: 'team',
      fresh: 'now',
      why: tr('You need to know before merging, so it changes the moment they overlap.'),
      g: '#ffdccf',
      b: '#a93a1e',
      reads: [tr('Names of files being changed'), tr('Which session changes them')],
    },
    {
      id: 'twait',
      kind: 'twait',
      name: tr('Where the team is stuck'),
      line: tr('Gathers whose answer the work is waiting for, across the team.'),
      goal: 'team',
      team: true,
      fresh: 'now',
      why: tr('The later you know, the longer the team sits idle, so it changes at once.'),
      span: 2,
      b: '#603cab',
      reads: [tr('Projects shared with the team'), tr('Whether it waits for approval or an answer'), tr('Who has to answer')],
    },
    {
      id: 'tnow',
      kind: 'tnow',
      name: tr('The team right now'),
      line: tr('Shows what each person’s agents are doing now.'),
      goal: 'team',
      team: true,
      fresh: 'open',
      why: tr('You need this only when you look, so it reads again when the board opens.'),
      g: '#e9e3d2',
      b: '#305b4c',
      reads: [tr('Projects shared with the team'), tr('Whether an agent is working')],
    },
    {
      id: 'neonclock',
      kind: '',
      page: 'neonclock',
      name: tr('Neon work clock'),
      line: tr('Shows this week’s work time big, like a neon sign.'),
      goal: 'look',
      fresh: 'open',
      why: later,
      g: '#0c1125',
      b: '#6ff0ff',
      e: '#0c1125',
      reads: [tr('When sessions start and end'), tr('Dates')],
      fixed: everything,
    },
    {
      id: 'gameboy',
      kind: '',
      page: 'gameboy',
      name: tr('Pixel work time'),
      line: tr('Shows work time by project on an old game screen.'),
      goal: 'look',
      fresh: 'open',
      why: later,
      g: '#9bbc0f',
      b: '#0f380f',
      e: '#0f380f',
      reads: [tr('Project names'), tr('When sessions start and end')],
      fixed: everything,
    },
    {
      id: 'subway',
      kind: '',
      page: 'subway',
      name: tr('Work line map'),
      line: tr('Joins the days you worked like subway stations.'),
      goal: 'look',
      fresh: 'open',
      why: later,
      g: '#fbf8ef',
      b: '#0b7a43',
      reads: [tr('When sessions start and end'), tr('Dates')],
      fixed: everything,
    },
  ]
  const all: Plugin[] = [...rows, ...pages()].map((r, i) => ({
    ...base,
    ai,
    look: i % 4,
    ...r,
    by: r.page && !r.full ? tr('An example VibeMon made') : '',
  }))
  all.splice(all.findIndex((p) => p.id === 'chat'), 0, {
    ...base,
    id: 'near',
    kind: 'near',
    name: tr('Live coders'),
    line: tr('Say hi to people who are coding right now, and talk.'),
    goal: 'fun',
    fresh: 'now',
    why: tr('It asks who is there every few seconds while you look, and now and then while it is on your board or others can see you.'),
    opens: 'near',
    look: 2,
    g: '#d5e6fa',
    b: '#35568b',
    reads: [tr('Names and places of people who chose to appear'), tr('Hellos and messages between you and them'), tr('Your time zone, only if you show your city')],
    never: [tr('Project names, conversations and code'), tr('Your location'), tr('Running commands on this computer')],
    ai: tr('None.'),
    fixed: tr('It reads none of your sessions.'),
  })
  return all
}

const grounds: [string, string, string][] = [
  ['#ffdccf', '#a93a1e', '#fffef5'],
  ['#d5e6fa', '#35568b', '#fffef5'],
  ['#bfe6d3', '#305b4c', '#fffef5'],
  ['#e1d7ff', '#603cab', '#fffef5'],
  ['#ffe897', '#211e19', '#fffef5'],
]
/** A plugin the person made, in the same shape as the ones in the market. */
export function mine(o: OwnPlugin): Plugin {
  const from = catalog().find((p) => p.id === o.base)
  const [g, b, e] = grounds[[...o.id].reduce((n, c) => n + c.charCodeAt(0), 0) % grounds.length]
  const first = o.versions[o.shown ?? o.cur]
  const reads = from?.reads ?? [tr('Project and session names'), tr('Work time and dates'), tr('Test and commit results')]
  // What a page reads can change with every look, and so does what is true.
  const typed = tr('Your own words to the coding tools')
  if (first?.quotes && !reads.includes(typed)) reads.push(typed)
  if (first?.asks) reads.push(tr('Token counts, and what your own “git”, “gh” and “vercel” say about your projects, if it shows them'))
  const never = [tr('Code and passwords')]
  if (first?.asks) never.push(tr('Your sign-in to GitHub or Vercel'))
  else never.push(tr('Sending anything to the internet'), tr('Running commands on this computer'))
  return {
    ...base,
    ...(from ?? {}),
    id: o.id,
    kind: first?.plain ? (from?.kind ?? '') : '',
    page: '',
    name: o.name || tr('New plugin'),
    line: from?.line ?? tr('A plugin you made by talking.'),
    goal: 'mine',
    fresh: o.fresh,
    why: from && from.fresh === o.fresh ? from.why : freshHow(o.fresh),
    span: sized(o.span),
    g: from?.g ?? g,
    b: from?.b ?? b,
    e: from?.e ?? e,
    look: from?.look ?? [...o.id].length % 4,
    reads,
    never: first?.asks || first?.quotes ? never : (from?.never ?? []),
    ai: tr('Used only while you make or change it. After that it only counts.'),
    fixed: '',
    uses: false,
    team: from?.team ?? false,
    own: o,
    by: '',
  }
}
export const owned = (id: string) => S.R.board.own.find((o) => o.id === id)
/** The ones the person made, without the records of market pages. */
export const madeByMe = () => S.R.board.own.filter((o) => !o.shelf)
export const isMine = (id: string) => !!owned(id) && !owned(id)!.shelf
/** The copy already made of a plugin, if there is one. */
export const copyOf = (id: string) => S.R.board.own.find((o) => o.base === id)
export function plugin(id: string): Plugin | undefined {
  const own = owned(id)
  if (!own || own.shelf) {
    const p = catalog().find((x) => x.id === id)
    if (p) return own ? { ...p, page: '', span: sized(own.span), own } : p
  }
  // On a board it goes by the name of the look that is shown there.
  const name = own?.versions[own.shown ?? own.cur]?.name
  return own ? { ...mine(own), ...(name ? { name } : {}) } : catalog().find((p) => p.id === id)
}
export const firstScope = (p: Plugin) => p.own?.scope ?? ALL
