// Only the IPC boundary is simulated here. The real providers and the
// encrypted storage boundary have separate isolated integration tests.
import assert from 'node:assert/strict'

export function folders(now) {
  return [
    ['atlas', 'atlas', 2],
    ['web', 'atlas/apps/web', 5],
    ['atlas-fix', 'atlas-fix', 8],
  ].map(([name, path, min], i) => ({
    key: 'choice-' + i,
    name,
    folder: '~/studio/' + path,
    tools: ['codex'],
    latest: 'codex',
    last: now - min * 60000,
  }))
}

export async function checkDiscovery({ context, base, report, check, inspect }) {
  const page = await context.newPage()
  const errors = [],
    requests = [],
    commands = []
  page.setDefaultTimeout(5100)
  page.on('pageerror', (e) => errors.push(e.message))
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(msg.text())
  })
  await page.route('**/*', (r) => {
    if (r.request().url().startsWith(base) || /^(data:|blob:)/.test(r.request().url()))
      return r.continue()
    requests.push('unexpected request')
    return r.abort()
  })
  let list = 0,
    scenario = 'merging'
  const state = structuredClone(report)
  const refresh = async () => {
    state.sequence++
    await page.evaluate(() =>
      window.dispatchEvent(new CustomEvent('crew-refresh', { detail: 'change' })),
    )
  }
  const button = (name) => page.getByRole('button', { name, exact: true }).first()
  const view = (label) => page.getByText(label, { exact: true }).first().waitFor()
  const snap = async (name) => {
    await page.evaluate(() => document.fonts.ready)
    await page.screenshot({ path: 'artifacts/ui/' + name + '.png' })
    await inspect(page, name)
  }
  function project(name, sourceTools) {
    return {
      id: 'project-01',
      alias: name,
      since: state.now,
      paused: false,
      consent: {
        tools: sourceTools,
        hooks: false,
        history: false,
        usage: false,
        git: false,
        otel: false,
        metrics: false,
        model: false,
      },
      brand: {
        name: '',
        language: 'en',
        days: 3,
        blocked: [],
        public: false,
        audience: '',
        problem: '',
        sample: null,
      },
    }
  }
  await page.exposeFunction('crewTest', async (request) => {
    if (request.op === 'window') return
    if (request.kind === 'read') return state
    state.sequence++
    if (request.kind === 'unlock') {
      Object.assign(state, {
        mode: 'local',
        platform: scenario === 'windows' ? 'windows' : 'macos',
        now: Date.now(),
        selected: null,
        projects: [],
        sessions: [],
        oneTime: {},
        recent: null,
        tools: ['codex', 'claude'].map((tool) => ({
          tool,
          installed: true,
          location: '/sample/' + tool,
          version: '1',
          signedIn: true,
          supported: true,
          state: 'connected',
        })),
      })
      return state
    }
    if (request.kind === 'removeImport') {
      assert.equal(request.project, 'project-01')
      Object.assign(state, { oneTime: {}, sessions: [], selected: null })
      return state
    }
    assert.equal(request.op, 'native')
    const cmd = request.command
    commands.push(cmd)
    switch (cmd.kind) {
      case 'findRecent': {
        assert.deepEqual(cmd.tools, ['codex', 'claude'])
        const rows = folders(state.now)
        const s = (state.recent = {
          id: 'list-' + ++list,
          rows,
          expires: Date.now() + 180000,
          waiting: [],
          issues: {},
          saved: 0,
          saving: false,
        })
        if (scenario === 'merging') s.waiting = ['claude']
        if (scenario === 'windows') {
          s.rows = rows
            .concat([
              {
                ...rows[0],
                key: 'different',
                last: rows[2].last - 1000,
                folder: '~/very/long/customer/another/repository/with/several/worktrees/atlas',
              },
            ])
            .map((row) => ({
              ...row,
              folder: row.folder.replace('~', 'C:/Work').replaceAll('/', '\\'),
            }))
        }
        if (scenario === 'empty' || scenario === 'reader' || scenario === 'saved') s.rows = []
        if (scenario === 'reader') s.issues = { claude: 'reader', codex: 'timeout' }
        if (scenario === 'saved') s.saved = 2
        break
      }
      case 'discardRecent':
        if (state.recent?.id === cmd.list) state.recent = null
        break
      case 'useRecent': {
        assert.equal(cmd.list, state.recent.id)
        const row = state.recent.rows.find((r) => r.key === cmd.key)
        assert(row)
        const p = project(row.name, row.tools)
        state.projects = [p]
        state.recent = null
        if (cmd.handoff) {
          const id = 'session-one'
          state.selected = id
          state.oneTime[p.id] = { tool: row.latest, session: id }
          state.sessions = [
            {
              id,
              project: p.id,
              alias: p.alias,
              at: row.last,
              lastActivity: row.last,
              source: row.latest,
              title: 'Sign-in',
              phase: 'unknown',
              pinned: false,
              lastKind: 'imported',
              turn: 'last',
              events: 1,
              requests: 0,
              meter: {
                input: 0,
                output: 0,
                cached: 0,
                retries: 0,
                measurements: 0,
                basis: null,
                gaps: false,
              },
              handoff: {
                session: id,
                revision: 'one',
                edited: false,
                goal: 'Continue work on sign-in.',
                change: 'A saved conversation is available. File changes haven’t been verified.',
                result: 'Saved conversation',
                risk: 'Verify before sharing.',
                next: 'Try the sign-in flow and check the first step that fails.',
                source: 'one',
              },
            },
          ]
        }
        break
      }
      case 'addProject':
        assert.equal(cmd.alias, '')
        assert.deepEqual(cmd.consent, project('sample', ['codex', 'claude']).consent)
        state.projects = [project('horizon', cmd.consent.tools)]
        state.recent = null
        break
      default:
        throw Error('Unexpected discovery operation')
    }
    return state
  })
  const start = async (mode) => {
    scenario = mode
    state.mode = 'welcome'
    await refresh()
    await button('Open personal workspace').click()
    await view('Both tools are ready')
    await button('Find recent projects').click()
  }
  try {
    await page.goto(base, { waitUntil: 'networkidle' })
    await start('merging')
    await view('Checking Claude Code…')
    const pick = page.locator('.recent-row')
    await pick.nth(1).click()
    const record = state.recent
    Object.assign(record.rows[1], {
      key: 'newer',
      latest: 'claude',
      tools: ['codex', 'claude'],
      last: state.now - 60000,
    })
    record.rows.sort((a, b) => b.last - a.last)
    record.waiting = []
    await refresh()
    await view('The latest session changed. Pick a folder again.')
    check(
      'Switching the latest source requires a new choice',
      (await button('Add & create handoff').isDisabled()) &&
        (await button('Add project only').isDisabled()),
    )
    await pick.first().click()
    await snap('recent-both')
    await button('Add & create handoff').click()
    await view('Your handoff is ready')
    assert.deepEqual(
      commands.find((c) => c.kind === 'useRecent'),
      { kind: 'useRecent', list: record.id, key: 'newer', handoff: true },
    )
    check(
      'Only one opaque choice reaches the handoff command',
      (await button('Open handoff').isEnabled()) && state.sessions.length === 1,
    )
    await snap('recent-handoff')
    await page.locator('.recent-note').getByRole('button', { name: 'Settings' }).click()
    await view('One-time handoff')
    await button('Remove import…').click()
    await button('Remove import').click()
    await page.getByText('One-time handoff', { exact: true }).waitFor({ state: 'hidden' })
    check(
      'A one-time import can be removed separately from its project',
      state.projects.length === 1 && !state.sessions.length,
    )
    await start('windows')
    await button('Show all 4').click()
    await pick.last().click()
    await snap('recent-windows')
    await button('Add project only').click()
    await view('Project added')
    const last = commands.filter((c) => c.kind === 'useRecent').at(-1)
    check(
      'Same folder names use distinct keys on Windows paths and can skip reading a session',
      last.key === 'different' && !last.handoff && !state.sessions.length,
    )
    await snap('recent-folder-only')
    await start('reader')
    await button('Choose Claude reader').waitFor()
    check(
      'A missing reader and timeout offer folder fallback without any implicit installation',
      (await button('Choose a folder').isEnabled()) &&
        !commands.some((c) => c.kind === 'chooseSdk'),
    )
    await snap('recent-reader')
    scenario = 'empty'
    await button('Find recent projects').click()
    await view('No recent folders found')
    await snap('recent-empty')
    scenario = 'saved'
    await button('Find recent projects').click()
    await view('You’re all caught up')
    state.recent = null
    await refresh()
    await view('Find your projects again')
    const count = list
    await button('Choose a folder').click()
    await view('Project added')
    check(
      'Empty, already added and expired lists support automatic folder names without retrying',
      count === list && !state.sessions.length && state.projects[0].alias === 'horizon',
    )
    await start('merging')
    await view('Checking Claude Code…')
    await page.keyboard.press('Escape')
    await page.locator('dialog[open]').waitFor({ state: 'hidden' })
    await refresh()
    check(
      'Escape discards an active discovery list and its pending source',
      !state.recent && commands.at(-1).kind === 'discardRecent',
    )
    assert.deepEqual(requests, [])
    assert.deepEqual(errors, [])
    console.log(
      'RECENT_UI auto_name=1 dual=1 stale=1 import=1 retract=1 folder_only=1 windows_paths=1 reader=1 timeout=1 empty=1 saved=1 expired=1 escape=1 requests=0 errors=0',
    )
  } finally {
    await page.close()
  }
}
