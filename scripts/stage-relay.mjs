import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { join } from 'node:path'
export function host() {
  return execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
    .match(/^host: (.+)$/m)[1]
    .trim()
}
/** The programs that go into the app next to its own. */
export const PROGRAMS = ['vibemon-relay', 'vibemon-terminal']
/** What the compiler gets for them. On Windows the parts of Visual C++ they use
 * go into the programs of a release, as Tauri does it for the app itself.
 * Otherwise they start only on computers where another program brought those. */
export function settings(triple, release, env = process.env) {
  if (!release || !triple.endsWith('-msvc')) return env
  const own = '-Ctarget-feature=+crt-static'
  // Cargo takes the first of the two and leaves the other alone.
  if (env.CARGO_ENCODED_RUSTFLAGS || !env.RUSTFLAGS) {
    const all = [env.CARGO_ENCODED_RUSTFLAGS, own].filter(Boolean)
    return { ...env, CARGO_ENCODED_RUSTFLAGS: all.join(String.fromCharCode(31)) }
  }
  return { ...env, RUSTFLAGS: env.RUSTFLAGS + ' ' + own }
}
export function stage(triple = host(), release = false) {
  if (!/^(aarch64|x86_64)-(apple-darwin|pc-windows-(msvc|gnu))$/.test(triple))
    throw Error('Unsupported desktop target')
  const suffix = triple.includes('windows') ? '.exe' : ''
  const output = 'src-tauri/sidecars'
  const explicit = triple !== host()
  execFileSync(
    'cargo',
    [
      'build',
      '--locked',
      ...PROGRAMS.flatMap((name) => ['-p', name]),
      ...(explicit ? ['--target', triple] : []),
      ...(release ? ['--release'] : []),
    ],
    { stdio: 'inherit', env: settings(triple, release) },
  )
  mkdirSync(output, { recursive: true })
  for (const program of PROGRAMS) {
    const name = join(output, program + '-' + triple + suffix)
    copyFileSync(
      join(
        process.env.CARGO_TARGET_DIR || 'target',
        explicit ? triple : '',
        release ? 'release' : 'debug',
        program + suffix,
      ),
      name,
    )
    const sha = createHash('sha256').update(readFileSync(name)).digest('hex')
    writeFileSync(name + '.sha256', sha + '\n')
    console.log(triple, program.replace('vibemon-', ''), 'sha256', sha)
  }
}
if (process.argv[1]?.endsWith('stage-relay.mjs'))
  stage(
    process.argv.slice(2).find((x) => !x.startsWith('-')),
    process.argv.includes('--release'),
  )
