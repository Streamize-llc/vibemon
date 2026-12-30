/** Mirrors buddy::rules::post_units and the Tellscene gateway. */
export function postUnits(text: string, channel: number) {
  let count = 0
  if (channel === 0) {
    for (const c of text.normalize('NFC')) {
      const n = c.codePointAt(0)!
      count +=
        n <= 4351 || (n >= 8192 && n <= 8205) || (n >= 8208 && n <= 8223) || (n >= 8242 && n <= 8247) ? 1 : 2
    }
  } else {
    for (const c of text) {
      if (!/[\p{Extended_Pictographic}\p{Regional_Indicator}\p{Emoji_Modifier}]/u.test(c)) {
        count++
        continue
      }
      const n = c.codePointAt(0)!
      count += n < 128 ? 1 : n <= 2047 ? 2 : n <= 65535 ? 3 : 4
    }
  }
  return count
}
