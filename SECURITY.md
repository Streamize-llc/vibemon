# Reporting a security concern

Please do not open a public issue. Use **Security → Report a vulnerability** in this repository. Only the maintainers see it.

Send the build number, OS family, affected boundary, expected result and minimal reproduction using invented data. Exclude personal paths, account IDs, credentials, crash dumps, provider responses, session content and unpublished posts. Do not demonstrate a finding by publishing a post or probing another account.

If a secret was exposed, stop using the affected connection, revoke or replace the credential with the issuing service, and notify the maintainer privately. Removing a file does not revoke a credential. Keep the workspace locked until the incident is understood.

## Boundaries to preserve

- Treat hook events, checked-out projects, tool output, model suggestions and network responses as untrusted inputs. No relay event may run a command, approve an operation or publish.
- Use OS-owned executable and manual folder pickers. Resolve a recent-project choice from a short-lived, provider-bound list using a random identifier. Reject arbitrary paths, stale sessions and changed directory identities. Never run repository scripts or follow unapproved worktrees. A selected CLI, Node installation or SDK executes with the user's privileges. Choose only installations you trust. The selection checks do not authenticate their publisher.
- A local user session, its OS credential store and its installed tools are trusted. Protection against another process running as the same user, a compromised host or an administrator is limited.
- Only Tellscene may perform social OAuth. Keep provider secrets, signing keys and server credentials out of client builds, logs, tests and pull requests.
- Record a send intention before sending. Check an uncertain result by its existing identifier. A timeout is never proof that a post failed.

## Releases

Official builds are made from version tags by a separate, protected process. The macOS app is signed and notarized by Apple, and the app installs an update only when its signature matches the key built into it. The Windows installer is not signed by a publisher yet. No secret is ever given to a pull request.
