// Generate portable, synthetic v1 schemas. CI checks the committed output.
import { createHash } from 'node:crypto'
import { writeFileSync, readFileSync, mkdirSync } from 'node:fs'
import { strict as assert } from 'node:assert'
const string = { type: 'string' }
const pos = { type: 'integer', minimum: 1, maximum: Number.MAX_SAFE_INTEGER }
const amount = { ...pos, minimum: 0 }
const bool = { type: 'boolean' }
const id = { type: 'string', pattern: '^[0-9a-f]{64}$' }
const names = (...values) => ({ type: 'string', enum: values })
const nullable = (value) => ({ anyOf: [value, { type: 'null' }] })
const shape = (props) => ({
  type: 'object',
  additionalProperties: false,
  properties: props,
  required: Object.keys(props),
})
const list = (items, maxItems) => ({ type: 'array', items, maxItems })
const channel = names('threads', 'x')
const kinds = names(
  'start',
  'prompt',
  'activity',
  'permission',
  'notice',
  'granted',
  'resolved',
  'denied',
  'toolOk',
  'toolFailed',
  'usage',
  'stop',
  'failed',
  'interrupted',
  'end',
  'compacted',
  'childEnd',
  'imported',
)
const tokens = { ...amount, maximum: 1_000_000_000_000 }
const usage = shape({
  basis: names('request', 'cumulative', 'otel'),
  measurement: id,
  input: tokens,
  output: tokens,
  cache: tokens,
  retry: bool,
})
const packet = shape({
  epoch: id,
  signal: shape({
    id,
    project: id,
    source: names('codex', 'claude'),
    session: id,
    turn: id,
    request: nullable(id),
    kind: kinds,
    at: pos,
    usage: nullable(usage),
  }),
})
// Older v1 relays have no anonymous tool correlation.
packet.properties.signal.properties.correlation = id
const attachment = shape({ sha256: id, alt: { ...string, minLength: 1, maxLength: 800 } })
const approval = shape({
  requestId: id,
  channel,
  connectionId: id,
  connectionVersion: pos,
  draftId: id,
  draftVersion: pos,
  body: { ...string, minLength: 1, maxLength: 560 },
  contentHash: id,
  attachment: nullable(attachment),
})
const op = (name, fields = {}) => shape({ op: { const: name }, ...fields })
const request = {
  oneOf: [
    ...['register', 'logout', 'accounts', 'link'].map((v) => op(v)),
    op('linkStatus', { attemptId: id }),
    op('cancel', { attemptId: id }),
    op('confirm', { attemptId: id, binding: id }),
    op('unlink', { id }),
    op('publish', {
      approval,
      image: nullable({ type: 'string', pattern: '^[A-Za-z0-9+/]+={0,2}$', maxLength: 530000 }),
    }),
    op('receipt', { id, metrics: bool }),
  ],
}
const handle = { ...string, pattern: '^@?[A-Za-z0-9_.-]{1,64}$' }
const connection = shape({ id, channel, version: pos, display: handle, writable: bool, media: bool })
const metrics = {
  type: 'object',
  additionalProperties: false,
  properties: Object.fromEntries(
    ['views', 'likes', 'replies', 'shares', 'reposts', 'quotes'].map((k) => [k, amount]),
  ),
}
const receipt = shape({
  requestId: id,
  jobId: id,
  status: names('pending', 'confirmed', 'linkPending', 'failed', 'unknown', 'cancelled'),
  remoteId: nullable({ ...string, pattern: '^[0-9]{1,32}$' }),
  url: nullable({
    ...string,
    pattern:
      '^https://(x[.]com/[A-Za-z0-9_]{1,15}/status/[0-9]{1,19}|(www[.])?threads[.](net|com)/@[A-Za-z0-9_.]+/post/[a-zA-Z0-9_-]+)$',
  }),
  publishedAt: nullable(pos),
  metrics,
  snapshots: list(shape({ day: { enum: [1, 7] }, checkedAt: pos, values: metrics }), 2),
})
const response = {
  oneOf: [
    receipt,
    shape({ connection }),
    shape({ connections: list(connection, 20) }),
    shape({ registered: { const: true } }),
    shape({ detached: { const: true } }),
    shape({ cancelled: { const: true } }),
    shape({
      attemptId: id,
      consentUrl: { ...string, pattern: '^https://[a-zA-Z0-9.-]+/vibemon/connect#[a-f0-9]{64}$' },
      expiresAt: pos,
    }),
    shape({
      state: names('waiting', 'review'),
      expiresAt: pos,
      binding: nullable(id),
      display: nullable(handle),
      channel: nullable(channel),
      media: bool,
    }),
  ],
}
const checks = { ...amount, maximum: 9999999 }
const ms = { ...pos, maximum: 86400000 }
const report = shape({
  schema: { const: 1 },
  commit: { ...string, pattern: '^([a-f0-9]{40}|[a-f0-9]{64})$' },
  result: {
    oneOf: [
      shape({ kind: { const: 'checks' }, passed: checks, failed: checks }),
      shape({ kind: { const: 'timing' }, before: ms, after: ms }),
    ],
  },
})
const sha = (x) => createHash('sha256').update(x).digest('hex')
const tuple = (parts) =>
  sha(
    Buffer.concat(
      parts.flatMap((s) => {
        const p = Buffer.from(s)
        const size = Buffer.alloc(8)
        size.writeBigUInt64BE(BigInt(p.length))
        return [size, p]
      }),
    ),
  )
function emit(path, value) {
  const content = JSON.stringify(value, null, 2) + '\n'
  const target = 'contracts/' + path
  if (process.argv.includes('--write')) {
    mkdirSync(target.slice(0, target.lastIndexOf('/')), { recursive: true })
    writeFileSync(target, content)
  } else
    assert.equal(readFileSync(target, 'utf8').replaceAll('\r\n', '\n'), content, path + ' has drifted')
}
for (const [name, rule] of Object.entries({ packet, request, response, report })) {
  emit('v1/' + name + '.schema.json', {
    $schema: 'http://json-schema.org/draft-07/schema#',
    title: 'VibeMon v1 ' + name,
    ...rule,
  })
}
const body = 'I tested local search. 18 passed, 0 failed.'
const contentHash = sha(JSON.stringify([body, null, null]))
const connectionId = sha('sample binding'),
  draftId = sha('sample draft')
const requestId = tuple(['post-v1', connectionId, '4', draftId, '2', 'Threads', contentHash])
emit('fixtures/request.json', {
  op: 'publish',
  approval: {
    requestId,
    channel: 'threads',
    connectionId,
    connectionVersion: 4,
    draftId,
    draftVersion: 2,
    body,
    contentHash,
    attachment: null,
  },
  image: null,
})
emit('fixtures/response.json', {
  requestId,
  jobId: sha('job'),
  status: 'linkPending',
  remoteId: '1234',
  url: null,
  publishedAt: 1800000000000,
  metrics: {},
  snapshots: [],
})
emit('fixtures/report.json', {
  schema: 1,
  commit: 'a'.repeat(40),
  result: { kind: 'timing', before: 1200, after: 380 },
})
emit('fixtures/packet.json', {
  epoch: sha('scoped permission'),
  signal: {
    id: sha('event'),
    project: sha('synthetic project'),
    source: 'codex',
    session: sha('session'),
    turn: sha('turn'),
    request: sha('request'),
    at: 1800000000000,
    kind: 'usage',
    usage: {
      basis: 'request',
      measurement: sha('measurement'),
      input: 81,
      output: 7,
      cache: 21,
      retry: false,
    },
  },
})
console.log('Contracts v1 · four schemas and four synthetic examples match')
