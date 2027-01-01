# Choosing projects

Vibemon reads sessions only for folders you select. Nothing is read from a folder until it is ticked, and unticking it deletes what was kept for it.

## First run

1. **Choose projects** lists folders that have Claude Code or Codex sessions inside the look-back period, with the session count and the last time. The list comes from file names and times; no conversation is opened to build it.
2. Tick the folders to follow. **Add another folder** opens the system folder picker for one that is not listed. Network shares are refused.
3. Choose the sources (Claude Code, Codex) and how far back to read: 7, 30 or 90 days.
4. Vibemon reads the selected folders and shows the first project it found.

Return later through **Projects → Manage folders** or **Settings → Project folders**.

## Where sessions come from

- Claude Code: `projects` under every `.claude` or `.claude-*` folder in your home folder, or under `CLAUDE_CONFIG_DIR` when it is set.
- Codex: `sessions` and `session_index.jsonl` under every `.codex` or `.codex-*` folder, or under `CODEX_HOME` when it is set.

Several tool homes on one computer are read together. Vibemon cannot tell which account wrote a session. If two people share a folder on one user account, both people's sessions appear.

These file formats are not a published contract. A row Vibemon does not recognize is skipped. After a tool update, counts can drop until the reader is updated; the original files are never changed.

## What Vibemon does not do

It does not read the login files of Claude Code or Codex, install hooks, or approve requests. It starts one of them only to write posts, after you agree, and to draw a box when you ask for one. It changes one thing in their settings: it adds the command `/vibemon` and its connection `vibemon-plugin` when the first setup is finished. A switch in Settings takes it out for good. Existing hooks from other tools keep working untouched.

Use local project folders on native macOS or Windows. WSL homes and UNC shares are not supported.
