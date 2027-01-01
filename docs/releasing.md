# Releasing and updates

Official builds are made in a private repository that holds the signing keys and receives the same source. This repository runs the checks and has no secrets. The rest of this page is for the people who make releases.

How a version reaches people, how the app updates itself, and when an update is required. `scripts/release.mjs` does each step and refuses the ones this policy rules out.

## Policy

| Rule | Why |
| --- | --- |
| Release numbers are `X.Y.Z` with no suffix. Patch for fixes, minor for features, major when stored data or a server contract changes incompatibly. | The app refuses other numbers. A suffix would compare in surprising ways. |
| A version is built once from its tag. Tags are never moved or reused, and a version is never published twice. | Every computer that has `X.Y.Z` has the same bytes. |
| There is one channel, `stable`. | Test builds stay on the tester's computer. |
| New versions spread in stages: 10 %, then 50 % about two days later, then 100 % after two more quiet days. | A bad build reaches few computers before it is stopped. |
| "Check now" in the app skips the stages, and so does a required update. | A person who asks gets the newest version. |
| Nothing is rolled back. A bad version is withdrawn and fixed with the next patch. | The app never installs an older version over a newer one. |
| A minimum version (a required update) is set only for: an exploitable security fix, a server or account protocol that no longer accepts the old version, or a stored-data change an old version would damage. Never for features. | A required update stops people mid-work. |
| Raise the minimum only to a version that has been at 100 % for two days. It can never be above the version on offer. | Otherwise nobody could satisfy it. |

## What the app does

| Situation | Behaviour |
| --- | --- |
| Setting "Check and download automatically" on (default) | Checks 20 seconds after start, then every 6 hours (1 hour after a failure). If this computer is due for the new version, downloads it in the background and verifies it. The toolbar shows "Update ready", and the next time the window comes to the front a yellow screen offers the version once, with the first line of its `whatsnew.json` entry. "Maybe later" puts that version off; the toolbar button brings the screen back. The update is put in place on "Update now", or when Vibemon quits (menu, tray, Dock, Cmd+Q, shutting down), and opens next time. |
| Setting off | No automatic network request. Settings → Update → "Check now" checks once and offers "Download and restart". |
| Required update (this version is below the minimum) | One notification. The work window and the menu bar window show only the yellow "You need to update" screen with quit and update. Every change, every reading of session files, reminders and posting wait. Signing out and disconnecting an SNS account still work. The check runs even with the setting off, and the last minimum is remembered offline. |
| First run of a newer version | One screen with the lines `ui/src/whatsnew.json` has for it, in the language of the app, until "Continue to Vibemon". |
| Version withdrawn | A downloaded copy that is not installed yet is discarded at the next check. Installed copies stay until the next patch. |
| Draft being written by Claude Code or Codex | Installing waits until it is done. |
| `--smoke`, `--memory` and builds without a signed channel | Updates are off and the page says so. |

The request is a plain `GET` of `latest.json` with no cookies, identifiers or query. The staged rollout is decided on the computer: a random number saved in `update.json` next to the store, hashed with the version. Erasing data draws a new number. The packages come from the same address as the feed; the app follows no redirects and accepts no other origin.

Each package is verified before it is installed: the minisign signature must come from the public key built into the app, and the signed version must equal the announced one. A package cannot be swapped for an older signed one.

## One-time setup

1. **Updater key.** `npx tauri signer generate -w <key folder>/updater.key` with a password. Keep both files and the password outside the repository and in the password manager. Installed apps trust only this key: losing it means every computer must reinstall by hand.
2. **Feed address.** Builds keep it for good, so it never changes. Chosen on 2026-12-19: `https://updates.vibemon.dev/stable/latest.json`. The releases repository's Pages site has the custom domain `updates.vibemon.dev`, and the DNS for `vibemon.dev` (Squarespace Domains) needs `CNAME updates → streamize-llc.github.io`. Once a Pages site has a custom domain its `github.io` address redirects, and the app refuses redirects, so never build with the `github.io` address.
3. **Releases repository.** Create the public, empty repository named in `packaging/releases/config.json`, then run `node scripts/release.mjs init --endpoint <feed address>`. It adds the site builder, the Pages workflow and an empty channel, and turns Pages on. Then run `node scripts/release.mjs readme` (try `--dry-run` first): it copies `README.md`, `docs/README.ko.md`, `PRIVACY.md` and the pictures they show to that repository in one commit, leaving out the parts between `<!-- source-only:start -->` and `<!-- source-only:end -->`, and sets its description and topics. Run it again whenever those files change.
4. **Source repository settings** (Settings → Secrets and variables → Actions):
   - secrets `TAURI_SIGNING_PRIVATE_KEY` (the key file's contents) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
   - variables `CREW_UPDATER_PUBKEY` (the `.pub` file's contents) and `CREW_UPDATER_ENDPOINT`
   - variable `VIBEMON_ERRORS_DSN` for the desktop error project. Official builds require the public, write-only DSN. Keep the value out of source control. Local builds with no DSN and the isolated demo send no diagnostics.
   - optional macOS signing: secrets `APPLE_CERTIFICATE` (base64 of the Developer ID `.p12`), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`; for notarization either `APPLE_API_ISSUER`, `APPLE_API_KEY` and `APPLE_API_PRIVATE_KEY` (an App Store Connect key with the Developer role, preferred) or `APPLE_ID`, `APPLE_PASSWORD` (app-specific) and `APPLE_TEAM_ID`. Only the Account Holder can create a Developer ID certificate.
   - optional Windows signing: variable `WINDOWS_SIGN_COMMAND` (Tauri `signCommand`, `%1` is the file) and the secrets that command needs, such as `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID`
5. Keep write access to the releases repository to the owner. On the free plan a private repository has no protected environments, so anyone who can push a tag can make a draft; only `publish` reaches users.

## Each release

1. `node scripts/release.mjs version X.Y.Z` sets `package.json`, `package-lock.json`, `tauri.conf.json`, `Cargo.toml` and `Cargo.lock`, and opens a changelog entry.
2. Write the entry in plain English for the person using the app; the app shows it as the release notes. To correct it after the version is out, edit it here and run `node scripts/release.mjs notes`. Date the heading: `## X.Y.Z · 2026-12-20`. Then write one to four short lines for the version in `ui/src/whatsnew.json`, in English and Korean: the update screens show them, the first line before the update and all of them after it. They travel in the feed as `words`, which versions before 0.9.0 ignore.
3. `npm run check`, `npm run notices` (it needs the packages of all three targets: `cargo fetch --locked`) and `node scripts/release.mjs check`. Commit, `git tag vX.Y.Z`, push the branch and the tag.
4. The `Release build` workflow runs every check, builds Apple Silicon, Intel Mac and Windows x64, signs the update packages and leaves them, with one manifest per target, in a draft release.
5. `CREW_UPDATER_PUBKEY="$(cat <key folder>/updater.key.pub)" node scripts/release.mjs publish X.Y.Z` downloads the draft, checks every hash, signature and signed version again, copies the files to the public repository and offers the version to 10 %. It refuses builds that are not signed for the operating system unless `--allow-unsigned` is given.
6. `node scripts/release.mjs status` until it prints `"current":true`. GitHub Pages can take a few minutes and caches for up to ten.
7. `node scripts/release.mjs rollout 50`, later `rollout 100`.
8. Bring the public source up to date. Releases are built in a private copy of this repository, because the signing keys live there; [Streamize-llc/vibemon](https://github.com/Streamize-llc/vibemon) gets the same files as one commit on top of its own history. Take over anything merged there first, so that the copy does not undo it. `npm run test:scope` has to report no findings.

## Without the private repository's runners

The same release can be made by hand when the private repository can't run its workflow. Steps 1 to 3 and everything from step 5 on stay as they are. Step 4 becomes:

1. Put the release's files on a branch of the public repository and start `Desktop verification` there with the input `package`: the five variables of the source repository settings as JSON in base64. It runs every check on both systems, and builds the Windows installer without any key.
2. On the Mac that holds the keys, with the variables and secrets of `release.yml` in the environment, run `node scripts/release.mjs build --target <target> --out <folder>` for `aarch64-apple-darwin` and `x86_64-apple-darwin`.
3. `gh run download <run> -n release-x86_64-pc-windows-msvc -D <folder>`, then `node scripts/release.mjs sign <folder>`. Take the package only from a run you started on that branch.
4. `node scripts/release.mjs draft <folder> --tag vX.Y.Z`.

The signing keys never leave that Mac.

## When something goes wrong

| Command | Effect |
| --- | --- |
| `rollout 0` | No new automatic downloads. "Check now" still finds it, and computers that already downloaded it install it when they quit. |
| `pause` | Withdraws the current version and offers the previous one. Downloaded copies are discarded. Then publish a fixed patch. |
| `minimum X.Y.Z` / `minimum none` | Sets or removes the required version. |

## Operating system signing

The update signature and the operating system's signature are separate. The first is required for every release. The second is what `publish` checks before stable.

Without a Developer ID, the Mac bundle gets an ad hoc seal. The first install then needs right-click → Open, and because the app keeps its store key in the Keychain, macOS asks again for Keychain access after each update. Without a Windows certificate, SmartScreen warns on the first install. Updates still install in both cases; use `--allow-unsigned` only for a test channel or an explicit owner decision.

## Files

| Path | Role |
| --- | --- |
| `src-tauri/src/updates.rs` | Feed and package transport, policy, rollout, signature and version checks |
| `src-tauri/src/upgrade.rs` | Schedule, download, install on restart or quit, required-update hold |
| `scripts/release.mjs` | Version, check, build, draft, publish, rollout, pause, minimum, status, init, readme |
| `scripts/stage-relay.mjs` | Builds the two programs that go into the app next to its own, `vibemon-relay` and `vibemon-terminal`. On Windows they carry the parts of Visual C++ they use |
| `packaging/windows/installer.nsh` | What the Windows installer does on top of Tauri's: it moves a `vibemon` that is open in a terminal aside, and removes the command with the app |
| `.github/workflows/release.yml` | Tag → checks, signed builds, draft release |
| `.github/workflows/verify.yml` | The checks; on request also the Windows installer, for signing elsewhere |
| `packaging/releases/site.mjs`, `pages.yml` | Copied into the releases repository; builds the feed and the download page |
| `packaging/releases/config.json` | Repository names, channel, how many versions stay on the site, first rollout share |
