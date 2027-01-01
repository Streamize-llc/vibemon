# Contributing

Thank you for looking. Bug reports, small fixes and new plugins for the market are the easiest things to take in. For anything larger, open an issue first and say what you want to change and why, so that nobody writes a week of code that does not fit.

## Before you start

1. Follow [Build from source](README.md#build-from-source). A build of your own opens without an account and keeps everything on your computer.
2. Use invented data and temporary folders. `--demo` shows the app with three made-up projects and touches nothing of yours. Never put real sessions, paths, account names or screenshots of them in an issue or a pull request.
3. Rules live in Rust (`crates/buddy`), screens in TypeScript (`ui`), and differences between macOS and Windows in the platform code. A change has to mean the same thing on both.

## What a change needs

- `npm run check` passes. It builds, lints, runs every Rust and contract test and drives each screen in a browser. Say in the pull request which system you ran it on.
- A test that fails without the change.
- Every sentence on a screen in English and Korean (`ui/src/locales/ko.json`, `crates/buddy/locales/ko.json`, and `crates/terminal/locales/ko.json` for the command `vibemon`). If you do not write Korean, say so and we will add it. English is the first language of the app; many of the browser checks open the Korean screens on purpose, so that both keep fitting.
- If the app would read, keep or send something new, a change to [PRIVACY.md](PRIVACY.md) in the same pull request, and a way to say no to it.
- `cargo fmt --all` for Rust. For TypeScript and JavaScript follow the file you are in.

A new dependency needs a reason, a license that allows redistribution and an updated [notice review](THIRD_PARTY_NOTICES.md): `npm run notices -- --write`. The checks fail while the list of licenses is behind.

Contributions come in under the [Apache License 2.0](LICENSE), the license of this repository. The name, the character and the pictures are kept apart: see [TRADEMARKS.md](TRADEMARKS.md).

Found a security problem? Do not open an issue. Follow [SECURITY.md](SECURITY.md).
