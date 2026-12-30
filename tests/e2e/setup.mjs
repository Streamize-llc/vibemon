// Only synthetic reports enter this page. No vendor executable, credentials,
// device clipboard, preferences or user-specific path is ever accessed.
import { folders, checkDiscovery } from './recent.mjs'
import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'

export async function checkSetup({ context, base, report, check, inspect }) {
  const page = await context.newPage()
  page.setDefaultTimeout(5100)
  const errors = [],
    external = []
  page.on('pageerror', (e) => errors.push(e.message))
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(msg.text())
  })
  await page.route('**/*', (r) => {
    const u = r.request().url()
    if (u.startsWith(base) || /^(data:|blob:)/.test(u)) return r.continue()
    external.push('request')
    return r.abort()
  })
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: {
        writeText: async (text) => {
          window.logCopy = text
        },
      },
    }),
  )
  const state = structuredClone(report)
  state.now = Date.now()
  const now = Date.UTC(2026, 5, 15, 5, 32)
  const entry = (step, tool, outcome, ms, version = null) => {
    if (!state.journal.disabled)
      state.journal.entries.unshift({
        at: now + state.sequence * 15000,
        step,
        tool,
        outcome,
        ms,
        version,
      })
  }
  const operations = []
  const refresh = async (detail = 'change') => {
    state.sequence++
    await page.evaluate(
      (detail) => window.dispatchEvent(new CustomEvent('crew-refresh', { detail })),
      detail,
    )
  }
  const finish = async (id, outcome) => {
    const job = state.pairing[id]
    assert(job)
    const success = outcome === 'connected'
    const version = id === 'codex' ? [0, 177, 4] : [2, 1, 351]
    const t = state.tools.find((p) => p.tool === id)
    Object.assign(t, {
      version: version.join('.'),
      supported: true,
      signedIn: success,
      state: outcome,
    })
    delete state.pairing[id]
    entry(
      job.phase === 'checking' ? 'checkLogin' : 'signIn',
      id,
      success ? 'verified' : outcome,
      success ? 1900 : outcome === 'signedOut' ? 10700 : 18004,
      version,
    )
    await refresh()
  }
  await page.exposeFunction('crewTest', async (a) => {
    if (a.op === 'window') return
    if (a.kind === 'read') return state
    state.sequence++
    if (a.kind === 'unlock') {
      state.mode = 'local'
      state.tools = ['codex', 'claude'].map((tool) => ({
        tool,
        location:
          tool === 'codex'
            ? '/sample/.nvm/versions/node/v24.13.0/bin/codex'
            : '/sample/.local/bin/claude',
        installed: true,
        state: 'detected',
        signedIn: false,
        supported: false,
        version: null,
      }))
      entry('openWorkspace', null, 'done', 3)
      for (const t of state.tools) entry('discover', t.tool, 'detected', 1)
    } else if (a.op === 'native') {
      operations.push(a.command)
      const { kind, tool, tools } = a.command
      if (kind === 'checkLogins') {
        for (const t of tools) {
          assert(
            !state.pairing[t] ||
              !['checking', 'signingIn', 'confirming'].includes(state.pairing[t].phase),
          )
          state.pairing[t] = { phase: 'checking', since: Date.now() }
        }
      } else if (kind === 'findRecent') {
        state.recent = {
          id: 'only-codex',
          rows: folders(state.now),
          waiting: [],
          saved: 0,
          issues: {},
          expires: Date.now() + 180000,
          saving: false,
        }
      } else if (kind === 'discardRecent') {
        if (state.recent?.id === a.command.list) state.recent = null
      } else if (kind === 'signIn') {
        assert.equal(state.tools.find((t) => t.tool === tool).state, 'signedOut')
        state.pairing[tool] = { phase: 'signingIn', since: Date.now() }
      } else if (kind === 'stopPairing') {
        delete state.pairing[tool]
      } else if (kind === 'discover') {
        const p = state.tools.find((t) => t.tool === tool)
        Object.assign(p, { installed: true, state: 'detected', version: null, supported: false })
      } else throw Error('Unexpected native command ' + kind)
    } else if (a.kind === 'clearLog' || a.kind === 'setLogging') {
      state.journal.entries = []
      if (a.kind === 'setLogging') state.journal.disabled = !a.enabled
    } else throw Error('unexpected setup action')
    return state
  })
  const button = (name) =>
    page.getByRole('button', { name, exact: typeof name === 'string' }).first()
  const visible = (s) =>
    page
      .getByText(s, { exact: typeof s === 'string' })
      .first()
      .waitFor()
  const row = (id) => page.locator('.pair-row[data-tool="' + id + '"]')
  const snap = async (name) => {
    await page.evaluate(() => document.fonts.ready)
    mkdirSync('artifacts/ui', { recursive: true })
    await page.screenshot({ path: 'artifacts/ui/' + name + '.png' })
    await inspect(page, name)
  }
  const widths = [
    [360, 480],
    [390, 620],
    [448, 704],
    [520, 701],
    [799, 680],
    [800, 640],
    [1176, 790],
  ]
  const geometry = async (stage) => {
    for (const [width, height] of widths) {
      await page.setViewportSize({ width, height })
      const info = await page.evaluate(() => {
        const d = document.querySelector('dialog[open]'),
          scroll = d.querySelector('.scroll-area')
        const r = d.getBoundingClientRect()
        const frame = [r.left, r.top, innerWidth - r.right, innerHeight - r.bottom]
        const footer = d.querySelector('.cta-zone,.sub-buttons,.recent-footer')
        return {
          frame,
          radius: getComputedStyle(d).borderRadius,
          shadow: getComputedStyle(d).boxShadow,
          overflow: scroll.scrollWidth - scroll.clientWidth,
          footer:
            !footer ||
            [footer, ...footer.querySelectorAll('button')].every((el) => {
              const rect = el.getBoundingClientRect()
              return rect.bottom <= r.bottom + 1 && rect.top >= r.top - 1
            }),
          vertical: footer ? scroll.scrollHeight - scroll.clientHeight : 0,
          oversize: [...d.querySelectorAll('.pair-ui button,.pair-ui .status,.pair-ui h2')].some(
            (b) => b.scrollWidth > b.clientWidth + 1,
          ),
          images:
            [...d.querySelectorAll('.pair-ui img')].every((i) => i.naturalWidth > 0) &&
            [...d.querySelectorAll('.pair-ui .pair-logo')].every((svg) => {
              const s = getComputedStyle(svg)
              return (
                parseFloat(s.height) - parseFloat(s.paddingTop) - parseFloat(s.paddingBottom) >=
                  22 && svg.getBoundingClientRect().width >= 22
              )
            }),
        }
      })
      if (width < 800) {
        assert.deepEqual(info.frame, [0, 0, 0, 0])
        assert.equal(info.radius, '0px')
        assert.equal(info.shadow, 'none')
      } else assert(info.frame.every((v) => v >= 10))
      assert(
        info.overflow <= 1 && info.footer && info.vertical <= 1 && !info.oversize && info.images,
        stage + ' ' + width + 'x' + height + ' ' + JSON.stringify(info),
      )
    }
    await page.setViewportSize({ width: 448, height: 704 })
    check('No dark frame in compact ' + stage + ' across five widths and two wide layouts', true)
  }
  try {
    await page.goto(base, { waitUntil: 'networkidle' })
    await button('Open personal workspace').click()
    await visible('Connect your tools')
    await page.evaluate(() => document.fonts.ready)
    check(
      'Detection alone cannot authorize a project',
      (await page.getByText('Login not checked', { exact: true }).count()) === 2 &&
        (await button('Check both logins').isEnabled()) &&
        !(await button('Find recent projects').count()) &&
        !operations.length,
    )
    await geometry('setup')
    await snap('tools-found')
    await button('Review tool paths').click()
    await visible('/sample/.local/bin/claude')
    await visible('/sample/.nvm/versions/node/v24.13.0/bin/codex')
    await button('Back').click()
    await button('Check both logins').click()
    await visible('Checking logins…')
    assert.deepEqual(operations, [{ kind: 'checkLogins', tools: ['codex', 'claude'] }])
    check(
      'One check starts both providers and does not initiate sign-in',
      (await button('Checking…').isDisabled()) && Object.keys(state.pairing).length === 2,
    )
    await finish('codex', 'connected')
    await visible('Codex is ready')
    await row('claude').getByText('Checking…', { exact: false }).waitFor()
    check(
      'Project choice is ready while the other login is pending',
      await button('Find recent projects').isEnabled(),
    )
    await geometry('first ready')
    await snap('tools-progress')
    await button('Find recent projects').click()
    await visible('Pick up where you left off')
    assert.deepEqual(operations.at(-1), { kind: 'findRecent', tools: ['codex'] })
    await page.locator('.recent-row').nth(1).click()
    await finish('claude', 'signedOut')
    await geometry('recent projects')
    check(
      'Late login results preserve the chosen folder and leave access off',
      (await page.locator('.recent-row[aria-pressed=true] b').textContent()) === 'web' &&
        (await page.locator('.recent-ui input').count()) === 0 &&
        (await button('Add & create handoff').isEnabled()) &&
        (await button('Add project only').isEnabled()) &&
        state.projects.length === 0 &&
        operations.length === 2,
    )
    await page.locator('.recent-row').first().click()
    await snap('tools-project')
    await button('Back').click()
    await visible('Not signed in')
    check(
      'One verified CLI can continue when the other is signed out',
      (await button('Find recent projects').isEnabled()) &&
        (await button('Sign in to Claude Code').isEnabled()) &&
        (await page.locator('.pair-ui code').count()) === 0,
    )
    await geometry('connected and signed out')
    await snap('tools-checked')
    await button('What can VibeMon access?').click()
    await visible('Monitoring is optional')
    await button('Back').click()
    await row('claude').locator('.pair-id').click()
    await visible('~/.local/bin/claude auth login')
    await button('Check again').click()
    await visible('Checking…')
    await finish('claude', 'loginTimeout')
    await visible('Check timed out')
    await button('Back').click()
    await visible('Check timed out')
    check(
      'A timeout offers a retry and is never presented as a signed out user',
      !(await button('Sign in to Claude Code').count()) &&
        (await button('Retry Claude Code').isEnabled()),
    )
    await snap('tools-timeout')
    await button('Connection details').click()
    await visible('Connection details')
    await visible('v2.1.351 · 18.0 s')
    await snap('tools-details')
    await button(/^Execution log/).click()
    await button('Copy log').waitFor()
    await geometry('execution log')
    await snap('tools-log')
    await button('Claude Code').click()
    await button('Copy log').click()
    const copied = await page.evaluate(() => window.logCopy)
    check(
      'Copy includes only selected sanitized checks',
      copied.includes('signedOut') &&
        copied.includes('loginTimeout') &&
        !/codex|sample|\.local|@|\.nvm|auth login/i.test(copied) &&
        copied.split('\n').length === 4,
    )
    await button('Clear log').click()
    await button('Clear all checks').click()
    await visible(/No checks here yet/)
    await page.getByRole('switch', { name: /Keep local diagnostics/ }).click()
    await button('Turn off and clear').click()
    await visible('Logging is off.')
    check(
      'Clearing and disabling logs leaves the verified login active',
      state.journal.disabled && state.journal.entries.length === 0 && state.tools[0].signedIn,
    )
    await button('Back').click()
    await button('Retry Claude Code').click()
    await visible('Checking…')
    assert.deepEqual(operations.at(-1), { kind: 'checkLogins', tools: ['claude'] })
    await finish('claude', 'signedOut')
    await button('Sign in to Claude Code').click()
    await visible('Waiting for sign-in')
    await refresh('peek')
    await page.keyboard.press('Control+Comma')
    await visible('Sign in to Claude Code')
    assert.deepEqual(operations.at(-1), { kind: 'signIn', tool: 'claude' })
    check(
      'Waiting cannot cancel a browser approval by requesting another check',
      (await button('Waiting for approval…').isDisabled()) && operations.at(-1).kind === 'signIn',
    )
    await geometry('sign in')
    await snap('tools-signin')
    await page.getByText('Use Terminal instead').click()
    await button('Stop waiting and show command').click()
    await visible('~/.local/bin/claude auth login')
    await button('Copy command').click()
    check(
      'Manual fallback stops waiting and copies a fixed command',
      operations.at(-1).kind === 'stopPairing' &&
        (await page.evaluate(() => window.logCopy)) === '~/.local/bin/claude auth login',
    )
    await button('Check again').click()
    await visible('Checking login…')
    await finish('claude', 'signedOut')
    await visible('Not signed in')
    await button('Back').click()
    await button('Sign in to Claude Code').click()
    await visible('Waiting for sign-in')
    state.pairing.claude = { phase: 'signInTimeout', since: Date.now() }
    await refresh()
    await visible('Sign-in expired')
    await button('Back').click()
    await button('Sign in to Claude Code').click()
    await visible('Waiting for sign-in')
    await button('Continue with Codex instead').click()
    await visible('Codex is ready')
    check(
      'Skipping Claude cancels the pending sign-in and keeps Codex',
      operations.at(-1).kind === 'stopPairing' && state.tools[0].signedIn,
    )
    await button('Sign in to Claude Code').click()
    await visible('Waiting for sign-in')
    state.pairing.claude = { phase: 'confirming', since: Date.now() }
    await refresh()
    await visible('Checking login…')
    check(
      'The CLI exit alone does not connect an account',
      !state.tools[1].signedIn && (await button('Checking…').isDisabled()),
    )
    await finish('claude', 'connected')
    await visible('Both tools are ready')
    await snap('tools-both')
    await button('Manage Claude Code').click()
    await button(/^Claude history reader/).waitFor()
    await page.getByText('Monitoring & removal').click()
    check(
      'Hook preview and removal stay available in tool details',
      (await button('Preview hooks').isEnabled()) &&
        (await button('Removal').isEnabled()) &&
        (await button('Forget').isEnabled()),
    )
    await button('Back').click()
    Object.assign(state.tools[0], { signedIn: false, state: 'signedOut' })
    await refresh()
    await visible('Claude Code is ready')
    await button('Sign in to Codex').click()
    await visible('Waiting for sign-in')
    await page.keyboard.press('Escape')
    await visible('Claude Code is ready')
    check(
      'Escape cancels a Codex sign-in and returns to the connected tool',
      operations.at(-1).kind === 'stopPairing',
    )
    for (const t of state.tools)
      Object.assign(t, {
        installed: false,
        signedIn: false,
        state: 'missing',
        location: null,
        version: null,
      })
    await refresh()
    await button('Find coding tools').click()
    await button('Find').click()
    await visible('Login not checked')
    await button('Back').click()
    await button('Check Codex').click()
    await visible('Checking logins…')
    assert.deepEqual(operations.at(-1), { kind: 'checkLogins', tools: ['codex'] })
    await finish('codex', 'connected')
    await visible('Codex is ready')
    check(
      'A single installed tool can be checked independently',
      await button('Find recent projects').isEnabled(),
    )
    // Same screen with native Windows executable names, two signed-out accounts,
    // and a return after an account change. No subprocess is launched here.
    state.platform = 'windows'
    for (const t of state.tools)
      Object.assign(t, {
        installed: true,
        supported: true,
        signedIn: false,
        state: 'signedOut',
        location: 'C:\\Tools\\' + t.tool + '.exe',
      })
    await refresh()
    await visible('Sign in to either tool to continue.')
    check(
      'Both signed-out tools offer explicit sign-in without project access',
      (await row('codex').getByRole('button', { name: 'Sign in to Codex' }).isEnabled()) &&
        (await row('claude').getByRole('button', { name: 'Sign in to Claude Code' }).isEnabled()) &&
        !(await button('Find recent projects').count()),
    )
    await row('claude').getByRole('button', { name: 'Sign in to Claude Code' }).click()
    await visible('Waiting for sign-in')
    await page.getByText('Use Terminal instead').click()
    await button('Stop waiting and show command').click()
    await visible('claude auth login')
    await button('Back').click()
    await row('codex').getByRole('button', { name: 'Sign in to Codex' }).click()
    await visible('Sign in to Codex')
    state.pairing.codex = { phase: 'signInFailed', since: Date.now() }
    await refresh()
    await visible('Sign-in incomplete')
    await page.getByText('Use Terminal instead').click()
    await visible('codex login')
    await button('Check again').click()
    await visible('Checking login…')
    state.mode = 'welcome'
    state.tools = []
    state.pairing = {}
    await refresh('pair-locked')
    await button('Open personal workspace').waitFor()
    await visible(/Account changed. Workspace locked/)
    check(
      'An account change closes Quick Pair and returns to the locked workspace',
      !(await page.locator('dialog[open]').count()),
    )
    assert.deepEqual(errors, [])
    assert.deepEqual(external, [])
    console.log(
      'TOOL_UI compact=5 wide=2 edge_px=0 found=2 verified=1 signed_out=1 timeout=1 copy_filtered=1 clear=1 disabled=1 requests=0 errors=0',
    )
    console.log(
      'PAIR_UI batch=1 early_project=1 late_preserved=1 fallback=1 cancelled=1 reverified=1 both=1 single=1 windows_paths=1 lock=1',
    )
  } finally {
    await page.close()
  }
  await checkDiscovery({ context, base, report, check, inspect })
}
