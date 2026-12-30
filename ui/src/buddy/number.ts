// Signing in with six digits typed on the phone: the way in for an account made
// with Apple, whose sign-in page this app cannot open.
import { I } from '../art'
import { shell } from '../bridge'
import { tr } from '../i18n'
import { B, S } from '../kit'
import { apple, google } from './world'
import './number.css'

let busy = false
let clock: number | undefined

const left = () => Math.max(0, (S.social.number?.until ?? 0) - Math.floor(Date.now() / 1000))
const words = (n: number) =>
  n >= 60
    ? tr('{m} min {s} s left', { m: Math.floor(n / 60), s: n % 60 })
    : tr('{s} s left', { s: n })

export const numberShown = () => !!S.social.number && !S.social.account.signedIn

/** The button on the first page. */
export const numberButton = () =>
  B(
    apple + (busy ? tr('Getting a number…') : tr('Continue with Apple')),
    S.social.account.available ? 'number' : 'noAuth',
    'btn full appleLogin',
    '',
    busy,
  )

export function numberPanel() {
  const number = S.social.number
  if (!number || !numberShown()) return ''
  const time = left()
  const digits = [...number.code].map((d) => `<b>${Number(d)}</b>`)
  const other = B(google + tr('Sign in with Google'), 'login:google', 'btn full google')
  const again = (style: string) =>
    B(busy ? tr('Getting a number…') : tr('Get a new number'), 'number', style, '', busy)
  return `<div class="numberBox"><span class="numberMark">${apple}</span>
 <h1>${time ? tr('Type this number on your phone') : tr('This number no longer works')}</h1>
 <p>${
   time
     ? tr('Open VibeMon on your phone and press “Enter the number”.')
     : tr('Its time ran out, or the phone said no.')
 }</p>
 ${
   time
     ? `<div class="digits" role="img" aria-label="${tr('Number to type on the phone')}: ${[...number.code].map(Number).join(' ')}">${digits.slice(0, 3).join('')}<i></i>${digits.slice(3).join('')}</div>
 <div class="numberTime">${I('clock')}<span id="number-left">${words(time)}</span></div>
 <div class="stack">${other}${again('btn full plain')}</div>`
     : `<div class="stack">${again('btn full gold')}${other}</div>`
 }</div>`
}

/** Counts down in place, and draws once more when the time is over. */
export function watchNumber(paint: () => void) {
  if (clock || !numberShown() || !left()) return
  clock = window.setInterval(() => {
    const time = numberShown() ? left() : 0
    const at = document.getElementById('number-left')
    if (time && at) at.textContent = words(time)
    if (time) return
    window.clearInterval(clock)
    clock = undefined
    if (numberShown()) paint()
  }, 500)
}

export async function askNumber(paint: () => void, fail: (e: unknown) => void) {
  if (busy) return
  busy = true
  paint()
  try {
    await shell('number')
  } catch (e) {
    fail(e)
  } finally {
    busy = false
    paint()
  }
}
