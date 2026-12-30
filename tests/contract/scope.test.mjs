import test from 'node:test'
import { strict as assert } from 'node:assert'
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, symlinkSync } from 'node:fs'
import { spawnSync, execFileSync } from 'node:child_process'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'

const fixture = (t) => {
  const temp = mkdtempSync(join(tmpdir(), 'crew-scope-'))
  t.after(() => rmSync(temp, { recursive: true, force: true }))
  const cwd = join(temp, 'candidate')
  mkdirSync(cwd)
  const env = {
    ...process.env,
    HOME: temp,
    USERPROFILE: temp,
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: join(temp, '.gitconfig'),
    GIT_TERMINAL_PROMPT: '0',
  }
  for (const key of Object.keys(env))
    if (
      /^GIT_(?:DIR|WORK_TREE|INDEX_FILE|CONFIG_COUNT|CONFIG_KEY_|CONFIG_VALUE_|OBJECT_DIRECTORY|ALTERNATE_OBJECT_DIRECTORIES)/.test(
        key,
      )
    )
      delete env[key]
  const git = (...args) =>
    execFileSync(
      'git',
      [
        '-c',
        'user.name=Fixture',
        '-c',
        'user.email=fixture@example.invalid',
        '-c',
        'commit.gpgsign=false',
        ...args,
      ],
      { cwd, env, stdio: 'pipe' },
    )
  const write = (file, v) => writeFileSync(join(cwd, file), v)
  const run = (expected) => {
    const out = spawnSync(process.execPath, [resolve('scripts/verify-public.mjs')], {
      cwd,
      env,
      encoding: 'utf8',
    })
    assert.equal(out.status, expected, out.stderr)
    assert(!out.stdout.includes('do-not-log'))
    return JSON.parse(out.stdout.replace(/^SCOPE /, ''))
  }
  git('init', '-q', '-b', 'main')
  write('README.md', 'All examples are synthetic')
  return { git, write, run, cwd }
}
test('scope review sees an old branch and a tagged credential even after removal', (t) => {
  const { git, write, run } = fixture(t)
  assert.equal(run(0).files, 1)
  git('add', 'README.md')
  git('commit', '-qm', 'baseline')
  assert.equal(run(0).commits, 1)
  git('switch', '-q', '-c', 'old')
  write('README.md', ['gh', 'p_', 'do-not-log'.replaceAll('-', ''), 'A'.repeat(32)].join(''))
  git('commit', '-qam', 'old')
  git('tag', '-a', 'archive', '-m', 'fixture')
  git('switch', '-q', 'main')
  write('CHANGELOG.md', 'No credentials here')
  const a = run(1)
  assert.equal(a.files, 2)
  assert.equal(a.tags, 1)
  assert.equal(a.localRefs, 3)
  assert(a.findings.credential >= 1)
  git('branch', '-D', 'old')
  assert(run(1).findings.credential >= 1)
})
test('scope review includes staged blobs and blocks private formats, binary masquerades and LFS pointers', (t) => {
  const { git, write, run } = fixture(t)
  write('README.md', 'sk-' + 'A'.repeat(36))
  git('add', 'README.md')
  write('README.md', 'safe')
  write('actual.sqlite', Buffer.from([0, 1, 2, 3]))
  write('secret.env', 'do-not-log')
  write('auth.json', 'do-not-log')
  write('PRIVACY.md', 'version ' + 'https://git-lfs.github.com/spec/v1\n')
  write('CONTRIBUTING.md', '/Us' + 'ers/do-not-log/data')
  write(
    'SECURITY.md',
    'C:' +
      String.fromCharCode(92) +
      'Users' +
      String.fromCharCode(92) +
      'do-not-log' +
      String.fromCharCode(92) +
      'docs',
  )
  if (process.platform !== 'win32') symlinkSync('README.md', join(cwdForLink(), 'CHANGELOG.md'))
  function cwdForLink() {
    return git('rev-parse', '--show-toplevel').toString().trim()
  }
  const b = run(1).findings
  for (const reason of ['path', 'binary', 'lfs', 'profile', 'credential'])
    assert(b[reason] >= 1, reason)
  assert.equal(b.profile, 2)
  if (process.platform !== 'win32') assert(b.link >= 1)
})
