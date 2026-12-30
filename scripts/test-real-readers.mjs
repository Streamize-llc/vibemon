// No user home, network or paid inference. Never relax this on systems
// without sandbox-exec: use the pure contract tests there.
import { execFileSync, spawnSync } from "node:child_process";
import {
  realpathSync,
  mkdtempSync,
  mkdirSync,
  writeFileSync,
  readFileSync,
  rmSync,
} from "node:fs";
import { join, dirname } from "node:path";
import { homedir } from "node:os";
import { randomUUID } from "node:crypto";
import { strict as assert } from "node:assert";
assert.equal(process.platform, "darwin");
function testRunner(pkg, target, suite) {
  const build = execFileSync(
    "cargo",
    [
      "test",
      "--locked",
      "-p",
      pkg,
      ...suite,
      "--no-run",
      "--message-format=json",
    ],
    { encoding: "utf8", maxBuffer: 16e6 },
  );
  const binary = build
    .trim()
    .split("\n")
    .map((s) => JSON.parse(s))
    .find((t) => t.executable && t.target.name === target)?.executable;
  assert(binary);
  return binary;
}
const provider = testRunner("crew-providers", "crew_providers", ["--lib"]);
const desktop = testRunner("vibemon-desktop", "local", ["--test", "local"]);
const dirs = ["node", "codex"].map((t) =>
  dirname(execFileSync("/usr/bin/which", [t], { encoding: "utf8" }).trim()),
);
dirs.push(join(homedir(), ".local/bin"));
const temp = realpathSync(mkdtempSync("/private/tmp/crew-reader-"));
const env = {
  HOME: temp,
  TMPDIR: temp,
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: "/dev/null",
  USER: "synthetic",
  LANG: "en_US.UTF-8",
  PATH: [...new Set(dirs), "/usr/bin", "/bin"].join(":"),
  CODEX_HOME: join(temp, ".codex"),
  CLAUDE_CONFIG_DIR: join(temp, ".claude"),
  DISABLE_TELEMETRY: "1",
  CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
};
const write = (file, data) => {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, data, { mode: 0o600, flag: "wx" });
};
const snapshots = new Map();
const jsonl = (path, rows) => {
  const text = rows.map((v) => JSON.stringify(v)).join("\n") + "\n";
  write(path, text);
  snapshots.set(path, text);
};
try {
  write(join(temp, ".synthetic-crew-test"), "offline");
  write(
    join(env.CODEX_HOME, "config.toml"),
    'cli_auth_credentials_store = "file"\n[analytics]\nenabled = false\n',
  );
  const date = new Date();
  date.setUTCMilliseconds(0);
  const stamp = date.toISOString();
  for (const excluded of [false, true]) {
    const cwd = join(temp, excluded ? "excluded" : "project with spaces");
    mkdirSync(cwd);
    const id = randomUUID(),
      turn = randomUUID();
    write(join(temp, excluded ? "denied-id" : "allowed-id"), id);
    const user = excluded ? "EXCLUDED_SESSION" : "Improve the image preview";
    const assistant = excluded
      ? "EXCLUDED_CONTENT"
      : "Look for the embedded preview first.";
    const base = {
      sessionId: id,
      cwd,
      version: "2.1.351",
      timestamp: stamp,
      isSidechain: false,
      userType: "external",
    };
    const one = randomUUID();
    jsonl(
      join(
        env.CLAUDE_CONFIG_DIR,
        "projects",
        cwd.replace(/[^a-zA-Z0-9]/g, "-"),
        id + ".jsonl",
      ),
      [
        {
          ...base,
          parentUuid: null,
          type: "user",
          uuid: one,
          message: { role: "user", content: user },
        },
        {
          ...base,
          parentUuid: one,
          type: "assistant",
          uuid: randomUUID(),
          message: {
            id: "unit-1",
            type: "message",
            model: "fixture",
            role: "assistant",
            content: [
              { type: "thinking", thinking: "SECRET_THINKING" },
              { type: "text", text: assistant },
              { type: "tool_use", name: "Tool", input: { arg: "SECRET_TOOL" } },
            ],
            stop_reason: "end_turn",
          },
        },
      ],
    );
    const event = (payload) => ({
      timestamp: stamp,
      type: "event_msg",
      payload,
    });
    const item = (role, text) => ({
      timestamp: stamp,
      type: "response_item",
      payload: {
        role,
        type: "message",
        content: [
          { type: role === "user" ? "input_text" : "output_text", text },
        ],
      },
    });
    jsonl(
      join(
        env.CODEX_HOME,
        "sessions",
        ...stamp.slice(0, 10).split("-"),
        "rollout-" +
          stamp.slice(0, 19).replaceAll(":", "-") +
          "-" +
          id +
          ".jsonl",
      ),
      [
        {
          timestamp: stamp,
          type: "session_meta",
          payload: {
            id,
            timestamp: stamp,
            cwd,
            originator: "codex_cli_rs",
            cli_version: "0.177.4",
            source: "cli",
            model_provider: "openai",
          },
        },
        event({ type: "task_started", turn_id: turn }),
        item("user", user),
        event({
          type: "user_message",
          message: user,
          images: [],
          local_images: [],
          text_elements: [],
        }),
        item("assistant", assistant),
        event({
          type: "agent_message",
          message: assistant,
          phase: "final_answer",
        }),
        event({
          type: "task_complete",
          turn_id: turn,
          last_agent_message: assistant,
        }),
      ],
    );
  }
  const deny = [
    ".codex",
    ".claude",
    ".claude.json",
    "Library/Keychains",
    "Library/Application Support/Claude",
  ]
    .map((p) => "(subpath " + JSON.stringify(join(homedir(), p)) + ")")
    .join("");
  const policy =
    "(version 1)(allow default)(deny network*)(deny file-read* file-write* " +
    deny +
    ")";
  for (const [binary, name, marker] of [
    [provider, "history::tests::real_readers", "READERS Codex=2"],
    [desktop, "imports_to_drafts", "PIPELINE codex_drafts=1"],
  ]) {
    const result = spawnSync(
      "/usr/bin/sandbox-exec",
      ["-p", policy, binary, "--ignored", "--exact", name, "--nocapture"],
      { cwd: temp, encoding: "utf8", timeout: 90000, env },
    );
    process.stdout.write(result.stdout || "");
    process.stderr.write(result.stderr || "");
    assert.equal(result.status, 0);
    assert(result.stdout.includes(marker));
    assert(result.stdout.includes("1 passed"));
  }
  for (const [path, source] of snapshots)
    assert.equal(readFileSync(path, "utf8"), source);
  console.log(
    "Unchanged source files = " + snapshots.size + ", network disabled",
  );
} finally {
  rmSync(temp, { recursive: true, force: true });
}
