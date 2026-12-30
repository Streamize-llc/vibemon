export type Source = 'startup' | 'script' | 'promise' | 'bridge' | 'action' | 'export'
const kinds = new Set([
  'TypeError',
  'RangeError',
  'ReferenceError',
  'SyntaxError',
  'URIError',
  'EvalError',
  'DOMException',
])

function coordinate(n?: number) {
  return n && Number.isSafeInteger(n) && n > 0 && n <= 0xffffffff ? n : undefined
}

// Never forward the error object, rejection reason, file name or stack text.
export function faultFor(source: Source, error: unknown, line?: number, column?: number) {
  const exception = error instanceof Error ? error : undefined
  const name = exception?.name
  const location = exception?.stack?.match(/(?:^|\n)[^\n]*?\.js:(\d+):(\d+)\)?(?:\n|$)/)
  return {
    source,
    kind: name && kinds.has(name) ? name : 'Error',
    line: coordinate(line) ?? coordinate(Number(location?.[1])),
    column: coordinate(column) ?? coordinate(Number(location?.[2])),
  }
}
