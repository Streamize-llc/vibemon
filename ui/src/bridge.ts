// The only way a screen reaches the native side. In a browser test the same
// calls go to an adapter the test installs.
import { isTauri, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { setLang, tr } from './i18n'
import { faultFor, type Source } from './diagnostics'
import type { Action, Report } from './types'
declare global {
  interface Window {
    crewTest?: (op: object) => Promise<unknown>
  }
}

export const native = isTauri()
const seen = new WeakSet<Error>()
export function reportError(source: Source, error: unknown, line?: number, column?: number) {
  if (!native) return
  try {
    if (error instanceof Error) {
      if (seen.has(error)) return
      seen.add(error)
    }
    const fault = faultFor(source, error, line, column)
    void invoke('report_error', { fault }).catch(() => {})
  } catch {
    // Reporting must never turn into another error, even for a throwing getter.
  }
}
if (native) {
  window.addEventListener('error', (event) =>
    reportError('script', event.error, event.lineno, event.colno),
  )
  window.addEventListener('unhandledrejection', (event) => reportError('promise', event.reason))
}
async function call<T>(name: string, body: Record<string, unknown>, test: object): Promise<T> {
  if (native) {
    try {
      return await invoke<T>(name, body)
    } catch (error) {
      // A string is an intentional user-facing Result::Err from Rust.
      if (error instanceof Error) reportError(name === 'load' ? 'startup' : 'bridge', error)
      throw error
    }
  }
  if (import.meta.env.DEV && window.crewTest) return (await window.crewTest(test)) as T
  throw Error(tr('Open this in the Vibemon app.'))
}
export const label = () => {
  if (native) return getCurrentWindow().label
  return new URLSearchParams(location.search).get('window') || 'main'
}
// Every report carries the language to draw in, so it is applied before any
// screen reads one.
const report = (r: Report) => (setLang(r.lang), r)
export const load = () => call<Report>('load', {}, { op: 'load' }).then(report)
export const act = (action: Action) =>
  call<Report>('act', { action }, { op: 'act', action }).then(report)
export const shell = (operation: string, value?: string) =>
  call<unknown>('shell_action', { operation, value }, { op: 'shell', operation, value })
export const drag = () => {
  if (native) void getCurrentWindow().startDragging()
}
export const on = async (name: 'buddy-refresh' | 'buddy-route', run: (value: string) => void) => {
  if (native) return listen<string>(name, (e) => run(e.payload))
  if (import.meta.env.DEV && window.crewTest) {
    const update = (e: Event) => run((e as CustomEvent<string>).detail || '')
    window.addEventListener(name, update)
    return () => window.removeEventListener(name, update)
  }
  return () => {}
}
export const verifySmoke = async (value: object) => {
  if (native) await invoke('smoke_verified', { value })
}
