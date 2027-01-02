// The flat pictures of the opening scene: three invented products, nine moving
// cards and the phone they land on. Drawn here on a canvas, so the page that
// has no 3D shows the same cards. Nothing in it is anybody's real product.
import { tr, trn } from '../../i18n'

export type Pen = CanvasRenderingContext2D
export const INK = '#211e19'
export const PAPER = '#fffdf8'
export const C = {
  gold: '#ffda61',
  brown: '#5a4a1c',
  coral: '#e8775a',
  red: '#d5422a',
  blue: '#cfe0f5',
  navy: '#2c5a92',
  mint: '#c9e7d6',
  green: '#2f6350',
  deep: '#1d3a32',
  peach: '#f7c9b6',
  rust: '#b4532f',
  lilac: '#e4dcf3',
  violet: '#6a559d',
  sand: '#ece5d3',
}
type Kind = 'news' | 'how' | 'story' | 'answer' | 'spread'
export type Item = {
  kind: Kind
  draw: (x: Pen, t: number, it: Item) => void
  bg: string
  fg?: string
  title: string
  form: string
  post: string
  /** The side taken on the card that is a game, and when. */
  side?: 'left' | 'right'
  at?: number
}
export type Product = { name: string; about: string; color: string; items: Item[] }

// ---- numbers ---------------------------------------------------------------

export const clamp = (v: number, a = 0, b = 1) => Math.min(b, Math.max(a, v))
export const mix = (a: number, b: number, t: number) => a + (b - a) * t
export const smooth = (a: number, b: number, v: number) => {
  const t = clamp((v - a) / (b - a))
  return t * t * (3 - 2 * t)
}
/** The same approach at any frame rate. */
export const damp = (a: number, b: number, k: number, dt: number) => mix(a, b, 1 - Math.exp(-k * dt))
export type Ease = (t: number) => number
export const ease = {
  line: (t: number) => t,
  out: (t: number) => 1 - (1 - t) ** 3,
  in: (t: number) => t ** 3,
  io: (t: number) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2),
  back: (t: number) => 1 + 2.7 * (t - 1) ** 3 + 1.7 * (t - 1) ** 2,
}

// ---- words and shapes --------------------------------------------------------

const FONT =
  '-apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, "Apple SD Gothic Neo", "Malgun Gothic", sans-serif'
export const type = (x: Pen, size: number, weight = 700) => {
  x.font = `${weight} ${size}px ${FONT}`
  x.letterSpacing = `${(-size * 0.035).toFixed(1)}px`
}
export const box = (x: Pen, a: number, b: number, w: number, h: number, r: number, color = '') => {
  x.beginPath()
  x.roundRect(a, b, w, h, r)
  if (!color) return
  x.fillStyle = color
  x.fill()
}
const dot = (x: Pen, a: number, b: number, r: number, color: string) => {
  x.beginPath()
  x.arc(a, b, r, 0, 7)
  x.fillStyle = color
  x.fill()
}
const shape = (x: Pen, d: string, color: string) => {
  x.fillStyle = color
  x.fill(new Path2D(d))
}
/** Lines of text from the top left corner. */
const lines = (x: Pen, text: string, a: number, b: number, size: number, color: string, weight = 700) => {
  type(x, size, weight)
  x.fillStyle = color
  x.textBaseline = 'top'
  text.split('\n').forEach((l, i) => x.fillText(l, a, b + i * size * 1.18))
}
/** The size at which the longest line still fits. */
const fit = (x: Pen, text: string, size: number, wide: number, weight = 700) => {
  type(x, size, weight)
  return Math.min(size, (size * wide) / Math.max(...text.split('\n').map((l) => x.measureText(l).width)))
}
const wrap = (x: Pen, text: string, wide: number) => {
  const out: string[] = []
  let now = ''
  for (const word of text.split(' ')) {
    if (now && x.measureText(now + ' ' + word).width > wide) {
      out.push(now)
      now = word
    } else now = now ? now + ' ' + word : word
  }
  return [...out, now]
}
const BUG =
  'M5 0h2v1h2v3h5V2h2V0h3v3h-2v2h2v2h2v2h2v7h-2v2h-2v2h-4v-2H8v2H4v-2H2v-2H0V9h2V7h2V5h3V3H5z'
/** The mark of the app, for the person the posts belong to. */
const bug = (x: Pen, a: number, b: number, scale: number) => {
  x.save()
  x.translate(a, b)
  x.scale(scale, scale)
  shape(x, BUG, INK)
  x.fillStyle = '#fffef5'
  x.fillRect(6, 8, 5, 5)
  x.fillRect(13, 8, 5, 5)
  x.fillStyle = INK
  x.fillRect(8, 9.5, 2, 2)
  x.fillRect(15, 9.5, 2, 2)
  x.restore()
}

// ---- what moves on the cards: 600 wide, 628 high ------------------------------

/** One letter in three typefaces, chosen in turn. */
function typefaces(x: Pen, t: number) {
  const on = Math.floor(t / 0.9) % 3
  const k = ease.out(clamp((t % 0.9) / 0.35))
  const at = mix((on + 2) % 3, on, on ? k : 1)
  box(x, 40 + at * 178, 318, 164, 226, 30, '#fff')
  x.textAlign = 'center'
  x.textBaseline = 'alphabetic'
  x.fillStyle = C.navy
  x.letterSpacing = '0px'
  const faces = [`800 112px ${FONT}`, '400 122px Georgia, serif', '400 118px "Snell Roundhand", "Segoe Script", cursive']
  faces.forEach((face, i) => {
    x.font = face
    x.fillText('Aa', 122 + i * 178, 470 + (i === on ? -8 * Math.sin(k * Math.PI) : 0))
  })
  x.textAlign = 'left'
}
/** Two bars that fill: the long wait and the short one. */
function waiting(x: Pen, t: number) {
  const u = t % 3.4
  const row = (name: string, seconds: number, color: string, y: number) => {
    lines(x, name, 44, y, 27, INK, 600)
    box(x, 44, y + 42, 512, 44, 14, 'rgba(33,30,25,.12)')
    box(x, 44, y + 42, Math.max(44, 512 * clamp(u / seconds)), 44, 14, color)
  }
  row(tr('Before the fix'), 3, C.rust, 340)
  row(tr('After the fix'), 0.55, INK, 470)
}
/** A gap falls out of a strip of film and the ends close up. */
function trimmed(x: Pen, t: number) {
  const u = t % 3
  const k = ease.io(clamp((u - 1) / 0.5))
  const fall = ease.in(clamp((u - 0.7) / 0.7)) * 330
  x.save()
  x.beginPath()
  x.rect(0, 210, 600, 418)
  x.clip()
  box(x, 30, 348, 540, 142, 26, 'rgba(29,58,50,.13)')
  box(x, 44 + k * 62, 362, 196, 114, 16, '#2f7d5b')
  box(x, 360 - k * 62, 362, 196, 114, 16, '#2f7d5b')
  x.globalAlpha = 1 - clamp(fall / 260)
  box(x, 244, 362 + fall, 112, 114, 16, C.coral)
  x.globalAlpha = 1
  box(x, 40 + (u / 3) * 512, 326, 8, 186, 4, INK)
  x.restore()
}
/** A road that splits. One side ends, and the person picks which. */
function fork(x: Pen, t: number, it: Item) {
  x.save()
  x.translate(0, 28)
  x.scale(2, 2)
  x.fillStyle = C.green
  x.fillRect(0, 178, 300, 130)
  shape(x, 'M0 178l38-34 34 34 46-54 52 54 40-38 46 38 44-26v26z', '#16302a')
  shape(x, 'M126 302C132 250 120 226 62 178h20c52 36 66 50 68 84 2-34 16-48 68-84h20c-58 48-70 72-64 124z', C.gold)
  const since = it.side ? t - (it.at ?? 0) : 0
  const u = clamp(since / 1.1)
  const gone = it.side === 'left' && u > 0.95 ? since - 1.05 : 0
  let [a, b] = [150 + Math.sin(t * 3) * 3, 282 - Math.abs(Math.sin(t * 6)) * 5]
  if (it.side) {
    const k = ease.io(u)
    const end = it.side === 'left' ? 74 : 226
    a = (1 - k) ** 2 * 150 + 2 * (1 - k) * k * 150 + k * k * end
    b = (1 - k) ** 2 * 282 + 2 * (1 - k) * k * 226 + k * k * 182
  }
  x.globalAlpha = clamp(1 - gone * 3)
  dot(x, a, b + gone * 60, 12 - u * 4, C.red)
  x.restore()
}
/** A runner on a bridge in the rain. */
function rain(x: Pen, t: number) {
  x.strokeStyle = 'rgba(207,224,245,.5)'
  x.lineWidth = 4
  x.lineCap = 'round'
  for (let i = 0; i < 34; i++) {
    const a = (i * 97) % 640
    const b = (i * 173 + t * 620) % 660
    x.beginPath()
    x.moveTo(a, b - 30)
    x.lineTo(a - 9, b + 8)
    x.stroke()
  }
  x.fillStyle = '#122238'
  x.fillRect(0, 548, 600, 80)
  x.fillStyle = '#4d7299'
  x.fillRect(0, 486, 600, 24)
  for (let i = -1; i < 7; i++) x.fillRect(((((i * 110 - t * 190) % 770) + 770) % 770) - 110, 418, 14, 130)
  const jump = Math.abs(Math.sin(t * 5)) * 66
  box(x, 236, 420 - jump, 66, 66, 16, C.gold)
  x.fillStyle = INK
  x.fillRect(274, 440 - jump, 10, 14)
}
/** One road crossed out, two drawn instead. */
function sketch(x: Pen, t: number) {
  const u = (t % 4) / 4
  x.lineCap = 'round'
  x.setLineDash([900, 900])
  const line = (d: string, from: number, to: number, color: string, wide: number) => {
    x.strokeStyle = color
    x.lineWidth = wide
    x.lineDashOffset = 900 * (1 - clamp((u - from) / (to - from)))
    x.stroke(new Path2D(d))
  }
  line('M150 590C150 500 150 430 152 300', 0, 0.16, '#8a7f63', 15)
  line('M96 380L210 500', 0.2, 0.27, C.red, 12)
  line('M210 380L96 500', 0.27, 0.34, C.red, 12)
  line('M430 590C432 500 424 440 346 318', 0.4, 0.56, INK, 15)
  line('M430 590C432 500 438 440 520 318', 0.52, 0.68, INK, 15)
  x.setLineDash([])
}
/** Loose tabs slide together into one note. */
function tabs(x: Pen, t: number) {
  const k = ease.io(smooth(0.25, 0.6, (t % 3.6) / 3.6))
  for (let i = 0; i < 13; i++) {
    const [a, b] = [110 + ((i * 131) % 430), 250 + ((i * 89) % 300)]
    x.save()
    x.translate(mix(a, 300, k), mix(b + Math.sin(t * 2 + i) * 7, 436 - i * 1.5, k))
    x.rotate(Math.sin(i * 7) * 0.35 * (1 - k))
    box(x, -62 - k * 90, -32 - k * 90, 124 + k * 180, 64 + k * 180, 12 + k * 14, i % 3 ? '#fffef8' : '#a6d6bc')
    x.fillStyle = '#7dbb99'
    if (k < 0.5) x.fillRect(-42, -6, 70, 10)
    x.restore()
  }
  if (k <= 0.8) return
  x.globalAlpha = (k - 0.8) * 5
  ;[190, 130, 170].forEach((w, i) => box(x, 196, 362 + i * 50, w, 18, 9, '#2f7d5b'))
  x.globalAlpha = 1
}
/** A question and its answer. */
function talk(x: Pen, t: number) {
  const u = t % 3.6
  const say = (text: string, y: number, from: number, mine: boolean) => {
    const k = ease.back(clamp((u - from) / 0.35))
    if (k <= 0) return
    const size = fit(x, text, 36, 444, 600)
    const wide = x.measureText(text).width * (size / 36) + 68
    x.save()
    x.translate(mine ? 556 : 44, y)
    x.scale(k, k)
    box(x, mine ? -wide : 0, 0, wide, 104, 34, mine ? C.violet : '#fff')
    type(x, size, 600)
    x.fillStyle = mine ? '#fff' : INK
    x.textBaseline = 'middle'
    x.fillText(text, mine ? 34 - wide : 34, 53)
    x.restore()
  }
  say(tr('Does it work on a phone?'), 300, 0.15, false)
  say(tr('Yes, it does'), 440, 1, true)
}
/** A voice. */
function voice(x: Pen, t: number) {
  for (let i = 0; i < 17; i++) {
    const h = 26 + Math.abs(Math.sin(t * 4 + i * 0.9) * Math.sin(t * 1.7 + i * 0.4)) * 200
    box(x, 44 + i * 30.6, 438 - h / 2, 18, h, 9, i % 4 === 1 ? INK : C.rust)
  }
}

const kinds = (): Record<Kind, [string, string]> => ({
  news: [tr('What’s new'), C.blue],
  story: [tr('Behind the scenes'), C.peach],
  how: [tr('How it’s used'), C.mint],
  answer: [tr('Answering a question'), C.lilac],
  spread: [tr('Made to be shared'), C.gold],
})
/** A whole card, 600 by 760, as it looks `t` seconds in. */
export function paint(x: Pen, it: Item, t: number) {
  const high = 628
  x.save()
  x.textAlign = 'left'
  x.beginPath()
  x.rect(0, 0, 600, high)
  x.clip()
  x.fillStyle = it.bg
  x.fillRect(0, 0, 600, high)
  it.draw(x, t, it)
  lines(x, it.title, 44, 46, fit(x, it.title, 61, 516), it.fg || INK)
  x.restore()
  x.fillStyle = PAPER
  x.fillRect(0, high, 600, 132)
  const [name, color] = kinds()[it.kind]
  type(x, 29, 600)
  const wide = x.measureText(name).width + 42
  box(x, 40, high + 36, wide, 60, 17, color)
  x.textBaseline = 'middle'
  x.fillStyle = INK
  x.fillText(name, 61, high + 67)
  type(x, 28, 500)
  x.fillStyle = '#665f53'
  x.fillText(it.form, 60 + wide, high + 67)
}

// ---- the three products ---------------------------------------------------------

export const examples = (): Product[] => {
  const video = trn(15, '{n} second video', '{n} second video')
  const [cards, picture, text] = [trn(3, '{n} picture card', '{n} picture cards'), tr('One picture'), tr('A text post')]
  return [
    {
      name: 'Framekit',
      about: tr('A video editor'),
      color: '#2f6bf0',
      items: [
        { kind: 'news', draw: typefaces, bg: C.blue, title: tr('Pick a typeface\nfor your captions'), form: picture, post: tr('Every video can have its own caption typeface now.') },
        { kind: 'how', draw: trimmed, bg: C.mint, title: tr('How to cut only\nthe awkward gaps'), form: video, post: tr('The silence between words, gone in one go.') },
        { kind: 'story', draw: waiting, bg: C.peach, title: tr('One letter changed.\nWhy the long wait?'), form: text, post: tr('I changed one letter, and it was making the whole video again.') },
      ],
    },
    {
      name: 'Pocket Run',
      about: tr('A running game'),
      color: '#16a391',
      items: [
        { kind: 'news', draw: rain, bg: '#20354f', fg: '#fffef5', title: tr('A new map is open:\nthe rainy bridge'), form: picture, post: tr('Run across a slippery bridge. It opened today.') },
        { kind: 'spread', draw: fork, bg: C.deep, fg: '#fffef5', title: tr('Left or right?\nOnly one survives'), form: video, post: tr('Left or right? Send it to a friend and take the other side.') },
        { kind: 'story', draw: sketch, bg: C.sand, title: tr('Why the road\nsplits in two'), form: text, post: tr('There was one road at first. Nobody played it twice.') },
      ],
    },
    {
      name: 'Quick Notes',
      about: tr('A notes app'),
      color: '#f0673c',
      items: [
        { kind: 'news', draw: voice, bg: C.peach, title: tr('You can say\nyour notes now'), form: video, post: tr('Hands full? Say it, and it turns into text.') },
        { kind: 'how', draw: tabs, bg: C.mint, title: tr('All those tabs,\ntidied in one go'), form: cards, post: tr('On a day with too many tabs, put them all in one note.') },
        { kind: 'answer', draw: talk, bg: C.lilac, title: tr('Can it do this?\nHere’s the answer'), form: text, post: tr('Someone asked whether it works on a phone. Yes, it does.') },
      ],
    },
  ]
}

// ---- the phone ------------------------------------------------------------------

/** The channel on a phone, 620 by 1310, with a post that slid in up to `k`. */
export function feed(x: Pen, post: { text: string; picture: HTMLCanvasElement } | null, k: number) {
  x.fillStyle = PAPER
  x.fillRect(0, 0, 620, 1310)
  const [name, now] = [tr('My channel'), tr('just now')]
  let y = 190
  if (post) {
    y -= (1 - ease.out(k)) * 760
    bug(x, 36, y + 6, 3)
    lines(x, name, 126, y + 4, 32, INK, 600)
    const wide = x.measureText(name).width
    lines(x, now, 142 + wide, y + 7, 28, '#776f61', 400)
    type(x, 30, 500)
    x.fillStyle = INK
    const text = wrap(x, post.text, 450)
    text.forEach((l, i) => x.fillText(l, 126, y + 54 + i * 42))
    const top = y + 72 + text.length * 42
    x.save()
    box(x, 126, top, 448, 469, 30)
    x.clip()
    x.drawImage(post.picture, 0, 0, 600, 628, 126, top, 448, 469)
    x.restore()
    y = top + 528
    x.fillStyle = '#e7e2d5'
    x.fillRect(0, y - 26, 620, 2)
  }
  for (let i = 0; i < 4; i++, y += 330) {
    box(x, 36, y, 68, 68, 34, '#ebe6d8')
    box(x, 126, y + 8, 180, 24, 12, '#ebe6d8')
    box(x, 126, y + 52, 430, 22, 11, '#f1ede1')
    box(x, 126, y + 92, 330, 22, 11, '#f1ede1')
    box(x, 126, y + 138, 448, 130, 26, '#f4f0e6')
  }
  x.fillStyle = PAPER
  x.fillRect(0, 0, 620, 160)
  type(x, 44, 700)
  x.fillStyle = INK
  x.textBaseline = 'middle'
  x.fillText(name, 40, 106)
  x.fillStyle = '#e7e2d5'
  x.fillRect(0, 158, 620, 2)
  box(x, 228, 22, 164, 42, 21, '#111')
}
