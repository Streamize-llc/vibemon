// Where the boxes of a board go. They fill the board from edge to edge
// without a gap, in the order the person gave them. Only numbers here: the
// same boxes on the same width always land in the same places.

export const COLUMNS = 12
/** One unit of height, and the seam between two boxes. */
export const UNIT = 80
export const SEAM = 8
export type Size = 1 | 2 | 3
export type Box = {
  size: Size
  /** The width it looks best at, and the least it can be read at. */
  want: number
  need: number
  /** The box that makes a new one. It takes what is left at the end. */
  last?: boolean
}
/** Column and row from 0, then how many of each it takes. */
export type Place = { x: number; y: number; w: number; h: number }

type Line = { cost: number; w: number[] }
type Plan = { cost: number; from: number; high: number; put: (y: number) => Place[] }
/** What a taller board costs against boxes of an odd width. */
const HIGH = 0.05
/** A box of the usual size next to a large one, as tall as that. */
const TALL = 0.45

export function pack(boxes: Box[], width: number): Place[] {
  const n = boxes.length
  if (!n) return []
  const pitch = (width + SEAM) / COLUMNS
  const least = boxes.map((b) => Math.min(COLUMNS, Math.max(1, Math.ceil((b.need + SEAM) / pitch - 0.001))))
  const cost = (i: number, w: number) => {
    const { want, last, size } = boxes[i]
    const off = (w * pitch - SEAM - want) / want
    return off * off * (off < 0 ? 2.2 : last ? 0.12 : size > 2 ? 1.9 : 1)
  }
  /** Boxes `a` up to `b` side by side over so many columns, as near as they
   * get to the widths they want. */
  const lines = new Map<number, Line | null>()
  const line = (a: number, b: number, columns: number): Line | null => {
    const key = (a * 64 + (b - a)) * 16 + columns
    const known = lines.get(key)
    if (known !== undefined) return known
    const w = least.slice(a, b)
    let left = columns - w.reduce((sum, x) => sum + x, 0)
    let made: Line | null = null
    if (left >= 0) {
      for (; left; left--) {
        let [best, gain] = [0, Infinity]
        for (let i = 0; i < w.length; i++) {
          const more = cost(a + i, w[i] + 1) - cost(a + i, w[i])
          if (more < gain) [best, gain] = [i, more]
        }
        w[best]++
      }
      made = { cost: w.reduce((sum, x, i) => sum + cost(a + i, x), 0), w }
    }
    lines.set(key, made)
    return made
  }
  const row = (w: number[], x: number, y: number, h: number): Place[] =>
    w.map((wide) => {
      const place = { x, y, w: wide, h }
      x += wide
      return place
    })
  const plans: Plan[] = Array(n + 1)
  plans[n] = { cost: 0, from: n, high: 0, put: () => [] }
  for (let i = n - 1; i >= 0; i--) {
    let best: Plan = { cost: Infinity, from: n, high: 0, put: () => [] }
    const offer = (price: number, to: number, high: number, put: Plan['put']) => {
      const total = price + high * HIGH + plans[to].cost
      if (total < best.cost - 1e-9) best = { cost: total, from: to, high, put }
    }
    const big = (k: number) => k < n && boxes[k].size > 2
    // The end of a run of boxes without a large one, from here.
    const run = (from: number) => {
      let to = from
      while (to < n && !big(to)) to++
      return to
    }
    // Side by side, all of the usual height.
    for (let to = i + 1; to <= run(i); to++) {
      const all = line(i, to, COLUMNS)
      if (!all) break
      // The one that makes a new one is a thin strip when it is alone.
      if (boxes[i].last) offer(0.1, to, 1, (y) => row(all.w, 0, y, 1))
      else offer(all.cost, to, 2, (y) => row(all.w, 0, y, 2))
    }
    // A large one with two lines of others beside it, on either side.
    const block = (at: number, a: [number, number], b: [number, number], to: number) => {
      for (let w = least[at]; w < COLUMNS; w++) {
        const [up, down] = [line(a[0], a[1], COLUMNS - w), line(b[0], b[1], COLUMNS - w)]
        if (!up || !down) break
        const left = at === i
        offer(cost(at, w) + up.cost + down.cost, to, 4, (y) => {
          const [one, two] = [row(up.w, left ? w : 0, y, 2), row(down.w, left ? w : 0, y + 2, 2)]
          const large = { x: left ? 0 : COLUMNS - w, y, w, h: 4 }
          return left ? [large, ...one, ...two] : [...one, large, ...two]
        })
      }
    }
    if (big(i)) {
      offer(cost(i, COLUMNS) + 0.3, i + 1, 4, (y) => row([COLUMNS], 0, y, 4))
      const end = Math.min(run(i + 1), i + 9)
      for (let mid = i + 2; mid <= end; mid++)
        for (let to = mid + 1; to <= end; to++) block(i, [i + 1, mid], [mid, to], to)
      // With one box beside it, or another large one.
      if (i + 1 < n)
        for (let w = least[i]; w <= COLUMNS - least[i + 1]; w++)
          offer(cost(i, w) + cost(i + 1, COLUMNS - w) + (big(i + 1) ? 0 : TALL), i + 2, 4, (y) => row([w, COLUMNS - w], 0, y, 4))
    } else {
      const at = run(i)
      if (big(at) && at - i < 5) {
        const end = Math.min(run(at + 1), at + 5)
        for (let to = at + 2; to <= end; to++) block(at, [i, at], [at + 1, to], to)
        if (at === i + 1)
          for (let w = least[i]; w <= COLUMNS - least[at]; w++)
            offer(cost(i, w) + cost(at, COLUMNS - w) + TALL, at + 1, 4, (y) => row([w, COLUMNS - w], 0, y, 4))
      }
    }
    plans[i] = best
  }
  const places: Place[] = []
  for (let i = 0, y = 0; i < n; ) {
    const plan = plans[i]
    const here = plan.put(y)
    if (plan.high === 2) shift(here, places, (k, w) => (w < least[i + k] ? Infinity : cost(i + k, w)))
    places.push(...here)
    y += plan.high
    i = plan.from
  }
  return places
}
/** Two lines whose seams run through look like a table. The second one gives
 * a column to the box that minds it least. */
function shift(here: Place[], above: Place[], cost: (k: number, w: number) => number) {
  if (here.length < 2 || !above.length) return
  const seams = (list: Place[]) => list.map((p) => p.x).filter(Boolean).join()
  const y = Math.max(...above.map((p) => p.y))
  const last = above.filter((p) => p.y + p.h === here[0].y)
  if (y !== last[0]?.y || seams(last) !== seams(here)) return
  let best: [number, number] | null = null
  let least = 0.35
  for (let a = 0; a < here.length; a++)
    for (let b = 0; b < here.length; b++) {
      if (a === b) continue
      const [p, q] = [here[a], here[b]]
      const more = cost(a, p.w - 1) + cost(b, q.w + 1) - cost(a, p.w) - cost(b, q.w)
      if (more < least) [best, least] = [[a, b], more]
    }
  if (!best) return
  here[best[0]].w--
  here[best[1]].w++
  let x = 0
  for (const p of here) {
    p.x = x
    x += p.w
  }
}
/** The size on screen of what a place holds. */
export const sizeOf = (p: Place, width: number) => {
  const pitch = (width + SEAM) / COLUMNS
  return { left: p.x * pitch, top: p.y * (UNIT + SEAM), width: p.w * pitch - SEAM, height: p.h * (UNIT + SEAM) - SEAM }
}
/** Whether two boxes share a seam. */
export const touch = (a: Place, b: Place) => {
  const across = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)
  const down = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
  return (across === 0 && down > 0) || (down === 0 && across > 0)
}
