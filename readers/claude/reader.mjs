// One bounded request per process using a separately verified SDK.
// No generation, client API, credentials, tools, writes, or model invocation.
import { readFileSync, realpathSync, lstatSync } from 'node:fs'
import { join, isAbsolute, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createHash } from 'node:crypto'
const uuid = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i
const guard = (ok) => {
  if (!ok) throw new Error('Check the selected session')
}
const visible = (row) => {
  if (
    !uuid.test(row.uuid) ||
    row.parent_tool_use_id ||
    row.parent_agent_id ||
    !['user', 'assistant'].includes(row.type)
  )
    return []
  const msg = row.message
  if (msg?.role !== row.type) return []
  const text =
    typeof msg.content === 'string'
      ? msg.content
      : Array.isArray(msg.content)
        ? msg.content
            .filter((c) => c?.type === 'text' && typeof c.text === 'string')
            .map((c) => c.text)
            .join(' ')
        : ''
  return text.trim() ? [{ uuid: row.uuid, text: text.slice(0, 2048) }] : []
}
const matches = (dir, cwd) => {
  try {
    return (
      !!cwd &&
      isAbsolute(cwd) &&
      realpathSync.native(cwd) === dir &&
      !lstatSync(cwd).isSymbolicLink()
    )
  } catch {
    return false
  }
}
async function read() {
  const sdk = process.argv[2]
  guard(sdk && isAbsolute(sdk))
  const manifest = JSON.parse(readFileSync(join(sdk, 'package.json'), 'utf8'))
  guard(manifest.name === '@anthropic-ai/claude-agent-sdk' && manifest.version === '0.3.351')
  const input = JSON.parse(readFileSync(0, 'utf8'))
  const { listSessions, getSessionMessages } = await import(
    pathToFileURL(join(sdk, 'sdk.mjs')).href
  )
  // This explicit list request is the sole cross-project operation. Do not
  // return the first prompt, title, transcript path, branch or SDK object.
  if (input.recent === true) {
    guard(Object.keys(input).length === 1)
    const rows = await listSessions({ limit: 100, includeProgrammatic: false })
    return rows
      .slice(0, 100)
      .flatMap(({ archived, sessionId: id, cwd, lastModified: last }) =>
        !archived &&
        uuid.test(id) &&
        Number.isSafeInteger(last) &&
        typeof cwd === 'string' &&
        cwd.length <= 4096 &&
        isAbsolute(cwd) &&
        !/^[/\\]{2}/.test(cwd)
          ? [{ id, cwd, last }]
          : [],
      )
  }
  guard(typeof input.dir === 'string' && isAbsolute(input.dir) && !/^[/\\]{2}/.test(input.dir))
  const dir = realpathSync.native(input.dir)
  guard(dir === resolve(input.dir) && matches(dir, input.dir))
  const items = await listSessions({
    dir,
    includeWorktrees: false,
    limit: 100,
    includeProgrammatic: false,
  })
  const selected = items.filter(
    (i) => uuid.test(i.sessionId) && matches(dir, i.cwd) && Boolean(i.archived) === input.archived,
  )
  if (input.session === null)
    return selected.map(({ sessionId: id, lastModified: last, archived }) => ({
      id,
      session: createHash('sha256').update(id).digest('hex'),
      last,
      archived: !!archived,
    }))
  const id = input.session
  guard(
    selected.some((i) => i.sessionId === id) &&
      Number.isSafeInteger(input.offset) &&
      input.offset >= 0,
  )
  if (input.once !== undefined) {
    const valid = (rows) => {
      const newest = rows
        .filter((i) => uuid.test(i.sessionId) && matches(dir, i.cwd) && !i.archived)
        .sort((a, b) => b.lastModified - a.lastModified || (a.sessionId < b.sessionId ? -1 : 1))[0]
      return (
        newest?.sessionId === id &&
        newest.lastModified === input.once &&
        Number.isSafeInteger(newest.fileSize) &&
        newest.fileSize <= 32 * 1024 * 1024
      )
    }
    guard(
      input.archived === false &&
        input.offset === 0 &&
        Number.isSafeInteger(input.once) &&
        valid(items) &&
        matches(dir, input.dir),
    )
    const tail = (await getSessionMessages(id, { dir, includeSystemMessages: true })).slice(-96)
    guard(
      tail.every((i) => i.session_id === id) &&
        matches(dir, input.dir) &&
        valid(
          await listSessions({
            dir,
            includeWorktrees: false,
            limit: 100,
            includeProgrammatic: false,
          }),
        ),
    )
    return {
      sessionId: id,
      offset: tail.length,
      boundary: tail.some((i) => i.type === 'system'),
      items: tail.flatMap(visible),
    }
  }
  let offset = input.offset,
    boundary = false
  const messages = []
  for (let page = 0; page < 5; page++) {
    guard(matches(dir, input.dir))
    const rows = await getSessionMessages(id, {
      dir,
      offset,
      limit: 32,
      includeSystemMessages: true,
    })
    if (!rows.length && offset > 0 && page === 0) {
      offset = 0
      boundary = true
      continue
    }
    guard(rows.every((r) => r.session_id === id))
    for (const r of rows) {
      if (r.type === 'system') boundary = true
      messages.push(...visible(r))
    }
    offset += rows.length
    if (rows.length < 32) break
  }
  return { sessionId: id, offset, boundary, items: messages }
}
read()
  .then((data) => process.stdout.write(JSON.stringify(data)))
  .catch(() => {
    process.exitCode = 1
  })
