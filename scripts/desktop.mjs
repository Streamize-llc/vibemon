import { execFileSync, spawnSync } from 'node:child_process'
import { stage, host, PROGRAMS } from './stage-relay.mjs'
import { homedir } from 'node:os'
import { readFileSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
const [task, ...args] = process.argv.slice(2)
const target = args.includes('--target') ? args[args.indexOf('--target') + 1] : host()
if (task === 'build') {
  // The public packaging command never reads signing material.
  for (const key of Object.keys(process.env)) {
    if (
      /^(?:APPLE_|TAURI_SIGNING_|TAURI_BUNDLER_WIX_|WINDOWS_CERTIFICATE|AZURE_CLIENT_SECRET)/.test(
        key,
      )
    )
      delete process.env[key]
  }
  if (!process.env.RUSTFLAGS && !process.env.CARGO_ENCODED_RUSTFLAGS) {
    const paths = [
      [homedir(), 'home'],
      [process.env.CARGO_HOME || join(homedir(), '.cargo'), 'cargo'],
      [process.env.RUSTUP_HOME || join(homedir(), '.rustup'), 'rust'],
      [realpathSync('.'), 'desktop'],
    ]
    process.env.CARGO_ENCODED_RUSTFLAGS = paths
      .map(([from, to]) => '--remap-path-prefix=' + from + '=' + to)
      .join(String.fromCharCode(31))
  }
}
stage(target, task === 'build' && !args.includes('--debug'))
if (task === 'build' && !args.includes('--bundles') && !args.includes('--no-bundle'))
  args.push('--bundles', target.includes('windows') ? 'nsis' : 'app')
const result = spawnSync(process.execPath, ['node_modules/@tauri-apps/cli/tauri.js', task, ...args], {
  stdio: 'inherit',
})
process.exitCode = result.status ?? 1

// An Apple Silicon linker's ad hoc signature covers the executable alone.
// Seal this local bundle after Tauri adds resources. Never replace an
// identity-based signature or recursively change the pinned programs next to it.
if (
  task === 'build' &&
  result.status === 0 &&
  process.platform === 'darwin' &&
  process.arch === 'arm64' &&
  args.length === 2 &&
  args[0] === '--bundles' &&
  args[1] === 'app' &&
  !process.env.CARGO_BUILD_TARGET
) {
  const app = join(process.env.CARGO_TARGET_DIR || 'target', 'release/bundle/macos/VibeMon.app')
  const bin = join(app, 'Contents/MacOS/vibemon-desktop')
  const pinned = PROGRAMS.map((name) => join(app, 'Contents/MacOS', name))
  const original = pinned.map((file) => readFileSync(file))
  const inspect = spawnSync('/usr/bin/codesign', ['-dv', bin], { encoding: 'utf8' })
  if (inspect.status !== 0 || !/^Signature=adhoc$/m.test(inspect.stderr))
    throw Error('Expected an ad hoc executable from the local compiler')
  const codesign = (...args) => execFileSync('/usr/bin/codesign', args, { stdio: 'inherit' })
  codesign('--force', '--sign', '-', '--timestamp=none', app)
  codesign('--verify', '--deep', '--strict', app)
  pinned.forEach((file, i) => {
    if (!original[i].equals(readFileSync(file))) throw Error('A packaged program changed: ' + PROGRAMS[i])
  })
  console.log('LOCAL_SEAL ad_hoc=1 deep_verify=1 relay_unchanged=1 terminal_unchanged=1 developer_id=0')
}
