// What the board screens remember while the app is open. None of it is saved.
import { S } from '../kit'
import type { Fresh, Said, Talk, Tile } from '../types'
import type { Size } from './boxes'

export const MINE = 'me'
/** A card's place on a board: the plugin and the size of its box. */
export type Seat = [string, number]
/** A board being arranged, with the steps that can be undone. */
export type Lay = { board: string; tiles: Seat[]; off: string[]; past: { tiles: Seat[]; off: string[] }[] }
export type Pick = { board: string; scope: string; fresh: Fresh; span: Size }
export const U = {
  /** The team whose pages are open. */
  team: '',
  tree: true,
  goal: 'all',
  /** Choices on a plugin's page, until it is put on a board. */
  pick: null as (Pick & { id: string }) | null,
  /** Which tab a new plugin goes to when it is done: a board. */
  target: MINE,
  /** Where the person pointed in the picture. */
  point: '',
  text: '',
  /** Tile just put down, ringed until the board is left. */
  just: '',
  /** The board being arranged. Saved once the person is done. */
  lay: null as Lay | null,
  /** The form open on the teams page. */
  form: '' as '' | 'new' | 'code',
  name: '',
  code: '',
  shares: new Set<number>(),
  manage: '',
  leaving: false,
  /** Whether the service carries apps to the phone, once that is known. */
  carried: '' as '' | 'sent' | 'soon',
  /** Checks that ran on a page, by plugin and version. */
  checked: {} as Record<string, 'running' | 'fixing' | 'ok' | 'bad'>,
  openedAt: 0,
  /** When a full view was opened. */
  fullAt: 0,
  /** When the person had a card read again, by board and plugin. */
  again: {} as Record<string, number>,
  /** The cards being read again right now. */
  rereading: new Set<string>(),
  /** The question shown on the phone of the connection page, by number. */
  ask: 0,
  /** Every project is listed there, not only the latest ones. */
  known: false,
  /** The project whose switch is on its way to the service. */
  allowing: '',
  /** Which view the conversation shows. */
  view: 'card' as 'card' | 'full' | 'window' | 'phone',
  /** The look chosen before anything is drawn, and the feel, by number. */
  look: '' as '' | 'plain' | 'own',
  feel: -1,
  /** The small list that is open: who makes it, or the earlier looks. */
  menu: '' as '' | 'start' | 'talk' | 'vers',
  /** The two tools are offered for one more account. */
  joinAi: false,
  /** What was asked for before anyone was chosen to do it. */
  after: null as (() => void) | null,
  /** The alerts are shown in place of the picture, one of them on the phone. */
  bells: false,
  peek: '',
  /** How the last test alert went. */
  rang: '',
  /** The next press in the picture says which part is meant. */
  pointing: false,
  /** Work a page wants done, while the person reads it. */
  work: null as { own: string; id: string; text: string; project: string } | null,
  /** When the drawing on screen began, by this window's clock. */
  began: { since: 0, at: 0 },
  /** Repairs already asked for, by plugin. */
  rounds: {} as Record<string, number>,
  /** Folders ticked to find posts in, while they are being chosen. */
  choose: null as string[] | null,
  /** Every folder is listed, not only the latest ones. */
  every: false,
  /** Product introductions typed and not saved yet, by project. */
  about: {} as Record<number, string>,
  /** The project AI is writing an introduction for. */
  intro: 0,
  /** Typed on the marketing pages and not used yet, by product. */
  wish: {} as Record<number, string>,
  asked: {} as Record<number, string>,
  answer: {} as Record<number, string>,
  words: {} as Record<number, string>,
  site: {} as Record<number, string>,
  avoid: {} as Record<number, string>,
  /** The product AI is writing an answer for, and the place it writes for. */
  answering: 0,
  piecing: '',
  /** The product whose answer was copied. */
  copied: 0,
  adding: false,
  passed: false,
  /** Folders ticked as parts of a product before the reading is agreed to. */
  parts: {} as Record<string, boolean>,
  /** The content pages. */
  ct: {
    /** The opening scene was asked for again. */
    intro: false,
    /** What is being handed to the tool, and the piece whose places are open. */
    busy: '',
    posting: '',
    /** The place that was opened last, as `piece:place`. */
    opened: '',
    /** When it is to go out, in the words of the time field. Empty is now. */
    at: '',
    saved: [] as string[],
    /** Typed and not used yet, by piece. */
    wish: {} as Record<string, string>,
    caption: {} as Record<string, string>,
    link: {} as Record<string, string>,
    count: {} as Record<string, Record<string, string>>,
    came: {} as Record<string, string>,
  },
  /** The page about people who code now. */
  near: {
    /** Whose talk is open. Empty leaves it to the page. */
    who: '',
    talk: null as Talk | null,
    /** Everything said that was read so far, oldest first. */
    items: [] as Said[],
    /** Words typed and not sent, by person. */
    words: {} as Record<string, string>,
    /** Words on their way to the service. */
    out: [] as { key: number; to: string; text: string }[],
    /** A hello on its way, by person. */
    greeting: '',
    menu: false,
    /** The person beside the talk, on a window too narrow for both. */
    side: false,
    /** Earlier words are being read. */
    older: false,
    /** What was chosen to show, before it is saved. */
    shown: '' as '' | 'city' | 'country' | 'off',
    reason: '',
  },
}
/** What posts are written about, in the order they were added. */
export const products = () => S.R.projects.filter((p) => p.posts && !p.partOf).sort((a, b) => a.id - b.id)
export const tilesOn = (board: string): Tile[] => S.R.board.places[board] ?? []
export const onBoard = (board: string, id: string) => tilesOn(board).find((t) => t.plugin === id)
/** Boards a plugin is on, mine first. */
export const homes = (id: string) => Object.keys(S.R.board.places).filter((b) => !!onBoard(b, id))
