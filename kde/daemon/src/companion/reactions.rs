//! The character's reactions: which mood an event deserves, and how a burst of
//! events becomes one reaction.
//!
//! Everything here is pure. The registry watcher and the approvals signal
//! watcher feed [`transition`] and [`outcome_mood`]; the reaction task in
//! `mod.rs` owns a [`Debounce`] and turns its answer into `Reaction` signals.

use crate::registry::{BlockedOn, State};

/// The nine moods the contract's `Reaction` signal carries
/// (kde/dbus/org.coucou.Daemon1.xml), the same names the widget draws
/// (`logic.js`, `MOODS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Greet,
    Happy,
    Alert,
    Gulp,
    Sleep,
    Wake,
    Dizzy,
    Love,
    Annoyed,
}

impl Mood {
    pub fn as_str(self) -> &'static str {
        match self {
            Mood::Greet => "greet",
            Mood::Happy => "happy",
            Mood::Alert => "alert",
            Mood::Gulp => "gulp",
            Mood::Sleep => "sleep",
            Mood::Wake => "wake",
            Mood::Dizzy => "dizzy",
            Mood::Love => "love",
            Mood::Annoyed => "annoyed",
        }
    }

    /// Which mood wins when several arrive inside one debounce window. A card
    /// waiting for a person is the most important thing on screen; a `wake` or a
    /// `sleep` is the least, because anything that just happened already says
    /// the character is awake.
    fn priority(self) -> u8 {
        match self {
            Mood::Alert => 90,
            Mood::Gulp => 80,
            Mood::Love => 70,
            Mood::Annoyed => 60,
            Mood::Dizzy => 50,
            Mood::Happy => 40,
            Mood::Greet => 30,
            Mood::Wake => 20,
            Mood::Sleep => 10,
        }
    }
}

/// The mood a session's state change deserves, or none.
///
/// `old` is what this daemon last saw for that session (None: it is new). Only
/// transitions react: a `Changed` signal also arrives for every step, and a
/// character that jumps on each of those is noise.
pub fn transition(old: Option<State>, new: State, blocked: Option<BlockedOn>) -> Option<Mood> {
    let Some(previous) = old else {
        // herdr reports sessions that ended before it first saw them.
        return (new != State::Gone).then_some(Mood::Greet);
    };
    if new == State::Blocked
        && previous != State::Blocked
        && matches!(blocked, Some(BlockedOn::Approval) | Some(BlockedOn::Question))
    {
        // A card is up. `blockedOn: terminal` is the opposite: the prompt went
        // back to the agent's own window, which is not something to celebrate.
        return Some(Mood::Alert);
    }
    if new == State::Error && previous != State::Error {
        return Some(Mood::Annoyed);
    }
    if new == State::Done && previous != State::Done {
        return Some(Mood::Happy);
    }
    None
}

/// The mood for the approval queue's `Resolved(id, outcome, by)`.
///
/// `terminal` is an agent asking in its own window and `answered` is a question
/// the user filled in: both are ordinary work continuing, so they get no
/// reaction. `gone` is an agent that left: nothing to say.
pub fn outcome_mood(outcome: &str) -> Option<Mood> {
    match outcome {
        "allow" => Some(Mood::Love),
        "deny" => Some(Mood::Gulp),
        "expired" => Some(Mood::Dizzy),
        _ => None,
    }
}

/// How long a burst is collected before the reaction is shown. Short enough
/// that a request still feels immediate, long enough that one turn of an agent
/// (start, tool, tool, finish) is one greeting rather than four faces.
pub const WINDOW_MS: u64 = 200;

/// Collects the moods of one window and yields the most important one.
///
/// Deliberately not a sliding window: a continuous stream of events must not
/// postpone the reaction for ever, so the deadline is set by the first mood and
/// never moved.
#[derive(Debug, Default)]
pub struct Debounce {
    deadline: Option<u64>,
    best: Option<Mood>,
}

impl Debounce {
    pub fn push(&mut self, now_ms: u64, mood: Mood) {
        if self.deadline.is_none() {
            self.deadline = Some(now_ms.saturating_add(WINDOW_MS));
        }
        match self.best {
            Some(best) if best.priority() >= mood.priority() => {}
            _ => self.best = Some(mood),
        }
    }

    pub fn pending(&self) -> bool {
        self.deadline.is_some()
    }

    /// How long the caller should wait before calling [`Debounce::take`]; 0 when
    /// nothing is waiting.
    pub fn wait_ms(&self, now_ms: u64) -> u64 {
        match self.deadline {
            Some(deadline) => deadline.saturating_sub(now_ms),
            None => 0,
        }
    }

    /// The window's mood once it has closed, else none.
    pub fn take(&mut self, now_ms: u64) -> Option<Mood> {
        match self.deadline {
            Some(deadline) if now_ms >= deadline => {
                self.deadline = None;
                self.best.take()
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_session_greets_and_a_gone_one_does_not() {
        assert_eq!(transition(None, State::Idle, None), Some(Mood::Greet));
        assert_eq!(transition(None, State::Working, None), Some(Mood::Greet));
        assert_eq!(transition(None, State::Gone, None), None);
    }

    #[test]
    fn only_real_transitions_react() {
        assert_eq!(transition(Some(State::Working), State::Working, None), None);
        assert_eq!(transition(Some(State::Working), State::Done, None), Some(Mood::Happy));
        assert_eq!(transition(Some(State::Done), State::Done, None), None);
        assert_eq!(transition(Some(State::Working), State::Error, None), Some(Mood::Annoyed));
        assert_eq!(transition(Some(State::Error), State::Error, None), None);
        assert_eq!(transition(Some(State::Done), State::Working, None), None, "back to work is no mood");
        assert_eq!(transition(Some(State::Idle), State::Gone, None), None);
    }

    #[test]
    fn a_card_alerts_but_a_hand_back_does_not() {
        assert_eq!(
            transition(Some(State::Working), State::Blocked, Some(BlockedOn::Approval)),
            Some(Mood::Alert)
        );
        assert_eq!(
            transition(Some(State::Working), State::Blocked, Some(BlockedOn::Question)),
            Some(Mood::Alert)
        );
        assert_eq!(transition(Some(State::Working), State::Blocked, Some(BlockedOn::Terminal)), None);
        assert_eq!(transition(Some(State::Working), State::Blocked, None), None);
        assert_eq!(transition(Some(State::Blocked), State::Blocked, Some(BlockedOn::Approval)), None);
    }

    #[test]
    fn the_outcomes_with_a_face_are_the_three_the_brief_names() {
        assert_eq!(outcome_mood("allow"), Some(Mood::Love));
        assert_eq!(outcome_mood("deny"), Some(Mood::Gulp));
        assert_eq!(outcome_mood("expired"), Some(Mood::Dizzy));
        for quiet in ["terminal", "answered", "gone", "", "something-new"] {
            assert_eq!(outcome_mood(quiet), None, "{quiet}");
        }
    }

    #[test]
    fn a_burst_is_one_reaction_and_the_most_important_wins() {
        let mut d = Debounce::default();
        assert!(!d.pending());
        d.push(1_000, Mood::Greet);
        d.push(1_010, Mood::Happy);
        d.push(1_050, Mood::Annoyed);
        assert_eq!(d.wait_ms(1_050), 150);
        assert_eq!(d.take(1_199), None, "the window is not over");
        assert_eq!(d.take(1_200), Some(Mood::Annoyed));
        assert!(!d.pending());
        assert_eq!(d.take(1_300), None);
    }

    #[test]
    fn the_deadline_is_set_by_the_first_mood_and_never_moved() {
        let mut d = Debounce::default();
        d.push(0, Mood::Happy);
        for at in 50..=190 {
            d.push(at, Mood::Greet);
        }
        assert_eq!(d.wait_ms(190), 10, "a stream of events cannot postpone it");
        assert_eq!(d.take(200), Some(Mood::Happy));
    }

    #[test]
    fn a_later_far_more_important_mood_still_waits_for_the_same_window() {
        let mut d = Debounce::default();
        d.push(0, Mood::Sleep);
        d.push(100, Mood::Alert);
        assert_eq!(d.take(WINDOW_MS), Some(Mood::Alert));
    }

    #[test]
    fn mood_names_are_the_contracts() {
        for mood in [
            Mood::Greet,
            Mood::Happy,
            Mood::Alert,
            Mood::Gulp,
            Mood::Sleep,
            Mood::Wake,
            Mood::Dizzy,
            Mood::Love,
            Mood::Annoyed,
        ] {
            assert!(
                ["greet", "happy", "alert", "gulp", "sleep", "wake", "dizzy", "love", "annoyed"]
                    .contains(&mood.as_str()),
                "{} is not in the contract",
                mood.as_str()
            );
        }
    }
}
