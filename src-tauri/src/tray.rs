//! Native status-item geometry shared by the shell and the screenshot harness.
//! The AppKit button is sized explicitly including the status-item insets.
//! Windows always gets a single square bitmap.
use crew_core::{Phase, Snapshot};
use serde::Serialize;
use tauri::image::Image;

#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub id: String,
    pub mode: usize,
    pub skin: usize,
}
#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub slots: Vec<Slot>,
    pub extra: usize,
    pub hidden_review: bool,
    pub target: Option<String>,
    pub urgent: Option<String>,
    pub tip: String,
    pub moving: bool,
}
impl Line {
    pub fn from(view: &Snapshot, windows: bool, quiet: bool) -> Self {
        let pending = |project: &str| {
            view.drafts.iter().any(|d| {
                d.draft.project == project
                    && !view.posts.iter().any(|p| {
                        p.draft_id == d.draft.id
                            && matches!(
                                p.status,
                                crew_core::Delivery::Confirmed | crew_core::Delivery::LinkPending
                            )
                    })
            })
        };
        let mode = |s: &crew_core::SessionView| match s.session.phase {
            Phase::Review | Phase::Failed => 1,
            _ if pending(&s.session.project)
                && s.handoff
                    .source
                    .as_ref()
                    .is_some_and(|id| view.drafts.iter().any(|d| &d.draft.evidence == id)) =>
            {
                2
            }
            Phase::Working => 0,
            _ => 3,
        };
        let mut order: Vec<_> = view.sessions.iter().collect();
        order.sort_by_key(|s| {
            (
                if s.session.phase == Phase::Review {
                    0
                } else if s.session.phase == Phase::Failed {
                    1
                } else if mode(s) == 2 {
                    2
                } else if mode(s) == 0 {
                    3
                } else {
                    4
                },
                std::cmp::Reverse(s.session.at),
            )
        });
        let urgent = order.first().map(|s| s.session.id.clone());
        let mut slots = Vec::with_capacity(3);
        if !windows {
            for pin in &view.pins {
                if let Some(s) = order.iter().find(|s| &s.session.id == pin) {
                    slots.push(Slot {
                        id: pin.clone(),
                        mode: mode(s),
                        skin: slots.len(),
                    });
                }
            }
        }
        let mut extra = 0;
        let mut hidden_review = false;
        let mut target = None;
        for s in &order {
            if slots.iter().any(|p| p.id == s.session.id) {
                continue;
            }
            if slots.len() < (if windows { 1 } else { 3 }) {
                slots.push(Slot {
                    id: s.session.id.clone(),
                    mode: mode(s),
                    skin: slots.len(),
                });
            } else if !windows {
                extra += 1;
                if target.is_none() {
                    target = Some(s.session.id.clone())
                }
                if s.session.phase == Phase::Review {
                    hidden_review = true;
                }
            }
        }
        let review = order
            .iter()
            .filter(|s| s.session.phase == Phase::Review)
            .count();
        let mut tip = if order.is_empty() {
            "VibeMon · Open Peek".into()
        } else {
            format!(
                "VibeMon · {} sessions · {} waiting · {} drafts",
                order.len(),
                review,
                view.drafts.len()
            )
        };
        if hidden_review {
            tip.push_str(" · A hidden session needs review")
        }
        if slots.is_empty() {
            slots.push(Slot {
                id: String::new(),
                mode: 3,
                skin: 0,
            })
        }
        let moving =
            !quiet && !view.preferences.reduced_motion && slots.iter().any(|s| s.mode == 0);
        Self {
            slots,
            extra,
            hidden_review,
            target,
            urgent,
            tip,
            moving,
        }
    }
    pub fn width(&self, windows: bool) -> usize {
        if windows {
            44
        } else {
            self.slots.len() * 48 + if self.extra > 0 { 54 } else { 0 }
        }
    }
    pub fn points(&self) -> (f64, f64, f64) {
        // AppKit reserves an extra 8 pt per edge on the reference display.
        let pixels = self.width(false) as f64;
        let image = (pixels * 0.46).min(66.);
        (image, 44. * image / pixels, image.ceil() + 16.)
    }
    pub fn hit(&self, x: f64, button: f64, windows: bool) -> Option<String> {
        let (w, _, _) = self.points();
        if button <= 0. || !button.is_finite() {
            return self.urgent.clone();
        }
        let image = w.min(button);
        self.select((x - (button - image) / 2.) / image, windows)
    }
    pub fn select(&self, ratio: f64, windows: bool) -> Option<String> {
        if windows || !ratio.is_finite() {
            return self.urgent.clone();
        }
        let pos = ((self.width(false) as f64 * ratio.clamp(0.0, 0.9999)) / 48.) as usize;
        self.slots
            .get(pos)
            .map(|slot| slot.id.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| self.target.clone())
    }
    pub fn render(&self, windows: bool, frame: usize) -> Image<'static> {
        use std::sync::OnceLock;
        static SHEET: OnceLock<Image<'static>> = OnceLock::new();
        let art = SHEET.get_or_init(|| {
            Image::from_bytes(include_bytes!("../icons/crew.png"))
                .expect("Bundled Mon sprite sheet")
        });
        let w = self.width(windows);
        let mut rgba = vec![0; w * 44 * 4];
        for (n, s) in self
            .slots
            .iter()
            .take(if windows { 1 } else { 3 })
            .enumerate()
        {
            for y in 0..44 {
                let idx = (y * w + n * 48) * 4;
                let col = if self.moving && s.mode == 0 {
                    (frame % 8) * 48
                } else {
                    0
                };
                let a =
                    ((y + (s.skin * 4 + s.mode) * 44) * 384 + col + if windows { 2 } else { 0 })
                        * 4;
                let row = 48.min(w) * 4;
                rgba[idx..idx + row].copy_from_slice(&art.rgba()[a..a + row])
            }
        }
        if self.extra > 0 && !windows {
            let start = w - 54;
            let mut fill = |x: usize, y: usize, dx: usize, dy: usize, c: [u8; 4]| {
                for v in y..(y + dy).min(44) {
                    for u in start + x..(start + x + dx).min(w) {
                        let i = (v * w + u) * 4;
                        rgba[i..i + 4].copy_from_slice(&c);
                    }
                }
            };
            let bg = [14, 23, 38, 255];
            let fg = if self.hidden_review {
                [255, 192, 112, 255]
            } else {
                [224, 247, 242, 255]
            };
            fill(2, 12, 50, 24, bg);
            fill(5, 9, 44, 30, bg);
            if self.hidden_review {
                fill(37, 0, 12, 13, bg);
                fill(40, 2, 6, 7, fg);
                fill(40, 11, 6, 3, fg);
            }
            let nums = [
                [7, 5, 5, 5, 7],
                [2, 6, 2, 2, 7],
                [7, 1, 7, 4, 7],
                [7, 1, 7, 1, 7],
                [5, 5, 7, 1, 1],
                [7, 4, 7, 1, 7],
                [7, 4, 7, 5, 7],
                [7, 1, 2, 2, 2],
                [7, 5, 7, 5, 7],
                [7, 5, 7, 1, 7],
                [0, 2, 7, 2, 0],
            ];
            let digits = if self.extra > 99 {
                vec![9, 9, 10]
            } else if self.extra >= 10 {
                vec![10, self.extra / 10, self.extra % 10]
            } else {
                vec![10, self.extra]
            };
            let step = if digits.len() == 3 { 3 } else { 4 };
            for (i, d) in digits.iter().enumerate() {
                for (y, bits) in nums[*d].iter().enumerate() {
                    for x in 0..3 {
                        if bits & (4 >> x) > 0 {
                            fill(
                                27 - (digits.len() * 4 - 1) * step / 2 + (i * 4 + x) * step,
                                25 - step * 5 / 2 + y * step,
                                step,
                                step,
                                fg,
                            )
                        }
                    }
                }
            }
        }
        Image::new_owned(rgba, w as u32, 44)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slot_budget_action_and_motion() {
        let now = 1_800_000_000_000;
        let mut view = crew_core::demo::sample(now, 0).snapshot(now);
        let line = Line::from(&view, false, false);
        assert_eq!(
            line.slots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            view.pins
        );
        assert_eq!(line.extra, 3);
        assert!(line.hidden_review);
        assert_eq!(line.select(0.98, false), view.selected);
        for (n, p) in view.pins.iter().enumerate() {
            assert_eq!(
                line.select((n as f64 + 0.5) * 48. / 198., false),
                Some(p.clone())
            )
        }
        let win = Line::from(&view, true, false);
        assert_eq!(win.slots.len(), 1);
        assert_eq!(win.slots[0].mode, 1);
        assert_eq!(win.select(0.2, true), view.selected);
        assert_eq!(win.render(true, 2).width(), 44);
        for count in [6, 3, 2, 1, 0] {
            view.sessions.truncate(count);
            let line = Line::from(&view, false, true);
            assert_eq!(line.slots.len(), count.clamp(1, 3));
            let (width, _, button) = line.points();
            assert!(button <= 83.);
            for (index, s) in line
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.id.is_empty())
            {
                for scale in [1., 1.25, 1.5, 2., 3.] {
                    let center = (index as f64 + 0.5) * 48. / line.width(false) as f64;
                    let x = (center * width + (button - width) / 2.) * scale;
                    assert_eq!(line.hit(x / scale, button, false), Some(s.id.clone()));
                }
            }
            if line.extra > 0 {
                assert_eq!(line.hit(button * 0.98, button, false), view.selected);
            }
            assert_eq!(line.render(false, 0).rgba(), line.render(false, 3).rgba());
            assert!(line.render(false, 0).rgba().iter().any(|&c| c != 0));
        }
    }
}
