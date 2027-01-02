# Checks

What each command proves and what it does not. macOS on Apple Silicon and Windows x64 are the two systems every change is checked on. Intel Mac builds are made for each release. Windows on ARM and WSL are not tried.

## Local checks

| Command | Checks | Limits |
| --- | --- | --- |
| `npm run test:scope` | Client files, index, local objects, refs and tags, suspicious paths and common secret patterns | No hosted logs, access audit, guarantee of secret discovery or rights clearance |
| `npm run build` | TypeScript and production assets | No native host |
| `npm run lint` | Staging of the relay and the terminal program, Rust formatting and strict Clippy | Current target only. `cargo clippy --target x86_64-pc-windows-gnu --workspace --all-targets` reads the Windows code on a Mac, after `node scripts/stage-relay.mjs x86_64-pc-windows-gnu` |
| `npm test` | Production screens, Cargo tests, app surface checks | No personal account or live provider |
| `npm run test:e2e` | Chrome driving every screen through an isolated bridge into the same Rust state rules, with invented projects: composer, tones, undo, cover image, copy, project and session pages, corrections, palettes, card image, first-run sheet, menu bar window, smallest window, and axe rules on each | Browser emulation cannot replace a native tray, screen reader or real monitor |
| `npm run check` | Scope, build, lint, core tests and browser checks, including the update page, pill, required-update sheet in both windows and the release tooling contract (signature verification, channel rules, feed shape) | No packaging or deployment |
| `npm run package` | The unsigned app or installer | No signing, notarization or publication |
| `npm run test:native` | Native webview sign-in, four setup steps, three invented projects, both channel drafts, card rendering, a drawing from a coding tool photographed by the real webview, the records a terminal asks for read by the hidden window, tray, windows and isolation | Requires a logged-in desktop session and a built app |
| `node tests/platform/smoke.mjs <installed-executable>` | The same on an installed Windows app with WebView2 | Requires an isolated Windows test machine |
| `node tests/platform/smoke.mjs <executable> --programs` | Opens no window: the relay and the terminal program start, are of this version, say what is missing without the app, and need no library Windows does not have | Not the app itself |
| `cargo run --release -p buddy --example probe -- 6` | Reads this computer's real Claude Code and Codex history for the six most recent folders and prints counts and timings only. Confirms no home path survives masking. | Prints nothing from the sessions unless `--show` is given. Never paste that output anywhere. |
| `cargo run -p vibemon-desktop --example picks -- claude /path/to/a/project` | Asks your own Claude Code or Codex for the proposals of a week about that project, through the code the app uses, and prints them. | Reads the session records of that folder and uses your plan. Nothing is kept or posted. |
| `cargo run -p vibemon-desktop --example studio -- claude /path/to/a/project offer.json` | Has a real session of your own coding tool make one piece from start to finish with the tools of the app. | Uses your plan, works in that project, which the tool has to trust already, and runs a browser without a window. `VIBEMON_TRIAL` names where the files go; keep it outside the checkout. Takes from ten minutes to an hour. Nothing is posted. |

`--demo` starts at sign-in for an interactive walkthrough. Choose the local workspace. `--smoke` checks the same invented sample in `src-tauri/src/sample.rs` and exits. It opens no store and discovers no history folders, and the test asserts both. The browser suite writes a picture of each screen and `report.json` under `artifacts/ui`. Keep that folder out of Git.

The browser suite has fourteen parts (`window`, `content`, `intro`, `facts`, `week`, `apps`, `pace`, `lay`, `market`, `near`, `self`, `english`, `tool`, `terminal`). `self` runs what the built app checks about itself (`ui/src/smoke.ts`) without a window: run it after moving a page or a button. `E2E_PART=<part>` runs one, so they can run side by side. `E2E_PLATFORM=windows` draws the Windows screens and `E2E_FONT=wide` draws plugin pages in letters as wide as those of Windows. `E2E_WEBKIT=<path of a Playwright WebKit>` draws with the engine the Mac app uses. Run the `market` and `tool` parts with it after changing a plugin page or the helper in it: that engine says only "Script error." of a page in a closed frame, and a native select box is 21px high there and looks right in Chrome. `E2E_CHROME=1` draws with the installed Chrome, which is what GitHub's runners use, and `E2E_FONT=none` draws as on a computer without Pretendard. `node tests/e2e/dots.mjs` knows `E2E_FONT`, `E2E_WEBKIT` and `E2E_CHROME` as well. Run the `market` part and that one with both before pushing: that Chrome keeps the pages of plugins in a process of their own, where one that is out of sight hears late of a new width and gets no resize event. `SCREENS_WEBKIT` does the same as `E2E_WEBKIT` for the pictures `scripts/screens.mjs` takes.

Rust tests in `crates/buddy` cover the readers for both tools with invented session files in temporary folders, masking of home paths, e-mail addresses and credential shapes, command classification, summary and draft rules, length limits, retention, and every action a screen can send.

The earlier engine keeps its own tests: `npm run test:readers` and the contract tests under `tests/contract`. `npm run test:installed` and the files it imports under `tests/e2e` (`installed.mjs`, `setup.mjs`, `recent.mjs`, `contrast.mjs`) drove the previous interface and no longer match the app. They are not part of `npm run check` and should be removed or rewritten before they are relied on.

### Plugins made in a coding tool

`node scripts/proof.mjs <out folder> <page.html>…` photographs pages the way a coding tool gets to see them. To go the whole way with the real tools, build a development app (`npm run build && node scripts/desktop.mjs build --debug --no-bundle`) and start it with a home folder of its own, so that it reads and changes nothing of yours: `HOME=/tmp/vt CREW_WORKSHOP_TRIAL=shown target/debug/vibemon-desktop --demo` (`hidden` puts its window away, as when only the menu bar is there). `target/debug/vibemon-desktop --vibemon-plugin`, started with the same `HOME`, is the server to give to Claude Code (`--mcp-config`) or Codex (`-c mcp_servers…`). The path of the home folder has to be short: a socket's name has a limit of about 100 letters. A shipped app has no such run.

What the switch in the settings does to the tools themselves is checked in throwaway settings folders with `CREW_TRY_TOOLS=<empty folder> CREW_TRY_BINARY=<app> cargo test -p vibemon-desktop --lib real_tools -- --ignored`. On Windows the pipe, the settings and the photographs are checked by the tests and by `npm run test:native`; the two tools themselves are not started there.

### Plugins in a terminal

The app answers the command `vibemon` over this computer's private socket. `cargo test -p vibemon-desktop --lib terminal` goes the whole way over a real socket with an app that has no windows: every state, many terminals at once, a slow or reloading window, and clients that send too much, too slowly or nonsense. `cargo test -p vibemon-desktop --test terminal` puts the real program at the other end, in a terminal nobody sees: the wall follows the board and the app's state, two terminals write on one list, an app starts while the last one is still leaving, and a script gets all fifteen as words. It builds the program first and runs on macOS only. The command itself is made, moved and removed in temporary folders with a stand-in for the person's shell. The `terminal` part of the browser suite checks the switch and draws what a terminal is given with the shared engine. `cargo test -p vibemon-terminal` starts the real program against a stand-in for the app: in a hidden terminal on a Mac (`pty`), and on both systems without one (`once`). In CI on Windows the same tests go over the pipe and run the `.cmd` file, and `packaging/windows/test-install.ps1` opens the program in two console windows, installs over both and removes everything. What the Windows consoles draw is not looked at there.

### Looking at your own history

`npm run check` uses invented projects only. To see how the screens hold up with real sessions, build a report from this computer and draw it in a browser. Both steps stay on the computer.

```sh
cargo run --release -p buddy --example probe -- 8 --report /path/outside/the/checkout/report.json
node tests/e2e/own.mjs /path/outside/the/checkout/report.json /path/outside/the/checkout/pictures
```

The report and the pictures hold real project names and masked session text. Keep them outside the checkout and delete them afterwards.

## By hand, before a release

- Real VoiceOver and Narrator, reduced motion, high contrast and 100 to 200 percent scaling.
- Several monitors, a screen with a cutout, a hidden tray and a restart of Explorer.
- Sleep and resume, launch at login, a second user on the same computer, and removal of the app.
- An update from the previous release: found, downloaded, put in place on Cmd+Q, on quitting from the Dock and the tray, and on "Update now", with the store kept.
- Closing either window with a typed draft in it.

The browser suite runs axe with the WCAG 2.2 AA rule set on every screen and one dark palette. The other palettes, focus order and assistive technology are checked by hand.
