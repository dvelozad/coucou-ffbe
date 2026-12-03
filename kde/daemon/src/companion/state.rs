//! The overall state the character acts out, and when it goes to sleep.
//!
//! One pure function decides, from what the registry holds, the single state
//! every surface shows: the panel's dot, the popup's line and the character must
//! agree, so the rule lives here and not in QML. The timer that turns the answer
//! into `asleep` is in `mod.rs`; this file only does arithmetic on values a
//! caller passes, so a test moves ten minutes with one argument.

use crate::registry::{Session, State};

/// What the character shows. Declaration order is the reporting priority, most
/// urgent first: a blocked session is worth a person's attention even while
/// another one is working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overall {
    Blocked,
    Error,
    Working,
    Done,
    Idle,
}

impl Overall {
    pub fn as_str(self) -> &'static str {
        match self {
            Overall::Blocked => "blocked",
            Overall::Error => "error",
            Overall::Working => "working",
            Overall::Done => "done",
            Overall::Idle => "idle",
        }
    }

    /// Whether there is anything to report, i.e. whether the character should
    /// stay awake. `Done` counts: a session nobody has looked at is news.
    pub fn busy(self) -> bool {
        self != Overall::Idle
    }
}

/// blocked (a waiting request, or a session blocked on its own prompt) > error >
/// working > done and unseen > idle.
///
/// `pending` is the approval queue's length: a request that has arrived but whose
/// session's own event has not been applied yet still blocks. A request is never
/// merely pending in this daemon, so it does not need a `blocked_on` check here.
pub fn overall(pending: usize, sessions: &[Session]) -> Overall {
    if pending > 0 {
        return Overall::Blocked;
    }
    let mut error = false;
    let mut working = false;
    let mut done = false;
    for session in sessions.iter().filter(|s| s.state != State::Gone) {
        match session.state {
            State::Blocked => return Overall::Blocked,
            State::Error => error = true,
            State::Working => working = true,
            // A done session somebody has opened is not news; the registry drops
            // it back to idle when the UI marks it seen.
            State::Done if !session.seen => done = true,
            _ => {}
        }
    }
    if error {
        Overall::Error
    } else if working {
        Overall::Working
    } else if done {
        Overall::Done
    } else {
        Overall::Idle
    }
}

/// Asleep after `after_min` minutes with nothing to report. 0 keeps the
/// character awake for ever (the user asked for that by setting it).
pub fn asleep(now_ms: u64, last_activity_ms: u64, after_min: u64) -> bool {
    if after_min == 0 {
        return false;
    }
    now_ms.saturating_sub(last_activity_ms) >= after_min.saturating_mul(60_000)
}

/// The looping mood for a state, named as the widget's `logic.js` names it
/// (`moodFor`): the reactions themselves are separate `Reaction` signals, so
/// this is only what the character rests in.
pub fn mood(state: Overall, asleep: bool) -> &'static str {
    if asleep {
        return "sleep";
    }
    match state {
        Overall::Blocked => "alert",
        Overall::Error => "annoyed",
        Overall::Done => "happy",
        Overall::Working | Overall::Idle => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::BlockedOn;

    fn session(state: State) -> Session {
        let mut s = Session::new("local", "claude", "claude", "abc");
        s.state = state;
        s
    }

    fn unseen_done() -> Session {
        let mut s = session(State::Done);
        s.seen = false;
        s
    }

    #[test]
    fn the_priority_is_blocked_error_working_done_idle() {
        let blocked = session(State::Blocked);
        let error = session(State::Error);
        let working = session(State::Working);
        assert_eq!(overall(0, &[]), Overall::Idle);
        assert_eq!(overall(0, &[unseen_done()]), Overall::Done);
        assert_eq!(overall(0, &[unseen_done(), working.clone()]), Overall::Working);
        assert_eq!(overall(0, &[working.clone(), error.clone()]), Overall::Error);
        assert_eq!(overall(0, &[error.clone(), blocked.clone()]), Overall::Blocked);
    }

    #[test]
    fn a_waiting_request_blocks_whatever_the_sessions_say() {
        assert_eq!(overall(1, &[session(State::Working)]), Overall::Blocked);
        assert_eq!(overall(2, &[]), Overall::Blocked);
    }

    #[test]
    fn a_blocked_session_blocks_even_on_its_own_prompt() {
        let mut s = session(State::Blocked);
        s.blocked_on = Some(BlockedOn::Terminal);
        assert_eq!(overall(0, &[s]), Overall::Blocked);
    }

    #[test]
    fn a_done_session_somebody_looked_at_is_not_news() {
        let mut seen = session(State::Done);
        seen.seen = true;
        assert_eq!(overall(0, &[seen]), Overall::Idle);
        assert_eq!(overall(0, &[unseen_done()]), Overall::Done);
    }

    #[test]
    fn a_gone_session_counts_for_nothing() {
        assert_eq!(overall(0, &[session(State::Gone)]), Overall::Idle);
        // Unseen does not matter: herdr still has the pane, the agent does not.
        let mut gone = session(State::Gone);
        gone.seen = false;
        assert_eq!(overall(0, &[gone]), Overall::Idle);
    }

    #[test]
    fn sleep_is_ten_quiet_minutes_and_zero_never_sleeps() {
        assert!(!asleep(0, 0, 10));
        assert!(!asleep(9 * 60_000, 0, 10));
        assert!(asleep(10 * 60_000, 0, 10));
        assert!(asleep(60 * 60_000, 0, 10));
        assert!(!asleep(24 * 60 * 60_000, 0, 0), "0 disables sleep");
        // A clock that went backwards is not a sleep.
        assert!(!asleep(0, 5_000, 10));
    }

    #[test]
    fn the_resting_mood_matches_the_widgets_rule() {
        assert_eq!(mood(Overall::Blocked, false), "alert");
        assert_eq!(mood(Overall::Error, false), "annoyed");
        assert_eq!(mood(Overall::Done, false), "happy");
        assert_eq!(mood(Overall::Working, false), "");
        assert_eq!(mood(Overall::Idle, false), "");
        assert_eq!(mood(Overall::Blocked, true), "sleep");
    }

    #[test]
    fn the_resting_set_is_busy_except_idle() {
        assert!(Overall::Blocked.busy());
        assert!(Overall::Done.busy());
        assert!(!Overall::Idle.busy());
    }
}
