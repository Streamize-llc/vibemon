// Pictures of products that don't exist, for the README: a one-thumb running
// game and a notes app. Drawn here so that nothing in the repository copies
// anybody's work.
const W = 1080
const H = 1920
const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}">${body}</svg>`
const font = 'font-family="-apple-system,BlinkMacSystemFont,Inter,Arial,Apple SD Gothic Neo,sans-serif" font-weight="800"'
const words = (text, y, size, fill = '#fffdf5') =>
  `<text x="${W / 2}" y="${y}" text-anchor="middle" font-size="${size}" ${font} letter-spacing="-3" fill="${fill}">${text}</text>`
const clamp = (x) => Math.min(1, Math.max(0, x))
const ease = (x) => (x < 0.5 ? 2 * x * x : 1 - (2 - 2 * x) ** 2 / 2)

/** The runner, seen from behind: a round body on two quick legs. */
function runner(x, y, size, step, colour) {
  const leg = Math.sin(step) * 20
  return `<g transform="translate(${x} ${y}) scale(${size})"><ellipse cx="0" cy="92" rx="62" ry="14" fill="#00000030"/><path d="M-20 40v${44 + leg}M20 40v${44 - leg}" stroke="#2b2330" stroke-width="17" stroke-linecap="round"/><rect x="-50" y="-66" width="100" height="116" rx="48" fill="${colour}"/><path d="M-50 -14h100" stroke="#fffdf5" stroke-width="15"/><path d="M-46 4l-22 ${26 - leg}M46 4l22 ${26 + leg}" stroke="${colour}" stroke-width="17" stroke-linecap="round"/></g>`
}
/** A storm of round clouds that comes up from below. */
function storm(top, t) {
  const puffs = Array.from({ length: 9 }, (_, i) => {
    const x = i * 150 - 60 + Math.sin(t * 9 + i) * 16
    const r = 130 + ((i * 53) % 60)
    return `<circle cx="${x}" cy="${top + ((i * 71) % 70)}" r="${r}"/>`
  }).join('')
  const flash = Math.sin(t * 40) > 0.86
  return `<g fill="#3b3357">${puffs}<path d="M0 ${top + 70}h${W}V${H}H0z"/></g><g fill="#2c2644" transform="translate(40 120)">${puffs}<path d="M-60 ${top + 90}h${W + 60}V${H}H-60z"/></g><path d="M640 ${top + 150}l-70 130h62l-46 120 128-166h-66l52-84z" fill="${flash ? '#fff3b0' : '#ffda61'}" opacity="${flash ? 1 : 0.55}"/>`
}
/** Two roads, one storm. `t` runs from 0 to 1 over the whole clip. Without
 * words it is the cover. */
export function roads(t, say = null) {
  // First the choice, then both runs, then the answer.
  const run = ease(clamp((t - 0.46) / 0.34))
  const over = clamp((t - 0.82) / 0.06)
  const step = t * 150
  const at = (side) => {
    const x = W / 2 + side * (26 + run * 296)
    return [x, 1230 - run * 400, 1.25 - run * 0.6]
  }
  const [lx, ly, ls] = at(-1)
  const [rx, ry, rs] = at(1)
  const fall = over * 210
  const body = `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f6845f"/><stop offset=".55" stop-color="#ffc46b"/><stop offset="1" stop-color="#ffe6a6"/></linearGradient></defs>
<path fill="url(#s)" d="M0 0h${W}v900H0z"/><circle cx="540" cy="560" r="150" fill="#fff0bf"/>
<path d="M0 620l190-150 170 130 200-190 210 170 160-120 150 110v200H0z" fill="#b6566a"/><path d="M0 720l260-120 240 110 270-130 310 130v140H0z" fill="#8a4767"/>
<path fill="#5c8a5b" d="M0 760h${W}v${H - 760}H0z"/><path fill="#6fa067" d="M0 760h${W}v90H0z"/>
<path d="M400 ${H}L470 1260Q470 1180 380 1100L150 770h90L500 1080q40 46 40 120 0-74 40-120L840 770h90L700 1100q-90 80-90 160l70 ${H - 1260}z" fill="#f3d9a4"/>
<path d="M540 ${H}v-560M516 1150L262 830M564 1150L818 830" stroke="#fffdf5" stroke-width="10" stroke-dasharray="46 40" stroke-dashoffset="${-t * 900}" fill="none"/>
<path d="M196 868l92-52 30 44-86 56z" fill="#2c2644"/><path d="M196 868l92-52" stroke="#a9744f" stroke-width="16"/>
<g fill="#8d8494"><circle cx="792" cy="${820 + Math.sin(t * 30) * 8}" r="34"/><circle cx="850" cy="790" r="24"/><circle cx="738" cy="866" r="20"/></g>
<g fill="#3f6b48"><path d="M70 1120l80-190 80 190zM880 1180l84-200 84 200zM120 1420l90-214 90 214zM800 1460l96-226 96 226z"/></g>
${storm(1640 - clamp(t / 0.46) * 210 - run * 90, t)}
${run || t > 0.46 ? runner(lx, ly + fall, ls * (1 - over * 0.5), step, '#e4572e') + runner(rx, ry - over * 24, rs, step, '#2f6fdb') : runner(W / 2, 1230, 1.35, step, '#e4572e')}`
  if (!say) return svg(body)
  const left = Math.max(1, 3 - Math.floor(t / 0.15))
  const top =
    t < 0.45
      ? words(say[0], 250, 132) + `<circle cx="540" cy="400" r="84" fill="#211e19"/>` + words(String(left), 444, 124, '#ffda61')
      : t < 0.84
        ? words(say[1], 250, 132)
        : words(say[2], 250, 124)
  return svg(`${body}<path d="M0 0h${W}v520H0z" fill="#1b1520" opacity=".34"/>${top}`)
}

/** Ledges over a drop, for the piece that went out before. */
export function jumps(text) {
  const ledge = (x, y, w) => `<path d="M${x} ${y}h${w}v900h-${w}z" fill="#3f6b48"/><path d="M${x} ${y}h${w}v44h-${w}z" fill="#9fd08a"/>`
  return svg(
    `<defs><linearGradient id="d" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3a7bd5"/><stop offset="1" stop-color="#c8ecff"/></linearGradient></defs><path fill="url(#d)" d="M0 0h${W}v${H}H0z"/><g fill="#ffffffb0"><circle cx="240" cy="760" r="70"/><circle cx="330" cy="730" r="92"/><circle cx="430" cy="770" r="66"/><circle cx="820" cy="980" r="54"/><circle cx="890" cy="956" r="72"/></g>${ledge(0, 1420, 330)}${ledge(470, 1300, 210)}${ledge(830, 1170, 250)}<path d="M300 1290q130 -330 270 -160" fill="none" stroke="#fffdf5" stroke-width="12" stroke-dasharray="26 26"/>${runner(430, 1010, 1.15, 1.4, '#e4572e')}<path d="M0 0h${W}v520H0z" fill="#12243f" opacity=".3"/>${words(text, 300, 118)}`,
  )
}

/** A kitchen wall of old notes, and one new one. */
export function notes(text) {
  const colours = ['#f7e7b4', '#f2c9b8', '#cfe3d4', '#d5dcf0', '#efe3d2']
  const all = []
  for (let row = 0; row < 8; row++)
    for (let col = 0; col < 5; col++) {
      const n = row * 5 + col
      const x = col * 228 - 30 + ((n * 37) % 46)
      const y = row * 236 + 10 + ((n * 53) % 50)
      const lines = Array.from({ length: 3 + (n % 3) }, (_, i) => `<path d="M26 ${48 + i * 32}h${70 + ((n * 31 + i * 47) % 78)}"/>`).join('')
      all.push(
        `<g transform="translate(${x} ${y}) rotate(${((n * 29) % 17) - 8} 100 100)"><path d="M4 8h200v204H4z" fill="#00000018"/><path d="M0 0h200v200H0z" fill="${colours[n % 5]}"/><g stroke="#8f8677" stroke-width="7" stroke-linecap="round">${lines}</g></g>`,
      )
    }
  return svg(
    `<path fill="#e9ded0" d="M0 0h${W}v${H}H0z"/><path d="M0 240h${W}M0 480h${W}M0 720h${W}M0 960h${W}M0 1200h${W}M0 1440h${W}M0 1680h${W}M270 0v${H}M540 0v${H}M810 0v${H}" stroke="#dccdbb" stroke-width="8"/>${all.join('')}<g transform="translate(300 1130) rotate(-4 240 200)"><path d="M10 18h480v420H10z" fill="#00000030"/><path d="M0 0h480v420H0z" fill="#ffda61"/><path d="M170 -34h140v70H170z" fill="#fffdf5" opacity=".7"/><text x="240" y="236" text-anchor="middle" font-size="78" ${font} letter-spacing="-2" fill="#211e19">${text}</text></g>`,
  )
}
