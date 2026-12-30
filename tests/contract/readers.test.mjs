import { test } from 'node:test'
import { strict as assert } from 'node:assert'
import { spawnSync } from 'node:child_process'
import { join } from 'node:path'
test('synthetic CLI subprocesses reject wrong users and projects, including switches while reading', () => {
  const tool = join(
    process.env.CARGO_TARGET_DIR || 'target',
    'debug',
    'examples',
    'read_fixture' + (process.platform === 'win32' ? '.exe' : ''),
  )
  const run = spawnSync(tool, [process.execPath], { encoding: 'utf8', timeout: 90000 })
  assert.equal(run.status, 0, run.stderr.slice(0, 670))
  const summary = run.stdout.trim().split(/\r?\n/)
  assert.equal(summary.length, 2)
  for (const line of summary) {
    assert.match(
      line,
      /^READER_FIXTURE tool=(codex|claude) missing=1 old=1 logout=1 wrong_account_reads=0 wrong_dir_reads=0 changed_account_cursors=0 active=1 archived=1 duplicates=0$/,
    )
    console.log(line)
  }
})
