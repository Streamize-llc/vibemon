// Redraws a screen in place. A frame that is taken out of the page loads
// again, so screens with frames change only what is different.
const same = (a: Node, b: Node) =>
  a.nodeType === b.nodeType &&
  a.nodeName === b.nodeName &&
  (a as HTMLElement).dataset?.key === (b as HTMLElement).dataset?.key
export function morph(from: Element, to: Element) {
  for (const { name } of [...from.attributes]) if (!to.hasAttribute(name)) from.removeAttribute(name)
  for (const { name, value } of [...to.attributes])
    if (from.getAttribute(name) !== value) from.setAttribute(name, value)
  // What draws its own content is left alone.
  if (from.classList.contains('tileFrame') || from.hasAttribute('data-own')) return
  if (from instanceof HTMLTextAreaElement || from instanceof HTMLInputElement) {
    const next = (to as HTMLInputElement).value
    if (from !== document.activeElement && from.value !== next) from.value = next
    return
  }
  const kept = new Map<string, Element>()
  for (const el of from.children) {
    const key = (el as HTMLElement).dataset?.key
    if (key) kept.set(key, el)
  }
  let at = from.firstChild
  for (const next of [...to.childNodes]) {
    const key = (next as HTMLElement).dataset?.key
    const known = key ? kept.get(key) : undefined
    if (known && known !== at) {
      // Take out what stands before a kept node instead of moving it.
      let gap = at
      const between: ChildNode[] = []
      while (gap && gap !== known) {
        between.push(gap)
        gap = gap.nextSibling
      }
      const wanted = new Set([...to.children].map((c) => (c as HTMLElement).dataset?.key).filter(Boolean))
      if (gap && between.every((n) => !wanted.has((n as HTMLElement).dataset?.key))) {
        for (const n of between) n.remove()
        at = known
      }
    }
    if (at && same(at, next)) {
      if (at.nodeType === 1) morph(at as Element, next as Element)
      else if (at.nodeValue !== next.nodeValue) at.nodeValue = next.nodeValue
      at = at.nextSibling
    } else if (known && known.parentNode === from) {
      from.insertBefore(known, at)
      morph(known, next as Element)
    } else from.insertBefore(next, at)
  }
  while (at) {
    const rest = at.nextSibling
    at.remove()
    at = rest
  }
}
