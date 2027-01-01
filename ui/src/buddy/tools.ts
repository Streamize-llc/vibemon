import { tr } from '../i18n'
import { I, inlineMark } from '../art'
import { E, S } from '../kit'
import { projects, toolKeys } from '../views'
import { commandOn } from '../board/workshop'
import { badge, chip, cta, group, ink, notice, row, seg, toggle } from './kit'

export type Binding = {
  project: number
  tool: number
  kind: number
  status: 'linked' | 'conflict' | 'expired' | 'paused'
  expires: number
  grants: number[]
  hours: number
}
export const tools = {
  linked: [] as Binding[],
  kind: 0,
  targets: [] as number[],
  folders: [] as number[],
  grants: [1, 2],
  lifetime: 1,
  warning: '',
  binary: '',
}
export const coding = ['Claude Code', 'Codex']
const labels = () => [
  [
    tr('Handoff command'),
    'hand',
    '/vibemon handoff',
    tr('Save the result and next steps when you invoke the command in the project.'),
  ],
  [
    tr('MCP connection'),
    'link',
    tr('When an agent picks up your work'),
    tr('Read only selected summaries on this computer. No files, actions or social posting.'),
  ],
  [
    tr('Event hooks'),
    'pulse',
    tr('When you need faster updates'),
    tr('Signal an update to the local reader. No prompts, code or external transmissions.'),
  ],
]
/** The one command sums up a session in every project, and it comes with the
 * first setup. Putting it into a single project is offered to those who
 * switched it off, and stays where that was done. */
const offered = () => {
  const everywhere = commandOn() || S.R.setup < S.R.done
  return labels().flatMap((l, i) => (i || !everywhere || tools.linked.some((b) => !b.kind) ? [[i, ...l] as const] : []))
}
export function extensions() {
  return (
    group(
      tr('Optional connections'),
      offered()
        .map(([i, name, ic, desc]) => {
          const on = tools.linked.some((b) => b.kind === i && b.status === 'linked')
          return row(
            'extension:' + i,
            ic,
            name,
            desc,
            chip(on ? tr('Connected') : tr('Optional'), on ? 'ok' : '') + I('right'),
          )
        })
        .join(''),
    ) +
    notice(
      tr(
        'You can see progress and post ideas using only local records. These connections are optional.',
      ),
    ) +
    group(
      tr('Learn more'),
      row(
        'compareTools',
        'layers',
        tr('What can these connections read?'),
        tr('Access, permissions and removal'),
      ),
    )
  )
}
export const compareTools = () =>
  offered()
    .map(([, name, ic, , desc]) => row('', ic, name, desc))
    .join('')
export function begin(kind: number) {
  const old = tools.linked.filter((b) => b.kind === kind && b.status !== 'paused')
  tools.warning = ''
  tools.binary = ''
  tools.kind = kind
  tools.targets = old.length
    ? [...new Set(old.map((b) => b.tool))]
    : S.R.settings.sources.flatMap((on, i) => (on ? [i] : [])).slice(0, 1)
  tools.folders = old.length
    ? old.map((b) => b.project)
    : eligible()
        .slice(0, 1)
        .map((p) => p.id)
  tools.grants = old[0]?.grants?.length ? [...old[0].grants] : [1, 2]
  tools.lifetime = Math.max(0, [24, 168, 720].indexOf(old[0]?.hours || 168))
}
const eligible = () => projects().filter((p) => tools.targets.some((t) => supports(p.id, t)))
function supports(id: number, t: number) {
  const p = projects().find((p) => p.id === id)
  if (!p || !S.R.settings.sources[t]) return false
  const f = S.R.found.find((f) => f.path === p.path)
  return !!(f && (t ? f.codex : f.claude)) || p.sessions.some((s) => s.tool === coding[t])
}
export function request() {
  const { kind, targets, folders, grants, lifetime } = tools
  return {
    kind,
    grants: kind === 1 ? grants : [],
    hours: [24, 168, 720][lifetime],
    links: folders.flatMap((project) =>
      targets.filter((t) => supports(project, t)).map((tool) => ({ project, tool })),
    ),
  }
}
const paths = [
  [
    '.claude/skills/vibemon/SKILL.md',
    '.agents/skills/vibemon/SKILL.md · .agents/skills/vibemon/agents/openai.yaml',
  ],
  ['.mcp.json', '.codex/config.toml'],
  ['.claude/settings.local.json', '.codex/hooks.json'],
]
const names = () => [tr('Project list'), tr('Progress'), tr('Handoff'), tr('Work summary')]
export function accessForm(review = false) {
  const { kind, targets, grants, lifetime } = tools
  const [name, ic, desc, about] = labels()[kind],
    list = eligible()
  tools.folders = tools.folders.filter((id) => list.some((p) => p.id === id))
  const old = tools.linked.filter((b) => b.kind === kind)
  const blocked = old.filter((b) => b.status === 'conflict'),
    present = old
  const plan = request()
  const form =
    group(
      tr('Coding tools to read'),
      coding
        .map((tool, i) =>
          toggle(
            'toolPick:' + i,
            inlineMark(tool),
            tool,
            kind === 0 ? (i ? '$vibemon handoff' : '/vibemon handoff') : '',
            targets.includes(i),
            true,
            !S.R.settings.sources[i],
          ),
        )
        .join(''),
    ) +
    group(
      tr('Projects'),
      list
        .map((p) =>
          toggle(
            'folderPick:' + p.id,
            badge(p, ink(p)),
            E(p.name),
            E(p.path),
            tools.folders.includes(p.id),
            true,
          ),
        )
        .join('') || row('pref:projects', 'folder', tr('No records found'), tr('Select a project')),
    ) +
    (kind === 1
      ? group(
          tr('Read-only access'),
          toolKeys
            .map((k, i) => toggle('grantPick:' + i, 'code', names()[i], k, grants.includes(i), false))
            .join(''),
        ) + group(tr('Access expires'), seg('toolLife', [tr('1 day'), tr('7 days'), tr('30 days')], lifetime))
      : '')
  const retired = old.filter((b) => !plan.links.some((l) => l.tool === b.tool && l.project === b.project))
  const changeList = plan.links
    .map((l) =>
      row(
        '',
        ic,
        E(list.find((p) => p.id === l.project)?.name) + ' · ' + coding[l.tool],
        E(paths[kind][l.tool]),
      ),
    )
    .join('')
  const removed = retired
    .map((b) =>
      row(
        '',
        'x',
        E(projects().find((p) => p.id === b.project)?.name || tr('Project')) + ' · ' + coding[b.tool],
        E(paths[kind][b.tool]),
      ),
    )
    .join('')
  const check =
    group(tr('Review changes'), changeList) +
    (removed ? group(tr('Disconnect'), removed) : '') +
    (kind === 1
      ? notice(
          grants.map((i) => names()[i]).join(' · ') +
            ' · ' +
            [tr('1 day'), tr('7 days'), tr('30 days')][lifetime],
          'clock',
        )
      : '') +
    (kind !== 0 && tools.binary ? row('', 'display', tr('Local executable'), E(tools.binary)) : '') +
    notice(
      tr('Review the project files before committing. Your coding tool may ask you to trust the connection.'),
      'shield',
    )
  const danger = blocked.length
    ? notice(tr('An existing configuration was found. Vibemon will not overwrite it.'), 'alert')
    : ''
  const body =
    notice(about, ic) +
    (review ? check : form) +
    danger +
    (tools.warning ? notice(E(tools.warning), 'alert') : '')
  const footer =
    (review
      ? cta('toolEdit', tr('Back'), false, 'pale')
      : present.length
        ? cta('toolRemove', tr('Disconnect'), false, 'pale')
        : cta('close', tr('Cancel'), false, 'pale')) +
    cta(
      review ? 'toolApply' : 'toolCheck',
      review ? tr('Apply changes') : tr('Review changes'),
      !!(review && tools.warning) || !plan.links.length || (kind === 1 && !grants.length),
    )
  return { name, desc, body, footer }
}
