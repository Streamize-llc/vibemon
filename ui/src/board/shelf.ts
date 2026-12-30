// The plugins of the market that are pages of their own: a card, a full view,
// and what is typed on them. Each is one file in `src-tauri/src/maker/samples`.
import { tr } from '../i18n'
import type { Fresh } from '../types'
import type { Goal, Plugin } from './catalog'

type Ink = [ground: string, body: string, eyes?: string]
type More = Partial<Pick<Plugin, 'fresh' | 'past' | 'quotes' | 'sends'>>

/** The ones the market opens with, best first. */
export const FIRST = ['rule', 'left', 'stand', 'bill', 'pet']

export function pages(): (Partial<Plugin> & Pick<Plugin, 'id' | 'kind' | 'name' | 'line' | 'goal' | 'fresh' | 'why' | 'reads'>)[] {
  const names = tr('Session and project names')
  const time = tr('Work time and dates')
  const tests = tr('Test and commit results')
  const typed = tr('What you type or tick on it')
  const said = tr('The last thing an agent reported')
  const next = tr('Next steps')
  const live = tr('Whether an agent is working or waiting')
  const later = tr('A few minutes late is fine, so it reads again only when you look.')
  const soon = tr('It shows what is going on right now, so it changes the moment that does.')
  const row = (id: string, goal: Goal, name: string, line: string, reads: string[], [g, b, e]: Ink, more: More = {}) => {
    const now = more.fresh === 'now'
    return {
      id,
      kind: '' as const,
      page: id,
      name,
      line,
      goal,
      reads,
      g,
      b,
      e: e ?? '#fffef5',
      fresh: 'open' as Fresh,
      why: now ? soon : later,
      full: true,
      ...(more.sends ? { ai: tr('It only counts. A session starts working only when you press send and say yes.') } : {}),
      ...more,
    }
  }
  return [
    row('rule', 'save', tr('Make it a rule'), tr('Finds what you keep telling your agents, and has one write it into their rule file.'), [tr('Your own words to the coding tools'), names, typed], ['#e1d7ff', '#603cab'], { quotes: true, sends: true }),
    row('left', 'miss', tr('Left half done'), tr('Tells you which projects stopped days ago and what comes next in each.'), [names, time, next, typed], ['#ffdccf', '#a93a1e'], { past: true, sends: true }),
    row('stand', 'tell', tr('Yesterday and today'), tr('Writes what to paste into the morning meeting, ready to copy.'), [names, time, next, tests, typed], ['#d5e6fa', '#35568b'], { past: true }),
    row('bill', 'tell', tr('Client invoice'), tr('Multiplies project time by your hourly rate and makes an invoice to copy.'), [tr('Project names'), time, typed], ['#f1ede1', '#305b4c'], { past: true }),
    row('pet', 'fun', tr('Pet that eats work'), tr('It grows on the hours you work. Rest too long and it dozes off.'), [tr('Project names'), time, tests, typed], ['#bfe6d3', '#305b4c'], { past: true }),
    row('now', 'miss', tr('Every AI at a glance'), tr('Puts sessions at work, waiting and just done on one card.'), [names, live, tr('How long it has waited')], ['#eef2f6', '#c8553d'], { fresh: 'now' }),
    row('away', 'miss', tr('While you were away'), tr('Gathers only what finished, got stuck or waits since you last looked.'), [names, live, tests, said, typed], ['#302e43', '#ffe897', '#302e43'], { fresh: 'now' }),
    row('cockpit', 'miss', tr('Today’s cockpit'), tr('Puts to-dos, a focus timer and waiting sessions on one panel.'), [names, live, time, typed], ['#c8d2dc', '#17212e'], { fresh: 'now', sends: true }),
    row('first10', 'tell', tr('First ten members'), tr('Keeps track of who you found, asked and won over, up to your first ten.'), [names, typed], ['#ffda61', '#211e19'], { sends: true }),
    row('worth', 'save', tr('Is the plan worth it?'), tr('Divides what you pay a month by the hours you worked.'), [time, tr('The allowance each tool reported'), typed], ['#d9f2df', '#1d6b45'], { past: true }),
    row('wrap', 'look', tr('My year in review'), tr('Shows your year in big numbers and one line about you.'), [names, time, tests], ['#ff5f74', '#7c1f4a'], { past: true }),
    row('grow', 'look', tr('Progress report'), tr('Shows whether you give agents work better than before.'), [time, tests, typed], ['#fff5d6', '#256b4f'], { past: true }),
    row('diary', 'look', tr('Diary of the day'), tr('Keeps each day as a page of a diary, and turns back to earlier ones.'), [names, time, tests, typed], ['#ffe9ec', '#b8475f'], { past: true }),
    row('cal', 'look', tr('Work calendar'), tr('Lays the week out hour by hour, so you see when you did what.'), [names, time, tests, typed], ['#f6f3ea', '#c8553d']),
    row('nerf', 'look', tr('Did the AI get worse?'), tr('Compares from your own records whether it fails more often than before.'), [tr('Model names'), tests, typed], ['#1f2638', '#ff8b6b', '#1f2638']),
    row('school', 'look', tr('School report card'), tr('Writes up attendance, awards and a teacher’s note like a school would.'), [names, time, tests, typed], ['#eef3e4', '#4d6b3c'], { past: true }),
    row('run', 'fun', tr('Logged like a run'), tr('Shows a day of work the way a running app shows a run.'), [names, time, tests, typed], ['#fc6b2d', '#fffaf5', '#1e0c03'], { past: true }),
    row('king', 'fun', tr('Growing kingdom'), tr('Every day of work adds a building, and a small town turns into a castle.'), [names, time, typed], ['#a9d8f7', '#a93a1e'], { past: true }),
    row('news', 'fun', tr('Work newspaper'), tr('Prints yesterday’s work as a front page with short articles.'), [names, time, tests, said, next, typed], ['#f3efe3', '#2d2a22'], { past: true }),
    row('receipt', 'fun', tr('Work receipt'), tr('Prints today’s work like a receipt from the supermarket.'), [names, time, tests, typed], ['#ff9a6a', '#2b1c13'], { past: true }),
    row('sheet', 'fun', tr('Game character sheet'), tr('Shows your class, your stats and your weak spot on a game screen.'), [names, time, tests, tr('Names of edited files'), tr('The allowance each tool reported'), typed], ['#2a2136', '#c8553d'], { past: true }),
    row('office', 'fun', tr('Pixel office'), tr('Gives each session a desk where someone works or takes a break.'), [names, live, said, typed], ['#f0dcc0', '#35568b'], { fresh: 'now' }),
    row('building', 'fun', tr('Vibe building'), tr('Gives each project a floor, with the agents at work on it.'), [names, live, time, said, typed], ['#211f4e', '#ffda61', '#211f4e'], { fresh: 'now', sends: true }),
  ]
}
