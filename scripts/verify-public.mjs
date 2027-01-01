// Fails on unexpected content. Does not fetch, upload, print matches or certify a release.
import { spawnSync } from 'node:child_process'
import { lstatSync, readFileSync, realpathSync } from 'node:fs'
import { resolve, relative } from 'node:path'
import { isUtf8 } from 'node:buffer'
const limit = 5 * 1024 * 1024
// .native: on Windows it expands short 8.3 names (RUNNER~1) the way Git
// reports the top level; the plain form keeps them and the two never match.
const real = realpathSync.native
const root = real('.')
const git = (...args) => {
  const { status, stdout } = spawnSync(
    'git',
    ['--no-replace-objects', '-c', 'core.fsmonitor=false', ...args],
    {
      maxBuffer: 128 * 1024 * 1024,
      env: { ...process.env, GIT_NO_LAZY_FETCH: '1', GIT_TERMINAL_PROMPT: '0' },
    },
  )
  if (status !== 0 || !stdout) throw Error('Git could not supply a complete local inventory')
  return stdout
}
const split = (data) => data.toString('utf8').split('\0').filter(Boolean)
const lines = (data) => data.toString('utf8').split(/\r?\n/).filter(Boolean)
const findings = new Map()
function fail(kind) {
  findings.set(kind, (findings.get(kind) || 0) + 1)
}
function pathCheck(path) {
  const allow =
    /^(?:(?:README|SECURITY|CONTRIBUTING|PRIVACY|CHANGELOG|THIRD_PARTY_NOTICES|TRADEMARKS|CODE_OF_CONDUCT)\.md|LICENSE|\.git(?:attributes|ignore)|\.cargo\/config\.toml|\.github\/(?:ISSUE_TEMPLATE\/[a-z-]+\.yml|workflows\/(?:verify|release)\.yml|pull_request_template\.md)|packaging\/releases\/pages\.yml|deny\.toml|Cargo\.(?:lock|toml)|package(?:-lock)?\.json|tsconfig\.json|vite\.config\.ts|(?:src-tauri|crates|ui|tests|scripts|contracts|readers|docs|packaging|licenses)\/[A-Za-z0-9_.@+/-]+\.(?:toml|tsx?|jsx?|css|html|mjs|rs|json|md|sh|ps1|nsh|txt|plist|png|icns|ico))$/
  if (
    !allow.test(path) ||
    /(^|\/)(?:\.{1,2}|\.env[^/]*|\.git|node_modules|target|dist|artifacts|gen|sidecars|backups?|private|internal|logs?|sessions?|secrets?|credentials?|auth\.json|service[-_]?account.*\.json)(?:\/|$)/i.test(
      path,
    )
  )
    fail('path')
  if (
    /\.(png|ico|icns)$/i.test(path) &&
    // App icons, the README pictures drawn by scripts/readme-media.mjs, and the
    // made-up board a coding tool sees, drawn by scripts/screens.mjs guide.
    !/^(?:src-tauri\/icons\/[a-zA-Z0-9@_-]+\.(?:png|ico|icns)|docs\/readme\/(?:ko\/)?[a-z0-9-]+\.png|src-tauri\/src\/workshop\/board-(?:ko|en)\.png)$/.test(
      path,
    )
  )
    fail('asset')
}
const image = (data) =>
  data.subarray(0, 8).equals(Buffer.from('89504e470d0a1a0a', 'hex')) ||
  data.subarray(0, 4).equals(Buffer.from('00000100', 'hex')) ||
  data.subarray(0, 4).toString() === 'icns'
const binaryPath = (name) => /\.(png|ico|icns)$/.test(name)
function content(data, isBinary) {
  if (data.length > limit) {
    fail('size')
    return
  }
  const knownImage = image(data)
  if (
    (isBinary !== undefined && knownImage !== isBinary) ||
    (!knownImage && (!isUtf8(data) || data.includes(0)))
  )
    fail('binary')
  const value = data.toString(knownImage ? 'latin1' : 'utf8')
  if (/^version https:\/\/git-lfs\.github\.com\/spec\/v1/m.test(value)) fail('lfs')
  if (
    /(?:\/(?:Users|home)\/(?!example(?:\/|$)|runner(?:\/|$))[\w.-]+\/|[A-Z]:[\\/]+Users(?:[\\/]{1,2})(?!example[\\/])[\w.-]+[\\/]|\\\\wsl[$.][\\/](?!example[\\/]))/i.test(
      value,
    )
  )
    fail('profile')
  if (
    /-----BEGIN (?:[A-Z ]+ )?PRIVATE KEY-----|\b(?:gh[pousr]_[A-Za-z0-9_]{30,}|github_pat_[A-Za-z0-9_]{30,}|(?:AKIA|ASIA)[A-Z0-9]{16}|sb_secret_[\w-]{16,}|xox[baprs]-[\w-]{20,}|sk-(?:ant-|proj-|svcacct-)?[A-Za-z0-9_-]{24,}|AIza[\w-]{35}|eyJ[A-Za-z0-9_-]{12,}\.[A-Za-z0-9_-]{12,}\.[A-Za-z0-9_-]{8,})/.test(
      value,
    )
  )
    fail('credential')
  if (
    /\b(?:client_secret|access_token|refresh_token|api_key|service_role_key|signing_private_key|private_key|authorization)["']?\s*[:=]\s*["'](?:bearer\s+)?[a-z0-9+/_.=-]{24,}["']|(?:https?|postgres(?:ql)?|redis|mongodb):\/\/[^\s/:@]+:[^\s/@]+@/i.test(
      value,
    )
  )
    fail('secret')
  if (
    /(?:\.\.\/){1,5}(?:tellscene-web|vibemon-(?:app|hooks|web)|docs\/(?:design|ideation|implementation))\b|https?:\/\/[a-z0-9-]+\.(?:internal|corp|lan)\b/i.test(
      value,
    )
  )
    fail('dependency')
  if (knownImage && value.includes('eXIf')) fail('metadata')
}
try {
  if (real(git('rev-parse', '--show-toplevel').toString().trim()) !== root)
    throw Error('Run from the client root')
  if (git('rev-parse', '--is-shallow-repository').toString().trim() === 'true') fail('shallow')
  const files = new Set(split(git('ls-files', '--cached', '--others', '--exclude-standard', '-z')))
  if (!files.size) fail('empty')
  for (const file of files) {
    pathCheck(file)
    const abs = resolve(root, file)
    try {
      const stat = lstatSync(abs)
      if (
        !stat.isFile() ||
        stat.isSymbolicLink() ||
        relative(root, real(abs)) !== relative(root, abs)
      ) {
        fail('link')
        continue
      }
      if (stat.size > limit) {
        fail('size')
        continue
      }
      content(readFileSync(abs), binaryPath(file))
    } catch {
      fail('missing')
    }
  }
  for (const entry of split(git('ls-files', '--stage', '-z')))
    if (!/^100(?:644|755) [a-f0-9]+ 0\t/.test(entry)) fail('index')
  const refs = lines(git('for-each-ref', '--format=%(refname)'))
  for (const name of refs) content(Buffer.from(name), false)
  const objects = lines(
    git('cat-file', '--batch-all-objects', '--batch-check=%(objectname) %(objecttype) %(objectsize)'),
  )
  const roots = new Set(),
    blobs = new Map()
  let commits = 0
  for (const entry of objects) {
    const [id, type, size] = entry.split(' ')
    if (
      !/^[a-f0-9]{40,64}$/.test(id) ||
      !['blob', 'tree', 'commit', 'tag'].includes(type) ||
      !Number.isSafeInteger(+size) ||
      +size > limit
    ) {
      fail('object')
      continue
    }
    if (type === 'tree') continue
    const data = git('cat-file', type, id)
    content(data)
    if (type === 'blob') {
      blobs.set(id, image(data))
      continue
    }
    if (type === 'commit') {
      commits++
      const top = data.toString().match(/^tree ([a-f0-9]{40,64})\n/)
      if (!top) fail('tree')
      else roots.add(top[1])
    }
    if (type === 'tag' && !/\ntype (?:commit|tag)\n/.test(data.toString())) fail('tag')
  }
  for (const entry of lines(git('for-each-ref', '--format=%(objecttype)')))
    if (!['commit', 'tag'].includes(entry)) fail('ref')
  for (const tree of roots)
    for (const row of split(git('ls-tree', '-rz', '--full-tree', tree))) {
      const item = row.match(/^100(?:644|755) blob ([a-f0-9]{40,64})\t(.+)$/)
      if (!item) {
        fail('tree')
        continue
      }
      pathCheck(item[2])
      if (blobs.get(item[1]) !== binaryPath(item[2])) fail('blob')
    }
  const result = {
    files: files.size,
    localRefs: refs.length,
    tags: refs.filter((x) => x.startsWith('refs/tags/')).length,
    commits,
    blobs: blobs.size,
    trees: roots.size,
    objects: objects.length,
    findings: Object.fromEntries(findings),
    hostedSurfaces: 'not assessed',
    rights: 'manual review',
    published: false,
  }
  console.log('SCOPE', JSON.stringify(result))
  if (findings.size) process.exitCode = 1
} catch {
  console.error('Scope scan incomplete. Check Git access, limits and local objects.')
  process.exitCode = 2
}
