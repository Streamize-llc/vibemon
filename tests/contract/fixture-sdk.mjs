// Synthetic only. Imported from a disposable SDK location by the reader test.
import { readFileSync, writeFileSync, appendFileSync } from 'node:fs'
import { resolve, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
const root = dirname(dirname(fileURLToPath(import.meta.url)))
const first = '11111111-1111-4111-8111-111111111111'
const denied = '22222222-2222-4222-8222-222222222222'
const archive = '33333333-3333-4333-8333-333333333333'
const check = (cond) => {
  if (!cond) throw Error('Unexpected fixture read')
}
export async function listSessions({ dir, includeWorktrees, includeProgrammatic }) {
  check(!includeWorktrees && !includeProgrammatic && dir === resolve(root, 'A 한글'))
  return [
    [first, dir, false],
    [denied, resolve(root, 'A 한글 sibling'), false],
    [archive, dir, true],
  ].map(([sessionId, cwd, archived]) => ({ sessionId, cwd, archived, lastModified: Date.now() }))
}
export async function getSessionMessages(id, { dir, offset }) {
  check(dir === resolve(root, 'A 한글') && [first, archive].includes(id))
  appendFileSync(resolve(root, 'calls'), 'claude.messages\n')
  if (readFileSync(resolve(root, 'scenario'), 'utf8') === 'switch')
    writeFileSync(resolve(root, 'scenario'), 'other')
  if (offset > 0) return []
  const row = { session_id: id, uuid: '88888888-8888-4888-8888-888888888888' }
  return [
    { ...row, type: 'system' },
    {
      ...row,
      type: 'assistant',
      message: {
        role: 'assistant',
        content: [
          { type: 'thinking', text: 'RAW_NEVER_RETAIN' },
          { type: 'text', text: 'Improve file preview RAW_NEVER_RETAIN' },
        ],
      },
    },
    {
      ...row,
      type: 'user',
      parent_tool_use_id: 'child',
      message: { role: 'user', content: 'UNRELATED' },
    },
  ]
}
