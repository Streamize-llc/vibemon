//! The app's own updates: the feed, its policy, and package verification.
//!
//! One static feed file names the newest version, a signed package per
//! platform and a small policy: how much of the installed base gets the
//! version automatically (`rollout`, in percent) and the lowest version still
//! supported (`minimum`). The feed and the packages must come from the same
//! configured HTTPS origin, with no redirect, query or credentials. A package
//! is installed only after the updater verifies its signature and the version
//! it was signed for. The request carries no identifier: the feed is the same
//! file for every computer, and the rollout decision is made on this computer.
use buddy::i18n::tr;
use crew_core::{require, Result};
use semver::Version;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::Duration};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

/// A message read in the current language each time it is used, so it can
/// stay a constant. `&Text` goes wherever a `&str` does.
pub struct Text(pub fn() -> &'static str);
impl std::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        (self.0)()
    }
}
impl From<&Text> for String {
    fn from(text: &Text) -> String {
        (text.0)().to_owned()
    }
}

pub const INACTIVE: &Text = &Text(|| tr("This build has no update channel."));
pub const INVALID: &Text =
    &Text(|| tr("Couldn't verify the downloaded update, so it wasn't installed."));
pub const UNAVAILABLE: &Text =
    &Text(|| tr("Couldn't reach the update server. Check your internet connection."));
const FEED_LIMIT: usize = 64 * 1024;
const PACKAGE_LIMIT: usize = 200 * 1024 * 1024;
const NOTES_LIMIT: usize = 4_000;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub version: String,
    pub notes: String,
    /// A few short lines for each language, when the feed has them.
    pub words: Words,
}
pub type Words = BTreeMap<String, Vec<String>>;
/// A newer version the feed announced for this platform, not yet downloaded.
#[derive(Clone)]
pub struct Pending {
    pub offer: Offer,
    metadata: Value,
}
/// What one successful check learned.
pub struct Checked {
    pub policy: Policy,
    pub pending: Option<Pending>,
}
/// The feed's rules for everyone who reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// Versions below this must update before they can be used.
    pub minimum: Option<Version>,
    /// Percent of computers that get `version` from an automatic check.
    pub rollout: u8,
}
pub struct Source {
    key: &'static str,
    url: Url,
}

/// A plain release number: three numbers and nothing else. Pre-release and
/// build suffixes are not part of the release policy.
pub fn plain(v: &str) -> Option<Version> {
    if v.len() > 32
        || v.split('.').count() != 3
        || !v.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return None;
    }
    Version::parse(v)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

/// Reads the optional `policy` object. A feed without one offers its version
/// to everyone and requires nothing.
pub fn policy(feed: &Value) -> Result<Policy> {
    let Some(p) = feed.get("policy") else {
        return Ok(Policy {
            minimum: None,
            rollout: 100,
        });
    };
    let p = p.as_object().ok_or(INVALID)?;
    require(p.keys().all(|k| k == "minimum" || k == "rollout"), INVALID)?;
    let minimum = match p.get("minimum") {
        None | Some(Value::Null) => None,
        Some(v) => Some(plain(v.as_str().ok_or(INVALID)?).ok_or(INVALID)?),
    };
    let rollout = match p.get("rollout") {
        None => 100,
        Some(v) => {
            let n = v.as_u64().ok_or(INVALID)?;
            require(n <= 100, INVALID)?;
            n as u8
        }
    };
    Ok(Policy { minimum, rollout })
}

/// A stable number from 0 to 99 for this computer and this version. The seed
/// is random, kept on this computer and never sent. A new version draws a new
/// bucket, so the same computers are not always first.
pub fn bucket(seed: u64, version: &str) -> u8 {
    let mut h = Sha256::new();
    h.update(b"vibemon-rollout\0");
    h.update(seed.to_be_bytes());
    h.update(version.as_bytes());
    let d = h.finalize();
    (u64::from_be_bytes(d[..8].try_into().unwrap_or_default()) % 100) as u8
}

/// Whether an announced version should be offered now. A check the person
/// asked for, or a version they must have, skips the staged rollout.
pub fn eligible(policy: &Policy, seed: u64, version: &str, manual: bool, required: bool) -> bool {
    manual || required || bucket(seed, version) < policy.rollout
}

/// Whether `current` is below the feed's minimum.
pub fn below(current: &Version, minimum: Option<&Version>) -> bool {
    minimum.is_some_and(|m| current < m)
}

/// Notes are shown as plain text. Control characters other than line breaks
/// are dropped and the length is capped.
pub fn notes(text: Option<&str>) -> String {
    text.unwrap_or_default()
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(NOTES_LIMIT)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The optional `words` object: up to four short lines for each language.
/// They are only shown, so a malformed part is left out and not refused.
pub fn words(feed: &Value) -> Words {
    let Some(all) = feed.get("words").and_then(Value::as_object) else {
        return Words::new();
    };
    all.iter()
        .filter(|(lang, _)| lang.len() == 2 && lang.bytes().all(|b| b.is_ascii_lowercase()))
        .take(8)
        .filter_map(|(lang, lines)| {
            let lines: Vec<String> = lines
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .map(|l| l.chars().filter(|c| !c.is_control()).take(160).collect())
                .filter(|l: &String| !l.trim().is_empty())
                .take(4)
                .collect();
            (!lines.is_empty()).then(|| (lang.clone(), lines))
        })
        .collect()
}

fn safe(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.query().is_none()
}

impl Source {
    /// The channel baked into this build, if any. Local and test builds have
    /// none and never contact a server.
    pub fn config() -> Result<Self> {
        let key = option_env!("CREW_UPDATER_PUBKEY").ok_or(INACTIVE)?;
        let url = Url::parse(option_env!("CREW_UPDATER_ENDPOINT").ok_or(INACTIVE)?)
            .map_err(|_| INACTIVE)?;
        require(key.len() >= 60 && key.len() < 2048 && safe(&url), INACTIVE)?;
        Ok(Self { key, url })
    }
    /// The public key that every package must be signed with.
    pub fn key(&self) -> &'static str {
        self.key
    }
    fn load<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        json: Value,
    ) -> Result<Option<Update>> {
        let updater = app
            .updater_builder()
            .pubkey(self.key)
            .endpoints(vec![self.url.clone()])
            .map_err(|_| INVALID)?
            .build()
            .map_err(|_| INVALID)?;
        let update = updater.restore_update(json).map_err(|_| INVALID)?;
        if let Some(u) = update.as_ref() {
            require(
                safe(&u.download_url)
                    && self.url.origin() == u.download_url.origin()
                    && plain(&u.version).is_some()
                    && (45..=4096).contains(&u.signature.len()),
                INVALID,
            )?;
        }
        Ok(update)
    }
    async fn get(
        &self,
        url: Url,
        limit: usize,
        progress: &mut (dyn FnMut(usize, Option<u64>) + Send),
    ) -> Result<Vec<u8>> {
        require(safe(&url) && url.origin() == self.url.origin(), INVALID)?;
        #[allow(unused_mut)]
        let mut builder = reqwest::Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(8));
        // A development build may trust one extra root so the whole flow can
        // be exercised against a local HTTPS server. Release builds cannot.
        #[cfg(debug_assertions)]
        if let Some(path) = std::env::var_os("CREW_UPDATER_TEST_ROOT") {
            let pem = std::fs::read(path).map_err(|_| UNAVAILABLE)?;
            let root = reqwest::Certificate::from_pem(&pem).map_err(|_| UNAVAILABLE)?;
            builder = builder.add_root_certificate(root);
        }
        let client = builder.build().map_err(|_| UNAVAILABLE)?;
        let mut r = client.get(url).send().await.map_err(|_| UNAVAILABLE)?;
        // No content means no release is published yet.
        if r.status().as_u16() == 204 && limit == FEED_LIMIT {
            return Ok(vec![]);
        }
        let total = r.content_length();
        require(
            r.status().as_u16() == 200 && total.is_none_or(|n| n <= limit as u64),
            UNAVAILABLE,
        )?;
        let mut data = vec![];
        while let Some(b) = r.chunk().await.map_err(|_| UNAVAILABLE)? {
            require(data.len() + b.len() <= limit, INVALID)?;
            data.extend_from_slice(&b);
            progress(data.len(), total)
        }
        require(!data.is_empty(), INVALID)?;
        Ok(data)
    }
    /// Reads the feed. `pending` is set when it announces a newer version
    /// with a package for this platform.
    pub async fn check(&self, app: &tauri::AppHandle) -> Result<Checked> {
        let bytes = self
            .get(self.url.clone(), FEED_LIMIT, &mut |_, _| ())
            .await?;
        if bytes.is_empty() {
            return Ok(Checked {
                policy: Policy {
                    minimum: None,
                    rollout: 100,
                },
                pending: None,
            });
        }
        let json: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
        self.read(app, json)
    }
    fn read<R: tauri::Runtime>(&self, app: &tauri::AppHandle<R>, json: Value) -> Result<Checked> {
        let policy = policy(&json)?;
        let pending = self.load(app, json.clone())?.map(|u| Pending {
            offer: Offer {
                version: u.version.clone(),
                notes: notes(u.body.as_deref()),
                words: words(&json),
            },
            metadata: json,
        });
        Ok(Checked { policy, pending })
    }
    /// Downloads and verifies the package `pending` announced. Nothing is
    /// installed here.
    pub async fn fetch(
        &self,
        app: &tauri::AppHandle,
        pending: &Pending,
        progress: &mut (dyn FnMut(usize, Option<u64>) + Send),
    ) -> Result<(Update, Vec<u8>)> {
        let item = self.load(app, pending.metadata.clone())?.ok_or(INVALID)?;
        require(item.version == pending.offer.version, INVALID)?;
        let data = self
            .get(item.download_url.clone(), PACKAGE_LIMIT, progress)
            .await?;
        item.verify(&data).map_err(|_| INVALID)?;
        Ok((item, data))
    }
}

#[cfg(test)]
impl Pending {
    pub fn sample(version: &str) -> Self {
        Self {
            offer: Offer {
                version: version.into(),
                notes: String::new(),
                words: Words::new(),
            },
            metadata: Value::Null,
        }
    }
}
#[cfg(test)]
impl Source {
    pub fn sample() -> Self {
        Self {
            key: "untrusted test key",
            url: Url::parse("https://updates.example/stable/latest.json").unwrap(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, path::Path, process::Command};

    fn v(s: &str) -> Version {
        plain(s).unwrap()
    }

    #[test]
    fn words_are_short_lines_and_never_refuse_a_feed() {
        let got = words(&json!({"words": {
            "ko": ["하나", "둘\u{7}", "", 3, "셋", "넷", "다섯"],
            "en": "not a list",
            "../x": ["no"],
        }}));
        assert_eq!(got.len(), 1);
        assert_eq!(got["ko"], ["하나", "둘", "셋", "넷"]);
        assert!(words(&json!({"words": []})).is_empty());
        assert!(words(&json!({})).is_empty());
    }

    #[test]
    fn release_numbers_are_plain() {
        assert!(plain("0.3.0").is_some());
        assert!(plain("10.20.30").is_some());
        for bad in [
            "0.3",
            "0.3.0.1",
            "v0.3.0",
            "0.3.0-beta.1",
            "0.3.0+1",
            "",
            "01.2.3",
            "a.b.c",
        ] {
            assert!(plain(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn policy_defaults_and_rejects_unknown_shapes() {
        assert_eq!(
            policy(&json!({"version":"1.0.0"})).unwrap(),
            Policy {
                minimum: None,
                rollout: 100
            }
        );
        let p = policy(&json!({"policy":{"minimum":"0.2.1","rollout":25}})).unwrap();
        assert_eq!(p.minimum, Some(v("0.2.1")));
        assert_eq!(p.rollout, 25);
        assert_eq!(
            policy(&json!({"policy":{"minimum":null}})).unwrap().minimum,
            None
        );
        for bad in [
            json!({"policy":{"rollout":101}}),
            json!({"policy":{"rollout":-1}}),
            json!({"policy":{"rollout":"50"}}),
            json!({"policy":{"minimum":"latest"}}),
            json!({"policy":{"minimum":"0.2.1-rc.1"}}),
            json!({"policy":{"force":true}}),
            json!({"policy":[]}),
        ] {
            assert!(policy(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn minimum_compares_as_versions() {
        let current = v("0.9.0");
        assert!(below(&current, Some(&v("0.10.0"))));
        assert!(!below(&current, Some(&v("0.9.0"))));
        assert!(!below(&current, Some(&v("0.8.12"))));
        assert!(!below(&current, None));
    }

    #[test]
    fn rollout_buckets_are_stable_spread_and_bypassable() {
        let p = |rollout| Policy {
            minimum: None,
            rollout,
        };
        assert_eq!(bucket(7, "1.2.0"), bucket(7, "1.2.0"));
        let mut hits = [0u32; 10];
        let mut moved = 0;
        for seed in 0..10_000u64 {
            let b = bucket(seed, "1.2.0");
            assert!(b < 100);
            hits[b as usize / 10] += 1;
            moved += u32::from(b != bucket(seed, "1.2.1"));
        }
        // Roughly a tenth in each decile, and a new version reshuffles.
        assert!(hits.iter().all(|h| (800..1200).contains(h)), "{hits:?}");
        assert!(moved > 9_000);
        let share = |rollout| {
            (0..10_000u64)
                .filter(|s| eligible(&p(rollout), *s, "1.2.0", false, false))
                .count()
        };
        assert_eq!(share(0), 0);
        assert_eq!(share(100), 10_000);
        assert!((2_200..2_800).contains(&share(25)));
        assert!(eligible(&p(0), 1, "1.2.0", true, false));
        assert!(eligible(&p(0), 1, "1.2.0", false, true));
    }

    #[test]
    fn notes_are_plain_and_capped() {
        assert_eq!(
            notes(Some(" 고친 점\n- 하나\u{1b}[31m ")),
            "고친 점\n- 하나[31m"
        );
        assert_eq!(notes(None), "");
        assert_eq!(
            notes(Some(&"가".repeat(5_000))).chars().count(),
            NOTES_LIMIT
        );
    }

    // Generate a disposable key and use the same plugin verification path as
    // the installer, without downloading, executing, or installing a package.
    #[test]
    fn signed_and_tampered_updater_packages() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let run = |args: &[&str]| {
            let result = Command::new("node")
                .arg(root.join("node_modules/@tauri-apps/cli/tauri.js"))
                .env_remove("TAURI_SIGNING_PRIVATE_KEY")
                .env_remove("TAURI_SIGNING_PRIVATE_KEY_PATH")
                .env_remove("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
                .current_dir(dir)
                .arg("signer")
                .args(args)
                .output()
                .unwrap();
            assert!(result.status.success(), "Failed to sign temporary fixture")
        };
        run(&["generate", "--ci", "-w", "sample", "-p", "test-passphrase"]);
        let valid = b"inert fixture 99.1.2";
        fs::write(dir.join("fixture"), valid).unwrap();
        run(&[
            "sign",
            "-f",
            "sample",
            "-p",
            "test-passphrase",
            "--app-version",
            "99.1.2",
            "fixture",
        ]);
        let key = fs::read_to_string(dir.join("sample.pub")).unwrap();
        let signature = fs::read_to_string(dir.join("fixture.sig")).unwrap();
        let key = key.trim().to_owned().leak();
        let signature = signature.trim();
        let mut ctx = tauri::test::mock_context(tauri::test::noop_assets());
        ctx.config_mut().plugins.0.insert(
            "updater".into(),
            json!({"pubkey":key,"endpoints":[],"requireSignedVersion":true}),
        );
        let app = tauri::test::mock_builder()
            .plugin(
                tauri_plugin_updater::Builder::new()
                    .pubkey(key.to_string())
                    .build(),
            )
            .build(ctx)
            .unwrap();
        let source = Source {
            key,
            url: Url::parse("https://updates.example/stable/latest.json").unwrap(),
        };
        let manifest =
            |version: &str, url: &str| json!({"version":version,"url":url,"signature":signature});
        let url = "https://updates.example/stable/99.1.2/desktop";
        let release = source
            .load(app.handle(), manifest("99.1.2", url))
            .unwrap()
            .unwrap();
        assert!(release.verify(valid).is_ok());
        assert!(release.verify(b"inert fixture 99.1.3").is_err());
        let impostor = source
            .load(app.handle(), manifest("99.1.5", url))
            .unwrap()
            .unwrap();
        assert!(impostor.verify(valid).is_err());
        assert!(source
            .load(app.handle(), manifest("0.0.0", url))
            .unwrap()
            .is_none());
        for bad in [
            "http://updates.example/file",
            "https://updates.example.evil/file",
            "https://user@updates.example/file",
            "https://updates.example/file?a=b",
        ] {
            assert!(source.load(app.handle(), manifest("99.1.2", bad)).is_err());
        }
        assert!(source
            .load(app.handle(), manifest("99.1.2-beta.1", url))
            .is_err());

        // The multi-platform feed the release scripts write, with a policy.
        let platforms: serde_json::Map<String, Value> = [
            "darwin-aarch64",
            "darwin-x86_64",
            "windows-x86_64",
            "windows-x86_64-nsis",
        ]
        .iter()
        .map(|k| (k.to_string(), json!({"url":url,"signature":signature})))
        .collect();
        let feed = json!({
            "version":"99.1.2","notes":"고친 점","pub_date":"2026-12-19T00:00:00Z",
            "platforms":platforms,"policy":{"minimum":"0.2.0","rollout":10}
        });
        let checked = source.read(app.handle(), feed.clone()).unwrap();
        assert_eq!(checked.policy.minimum, Some(v("0.2.0")));
        assert_eq!(checked.policy.rollout, 10);
        let pending = checked.pending.unwrap();
        assert_eq!(pending.offer.version, "99.1.2");
        assert_eq!(pending.offer.notes, "고친 점");
        let mut broken = feed.clone();
        broken["policy"]["rollout"] = json!(500);
        assert!(source.read(app.handle(), broken).is_err());
        let mut older = feed;
        older["version"] = json!("0.0.1");
        assert!(source.read(app.handle(), older).unwrap().pending.is_none());
        println!("SIGNED valid=1 altered_denied=1 version_denied=1 downgrade_denied=1 origins_denied=4 prerelease_denied=1 feed=1 installed=0");
    }
}
