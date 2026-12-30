# Portable data contracts · v1

The files under [contracts/v1](../contracts/v1) are JSON Schema draft 7. The [examples](../contracts/fixtures) are synthetic. These shapes cover the local hook packet, evidence report and approved post and receipt boundary. They are separate from authentication, internal queues and service credentials.

| File | Boundary | Required behavior |
| --- | --- | --- |
| `packet.schema.json` | Relay to local desktop | Validate size, scope, epoch, event age and known fields. A packet cannot carry a command or approval. |
| `report.schema.json` | User-selected local measurement | Bind the exact revision. Check the result kind and numeric limits before suggesting copy. |
| `request.schema.json` | VibeMon gateway | Bind the approved body, attachment, account, channel and versions. A changed message needs a new approval. |
| `response.schema.json` | Server receipt | Keep accepted, uncertain, confirmed and link-pending outcomes separate. Omit unavailable metrics. |

## Local measurement

Export a small JSON file in the permitted project. Replace the sample commit with the current full revision. Use your own measured data. Duration fields are milliseconds.

```json
{
  "schema": 1,
  "commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "result": { "kind": "timing", "before": 1200, "after": 380 }
}
```

The client verifies format, bounds, revision and file identity. It cannot authenticate how a measurement was made. A report cannot claim a deployment. Changes or removal can withdraw the evidence. Retain the original test procedure outside the client.

Usage imports are optional. The parser accepts known Codex usage update records and Claude OTLP JSON request events with an existing unambiguous session. It does not enable telemetry in either tool. Avoid exporting prompts or headers. Missing counters stay unknown.

## Compatibility

Run `npm run check:contracts` for a drift check. Use `node scripts/contracts.mjs --write` only for a reviewed change. Run `npm test` to exercise strict unknown-field rejection, real serialized client objects and synthetic CLI processes. Version a breaking change explicitly. Clients must reject an unsupported state and retain the local draft. A response loss must lead to an existing-request lookup.
## Optional Codex review export

The session detail view accepts a minimized JSON export from a Codex App Server client you already control. It does not attach to a terminal, start a thread or respond to a request. A normal Codex CLI installation does not automatically produce this file. A session must already have an observed prompt in the selected project and be authorized for live activity.

Use `schema: 1`, one `streamId` of 64 lowercase hexadecimal characters unique to the transport, and at most 512 `notifications` from a single thread. Use epoch milliseconds for timestamps. Only the field subset below is allowed. Omit command text, paths, inputs, secrets and verdicts. File-change and permissions requests use the same reduced fields. A resolution must include its matching request in this export. Order and replay are handled locally.

```json
{
  "schema": 1,
  "streamId": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "notifications": [
    {"method": "item/commandExecution/requestApproval", "id": 7, "observedAt": 1800000000100,
      "params": {"threadId": "sample", "turnId": "turn", "itemId": "tool", "startedAtMs": 1800000000000}},
    {"method": "serverRequest/resolved", "observedAt": 1800000000300,
      "params": {"threadId": "sample", "requestId": 7}}
  ]
}
```

The [Codex App Server notification](https://developers.openai.com/codex/app-server/) indicates that a request closed or cleared. It cannot establish that the user granted permission. Hook-only observations are kept distinct. An anonymous hook prompt may be matched to one unambiguous tool completion by a session-scoped fingerprint. Ambiguous prompts remain for review until a lifecycle event or timeout. [Codex hook inputs](https://developers.openai.com/codex/hooks/) · [Claude hook inputs](https://code.claude.com/docs/en/hooks).

When present, a Claude `prompt_id` is hashed in the project, provider and session scope. An older prompt's late completion cannot close a newer review. A session-wide end without a prompt identifier can still close the session. See the [Claude hook reference](https://code.claude.com/docs/en/hooks).

For the installed-tool fixture the Codex request reports 53 input tokens including six cached tokens and nine output tokens. The independent [Claude telemetry export](https://code.claude.com/docs/en/monitoring-usage) reports 43 ordinary input, four cache creation, six cache reads and nine output. Each totals 62 synthetic tokens. Reimporting the same observation cannot increase the total. Telemetry requires both a live or selected session and permission. These fixed values come from the local responder.

## Synthetic compatibility samples

The [hook cases](../contracts/fixtures/hooks) describe the input subset that the relay consumes. The Rust harness supplies per-case synthetic session IDs, a Codex turn where relevant and deterministic receiving times. It replays concurrent sessions forward, reversed and repeated. Claude 2.1.347 is a compatibility baseline for the common lifecycle. The 2.1.351 fixture adds compaction, child completion, late notifications, classifier denial and failure cases. These differences describe test coverage. They do not assert when a vendor first shipped an event. The Codex 0.177.4 set covers a missing exit code and a retried model request. Unknown versions require a separate, isolated tool check.
