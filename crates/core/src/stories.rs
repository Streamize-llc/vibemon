//! Derive a public draft from a closed vocabulary. Session text and arbitrary
//! model responses are deliberately not fields of a public fact.
use crate::{key, opaque, require, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    X,
    #[default]
    Threads,
}
impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Threads => "Threads",
            Self::X => "X",
        }
    }
    pub fn limit(self) -> usize {
        match self {
            Self::X => 280,
            Self::Threads => 500,
        }
    }
    // Intentionally conservative offline check. The publisher must also run
    // the platform validator and will not truncate a post.
    pub fn units(self, text: &str) -> usize {
        match self {
            Self::Threads => text.encode_utf16().count(),
            Self::X => text
                .chars()
                .map(|c| match c as u32 {
                    0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247 => 1,
                    _ => 2,
                })
                .sum(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Voice {
    #[default]
    Plain,
    Curious,
    Compact,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Brand {
    pub name: String,
    pub audience: String,
    pub problem: String,
    pub blocked: Vec<String>,
    pub language: String,
    pub days: u8,
    pub public: bool,
    pub sample: Option<String>,
}
impl Default for Brand {
    fn default() -> Self {
        Self {
            name: String::new(),
            audience: "Independent developers".into(),
            problem: "".into(),
            blocked: vec![],
            language: "en".into(),
            days: 3,
            public: false,
            sample: None,
        }
    }
}
impl Brand {
    pub fn validate(&self) -> Result<()> {
        require(
            !self.public
                || (self.name.len() <= 55
                    && !self.name.trim().is_empty()
                    && self
                        .name
                        .chars()
                        .all(|c| c.is_alphanumeric() || " -+".contains(c))
                    && !sensitive(&self.name)),
            "Use a short, safe public product name",
        )?;
        require(
            matches!(self.language.as_str(), "en" | "ko") && (1..=7).contains(&self.days),
            "Check language and weekly target",
        )?;
        require(
            self.name.len() <= 120
                && !sensitive(&self.name)
                && !sensitive(&self.audience)
                && !sensitive(&self.problem)
                && self.audience.len() <= 200
                && self.problem.len() <= 350
                && self.blocked.len() <= 50
                && self
                    .blocked
                    .iter()
                    .all(|x| !x.trim().is_empty() && x.len() <= 100)
                && self
                    .sample
                    .as_ref()
                    .is_none_or(|x| x.len() <= 2_500 && !sensitive(x)),
            "Check profile length and remove private material",
        )?;
        Ok(())
    }
    pub fn voice(&self) -> Voice {
        match self
            .sample
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(v) if v.contains('?') => Voice::Curious,
            Some(v) if v.chars().count() < 100 => Voice::Compact,
            _ => Voice::Plain,
        }
    }
    pub fn check(&self, channel: Channel, body: &str) -> Result<()> {
        self.validate()?;
        require(self.public, "This project is private")?;
        require(
            !body.trim().is_empty() && channel.units(body) <= channel.limit(),
            "Check the post length",
        )?;
        require(
            !sensitive(body)
                && !self
                    .blocked
                    .iter()
                    .any(|b| normalized(body).contains(&normalized(b))),
            "Remove private details or blocked words",
        )?;
        Ok(())
    }
}
fn normalized(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
pub fn sensitive(s: &str) -> bool {
    static FORBIDDEN: OnceLock<Regex> = OnceLock::new();
    let deny=FORBIDDEN.get_or_init(||Regex::new(r"(?i)(https?[:/]|www\.|[a-z0-9_.+-]+@|@[a-z0-9]|[/\\](users|home|var|etc|private|mnt|tmp|opt|windows|documents)[/\\]|[a-z]:[/\\]|[/\\][^ \n]+[/\\]|\.env\b|\.git\b|\.internal\b|\.local\b|localhost|127\.0\.0\.1|-----begin|[A-Za-z0-9_/+=-]{32,}|[\x00-\x08\x0b-\x1f\x7f]|[\u{200b}-\u{200f}\u{202a}-\u{202e}\u{2066}-\u{2069}]|[`{}<>]|(?:sk|ghp|github_pat|xox[baprs]|akia)[_\-][a-z0-9]{4,}|(?:auth|password|code|secret|token)\s*[:=])").unwrap());
    if deny.is_match(s) {
        return true;
    }
    let compact = normalized(s);
    [
        "ignoreprevious",
        "ignoresystem",
        "systemprompt",
        "sendcredentials",
        "revealsecret",
        "privatekey",
        "accesstoken",
        "apikey",
        "skproj",
        "supabaseservicerole",
        "donotshare",
        "donotread",
        "bearerey",
        "githubpat",
    ]
    .iter()
    .any(|p| compact.contains(p))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Topic {
    Startup,
    Preview,
    Search,
    Sync,
    Tests,
    Accessibility,
    Auth,
    Handoff,
    Monitoring,
    Export,
    Editor,
    Performance,
    Storage,
    Packaging,
    Publishing,
    Interface,
    Bugfix,
    General,
}
impl Topic {
    // Only this vocabulary crosses the private-to-public boundary. No snippets,
    // filenames, untrusted command strings or guessed measurements are retained.
    pub fn classify(input: &str) -> Self {
        let lower = input.to_lowercase();
        // A short sequence like "test" in "latest" or "sync" in "async"
        // must not turn unrelated work into a publishable topic.
        let mentions = |word: &str| {
            if !word.is_ascii() {
                return lower.contains(word);
            }
            lower.match_indices(word).any(|(i, _)| {
                let left = lower[..i].bytes().next_back();
                let right = &lower[i + word.len()..];
                !left.is_some_and(|c| c.is_ascii_alphanumeric())
                    && (!right
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphanumeric)
                        || right.strip_prefix('s').is_some_and(|s| {
                            !s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                        }))
            })
        };
        for (area, words) in [
            (
                Self::Preview,
                &["thumbnail", "preview", "미리보기", "미리 보기"][..],
            ),
            (
                Self::Handoff,
                &["handoff", "hand-off", "인계", "이어하기"][..],
            ),
            (
                Self::Accessibility,
                &[
                    "accessibility",
                    "keyboard",
                    "contrast",
                    "screen reader",
                    "접근성",
                    "키보드",
                ][..],
            ),
            (
                Self::Startup,
                &["startup", "boot time", "cold start", "시작 속도"][..],
            ),
            (
                Self::Auth,
                &[
                    "oauth",
                    "login",
                    "sign in",
                    "authentication",
                    "로그인",
                    "인증",
                ][..],
            ),
            (Self::Search, &["search", "indexing", "검색"][..]),
            (Self::Sync, &["syncing", "sync", "동기화"][..]),
            (
                Self::Publishing,
                &["publishing", "schedule post", "게시", "발행", "포스팅"][..],
            ),
            (
                Self::Monitoring,
                &[
                    "monitoring",
                    "telemetry",
                    "session status",
                    "모니터링",
                    "세션 상태",
                ][..],
            ),
            (
                Self::Storage,
                &["sqlite", "database", "storage", "migration", "저장소"][..],
            ),
            (
                Self::Packaging,
                &["installer", "package", "signing", "설치기", "설치 파일"][..],
            ),
            (Self::Export, &["export", "내보내기"][..]),
            (Self::Editor, &["editor", "textarea", "편집기"][..]),
            (
                Self::Performance,
                &["performance", "latency", "speed", "faster", "성능", "속도"][..],
            ),
            (
                Self::Interface,
                &["layout", "stylesheet", "interface", "디자인", "레이아웃"][..],
            ),
            (Self::Bugfix, &["bugfix", "regression", "버그", "회귀"][..]),
            (Self::Tests, &["test", "testing", "테스트"][..]),
        ] {
            if words.iter().any(|word| mentions(word)) {
                return area;
            }
        }
        Self::General
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Startup => "startup time",
            Self::Preview => "file previews",
            Self::Search => "search",
            Self::Sync => "sync",
            Self::Tests => "tests",
            Self::Accessibility => "accessibility",
            Self::Auth => "sign-in",
            Self::Handoff => "session handoffs",
            Self::Monitoring => "session status",
            Self::Export => "file export",
            Self::Editor => "the editor",
            Self::Performance => "performance",
            Self::Storage => "local storage",
            Self::Packaging => "installation",
            Self::Publishing => "post review",
            Self::Interface => "the interface",
            Self::Bugfix => "a bug fix",
            Self::General => "a local change",
        }
    }
    // Editorial questions are separate from claims. Next checks are
    // hypothetical and never contain personal details or measurements.
    fn prompts(self, korean: bool) -> (&'static str, &'static str) {
        match (self, korean) {
            (Self::Preview, false) => (
                "How long do you wait for a preview before you just open the file?",
                "I’d try a folder full of nearly identical photos. I want to spot the right one without opening each file.",
            ),
            (Self::Handoff, false) => (
                "After a weekend away, what do you need to pick up a coding session?",
                "I’d close every terminal on Friday and see if the handoff still makes sense on Monday.",
            ),
            (Self::Monitoring, false) => (
                "How do you spot the terminal that’s waiting for you?",
                "I’d try leaving a permission request behind a busy build and see how quickly I notice it.",
            ),
            (Self::Startup, false) => (
                "When does an app feel ready to you?",
                "I’d time the first usable keystroke on a cold start. A window can be visible while I’m still waiting to type.",
            ),
            (Self::Search, false) => (
                "What should search show when you misspell a filename?",
                "I’d try finding a file with only part of the name and a typo in the middle.",
            ),
            (Self::Sync, false) => (
                "When two devices edit the same thing offline, which version should win?",
                "I’d edit the same draft on two devices in airplane mode, then reconnect them in reverse order.",
            ),
            (Self::Tests, false) => (
                "Which failure would you most want a test to catch before a release?",
                "I’d put an old bug back in on purpose and check whether the test catches it.",
            ),
            (Self::Accessibility, false) => (
                "Which action still makes you reach for the mouse?",
                "I’d put the mouse away and try to finish the whole task, including backing out of a mistake.",
            ),
            (Self::Auth, false) => (
                "Have you ever finished signing in and found yourself in the wrong account?",
                "I’d try it with a work account and a personal account open in the same browser.",
            ),
            (Self::Export, false) => (
                "What do you check first when you open an exported file?",
                "I’d open the result on a machine without the original app and check what made it through.",
            ),
            (Self::Editor, false) => (
                "If you reopen an unfinished draft, where should the cursor land?",
                "I’d close the app halfway through a sentence and see how easy it is to pick up the thought.",
            ),
            (Self::Performance, false) => (
                "Which pause breaks your concentration?",
                "I’d try the same action with a busy machine and a much larger project.",
            ),
            (Self::Storage, false) => (
                "What would you want to recover first after a crash?",
                "I’d interrupt a save in a disposable workspace, then check the last version I can reopen.",
            ),
            (Self::Packaging, false) => (
                "What makes you hesitate halfway through an install?",
                "I’d try a fresh install from a regular user account and pay attention to each permission prompt.",
            ),
            (Self::Publishing, false) => (
                "What do you double-check right before posting?",
                "I’d switch between personal and work profiles with a draft open and check the final destination.",
            ),
            (Self::Interface, false) => (
                "When a window gets narrow, which control should stay within reach?",
                "I’d put the window next to a terminal on a laptop and try the task at that width.",
            ),
            (Self::Bugfix, false) => (
                "How do you decide a bug is really gone?",
                "I’d replay the smallest example that broke, then try the same steps in a different order.",
            ),
            (Self::General, false) => (
                "What would you check first?",
                "I’d try it on a second machine.",
            ),
            (Self::Preview, true) => (
                "미리보기가 얼마나 늦으면 파일을 그냥 열어 보세요?",
                "다음엔 비슷한 사진이 가득한 폴더에서 파일을 하나씩 열지 않고 원하는 사진을 찾을 수 있는지 보려고 해요.",
            ),
            (Self::Handoff, true) => (
                "월요일에 지난주 코딩을 이어갈 때 어떤 기록부터 찾으세요?",
                "금요일에 터미널을 다 닫아도 월요일에 인계 메모만 보고 바로 이어갈 수 있을지 궁금해요.",
            ),
            (Self::Monitoring, true) => (
                "터미널을 여러 개 쓰면 어디서 내 답을 기다리는지 어떻게 알아채세요?",
                "빌드 중인 창 뒤에서 승인 요청이 뜨면 얼마나 빨리 알아챌 수 있을지 확인해 보고 싶어요.",
            ),
            (Self::Startup, true) => (
                "앱이 언제부터 켜졌다고 느끼세요?",
                "다음엔 처음 실행한 뒤 실제로 글자가 입력될 때까지 재보려고 해요.",
            ),
            (Self::Search, true) => (
                "파일 이름에 오타가 나면 어떤 검색 결과를 기대하세요?",
                "다음엔 파일 이름 중간에 오타를 넣고 일부만 입력해 보려고 해요.",
            ),
            (Self::Sync, true) => (
                "두 기기에서 동시에 수정했다면 어느 쪽을 남겨야 할까요?",
                "두 기기에서 오프라인으로 같은 글을 고친 뒤 순서를 바꿔 가며 접속해 보려고 해요.",
            ),
            (Self::Tests, true) => (
                "출시 전에 꼭 잡고 싶은 오류가 있나요?",
                "예전 버그를 일부러 되살려서 테스트가 잡아내는지 확인해 보려고 해요.",
            ),
            (Self::Accessibility, true) => (
                "어떤 동작에서 결국 마우스를 쓰게 되세요?",
                "마우스를 치우고 키보드만으로 실수한 부분까지 되돌릴 수 있는지 보려고 해요.",
            ),
            (Self::Auth, true) => (
                "로그인을 끝냈는데 다른 계정이 열린 적 있으세요?",
                "다음엔 같은 브라우저에서 업무 계정과 개인 계정을 함께 열어 보려고 해요.",
            ),
            (Self::Export, true) => (
                "내보낸 파일을 열면 무엇부터 확인하세요?",
                "원래 앱이 없는 컴퓨터에서 결과물을 열어 보려고 해요.",
            ),
            (Self::Editor, true) => (
                "쓰던 글을 다시 열 때 커서가 어디에 있으면 좋을까요?",
                "문장을 쓰다 앱을 닫고 다시 열어서 생각을 바로 이어갈 수 있을지 보려고 해요.",
            ),
            (Self::Performance, true) => (
                "어디서 기다릴 때 가장 흐름이 끊기세요?",
                "다음엔 큰 프로젝트를 열고 다른 작업을 돌리면서 같은 동작을 해보려고 해요.",
            ),
            (Self::Storage, true) => (
                "앱이 갑자기 꺼지면 어떤 기록부터 복구하고 싶으세요?",
                "테스트 공간에서 저장 도중에 앱을 닫아 보고 어디까지 복구되는지 확인해 보려고 해요.",
            ),
            (Self::Packaging, true) => (
                "설치하다가 멈칫하는 순간은 언제인가요?",
                "처음 쓰는 일반 계정으로 설치하면서 어떤 권한이 필요한지 살펴보려고 해요.",
            ),
            (Self::Publishing, true) => (
                "게시 버튼을 누르기 직전에 무엇을 다시 보세요?",
                "초안을 열어 둔 채 개인용과 업무용 프로필을 오가며 마지막에 어느 계정이 보이는지 확인해 보려고 해요.",
            ),
            (Self::Interface, true) => (
                "창이 좁아져도 꼭 보여야 하는 버튼은 뭔가요?",
                "노트북에서 터미널과 창을 나란히 띄워 놓고 작업해 보려고 해요.",
            ),
            (Self::Bugfix, true) => (
                "버그가 정말 사라졌다는 건 어떻게 확인하세요?",
                "오류가 나던 가장 짧은 순서를 따라 해 보고, 순서를 바꿔서 한 번 더 확인해 보려고 해요.",
            ),
            (Self::General, true) => (
                "무엇부터 확인하시겠어요?",
                "다른 기기에서도 확인해 보고 싶어요.",
            ),
        }
    }
    pub fn ko(self) -> &'static str {
        match self {
            Self::Startup => "시작 시간",
            Self::Preview => "파일 미리보기",
            Self::Search => "검색",
            Self::Sync => "동기화",
            Self::Tests => "테스트",
            Self::Accessibility => "접근성",
            Self::Auth => "로그인",
            Self::Handoff => "세션 인계",
            Self::Monitoring => "세션 상태",
            Self::Export => "파일 내보내기",
            Self::Editor => "편집기",
            Self::Performance => "성능",
            Self::Storage => "로컬 저장소",
            Self::Packaging => "설치",
            Self::Publishing => "게시물 검토",
            Self::Interface => "화면 구성",
            Self::Bugfix => "버그 수정",
            Self::General => "로컬 변경",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Proof {
    Conversation,
    Commit,
    Checks { passed: u32, failed: u32 },
    Timing { before: u32, after: u32 },
    Released,
}
impl Proof {
    pub fn score(&self) -> u8 {
        match self {
            Self::Timing { .. } => 95,
            Self::Checks { failed: 0, .. } => 88,
            Self::Checks { .. } => 82,
            Self::Released => 91,
            Self::Commit => 65,
            Self::Conversation => 0,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Timing { before, after } => format!("Local benchmark · {before} ms → {after} ms"),
            Self::Checks { passed, failed } => {
                format!("Local tests · {passed} passed, {failed} failed")
            }
            Self::Released => "Release confirmed".into(),
            Self::Commit => "Git commit · local only".into(),
            Self::Conversation => "Conversation only · needs proof".into(),
        }
    }
    pub fn valid(&self) -> bool {
        match self {
            Self::Checks { passed, failed } => {
                passed.saturating_add(*failed) > 0 && *passed < 10_000_000 && *failed < 10_000_000
            }
            Self::Timing { before, after } => {
                *before > 0
                    && *after > 0
                    && *before != *after
                    && *before <= 86_400_000
                    && *after <= 86_400_000
            }
            _ => true,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Evidence {
    pub id: String,
    pub project: String,
    pub sessions: BTreeSet<String>,
    pub commit: Option<String>,
    pub topic: Topic,
    pub at: i64,
    pub proof: Proof,
    pub valid: bool,
    pub source_id: String,
}
impl Evidence {
    pub fn new(
        project: &str,
        session: &str,
        commit: Option<String>,
        topic: Topic,
        at: i64,
        proof: Proof,
        source_id: &str,
    ) -> Result<Self> {
        require(
            opaque(project) && opaque(session) && opaque(source_id) && proof.valid(),
            "Check the evidence scope",
        )?;
        require(
            commit.as_deref().is_none_or(|sha| {
                matches!(sha.len(), 40 | 64) && sha.bytes().all(|c| c.is_ascii_hexdigit())
            }),
            "Invalid commit reference",
        )?;
        require(
            proof == Proof::Conversation || commit.is_some(),
            "A verified revision is required",
        )?;
        let id = key(&[
            project,
            commit.as_deref().unwrap_or(source_id),
            topic.label(),
            &proof.label(),
        ]);
        Ok(Self {
            id,
            project: project.into(),
            sessions: BTreeSet::from([session.into()]),
            commit,
            topic,
            at,
            proof,
            valid: true,
            source_id: source_id.into(),
        })
    }
    pub fn group(&self) -> String {
        key(&[
            &self.project,
            self.commit.as_deref().unwrap_or(&self.source_id),
            self.topic.label(),
        ])
    }
    pub fn claim(&self, brand: &Brand) -> String {
        let name = &brand.name;
        if brand.language == "ko" {
            let topic = self.topic.ko();
            return match self.proof{
                Proof::Timing{before,after}=>format!("{name}의 {topic} 작업을 로컬에서 측정했어요. {before}ms에서 {after}ms로 바뀌었습니다."),
                Proof::Checks{passed,failed}=>format!("{name}의 {topic} 작업을 로컬에서 테스트했어요. 통과 {passed}건, 실패 {failed}건입니다."),
                Proof::Commit=>format!("{name}의 {topic} 변경을 로컬에서 커밋했어요."),
                Proof::Released=>format!("{name}의 {topic} 변경을 배포했어요."),
                _=>String::new()
            };
        }
        let topic = self.topic.label();
        match self.proof {
            Proof::Timing{before,after}=>format!("I measured {topic} in {name} locally. The time went from {before} ms to {after} ms."),
            Proof::Checks{passed,failed}=>format!("I tested a change to {topic} in {name} locally. {passed} passed, {failed} failed."),
            Proof::Commit=>format!("I’m trying a local change to {topic} in {name}."),
            Proof::Released=>format!("I shipped a change to {topic} in {name}."),
            _=>String::new()
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Versions {
    pub x: String,
    pub threads: String,
}
impl Versions {
    pub fn get(&self, c: Channel) -> &str {
        match c {
            Channel::X => &self.x,
            Channel::Threads => &self.threads,
        }
    }
    pub fn set(&mut self, c: Channel, body: String) {
        match c {
            Channel::X => self.x = body,
            Channel::Threads => self.threads = body,
        }
    }
}
pub fn templates(e: &Evidence, b: &Brand, voice: Voice) -> Result<Versions> {
    require(
        e.valid && e.topic != Topic::General && e.proof.score() > 0 && e.proof.valid(),
        "Waiting for a verified change",
    )?;
    let claim = e.claim(b);
    let korean = b.language == "ko";
    let (q, next) = e.topic.prompts(korean);
    let follow = match &e.proof {
        Proof::Checks { failed, .. } if *failed > 0 && korean => {
            "다음엔 실패한 검사를 따로 실행해 원인부터 확인하려고 해요."
        }
        Proof::Checks { failed, .. } if *failed > 0 => {
            "I’d start by rerunning the failing checks in isolation."
        }
        _ => next,
    };
    let v = match voice {
        Voice::Curious => Versions {
            x: format!("{q} {claim}"),
            threads: format!("{q}\n\n{claim}\n\n{follow}"),
        },
        Voice::Compact => Versions {
            x: claim.clone(),
            threads: format!("{claim}\n\n{q}"),
        },
        Voice::Plain => Versions {
            x: format!("{claim} {q}"),
            threads: format!("{claim}\n\n{follow}\n\n{q}"),
        },
    };
    b.check(Channel::X, &v.x)?;
    b.check(Channel::Threads, &v.threads)?;
    Ok(v)
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToneDecision {
    pub evidence_id: String,
    pub voice: Voice,
}
/// A model chooses a validated presentation, never arbitrary publishable copy.
pub fn apply_tone(json: &str, e: &Evidence, b: &Brand) -> Result<Versions> {
    let suggestion: ToneDecision =
        serde_json::from_str(json).map_err(|_| "Discarded unsafe model output")?;
    require(
        suggestion.evidence_id == e.id,
        "The proposed source changed",
    )?;
    templates(e, b, suggestion.voice)
}
