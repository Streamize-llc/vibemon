// The view the native side sends. Field names follow `buddy::state::Report`.
export type Tool = 'Claude Code' | 'Codex'
export type Event = {
  eligible: boolean
  proof: string
  handoff: boolean
  unknown: string
  metric: Project['story']['metric']
  id: string
  at: number
  tool: Tool
  title: string
  asked: string
  next: string
  suggestion: string
  body: string
  session: string
  tested: boolean
  /** How the newest test run of the turn ended. */
  tests: Tests
  committed: boolean
  pushed: boolean
  deployed: boolean
  edits: number
}
export type Tests = 'none' | 'passed' | 'failed' | 'ran'
/** Where a session ran: in its project, above it, across several, or outside any. */
export type Scope = 'own' | 'above' | 'mixed' | 'outside'
export type SessionRow = {
  id: string
  tool: Tool
  title: string
  branch: string
  model: string
  started: number
  ended: number
  requests: number
  edits: number
  commands: number
  /** Started by a script, not by a person. */
  auto: boolean
  /** Seconds the tool worked. */
  worked: number
  /** Seconds of that in the last seven days. */
  week: number
  tests: Tests
  committed: boolean
  pushed: boolean
  deployed: boolean
  scope: Scope
  /** Read from a record the tool had compressed. */
  packed: boolean
  helpers: [number, number]
}
/** One open session, as the tools report it. Field names follow `buddy::now::Now`. */
export type Now = {
  session: string
  canResume: boolean
  id: string
  tool: Tool
  project: number
  name: string
  title: string
  status: 'working' | 'approval' | 'question' | 'waiting' | 'background' | 'done' | 'unknown'
  since: number
  visit: 'yes' | 'no' | 'unknown'
  auto: boolean
  source: 'direct' | 'record'
  waits: boolean
}
export type Draft = {
  text: string
  rev: number
  media: boolean
  tone: number
  edited: boolean
  undo: boolean
  limit: number
  problem: string | null
}
/** Something worth telling strangers about, with both drafts. */
export type Idea = {
  id: string
  kind: 'new' | 'problem' | 'number' | 'asked' | 'own'
  /** The kind in the person's language. */
  label: string
  title: string
  why: string
  picture: string
  made: number
  seen: boolean
  later: boolean
  /** When it went out, or 0. */
  posted: number
  texts: [string, string]
  basis: { event: string; at: number; tool: Tool; asked: string; said: string }[]
  /** The same story for places with their own form. */
  pieces: Record<string, { title: string; body: string }>
}
export type Medium = 'video' | 'picture' | 'cards' | 'text'
/** One proposal of this week. Field names follow `buddy::content`. */
export type Offer = {
  id: string
  made: number
  title: string
  viewer: string
  /** Why somebody would send it to a friend. */
  reason: string
  format: string
  /** The form in the person's language. */
  label: string
  medium: Medium
  seconds: number
  source: string
  scene: string
  back: 'product' | 'drawing' | 'words'
  /** When the picture behind the words was made, or 0. */
  cover: number
  texts: [string, string]
  seen: boolean
  no: boolean
  /** What was made from it, or nothing. */
  piece: string
}
/** Where a piece went out, and how it did there when somebody last looked. */
export type Out = {
  place: string
  at: number
  post: string
  url: string
  numbers: { at: number; views: number; reach: number; likes: number; replies: number; shares: number }
  /** How many comments there were when the person had answered them. */
  heard: number
}
export type Piece = {
  id: string
  offer: string
  created: number
  title: string
  viewer: string
  reason: string
  request: string
  format: string
  label: string
  medium: Medium
  stage: 'waiting' | 'making' | 'ready' | 'posted'
  steps: { story: string; scenes: number; drawings: number; looks: number; joining: boolean; asks: boolean }
  /** 1 is Claude Code, 2 is Codex. */
  tool: number
  job: string
  heard: number
  error: string
  made: { at: number; version: number; files: number; width: number; height: number; seconds: number; sound: boolean; bytes: number }
  caption: string
  alt: string
  proofs: { number: string; from: string }[]
  checks: string[]
  /** What the person asked for and the file does not answer yet. */
  wishes: string[]
  out: Out[]
  /** How many people it brought to the product, once the person wrote it down. */
  came: { at: number; people: number }
}
export type Content = {
  offers: Offer[]
  pieces: Piece[]
  /** How each form did for this product. */
  forms: { format: string; label: string; tried: number; far: number; short: number; best: number; rests: boolean }[]
}
/** How one product stands this week. Field names follow `buddy::promo::View`. */
export type Week = {
  /** 0 not said, then before launch, first users, a new version. */
  goal: number
  /** The tone of this product's posts, or null for the usual one. */
  tone: number | null
  avoid: string
  site: string
  places: string[]
  read: number
  none: string
  search: string[]
  release: string
  changes: string[]
  launch: boolean
  /** A composer was opened and nobody said yet whether it went out. */
  opened: { idea: string; place: string; at: number } | null
  skipped: boolean
  posted: boolean
  replied: boolean
  checked: boolean
  left: boolean
  weeks: boolean[]
  sent: { idea: string; title: string; place: string; at: number }[]
  passed: string[]
}
export type Project = {
  identity?: string
  metric: Project['story']['metric']
  bookmarks: string[]
  source: string
  suggestion: string
  comparison: boolean
  story: {
    source: string
    at: number
    title: string
    reason: string
    confirmed: string
    observed: string
    unknown: string
    next: string
    metric: { id: string; before: string; after: string; quote: string } | null
  }
  id: number
  name: string
  path: string
  title: string
  state: string
  tone: string
  /** What the agent reported, in its own words. */
  summary: string
  /** What the record itself shows. */
  observed: string
  /** What the record does not hold. May be empty. */
  unknown: string
  /** The next step the tool wrote down. May be empty. */
  next: string
  found: [boolean, boolean, boolean]
  at: number
  branch: string
  ver: number
  /** Sessions a person started. */
  count: number
  /** Sessions a script started. Folded away. */
  scriptedCount: number
  counts: [number, number, number]
  scripted: [number, number, number]
  byTool: [[number, number], [number, number], [number, number]]
  /** Seconds the tools worked on each of the last seven days. */
  days: number[]
  star: boolean
  later: boolean
  sync: boolean
  share: boolean
  mcp: boolean
  note: string
  events: Event[]
  sessions: SessionRow[]
  drafts: [Draft, Draft]
  /** Seconds the tools worked in each period. */
  worked: [number, number, number]
  corrections: Record<string, { at: number; body: string }[]>
  /** The idea on the editor, or nothing. */
  idea: string
  ideas: Idea[]
  /** The person chose to find posts in it. */
  posts: boolean
  /** What the product is, in the person's own words. */
  about: string
  /** The product this repository counts to, or 0. */
  partOf: number
  week: Week
  /** This week's proposals and what was made. */
  content: Content
  /** Repositories that look like parts of this one. */
  near: { id: string; name: string; path: string; inside: boolean; on: boolean }[]
  /** Failed test runs on each of the last seven days, today last. */
  fails: number[]
  /** Times an agent only agreed this week, and how often it was wrong right after. */
  agreed: [number, number]
  /** Seconds worked by weekday and hour, Monday first. */
  heat: number[]
  /** Files fixed again and again in one session. */
  loops: Loop[]
  asks: Repeat[]
}
export type Loop = { file: string; rounds: number; edits: number; at: number; session: string }
/** Two sessions that changed the same file. */
export type Overlap = { file: string; project: number; tools: string[]; titles: string[]; at: number }
/** What is left of a tool's allowance, as the tool itself recorded it. */
export type Gauge = { tool: Tool; left: number; window: number; resets: number; read: number }
/** Read only while a page asks for it. Field names follow `buddy::readings`. */
export type Reading = 'off' | 'reading' | 'ok'
export type Reach = 'ok' | 'none' | 'signin' | 'offline'
export type Readings = {
  money: { state: Reading; day: number; prices: string; rows: { project: number; model: string; usd: number; hour: number; unpriced: number }[] }
  /** What each open session hands to the model, by its key in the records. */
  tokens: Record<string, number>
  /** Lines added and removed and commits, for each of the last seven days. */
  lines: { state: Reading; day: number; rows: { project: number; days: [number, number, number][] }[] }
  deploys: {
    state: Reading
    rows: { project: number; name: string; what: 'check' | 'deploy'; reach: Reach; state: 'ok' | 'bad' | 'run'; at: number }[]
  }
  stars: { state: Reading; rows: { project: number; repo: string; reach: Reach; stars: number; since: string }[] }
}
export type FreshKind = 'now' | 'turn' | 'open' | 'night' | 'week' | 'month'
/** A daily one may name its hour, "night@0800", and a weekly one its day too,
 * "week@1@0900". 1 is Monday. */
export type Fresh = FreshKind | `night@${string}` | `week@${string}`
export type Tile = {
  plugin: string
  /** 1 as usual, 2 wide, 3 large. A team's board has the first two. */
  span: number
  /** Shown in its own colours instead of the board's. */
  raw?: boolean
  /** "all", or the id of the project it reads. */
  scope: string
  fresh: Fresh
  read: number
  data: unknown
  /** The same reading as whoever sees it elsewhere may have it: my phone, or
   * the team whose board this is. `of` names the projects it was read from. */
  away: { of: string; data: unknown } | null
  /** Its hour has come, or it was never read. */
  due: boolean
}
/** What one day held, by project, the longest work first. */
export type Day = {
  /** Local days since the epoch. */
  day: number
  rows: { project: number; name: string; seconds: number; sessions: number; fails: number; work: { title: string; tool: Tool; seconds: number }[] }[]
}
/** A reason a plugin tells the person something, with the words as they would
 * arrive now. `next` is 0 when nothing but a value decides. */
export type Alert = {
  id: string
  title: string
  how: string
  kind: 'date' | 'clock' | 'when' | 'still' | 'done'
  next: number
  /** 1 is Monday. Empty means every day. */
  days: number[]
  time: string
  text: string
  on: boolean
}
/** Work a plugin handed to a session. */
export type Errand = {
  id: string
  text: string
  project: number
  session: string
  title: string
  tool: string
  state: 'sent' | 'working' | 'waiting' | 'done' | 'failed'
  at: number
  ended: number
  why: string
}
/** A coding tool's account that plugins can be made with. The address is only
 * shown on this computer. */
export type Account = {
  id: string
  tool: 'claude' | 'codex'
  who: string
  plan: string
  state: 'checking' | 'in' | 'out'
  /** Percent left of the allowance that runs out first, where it is known. */
  left: number | null
  resets: number
}
export type OwnPlugin = {
  id: string
  name: string
  /** The market plugin it started from, or nothing. */
  base: string
  /** A page of the market itself, on a board as it is. Its id is the market's. */
  shelf: boolean
  scope: string
  fresh: Fresh
  span: number
  free: boolean
  says: { mine: boolean; text: string; at: number }[]
  /** `plain` is a look the app draws itself, so there is no page for it.
   * `quotes` shows what the person typed, so no picture of it is sent.
   * `past` shows days from before this week.
   * `asks` shows facts that are read only for a page that asks for them.
   * `dots` is drawn with dots, so a terminal can show it as well.
   * `full` also draws a large view the person opens from the card. */
  versions: {
    label: string
    free: boolean
    at: number
    plain: boolean
    name: string
    lang: string
    quotes: boolean
    past: boolean
    asks: boolean
    dots: boolean
    full: boolean
    /** Works at the size of a phone: 1 yes, -1 no, 0 not looked at yet. */
    fit: number
  }[]
  cur: number
  shown: number | null
  chips: string[]
  made: number
  /** What the page itself saved. */
  kept: unknown
  alerts: Alert[]
  /** They were asked about alerts, and what they said. */
  asked: boolean
  allowed: boolean
  phone: boolean
  mac: boolean
  /** It may hand work to a session without asking each time. */
  trusted: boolean
  errands: Errand[]
  /** Kept off the person's phone, which shows only the card's picture. */
  stay: boolean
  /** Looks back only as far as the records are kept. */
  brief: boolean
  /** The last change from the phone the service still holds, 0 for none. */
  took: number
}
/** A request in the person's own words. It stays on this computer. */
export type Repeat = { text: string; times: number; sessions: number; project: number; at: number; session: string }
export type Found = {
  id: string
  name: string
  path: string
  sessions: number
  last: number
  claude: number
  codex: number
  on: boolean
  /** Posts are found in it. */
  posts: boolean
}
export type Settings = {
  sources: boolean[]
  period: number
  retention: number
  engine: number
  paused: boolean
  login: boolean
  notify: boolean
  quiet: boolean
  quietStart: number
  quietEnd: number
  privateAlerts: boolean
  reducedMotion: boolean
  personalize: boolean
  style: number
  voice: string
  topics: boolean[]
  seen: string[]
  tools: boolean[]
  remote: boolean
  expiry: number
  card: {
    period: number
    style: number
    stats: boolean
    handle: boolean
    friday: boolean
  }
  scanned: number
  autoUpdate: boolean
  /** 0 follows the system, 1 English, 2 Korean. */
  language: number
  /** Tell me when a session has waited for me for a minute. */
  waiting: boolean
  /** Count runs a script started among what is open now. */
  scripted: boolean
  /** Ask GitHub and Vercel for the plugins that show them. */
  outside: boolean
  /** The tools plugins can be made from: Claude Code, Codex. */
  workshop: [boolean, boolean]
  /** The command for the terminal: where it is, and what the person has to add
   * to which file before terminals look there. */
  terminal: { on: boolean; link: string; line: string; file: string }
}
// The app's own update. Field names follow `buddy::state::UpdateView`.
export type UpdateView = {
  channel: boolean
  phase:
    'off' | 'idle' | 'checking' | 'latest' | 'available' | 'downloading' | 'ready' | 'installing' | 'failed'
  current: string
  version: string
  notes: string
  progress: number
  checked: number
  required: boolean
  minimum: string
  error: string
  going: boolean
  later: boolean
  after: boolean
  words: Record<string, string[]>
}
/** One of the four ways of working, as counted from the sessions. */
export type PersonaAxis = {
  key: 'start' | 'width' | 'finish' | 'handoff'
  /** 0 is all the way to the first letter, 100 to the second. */
  lean: number
  pole: 0 | 1
  letter: string
  strength: 'unknown' | 'even' | 'slight' | 'clear'
  evidence: number
  claim: string
  /** 0 not answered, 1 yes, 2 partly, 3 no. */
  answer: number
  note: string
}
/** An axis that leans another way than when the person last checked. */
export type PersonaShift = {
  axis: number
  pole: 0 | 1
  /** The person had answered the old sentence; that answer is set aside. */
  answered: boolean
}
export type Persona = {
  state: 'idle' | 'reading' | 'early' | 'ready'
  asked: number
  confirmed: number
  seen: boolean
  checked: number
  /** When the type is compared again with what was confirmed. */
  due: number
  /** What moved, once the month is up or at once when an answer was set aside. */
  shifts: PersonaShift[]
  /** No notification when the type moves. */
  quiet: boolean
  quietStart: number
  quietEnd: number
  privateAlerts: boolean
  reducedMotion: boolean
  personalize: boolean
  code: string
  /** Index of the character, or -1 for the all-rounder. */
  kind: number
  axes: PersonaAxis[]
  metrics: {
    sessions: number
    days: number
    turns: number
    windows: number
    overlap: number
    most: number
    helpers: number
    took: number
    short: number
    ships: number
    tested: number
    fixed: number
    planned: number
    first: number
    claude: number
    peak: number
    projects: number
  }
  projects: { id: number; name: string; sessions: number; worked: number; focus: boolean }[]
  focus: number[]
  intro: string
  need: number
  effects: ('careful' | 'focus' | 'writer')[]
  memo: string
}
export type Report = {
  build: string
  platform: string
  now: number
  offset: number
  setup: number
  /** The setup step that means setup is finished. */
  done: number
  persona: Persona
  theme: string
  /** The language the screens are drawn in, already resolved. */
  lang: 'en' | 'ko'
  live: {
    scanning: boolean
    error: string
    claude: number
    codex: number
    protected: boolean
    sample: boolean
    writers: [boolean, boolean]
    writing: number
    /** A week of work is being read for ideas. */
    picking: boolean
    update: UpdateView
    now: {
      rows: Now[]
      /** Sessions that wait and that work in folders that were not chosen. */
      elsewhere: [number, number]
      /** Open sessions left out of the rows: their last turn ended over a day ago. */
      rested: number
    }
    limits: Gauge[]
    facts: Readings
    /** The plugin a coding tool is drawing now. */
    making: string
    /** What the tool said it understood, while it is still drawing. */
    draft: { since: number; account: string; shows: string; press: string; keeps: string; instead: string; fixing: boolean }
    accounts: Account[]
    /** The tool whose sign-in page is open. */
    signing: string
    /** Whether the service rings the phone: 0 not known, 1 yes, -1 not yet. */
    bells: number
    /** The command for making plugins is being put into the tools, or taken out. */
    fitting: boolean
    /** Whether content can be filmed and drawn here, and pictures asked for. */
    able: [boolean, boolean]
  }
  found: Found[]
  /** The look once a week for three proposals. `old` was agreed to before
   * something else was passed on, so it is asked again. */
  picks: { on: boolean; agreed: number; old: boolean; ran: number; none: string; held: number; error: string; others: boolean; met: boolean }
  projects: Project[]
  board: {
    places: Record<string, Tile[]>
    own: OwnPlugin[]
    /** The conversation left open. */
    open: string
    /** The account plugins are made with. */
    ai: string
  }
  /** Every day still known, oldest first, when a plugin looks back. */
  past: Day[]
  overlaps: Overlap[]
  /** Requests made more than once this week, over all the projects. */
  asks: Repeat[]
  settings: Settings
}
export type Action = { op: string } & Record<string, unknown>
/** The Vibemon account and SNS posting, as the native side reports them. No tokens. */
export type SnsAccount = {
  linkedAt?: number
  binding?: string
  channel: 'x' | 'threads' | 'instagram'
  state: 'none' | 'linked' | 'needs_reconnect' | 'testers_only' | 'unavailable'
  handle: string
  usedToday: number
  dailyLimit: number
  /** The account takes pictures and videos with a post. */
  media?: boolean
}
/** What the network said one day or seven days after a post went up. A number
 * it did not give is absent, never zero. */
export type SnsReading = {
  day: 1 | 7
  checkedAt: number
  values: Partial<Record<'views' | 'reach' | 'likes' | 'replies' | 'reposts' | 'quotes' | 'shares' | 'saves', number>>
}
export type SnsPost = {
  draftRef?: string
  id: string
  requestId: string
  channel: 'x' | 'threads' | 'instagram'
  state: 'queued' | 'scheduled' | 'publishing' | 'published' | 'failed' | 'cancelled'
  url: string
  error: string
  scheduledAt: number
  publishedAt: number
  /** The title picture went up with the words. */
  picture?: boolean
  results?: SnsReading[]
}
export type TeamRole = 'owner' | 'admin' | 'member'
export type TeamMember = {
  id: string
  name: string
  role: TeamRole
  me: boolean
  /** Names of the projects this person shows the team. */
  shares: string[]
  working: number
  waiting: { title: string; project: string; since: number }[]
  /** What the newest working session is about. */
  doing: string
  seen: number
  /** The projects above, and where telling people about each stands this week. */
  products: { id: string; name: string; stand: Stand | '' }[]
}
/** Where a product stands this week, in the words the service passes on. */
export type Stand = 'reading' | 'asked' | 'rest' | 'ready' | 'quiet' | 'launch' | 'reply' | 'check' | 'done'
export type Team = {
  id: string
  name: string
  role: TeamRole
  members: TeamMember[]
  asks: { id: string; name: string; at: number }[]
  /** Only for people who may invite. */
  invite: { url: string; code: string; days: number; approve: boolean; expires: number } | null
  /** Whether the owner's plan lets the team take in more people. */
  open: boolean
  edit: 'all' | 'admins'
  alarm: 'asked' | 'all' | 'none'
  /** Identities of my projects the team sees. */
  mine: string[]
  /** What the team arranged. `page` is a still picture of a plugin that
   * `by` made. */
  board?: { rev: number; tiles: { plugin: string; span: number; scope: string; fresh: string; name?: string; by?: string; page?: string }[] }
}
/** A team someone asked me into, before I said yes. */
export type TeamGuest = { code: string; name: string; from: string; members: string[]; approve: boolean }
export type Teams = {
  /** '' not asked yet, 'ok', 'none' when the service has no teams yet. */
  state: '' | 'ok' | 'none' | 'offline'
  list: Team[]
  guest: TeamGuest | null
  busy: boolean
}
/** Assistant apps, like Claude, that may ask about my work. */
export type Assistant = {
  /** '' not asked yet, 'ok', 'none' while the service has no such connections. */
  state: '' | 'ok' | 'none' | 'offline'
  links: { app: 'claude' | 'claude_code'; at: number }[]
  /** Projects the service holds, from any of my computers. */
  projects: { device: string; computer: string; local: string; name: string; on: boolean; here: boolean }[]
  /** Answers given since Monday. */
  week: number
  /** The newest ones first. `n` is -1 when the computer was off or paused. */
  told: { app: string; what: 'waiting' | 'posts' | 'progress'; n: number; project: string; at: number }[]
  /** Claude is open in the browser and nobody signed in there yet. */
  waiting: boolean
}
/** Someone who codes. `zone` is empty unless they chose to show their city,
 * and `seen` is 0 when they do not appear. */
export type Who = { id: string; name: string; country: string; zone: string; tool: string; seen: number; now: boolean }
/** One thing said: `text`, or `line`, a ready sentence in the reader's words. */
export type Said = { id: string; text: string; line: string; mine: boolean; at: number }
/** People who are coding now, and the ones I talk with. */
export type Near = {
  /** '' not asked yet, 'ok', 'none' while the service has none of this. */
  state: '' | 'ok' | 'none' | 'offline'
  /** `shown` is empty until the person was asked where to appear. */
  me: { shown: '' | 'city' | 'country' | 'off'; on: boolean; name: string; country: string; zone: string }
  greetings: (Who & { at: number })[]
  talks: (Who & { open: boolean; unread: number; text: string; line: string; mine: boolean; at: number })[]
  people: (Who & { greeted: boolean })[]
  hidden: { id: string; name: string }[]
}
/** What there is between me and one person. */
export type Talk = {
  who: Who
  state: 'talk' | 'greeting' | 'greeted' | 'left' | 'new'
  met: number
  items: Said[]
  more: boolean
  /** Recent days on which both coded, as YYYY-MM-DD, and how many in all. */
  days: string[]
  together: number
}
export type Social = {
  teams?: Teams
  assistant?: Assistant
  near?: Near
  locked?: boolean
  /** No account service in this build: the app opens without one. */
  open?: boolean
  studio?: Record<string, { rev: number; data: import('./buddy/channelEngine').Memory }>
  account: {
    available: boolean
    signedIn: boolean
    name: string
    email: string
    provider: string
    waiting: boolean
  }
  /** The digits to type on the phone. `until` is 0 once they are used up. */
  number?: { code: string; until: number } | null
  server: '' | 'ok' | 'offline' | 'closed' | 'login'
  accounts: SnsAccount[]
  posts: SnsPost[]
  linking: string
  sending: string
  message: string
}
