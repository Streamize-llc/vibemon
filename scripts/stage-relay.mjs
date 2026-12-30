import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { join } from 'node:path'
export function host() {
  return execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
    .match(/^host: (.+)$/m)[1]
    .trim()
}
export function stage(triple = host(), release = false) {
  if (!/^(aarch64|x86_64)-(apple-darwin|pc-windows-(msvc|gnu))$/.test(triple))
    throw Error('Unsupported desktop target')
  const suffix = triple.includes('windows') ? '.exe' : ''
  const output = 'src-tauri/sidecars'
  const explicit = triple !== host()
  const name = join(output, 'vibemon-relay-' + triple + suffix)
  execFileSync(
    'cargo',
    [
      'build',
      '--locked',
      '-p',
      'vibemon-relay',
      ...(explicit ? ['--target', triple] : []),
      ...(release ? ['--release'] : []),
    ],
    { stdio: 'inherit' },
  )
  mkdirSync(output, { recursive: true })
  copyFileSync(
    join(
      process.env.CARGO_TARGET_DIR || 'target',
      explicit ? triple : '',
      release ? 'release' : 'debug',
      'vibemon-relay' + suffix,
    ),
    name,
  )
  const sha = createHash('sha256').update(readFileSync(name)).digest('hex')
  writeFileSync(name + '.sha256', sha + '\n')
  console.log(triple, 'relay sha256', sha)
}
if (process.argv[1]?.endsWith('stage-relay.mjs'))
  stage(
    process.argv.slice(2).find((x) => !x.startsWith('-')),
    process.argv.includes('--release'),
  )
