// The words the screens show. English is written in the code; other
// languages are catalogs keyed by that English, in `locales/<code>.json`.
// `scripts/i18n.mjs` checks every `tr`/`trn` key against the catalogs, so keys
// must be plain string literals. Never call these at module load: the
// language arrives with the first report.
import ko from './locales/ko.json'

export type Lang = 'en' | 'ko'
type Args = Record<string, string | number>
const catalogs: Record<Lang, Record<string, string> | null> = { en: null, ko }
// Until the first report arrives (or if it never does) the browser's guess is used.
let current: Lang = /^ko\b/i.test(globalThis.navigator?.language ?? '') ? 'ko' : 'en'
if (globalThis.document) document.documentElement.lang = current

export const setLang = (lang: Lang) => {
  current = catalogs[lang] !== undefined ? lang : 'en'
  document.documentElement.lang = current
}
export const lang = () => current
/** Runs `run` with another language's words, for a page written in it. */
export function inLang<T>(lang: Lang, run: () => T): T {
  const before = current
  current = lang
  try {
    return run()
  } finally {
    current = before
  }
}
const fill = (text: string, args?: Args) =>
  args ? text.replace(/\{(\w+)\}/g, (m, k: string) => (k in args ? String(args[k]) : m)) : text

/** The current language's text for `en`, with `{name}` placeholders filled. */
export const tr = (en: string, args?: Args) => fill(catalogs[current]?.[en] ?? en, args)
/** `one` for a count of 1 in English, otherwise `other`. Catalogs translate
 * `other` only. `{n}` is the count, formatted for the language. */
export const trn = (n: number, one: string, other: string, args?: Args) =>
  fill(current === 'en' && n === 1 ? one : (catalogs[current]?.[other] ?? other), {
    n: n.toLocaleString(current),
    ...args,
  })
