// A board of boxes: whatever a person puts on it, in whatever order and at
// whatever width, it is filled without a gap and every colour can be read.
import { test } from 'node:test'
import { strict as assert } from 'node:assert'
import { COLUMNS, SEAM, pack, sizeOf, touch } from '../../ui/src/board/boxes.ts'
import { TONES, apart, assign, family, homeOf } from '../../ui/src/board/tones.ts'

const PALETTES = ['butter', 'poppy', 'cobalt', 'grove', 'taffy', 'iris', 'stone', 'volt', 'lagoon']
const make = { size: 1, want: 170, need: 150, last: true }
const kinds = [
  { size: 1, want: 285, need: 264 },
  { size: 1, want: 330, need: 280 },
  { size: 1, want: 400, need: 264 },
  { size: 2, want: 640, need: 440 },
  { size: 3, want: 470, need: 420 },
]
// The same numbers every run.
let seed = 20261228
const roll = (n) => ((seed = (seed * 16807) % 2147483647) % n)
const some = (n) => Array.from({ length: n }, () => kinds[roll(kinds.length)])

test('a board of boxes has no gap and no overlap, at every width', () => {
  for (let n = 0; n <= 40; n++)
    for (const width of [500, 560, 700, 846, 970, 1100, 1400, 1900]) {
      const boxes = [...some(n), make]
      const places = pack(boxes, width)
      assert.equal(places.length, boxes.length)
      const taken = new Set()
      for (const { x, y, w, h } of places) {
        assert(x >= 0 && w > 0 && x + w <= COLUMNS, `inside ${width}`)
        for (let i = x; i < x + w; i++)
          for (let j = y; j < y + h; j++) {
            assert(!taken.has(i + '.' + j), `${n} boxes at ${width}: two in one place`)
            taken.add(i + '.' + j)
          }
      }
      const high = Math.max(...places.map((p) => p.y + p.h))
      assert.equal(taken.size, high * COLUMNS, `${n} boxes at ${width}: a gap`)
    }
})
test('every box is as wide as it has to be to be read', () => {
  for (let n = 1; n <= 30; n++)
    for (const width of [560, 846, 1100, 1500]) {
      const boxes = [...some(n), make]
      pack(boxes, width).forEach((p, i) => {
        const least = Math.min(boxes[i].need, width)
        assert(sizeOf(p, width).width >= least - 1, `${n} boxes at ${width}: ${sizeOf(p, width).width} < ${least}`)
      })
    }
})
test('boxes keep the order they were given', () => {
  for (let n = 2; n <= 24; n++) {
    const places = pack([...some(n), make], 1100)
    for (let i = 1; i < places.length; i++) {
      const [a, b] = [places[i - 1], places[i]]
      // The next one starts further along, or further down.
      assert(b.y > a.y || b.x > a.x, `${n}: ${i}`)
    }
    assert.equal(places[0].y, 0)
  }
})
test('a large box is twice as tall, and the last one closes the board', () => {
  const places = pack([kinds[4], kinds[0], kinds[1], kinds[2], make], 1100)
  assert.equal(sizeOf(places[0], 1100).height, 344)
  assert.equal(sizeOf(places[1], 1100).height, 168)
  const end = places.at(-1)
  assert.equal(end.x + end.w, COLUMNS)
  assert.equal(end.y + end.h, Math.max(...places.map((p) => p.y + p.h)))
  assert(sizeOf({ x: 0, y: 0, w: COLUMNS, h: 2 }, 1100).width === 1100 && SEAM === 8)
})
test('a board of forty is laid out at once', () => {
  const boxes = [...some(40), make]
  const from = performance.now()
  for (let i = 0; i < 20; i++) pack(boxes, 1100)
  assert((performance.now() - from) / 20 < 25)
})
test('every colour of a box can be read in all nine palettes', () => {
  for (const name of PALETTES)
    for (const tone of TONES) {
      const t = family(name)[tone]
      const at = `${name} ${tone}`
      assert(apart(t.k, t.g) >= 7 || (name === 'cobalt' && tone === 'loud' && apart(t.k, t.g) >= 6), `${at}: ink ${apart(t.k, t.g)}`)
      assert(apart(t.s, t.g) >= 4.5, `${at}: quiet ink`)
      assert(apart(t.k, t.c) >= 4.5, `${at}: ink on a panel ${apart(t.k, t.c)}`)
      assert(apart(t.s, t.c) >= 4.5, `${at}: quiet ink on a panel`)
      assert(apart(t.h, t.g) >= 4.5, `${at}: what waits ${apart(t.h, t.g)}`)
      assert(apart(t.o, t.a) >= 3, `${at}: ink on the accent ${apart(t.o, t.a)}`)
    }
})
test('no two boxes that touch have the same ground while there is another', () => {
  for (let n = 1; n <= 26; n++) {
    const places = pack([...some(n), make], 1100).slice(0, n)
    const homes = places.map((_, i) => homeOf('mine-' + i))
    const near = places.map((p, i) => places.slice(0, i).flatMap((q, j) => (touch(q, p) ? [j] : [])))
    const tones = assign(homes, near)
    near.forEach((all, i) => all.forEach((j) => assert.notEqual(tones[i], tones[j], `${n}: ${i} and ${j}`)))
  }
})
