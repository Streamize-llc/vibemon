//! What a shell line did, read from the program each part of it runs, and how
//! a test run ended, read from its result. A word inside an argument never
//! counts: `grep -r "git push" docs` is a search, not a push.
use regex::Regex;
use std::sync::OnceLock;

/// What the commands of one shell line did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kinds {
    pub test: bool,
    pub commit: bool,
    pub push: bool,
    pub deploy: bool,
}
impl Kinds {
    pub fn any(self) -> bool {
        self.test || self.commit || self.push || self.deploy
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Test,
    Commit,
    Push,
    Deploy,
}

fn pattern(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("static pattern"))
}
macro_rules! re {
    ($source:expr) => {{
        static CELL: OnceLock<Regex> = OnceLock::new();
        pattern(&CELL, $source)
    }};
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Token {
    text: String,
    /// Shell punctuation, as opposed to a word that happens to hold it.
    mark: bool,
}

const MARKS: &str = "();<>|&\n";
const REDIRECTS: [&str; 11] = [
    ">&", "&>", "<&", ">>", ">", "<", "<<", "<<<", "&>>", ">|", "<>",
];

/// Drops here-documents: their body is input, not commands.
fn without_heredocs(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    while let Some(found) = line[at..].find("<<") {
        let start = at + found;
        let mut i = start + 2;
        if bytes.get(i) == Some(&b'<') {
            // A here-string. Keep it and look past it.
            out.push_str(&line[at..i + 1]);
            at = i + 1;
            continue;
        }
        if bytes.get(i) == Some(&b'-') {
            i += 1
        }
        while matches!(bytes.get(i), Some(b' ' | b'\t')) {
            i += 1
        }
        let quote = match bytes.get(i) {
            Some(q @ (b'\'' | b'"')) => {
                i += 1;
                Some(*q)
            }
            _ => None,
        };
        let word = i;
        while bytes
            .get(i)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            i += 1
        }
        let name = &line[word..i];
        let named = !name.is_empty()
            && !name.as_bytes()[0].is_ascii_digit()
            && quote.is_none_or(|q| bytes.get(i) == Some(&q));
        // The body ends at a line that holds only the word.
        let end = named
            .then(|| {
                let mut from = i;
                loop {
                    let next = line[from..].find('\n')? + from + 1;
                    let stop = line[next..].find('\n').map_or(line.len(), |n| next + n);
                    if line[next..stop].trim_end_matches([' ', '\t']) == name {
                        return Some(stop);
                    }
                    from = next;
                }
            })
            .flatten();
        match end {
            Some(end) => {
                out.push_str(&line[at..start]);
                out.push(' ');
                at = end
            }
            None => {
                out.push_str(&line[at..start + 2]);
                at = start + 2
            }
        }
    }
    out.push_str(&line[at..]);
    out
}

/// Splits a shell line into words and punctuation. Quotes group, a backslash
/// escapes, `#` starts a comment that runs to the end of the line.
fn tokens(line: &str) -> Vec<Token> {
    let line = without_heredocs(line).replace("\\\n", " ");
    let mut out: Vec<Token> = Vec::new();
    let mut word = String::new();
    let mut open = false;
    // True while the last token is a run of punctuation that can still grow.
    let mut run = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    let flush = |word: &mut String, open: &mut bool, out: &mut Vec<Token>| {
        if *open {
            out.push(Token {
                text: std::mem::take(word),
                mark: false,
            });
            *open = false
        }
    };
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None
            } else if c == '\\' && q == '"' {
                match chars.next() {
                    Some(n @ ('"' | '\\' | '$' | '`')) => word.push(n),
                    Some(n) => {
                        word.push('\\');
                        word.push(n)
                    }
                    None => word.push('\\'),
                }
            } else {
                word.push(c)
            }
            continue;
        }
        if MARKS.contains(c) {
            flush(&mut word, &mut open, &mut out);
            match out.last_mut() {
                Some(last) if run => last.text.push(c),
                _ => out.push(Token {
                    text: c.to_string(),
                    mark: true,
                }),
            }
            run = true;
            continue;
        }
        run = false;
        match c {
            '\'' | '"' => {
                quote = Some(c);
                open = true
            }
            '\\' => {
                if let Some(n) = chars.next() {
                    word.push(n);
                    open = true
                }
            }
            ' ' | '\t' | '\r' => flush(&mut word, &mut open, &mut out),
            '#' => {
                flush(&mut word, &mut open, &mut out);
                while chars.peek().is_some_and(|n| *n != '\n') {
                    chars.next();
                }
            }
            c => {
                word.push(c);
                open = true
            }
        }
    }
    flush(&mut word, &mut open, &mut out);
    out
}

/// The commands of a line: split at pipes, `&&`, `;`, newlines and brackets.
fn segments(line: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for token in tokens(line) {
        if token.mark {
            let core = token.text.replace('\n', "");
            if REDIRECTS.contains(&core.as_str()) {
                current.push(token.text)
            } else if !current.is_empty() {
                out.push(std::mem::take(&mut current))
            }
        } else {
            current.push(token.text)
        }
    }
    if !current.is_empty() {
        out.push(current)
    }
    out
}

fn is_env(word: &str) -> bool {
    re!(r"^[A-Za-z_][A-Za-z0-9_]*=").is_match(word)
}
fn is_python(word: &str) -> bool {
    re!(r"^python[\d.]*$").is_match(word)
}

/// Removes what stands in front of the program: variables, `sudo`, `npx`,
/// `timeout 30`, `uv run` and the like.
fn strip(words: &[String]) -> &[String] {
    let mut t = words;
    loop {
        let Some(head) = t.first().map(String::as_str) else {
            return t;
        };
        if is_env(head) || matches!(head, "{" | "!" | "then" | "do" | "if" | "else") {
            t = &t[1..];
            continue;
        }
        if matches!(
            head,
            "sudo"
                | "time"
                | "nohup"
                | "command"
                | "exec"
                | "npx"
                | "bunx"
                | "xcrun"
                | "caffeinate"
                | "stdbuf"
                | "nice"
        ) {
            t = &t[1..];
            if matches!(head, "npx" | "bunx" | "caffeinate" | "stdbuf" | "nice") {
                while let Some(flag) = t.first().filter(|w| w.starts_with('-')) {
                    let takes_value = matches!(
                        flag.as_str(),
                        "-p" | "--package" | "-c" | "-n" | "-t" | "-w"
                    ) && t.len() > 1
                        && !(head == "npx" && flag == "-n");
                    t = &t[if takes_value { 2 } else { 1 }..];
                }
            }
            continue;
        }
        if matches!(head, "timeout" | "gtimeout") {
            t = &t[1..];
            while t
                .first()
                .is_some_and(|w| w.starts_with('-') || re!(r"^[\d.]+[smhd]?$").is_match(w))
            {
                t = &t[1..]
            }
            continue;
        }
        if head == "env" {
            t = &t[1..];
            while t.first().is_some_and(|w| is_env(w) || w.starts_with('-')) {
                t = &t[1..]
            }
            continue;
        }
        if matches!(head, "pnpm" | "yarn" | "npm")
            && t.get(1)
                .is_some_and(|w| matches!(w.as_str(), "exec" | "dlx" | "x"))
        {
            t = &t[2..];
            continue;
        }
        if matches!(
            head,
            "uv" | "poetry" | "pipenv" | "hatch" | "pdm" | "rye" | "doppler" | "dotenvx"
        ) && t.get(1).is_some_and(|w| w == "run")
        {
            t = &t[2..];
            while t.first().is_some_and(|w| w.starts_with('-')) {
                t = &t[1..]
            }
            continue;
        }
        if is_python(head) && t.len() > 2 && t[1] == "-m" {
            t = &t[2..];
            continue;
        }
        return t;
    }
}

/// The script a package manager runs, past workspace and folder flags.
fn package_script(t: &[String]) -> &str {
    let mut i = 1;
    while let Some(a) = t.get(i).map(String::as_str) {
        if matches!(
            a,
            "--filter" | "-F" | "-C" | "--dir" | "--prefix" | "-w" | "--workspace" | "--cwd"
        ) || (a == "workspace" && t[0].ends_with("yarn"))
        {
            i += 2
        } else if a.starts_with('-') || a == "run" || a == "run-script" {
            i += 1
        } else {
            return a;
        }
    }
    ""
}

fn plain(rest: &[String]) -> Vec<&str> {
    rest.iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with('-'))
        .collect()
}

fn kind_of(t: &[String]) -> Option<Kind> {
    let first = t.first()?;
    let head = first.rsplit('/').next().unwrap_or(first);
    let rest = &t[1..];
    let words = plain(rest);
    let sub = words.first().copied().unwrap_or("");
    let has = |name: &str| rest.iter().any(|a| a == name);
    if head == "git" {
        let mut i = 1;
        while let Some(a) = t.get(i).filter(|a| a.starts_with('-')) {
            i += if matches!(a.as_str(), "-C" | "-c" | "--git-dir" | "--work-tree") {
                2
            } else {
                1
            }
        }
        // -n means dry-run for push, but --no-verify for commit.
        let args = t.get(i + 1..).unwrap_or_default();
        if args.iter().take_while(|w| *w != "--").any(|w| {
            matches!(
                w.as_str(),
                "--dry-run"
                    | "--help"
                    | "-h"
                    | "--version"
                    | "--short"
                    | "--porcelain=v1"
                    | "--long"
            ) || (t[i] == "commit" && w == "--porcelain")
                || (t[i] == "push" && w.starts_with('-') && !w.starts_with("--") && w.contains('n'))
        }) {
            return None;
        }
        return match t.get(i).map(String::as_str) {
            Some("commit") => Some(Kind::Commit),
            Some("push") => Some(Kind::Push),
            _ => None,
        };
    }
    if matches!(
        head,
        "pytest"
            | "py.test"
            | "jest"
            | "vitest"
            | "mocha"
            | "rspec"
            | "phpunit"
            | "ava"
            | "nextest"
            | "tox"
            | "nox"
    ) {
        return Some(Kind::Test);
    }
    if head == "playwright" && sub == "test" {
        return Some(Kind::Test);
    }
    if matches!(
        head,
        "go" | "cargo"
            | "swift"
            | "deno"
            | "bun"
            | "dotnet"
            | "mvn"
            | "flutter"
            | "dart"
            | "mix"
            | "zig"
    ) && matches!(sub, "test" | "nextest")
    {
        return Some(Kind::Test);
    }
    if head == "xcodebuild" && (has("test") || has("test-without-building")) {
        return Some(Kind::Test);
    }
    if matches!(head, "gradle" | "gradlew")
        && words
            .iter()
            .any(|a| re!(r"^(?::?[\w:-]*)?(?:test|check|connectedAndroidTest)\w*$").is_match(a))
    {
        return Some(Kind::Test);
    }
    if matches!(head, "npm" | "pnpm" | "yarn" | "bun") {
        let script = package_script(t);
        if matches!(script, "t" | "test")
            || re!(r"^(?:tests?(?:[:.-][\w:.-]+)?|e2e|[\w-]+:tests?)$").is_match(script)
        {
            return Some(Kind::Test);
        }
        if re!(r"(?:^|[:.-])(?:version|check|status|notes|plan|preview|dry-run|prepare|changelog)$")
            .is_match(script)
        {
            return None;
        }
        if script == "publish"
            || re!(r"^(?:deploy|release|ship)(?:[:.-][\w:.-]+)?$").is_match(script)
        {
            return Some(Kind::Deploy);
        }
        return None;
    }
    if matches!(head, "make" | "just" | "task") {
        if matches!(sub, "test" | "tests" | "check" | "e2e") {
            return Some(Kind::Test);
        }
        if matches!(sub, "deploy" | "release" | "publish") {
            return Some(Kind::Deploy);
        }
    }
    let runner = matches!(head, "bash" | "sh" | "zsh" | "pwsh")
        || is_python(head)
        || matches!(head, "node" | "tsx" | "deno" | "bun" | "ts-node");
    let direct = (first.ends_with(".sh") || first.ends_with(".ps1")) && first.contains('/');
    if runner || direct {
        let full = if direct { first.as_str() } else { sub };
        if runner && matches!(head, "node" | "tsx" | "ts-node") && has("--test") {
            return Some(Kind::Test);
        }
        if re!(
            r"(?:^|/)tests?/run\.(?:sh|ps1)$|(?:^|/)run[-_]?tests?\.(?:sh|py|mjs|js|ts|ps1)$|(?:^|/)runtests?\.sh$|(?:^|/)[\w.-]+\.(?:test|spec)\.(?:mjs|cjs|js|ts|tsx)$|(?:^|/)test_\w+\.py$"
        )
        .is_match(full)
        {
            return Some(Kind::Test);
        }
        if re!(r"(?:^|/)(?:deploy|release|publish)[\w.-]*\.(?:sh|mjs|js|ts|py|ps1)$").is_match(full)
        {
            return Some(Kind::Deploy);
        }
        return None;
    }
    let deploy = match head {
        "vercel" => {
            matches!(sub, "deploy" | "redeploy" | "promote" | "rollback")
                || (sub.is_empty()
                    && !rest
                        .iter()
                        .any(|a| matches!(a.as_str(), "--version" | "-v" | "--help" | "-h")))
        }
        "eas" => matches!(sub, "update" | "submit"),
        "supabase" => {
            matches!(
                words.get(..2),
                Some(["functions", "deploy"] | ["db", "push"] | ["secrets", "set"])
            ) || (matches!(words.get(..2), Some(["migration", "up"])) && has("--linked"))
        }
        "wrangler" => {
            matches!(words.first(), Some(&("deploy" | "publish")))
                || matches!(
                    words.get(..2),
                    Some(["pages", "deploy"] | ["versions", "deploy"])
                )
                || (matches!(words.get(..3), Some(["d1", "migrations", "apply"]))
                    && has("--remote"))
        }
        "firebase" | "fly" | "flyctl" | "netlify" | "modal" | "railway" | "heroku" => {
            sub == "deploy"
        }
        "gcloud" => rest.iter().take(4).any(|a| a == "deploy"),
        "gh" => matches!(words.get(..2), Some(["release", "create"])),
        "docker" => sub == "push",
        "terraform" | "tofu" | "pulumi" => matches!(sub, "apply" | "up"),
        "kubectl" => {
            sub == "apply"
                || matches!(
                    words.get(..2),
                    Some(["rollout", "restart" | "resume" | "undo"])
                )
        }
        "fastlane" => words
            .iter()
            .any(|a| matches!(*a, "deploy" | "release" | "publish" | "beta")),
        "twine" => sub == "upload",
        "cargo" => sub == "publish",
        _ => false,
    };
    deploy.then_some(Kind::Deploy)
}

/// A deploy line that only looks: a dry run, a help page, a status check.
fn only_looks(t: &[String]) -> bool {
    let rest = &t[1..];
    let head = t[0].as_str();
    if rest.iter().any(|a| {
        matches!(
            a.as_str(),
            "--help" | "-h" | "--dry-run" | "--version" | "--check" | "--dryrun" | "--plan"
        ) || a.starts_with("--dry-run=")
    }) {
        return true;
    }
    let script = [".sh", ".mjs", ".js", ".py", ".ts"]
        .iter()
        .any(|x| head.ends_with(x));
    if matches!(head, "bash" | "sh" | "zsh" | "node" | "python3" | "python")
        && rest
            .first()
            .is_some_and(|a| matches!(a.as_str(), "-n" | "--check" | "-c"))
    {
        return true;
    }
    (script || matches!(head, "bash" | "sh" | "node" | "python3" | "python" | "tsx"))
        && rest
            .iter()
            .take(2)
            .filter(|a| !a.starts_with('-'))
            .any(|a| {
                matches!(
                    a.as_str(),
                    "version"
                        | "preview"
                        | "prepare"
                        | "notes"
                        | "help"
                        | "changelog"
                        | "smoke"
                        | "init"
                        | "status"
                        | "list"
                        | "ls"
                        | "check"
                        | "verify"
                        | "test"
                        | "plan"
                        | "diff"
                )
            })
}

/// What the programs on this line did.
pub fn kinds(line: &str) -> Kinds {
    read(line, 0)
}

fn read(line: &str, depth: u8) -> Kinds {
    let mut out = Kinds::default();
    for segment in segments(line) {
        let t = strip(&segment);
        // `bash -lc "…"` runs the string it is given.
        if depth < 3 && t.len() > 2 && matches!(t[0].as_str(), "bash" | "sh" | "zsh") {
            let script = t[1..]
                .windows(2)
                .find(|w| w[0].starts_with('-') && !w[0].starts_with("--") && w[0].ends_with('c'));
            if let Some(script) = script {
                let inner = read(&script[1], depth + 1);
                out.test |= inner.test;
                out.commit |= inner.commit;
                out.push |= inner.push;
                out.deploy |= inner.deploy;
                continue;
            }
        }
        match kind_of(t) {
            Some(Kind::Test)
                if !t.iter().any(|v| {
                    matches!(
                        v.as_str(),
                        "--no-run"
                            | "--list"
                            | "--collect-only"
                            | "--help"
                            | "--version"
                            | "--dry-run"
                    )
                }) =>
            {
                out.test = true
            }
            Some(Kind::Commit) => out.commit = true,
            Some(Kind::Push) => out.push = true,
            Some(Kind::Deploy) if !only_looks(t) => out.deploy = true,
            _ => {}
        }
    }
    out
}

/// How a test run ended, as far as the record shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    /// It ran. The record does not say how it ended: the output was cut, the
    /// run went to the background or it was interrupted.
    Unknown,
}

/// What a command's result row holds.
#[derive(Clone, Debug, Default)]
pub struct Result<'a> {
    pub exit: Option<i64>,
    /// The tool noticed a failing test run behind a pipe.
    pub hidden_failure: bool,
    pub interrupted: bool,
    pub background: bool,
    /// The last part of the output.
    pub tail: &'a str,
}

/// Counts of zero ("0 failed", "errors: 0") are removed before looking for
/// failures, and count as a pass on their own.
fn without_zero_counts(tail: &str) -> (String, bool) {
    let named = re!(r#"(?i)\b(?:failed|failures?|failing|fail|errors?)\b"?\s*[:=]?\s*"?0\b"#);
    let counted = re!(r"(?i)\b0\s+(?:failed|failing|failures?|errors?|fail)\b");
    let mut spans: Vec<(usize, usize)> = named
        .find_iter(tail)
        .filter(|m| {
            // "errors: 0.5" is a measurement, not a count of zero.
            let after = &tail.as_bytes()[m.end()..];
            !(after.first() == Some(&b'.') && after.get(1).is_some_and(u8::is_ascii_digit))
        })
        .map(|m| (m.start(), m.end()))
        .collect();
    spans.extend(counted.find_iter(tail).map(|m| (m.start(), m.end())));
    spans.sort_unstable();
    let mut out = String::with_capacity(tail.len());
    let mut at = 0;
    for (start, end) in &spans {
        if *start < at {
            continue;
        }
        out.push_str(&tail[at..*start]);
        out.push(' ');
        at = *end
    }
    out.push_str(&tail[at..]);
    (out, !spans.is_empty())
}

fn says_failed(text: &str) -> bool {
    let counted = re!(r"\b[1-9]\d*\s+(?:tests?\s+)?(?:failed|failing|failures?|errors?)\b");
    let follows = re!(r"^\s*[:=]?\s*\d");
    if counted
        .find_iter(text)
        // "3 errors: 0" names a category and then its count.
        .any(|m| !follows.is_match(&text[m.end()..]))
    {
        return true;
    }
    re!(
        r#"(?m)\b(?:failed|failures?|fail|errors?)\b"?\s*[:=]?\s*"?[1-9]\d*\b|\bFAIL(?:ED|URE)?\b|test result: FAILED|^not ok \d|✗|✖|^\s*×|^error(?:\[|:)|\berror: |\bError: |build failed|Type checking failed|panicked at|Traceback \(most recent|AssertionError|BUILD FAILED"#
    )
    .is_match(text)
}

fn says_passed(text: &str) -> bool {
    re!(
        r"(?mi)\b[1-9]\d*\s+(?:tests?\s+)?pass(?:ed|ing)?\b|\bpass(?:ed)?\b\s*[:=]?\s*[1-9]\d*\b|all\s+(?:\d+\s+)?tests?\s+pass|test result: ok\. [1-9]|Tests?:?\s+[1-9]\d* passed|^\s*PASS\b|^ok\s+\S+\s+[\d.]+s\b|\bOK \(\d+ tests?\)|BUILD SUCCESSFUL"
    )
    .is_match(text)
}

/// Reads a test run's result. Anything the record does not settle is
/// `Unknown`, never a pass.
pub fn outcome(result: &Result) -> Outcome {
    if result.background || result.interrupted {
        return Outcome::Unknown;
    }
    if result.hidden_failure || result.exit.is_some_and(|code| code != 0) {
        return Outcome::Fail;
    }
    let (text, zero) = without_zero_counts(result.tail);
    if says_failed(&text) {
        Outcome::Fail
    } else if says_passed(&text) || zero {
        Outcome::Pass
    } else {
        Outcome::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(test: bool, commit: bool, push: bool, deploy: bool) -> Kinds {
        Kinds {
            test,
            commit,
            push,
            deploy,
        }
    }
    const NONE: Kinds = Kinds {
        test: false,
        commit: false,
        push: false,
        deploy: false,
    };

    #[test]
    fn reads_the_program_not_the_words() {
        assert_eq!(
            kinds("cd app && npm run test -- a"),
            k(true, false, false, false)
        );
        assert_eq!(
            kinds("bash -lc 'git -C x commit -m ok'"),
            k(false, true, false, false)
        );
        assert_eq!(
            kinds("zsh -c \"cd app && npm test\""),
            k(true, false, false, false)
        );
        assert_eq!(kinds("bash -c 'grep -r \"git push\" .'"), NONE);
        assert_eq!(kinds("git -C x commit -m ok"), k(false, true, false, false));
        assert_eq!(
            kinds("npx supabase db push --linked"),
            k(false, false, false, true)
        );
        assert_eq!(kinds("ls -la"), NONE);
        // A search for the words is not the thing itself.
        assert_eq!(kinds(r#"grep -rn "git push" docs | head"#), NONE);
        assert_eq!(kinds("rg 'vercel deploy' README.md"), NONE);
        assert_eq!(kinds("echo 'npm test' >> notes.txt"), NONE);
        assert_eq!(kinds("cat tests/run.sh"), NONE);
        // A push is not a deploy.
        assert_eq!(kinds("git push origin main"), k(false, false, true, false));
        assert_eq!(
            kinds("git add -A && git commit -m 'x' && git push"),
            k(false, true, true, false)
        );
        assert_eq!(kinds("git status; git log --oneline | head -3"), NONE);
    }

    #[test]
    fn sees_past_wrappers_and_flags() {
        for line in [
            "FOO=1 BAR=2 pytest -q",
            "sudo timeout 300 cargo test --workspace",
            "uv run pytest tests/",
            "python3 -m pytest -x",
            "pnpm --filter web test",
            "npm run test:e2e",
            "yarn workspace app test",
            "bash tests/run.sh",
            "./scripts/run_tests.sh",
            "node --test tests/",
            "npx vitest run",
            "(cd web && bun test)",
            "xcodebuild -scheme App test",
            "./gradlew :app:testDebugUnitTest",
            "make check",
        ] {
            assert!(kinds(line).test, "{line}");
        }
        for line in [
            "vercel --prod",
            "npx vercel deploy --prebuilt",
            "eas update --branch production",
            "supabase functions deploy api",
            "wrangler deploy",
            "npm publish",
            "pnpm run deploy:prod",
            "gh release create v1.0.0",
            "./scripts/deploy.sh production",
            "fly deploy",
        ] {
            assert!(kinds(line).deploy, "{line}");
        }
        for line in [
            "vercel --version",
            "eas build --platform ios",
            "supabase db push --dry-run",
            "wrangler deploy --dry-run",
            "./scripts/deploy.sh status",
            "bash -n scripts/deploy.sh",
            "supabase migration list --linked",
            "vercel ls",
            "npm run build",
        ] {
            assert!(!kinds(line).deploy, "{line}");
        }
    }

    #[test]
    fn rehearsals_and_queries_are_not_results() {
        for line in [
            "git commit --dry-run",
            "git -C repo commit --short",
            "git push -n origin main",
            "git push -fn",
            "git push --dry-run",
            "bash -lc 'git push --dry-run'",
            "node scripts/release.mjs version",
            "npm run release:notes",
            "kubectl rollout status deployment/site",
            "cargo test --no-run",
            "vercel deploy --help",
            "kubectl apply --dry-run=server",
        ] {
            assert_eq!(kinds(line), NONE, "{line}");
        }
        assert!(kinds("git commit -n -m change").commit);
        assert!(kinds("git push --porcelain").push);
        assert!(kinds("node scripts/release.mjs deploy").deploy);
    }

    #[test]
    fn here_documents_and_comments_are_not_commands() {
        let line = "cat > notes.md <<'EOF'\ngit push origin main\nnpm test\nEOF\nls";
        assert_eq!(kinds(line), NONE);
        assert_eq!(kinds("ls # then git push"), NONE);
        assert_eq!(kinds("ls # note\ngit push"), k(false, false, true, false));
        assert_eq!(kinds("python3 - <<PY\nprint('cargo test')\nPY\n"), NONE);
        let split = "git commit -m \"$(cat <<'EOF'\nFix the list\n\nnpm test passes\nEOF\n)\"";
        assert_eq!(kinds(split), k(false, true, false, false));
        assert_eq!(kinds("grep x <<< 'git push'"), NONE);
        assert_eq!(kinds("echo \"unterminated && git push"), NONE);
    }

    fn end(tail: &str) -> Outcome {
        outcome(&Result {
            tail,
            ..Result::default()
        })
    }

    #[test]
    fn a_test_run_is_pass_fail_or_unknown() {
        assert_eq!(
            end("test result: ok. 31 passed; 0 failed; 0 ignored"),
            Outcome::Pass
        );
        assert_eq!(end("Tests:       12 passed, 12 total"), Outcome::Pass);
        assert_eq!(end("254 passed in 31.20s"), Outcome::Pass);
        assert_eq!(end("ok  \tgithub.com/x/y\t0.412s"), Outcome::Pass);
        assert_eq!(end("errors: 0, warnings: 3"), Outcome::Pass);
        assert_eq!(
            end("test result: FAILED. 30 passed; 1 failed"),
            Outcome::Fail
        );
        assert_eq!(end("Tests: 2 failed, 10 passed, 12 total"), Outcome::Fail);
        assert_eq!(end(" FAIL  src/a.test.ts"), Outcome::Fail);
        assert_eq!(end("error: could not compile `app`"), Outcome::Fail);
        assert_eq!(end("Traceback (most recent call last):"), Outcome::Fail);
        // Nothing that settles it.
        assert_eq!(end("Compiling app v0.1.0"), Outcome::Unknown);
        assert_eq!(end(""), Outcome::Unknown);
        assert_eq!(end("error rate: 0.5"), Outcome::Unknown);
        // The exit code and the tool's own notice win over the text.
        let failed = Result {
            exit: Some(1),
            tail: "12 passed",
            ..Result::default()
        };
        assert_eq!(outcome(&failed), Outcome::Fail);
        let hidden = Result {
            hidden_failure: true,
            tail: "12 passed",
            ..Result::default()
        };
        assert_eq!(outcome(&hidden), Outcome::Fail);
        // A run nobody saw the end of is never a pass.
        for (interrupted, background) in [(true, false), (false, true)] {
            let cut = Result {
                interrupted,
                background,
                tail: "12 passed",
                ..Result::default()
            };
            assert_eq!(outcome(&cut), Outcome::Unknown);
        }
    }

    /// Prints what each line of a file of JSON strings is, for comparing
    /// with another classifier. `CMD_LINES=in.jsonl CMD_OUT=out.txt`.
    #[test]
    #[ignore]
    fn classify_a_file() {
        let (Ok(from), Ok(to)) = (std::env::var("CMD_LINES"), std::env::var("CMD_OUT")) else {
            return;
        };
        let mut out = String::new();
        for line in std::fs::read_to_string(from).unwrap().lines() {
            let command: String = serde_json::from_str(line).unwrap();
            let k = kinds(&command);
            let mut names = Vec::new();
            for (on, name) in [
                (k.commit, "commit"),
                (k.deploy, "deploy"),
                (k.push, "push"),
                (k.test, "test"),
            ] {
                if on {
                    names.push(name)
                }
            }
            out.push_str(&names.join(","));
            out.push('\n')
        }
        std::fs::write(to, out).unwrap()
    }
}
