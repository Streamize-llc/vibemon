//! What a widget keeps, and getting it to the app: a tick, a line that was
//! typed, a best score. A change made while the app does not answer waits
//! here and is sent when it does.
use crate::{
    ask::Silence,
    wire::{Answer, State},
};
use serde_json::Value;
use std::time::{Duration, Instant};

/// How long to wait after nobody answered.
const AGAIN: Duration = Duration::from_millis(1500);

#[derive(Debug)]
pub struct Keep {
    /// What the app keeps, as far as it is known here.
    known: Option<Value>,
    /// Since when. An answer to an older question says nothing new.
    since: Instant,
    /// A change that is not on its way yet, and what it began with.
    next: Option<Value>,
    base: Option<Value>,
    /// The one that is on its way.
    sent: Option<Value>,
    not_before: Instant,
    /// It did not work at the first try, so the person has been told.
    late: bool,
}
/// What came of sending a change.
#[derive(Debug, PartialEq)]
pub enum Told {
    /// It is with the app. The widget gets this, where the phone had changed
    /// something as well.
    Kept { merged: Option<Value>, late: bool },
    /// Not yet: it is tried again. True the first time.
    Waits(bool),
    /// The app does not know this widget any more.
    Lost,
}
impl Keep {
    pub fn new(known: Option<Value>, now: Instant) -> Self {
        Self {
            known,
            since: now,
            next: None,
            base: None,
            sent: None,
            not_before: now,
            late: false,
        }
    }
    /// The app says it keeps this. Gives back whether that is news for the
    /// widget: never over a change of its own that is still here.
    pub fn heard(&mut self, kept: Option<Value>, asked: Instant) -> bool {
        if self.waits() || asked < self.since || kept == self.known {
            return false;
        }
        self.known = kept;
        true
    }
    pub fn known(&self) -> Option<&Value> {
        self.next
            .as_ref()
            .or(self.sent.as_ref())
            .or(self.known.as_ref())
    }
    pub fn change(&mut self, kept: Value) {
        if !self.waits() {
            self.base = self.known.clone()
        }
        self.next = Some(kept)
    }
    pub fn waits(&self) -> bool {
        self.next.is_some() || self.sent.is_some()
    }
    /// The change to send now, with what it began with.
    pub fn due(&mut self, now: Instant) -> Option<(Value, Option<Value>)> {
        if self.sent.is_some() || now < self.not_before {
            return None;
        }
        self.sent = self.next.take();
        Some((self.sent.clone()?, self.base.clone()))
    }
    /// When to look again.
    pub fn wake(&self) -> Option<Instant> {
        (self.sent.is_none() && self.next.is_some()).then_some(self.not_before)
    }
    /// Tries at once, on the way out.
    pub fn hurry(&mut self, now: Instant) {
        self.not_before = now
    }
    pub fn back(&mut self, got: &Result<Answer, Silence>, now: Instant) -> Told {
        let Some(sent) = self.sent.take() else {
            return Told::Waits(false);
        };
        match got {
            Ok(a) if a.state == State::Ok => {
                let all = a.kept.clone().unwrap_or_else(|| sent.clone());
                self.since = now;
                self.known = Some(all.clone());
                // Another change came in the meantime. It began with the one
                // that is with the app now.
                self.base = Some(sent.clone());
                let late = std::mem::take(&mut self.late);
                let merged = (self.next.is_none() && all != sent).then_some(all);
                Told::Kept { merged, late }
            }
            Ok(a) if a.state == State::Unknown => {
                self.next = None;
                Told::Lost
            }
            _ => {
                self.next.get_or_insert(sent);
                self.not_before = now + AGAIN;
                Told::Waits(!std::mem::replace(&mut self.late, true))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok(kept: Value) -> Result<Answer, Silence> {
        Ok(Answer {
            kept: Some(kept),
            ..Answer::default()
        })
    }
    #[test]
    fn a_change_waits_for_the_app_and_keeps_what_it_began_with() {
        let now = Instant::now();
        let mut k = Keep::new(Some(json!(0)), now);
        k.change(json!(1));
        assert_eq!(k.due(now), Some((json!(1), Some(json!(0)))));
        assert_eq!(k.due(now), None);
        assert_eq!(k.back(&Err(Silence::Closed), now), Told::Waits(true));
        k.change(json!(2));
        assert_eq!(k.due(now), None);
        assert_eq!(k.wake(), Some(now + AGAIN));
        // The app came back with what it had. That does not undo the change.
        assert!(!k.heard(Some(json!(0)), now + AGAIN));
        let later = now + AGAIN;
        assert_eq!(k.due(later), Some((json!(2), Some(json!(0)))));
        assert_eq!(k.back(&Err(Silence::Late), later), Told::Waits(false));
        k.hurry(later);
        k.due(later).unwrap();
        let merged = Some(json!([2, 7]));
        assert_eq!(
            k.back(&ok(json!([2, 7])), later),
            Told::Kept { merged, late: true }
        );
        assert!(!k.waits());
        // Asked before that, answered after it.
        assert!(!k.heard(Some(json!(0)), now));
        assert!(k.heard(Some(json!(5)), later));
        assert_eq!(k.known(), Some(&json!(5)));
    }
    #[test]
    fn a_second_change_follows_the_first() {
        let now = Instant::now();
        let mut k = Keep::new(None, now);
        k.change(json!(1));
        k.due(now).unwrap();
        k.change(json!(2));
        assert_eq!(
            k.back(&ok(json!([1, 9])), now),
            Told::Kept {
                merged: None,
                late: false
            }
        );
        assert_eq!(k.due(now), Some((json!(2), Some(json!(1)))));
        let gone = Ok(Answer {
            state: State::Unknown,
            ..Answer::default()
        });
        assert_eq!(k.back(&gone, now), Told::Lost);
        assert!(!k.waits());
    }
}
