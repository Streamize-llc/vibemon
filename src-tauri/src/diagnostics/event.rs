//! Build Sentry envelopes exclusively from validated local values.
use super::{source_id, Fault, Pending};
use sentry_types::protocol::v7::{
    Envelope, Event, Exception, Frame, Level, Mechanism, OsContext, Stacktrace,
};
use std::time::{Duration, UNIX_EPOCH};

// Resolve only filenames compiled into the public desktop client.
fn source_name(id: u32) -> String {
    [
        "main.rs",
        "lib.rs",
        "shell.rs",
        "account.rs",
        "online.rs",
        "social.rs",
        "journal.rs",
        "state.rs",
        "motion.rs",
        "live.rs",
        "upgrade.rs",
        "updates.rs",
        "sources.rs",
        "history.rs",
        "writer.rs",
        "tools.rs",
        "tray.rs",
        "workspace.rs",
        "diagnostics.rs",
        "native.rs",
        "card.rs",
        "rules.rs",
        "cmd.rs",
        "now.rs",
    ]
    .into_iter()
    .find(|file| source_id(file) == id)
    .map_or_else(|| format!("Source {id:08x}"), str::to_owned)
}

impl Pending {
    pub(super) fn envelope(&self, os_name: &'static str) -> std::io::Result<Vec<u8>> {
        let (component, ty, detail, position) = match self.fault {
            Fault::Startup => ("startup", "LaunchError".into(), "Open desktop".into(), None),
            Fault::Native(code) => (
                "native",
                "NativeCrash".into(),
                format!("Exception 0x{code:08x}"),
                None,
            ),
            Fault::Panic { site, line, column } => (
                "rust",
                "RustPanic".into(),
                source_name(site),
                Some((line, Some(column))),
            ),
            Fault::Handled(op) => ("rust", "DesktopError".into(), format!("{op:?}"), None),
            Fault::Ui { popup, fault } => (
                if popup { "popup" } else { "main" },
                format!("{:?}", fault.kind),
                format!("{:?}", fault.source),
                fault.line.map(|l| (l, fault.column)),
            ),
        };
        let web = matches!(self.fault, Fault::Ui { .. });
        let fatal = self.fault.fatal();
        let unhandled = self.fault.unhandled();
        let location = position
            .map(|(line, col)| format!("{line}:{}", col.unwrap_or(0)))
            .unwrap_or_default();
        let event = Event {
            event_id: self.id,
            timestamp: UNIX_EPOCH + Duration::from_secs(self.date),
            platform: if web { "javascript" } else { "native" }.into(),
            level: if fatal { Level::Fatal } else { Level::Error },
            environment: Some("production".into()),
            release: Some(format!("vibemon-desktop@{}", self.version).into()),
            tags: [
                ("client".into(), "desktop".into()),
                ("os".into(), os_name.into()),
                ("arch".into(), std::env::consts::ARCH.into()),
                ("component".into(), component.into()),
            ]
            .into(),
            contexts: [(
                "os".into(),
                OsContext {
                    name: Some(os_name.into()),
                    ..Default::default()
                }
                .into(),
            )]
            .into(),
            culprit: Some(format!("desktop/{component}/{detail}")),
            fingerprint: vec![
                "desktop".into(),
                os_name.into(),
                component.into(),
                ty.clone().into(),
                detail.clone().into(),
                location.into(),
            ]
            .into(),
            exception: vec![Exception {
                ty,
                value: Some(detail),
                mechanism: Some(Mechanism {
                    ty: if web { "webview" } else { component }.into(),
                    handled: Some(!unhandled),
                    ..Default::default()
                }),
                stacktrace: position.map(|(line, col)| Stacktrace {
                    frames: vec![Frame {
                        filename: Some(if web {
                            "vibemon-ui.js".into()
                        } else {
                            match self.fault {
                                Fault::Panic { site, .. } => source_name(site),
                                _ => "vibemon.rs".into(),
                            }
                        }),
                        lineno: Some(line.into()),
                        colno: col.map(u64::from),
                        in_app: Some(true),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }]
            .into(),
            ..Default::default()
        };
        let mut envelope = Envelope::new();
        envelope.add_item(event);
        let mut bytes = Vec::new();
        envelope.to_writer(&mut bytes)?;
        Ok(bytes)
    }
}
