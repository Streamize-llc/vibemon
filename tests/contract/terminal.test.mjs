import test from 'node:test'
import { strict as assert } from 'node:assert'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const read = (file) => readFileSync(file, 'utf8')
const words = (text) => [...text.matchAll(/["'](\w+)["']/g)].map((m) => m[1])

test('the window hands a terminal the fields the app lets through, and no others', () => {
  const window = words(read('ui/src/board/terminal.ts').match(/const FIELDS = \[([^\]]*)\]/)[1])
  const app = words(read('src-tauri/src/terminal/desk.rs').match(/const FIELDS: [^=]*= \[([^;]*)\];/)[1])
  assert.deepEqual(window, app)
  for (const never of ['sessions', 'posts', 'agreed', 'repeats', 'models']) assert(!app.includes(never), never)
})
test('the records are read without a timer or a painted frame, which a hidden window gets late', () => {
  const source = read('ui/src/board/terminal.ts')
  assert(!/setTimeout|setInterval|requestAnimationFrame|requestIdleCallback/.test(source))
})
test('only the work window may hand over records or turn the terminal on', () => {
  const act = read('src-tauri/src/shell/terminal.rs').split('pub async fn act(')[1]
  assert.match(act, /from == "main"/)
  assert(act.indexOf('from == "main"') < act.indexOf('desk.take('))
  const own = read('src-tauri/src/shell.rs').match(/const OF_OWN: [^=]*= \[([^\]]*)\]/)[1]
  assert(!/terminal/i.test(own))
})
test('nothing of a terminal leaves this computer or writes to a shell file', () => {
  const folder = 'src-tauri/src/terminal'
  const files = ['src-tauri/src/terminal.rs', 'src-tauri/src/shell/terminal.rs', 'crates/terminal/src/wire.rs']
  for (const file of [...files, ...readdirSync(folder).filter((f) => f.endsWith('.rs')).map((f) => join(folder, f))]) {
    assert(!/reqwest|TcpStream|TcpListener|UdpSocket|https?:\/\//.test(read(file)), file)
  }
  // The names of shell files are words to show. None is ever opened.
  const link = read(join(folder, 'link.rs')).split('#[cfg(test)]\nmod tests')[0]
  for (const line of link.split('\n').filter((l) => /\.zshrc|bash_profile|\$PROFILE/.test(l)))
    assert(!/fs::|File|open|write/.test(line), line)
})
test('the program in a terminal has no way to the network, to files or to other programs', () => {
  const manifest = read('crates/terminal/Cargo.toml')
  assert(!/reqwest|ureq|hyper|tokio|curl|tungstenite|native-tls|rustls/.test(manifest), 'no network client')
  // The engine for the scripts comes without its own files and processes.
  assert.match(manifest, /^rquickjs = \{[^}]*default-features = false, optional = true \}$/m)
  for (const file of readdirSync('crates/terminal/src').filter((f) => f.endsWith('.rs') && f !== 'sample.rs')) {
    const source = read(join('crates/terminal/src', file)).split('#[cfg(test)]\nmod tests')[0]
    assert(!/std::net|TcpStream|TcpListener|UdpSocket|https?:\/\//.test(source), file)
    if (file !== 'make.rs') assert(!/fs::|File::|OpenOptions/.test(source), file)
    // Only the app itself is ever started, when it is not open. The one
    // exception has rules of its own below.
    if (!['ask.rs', 'make.rs'].includes(file)) assert(!/Command::new/.test(source), file)
  }
  const starts = [...read('crates/terminal/src/ask.rs').matchAll(/Command::new\(([^)]*)\)/g)].map((m) => m[1])
  assert.deepEqual(starts, ['"/usr/bin/open"', 'p'])
})
test('a wish opens the person’s own coding tool and nothing else, and only because they typed it', () => {
  const source = read('crates/terminal/src/make.rs').split('#[cfg(test)]\nmod tests')[0]
  // One program, found by one of two names, with the words as one argument.
  assert.deepEqual([...source.matchAll(/Command::new\(([^)]*)\)/g)].map((m) => m[1]), ['&way.program'])
  assert.deepEqual(words(source.match(/fn program\(self\)[^}]*\{[^}]*\}/)[0]), ['claude', 'codex'])
  assert.equal([...source.matchAll(/\.args?\(/g)].length, 1)
  assert.match(source, /run\.arg\(first\(way\.tool, &wish\)\)/)
  // It looks for the command of Vibemon and at when an account was used. It
  // opens no other file and writes none.
  const files = [...source.matchAll(/(?<!unix::)fs::(\w+)/g)].map((m) => m[1])
  assert.deepEqual([...new Set(files)].sort(), ['metadata', 'read_dir', 'read_to_string'])
  assert.equal(files.filter((f) => f === 'read_to_string').length, 1)
  assert(!/File::|OpenOptions/.test(source))
  // The command line leads here. What a plugin draws or the app answers does not.
  for (const file of readdirSync('crates/terminal/src').filter((f) => f.endsWith('.rs') && f !== 'main.rs'))
    assert(!/\bmake::/.test(read(join('crates/terminal/src', file)).replace(/^\/\/.*$/gm, '')), file)
  const main = read('crates/terminal/src/main.rs')
  assert.equal([...main.matchAll(/make::make\(/g)].length, 1)
  assert.match(main, /Ok\(Ask::Make\(wish\)\) if sees => create\(/)
})
test('the installer of Windows makes way for a running program as the app does', () => {
  const installer = read('packaging/windows/installer.nsh')
  const link = read('src-tauri/src/terminal/link.rs')
  const names = words(link.match(/\[("old"[^\]]*)\]\.map/)[1]).map((end) => 'vibemon-terminal.' + end)
  assert(names.length > 1)
  assert.deepEqual([...installer.matchAll(/!insertmacro CREW_ASIDE "([^"]+)"/g)].map((m) => m[1]), names)
  assert.deepEqual([...installer.matchAll(/Delete "\$INSTDIR\\(vibemon-terminal\.\w+)"/g)].map((m) => m[1]), names)
  // It takes away the command only when its second line says it is ours.
  const mark = link.match(/const MARK: &str = "([^"]+)";/)[1]
  assert(installer.includes(`== "${mark}$\\r$\\n"`))
  assert.match(link, /"@echo off",\s*MARK,/)
  const config = JSON.parse(read('src-tauri/tauri.conf.json'))
  assert.equal(config.bundle.windows.nsis.installerHooks, '../packaging/windows/installer.nsh')
})
test('the program goes into the app and is checked wherever the relay is', () => {
  const config = JSON.parse(read('src-tauri/tauri.conf.json'))
  assert.deepEqual(config.bundle.externalBin, ['sidecars/vibemon-relay', 'sidecars/vibemon-terminal'])
  for (const file of [
    'scripts/stage-relay.mjs',
    'src-tauri/build.rs',
    'tests/platform/smoke.mjs',
    'packaging/macos/verify-release.sh',
    'packaging/windows/test-install.ps1',
    'packaging/windows/verify-release.ps1',
  ])
    assert.match(read(file), /vibemon-terminal/, file)
  // Both are sealed with the app and compared afterwards.
  assert.match(read('scripts/desktop.mjs'), /PROGRAMS\.map/)
  assert.match(read('Cargo.toml'), /"crates\/terminal"/)
  assert.match(read('crates/terminal/Cargo.toml'), /^name = "vibemon-terminal"$/m)
})
