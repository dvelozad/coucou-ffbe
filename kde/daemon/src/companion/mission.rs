//! Mission Control: the Camp party and the characters that have art.
//!
//! `GET {base}/api/party` names the party, the active leader and each member's
//! sprite; `GET {base}/static/companion/party.json` lists the other characters.
//! The addresses are tried in order (loopback first, then whatever tailnet
//! address the user configured), with a four-second budget each, and the last
//! good answer is kept by the caller so a dashboard that is down does not strip
//! every session of its unit.
//!
//! The network lives behind [`MissionControl`] so the tests need no sockets and
//! no server, and the daemon can be started with Mission Control unreachable.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use serde_json::Value;

use super::units::{leader_char_id, unit_tiers, valid_dir, UnitTiers, MOOGLE, MOG};

/// `GET /api/party` under a base address.
pub const PARTY: &str = "api/party";
/// `GET /static/companion/party.json` under the same base address.
pub const CURATED: &str = "static/companion/party.json";
/// The dashboard is on this machine or in the tailnet: four seconds is generous
/// and short enough that the refresh never overlaps the next one.
pub const TIMEOUT: Duration = Duration::from_secs(4);
/// A party list is a few kilobytes; a reader that sends more is not Mission
/// Control and must not grow the daemon's memory.
pub const MAX_BODY: usize = 2 * 1024 * 1024;

/// One HTTP GET, as JSON. None for every way it can fail: no address, no route,
/// a non-2xx answer, a body that is not JSON, or a server that is too slow. The
/// caller only ever falls back.
pub trait MissionControl: Send + Sync {
    fn get<'a>(
        &'a self,
        base: &'a str,
        path: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>>;
}

/// The real one, through `coucou_core::net` (bounded reads, no system proxy for
/// a loopback address, the same client the chat providers use).
pub struct Http;

impl MissionControl for Http {
    fn get<'a>(
        &'a self,
        base: &'a str,
        path: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>> {
        Box::pin(async move {
            let url = coucou_core::net::normalise_server_url(base).ok()?;
            let client = coucou_core::net::client(&url, TIMEOUT).ok()?;
            let response = client.get(coucou_core::net::join(&url, path)).send().await.ok()?;
            if !response.status().is_success() {
                return None;
            }
            let body = coucou_core::net::read_capped(response, MAX_BODY).await.ok()?;
            serde_json::from_slice(&body).ok()
        })
    }
}

/// What Mission Control said, kept whole: the tiers to assign from and the party
/// API for the names and the leader.
#[derive(Clone, Debug, PartialEq)]
pub struct Catalogue {
    pub tiers: UnitTiers,
    pub party: Value,
}

impl Catalogue {
    /// The Camp's own name for a unit ("Kelvin"), when the party lists one; a
    /// sheet's own name may be the Japanese one.
    pub fn name(&self, dir: &str) -> Option<&str> {
        let members = self.party.get("members")?.as_array()?;
        members.iter().find_map(|member| {
            let object = member.as_object()?;
            let member_dir = object
                .get("character")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .or_else(|| object.get("id").and_then(Value::as_str));
            if member_dir != Some(dir) {
                return None;
            }
            object.get("name").and_then(Value::as_str).filter(|n| !n.is_empty())
        })
    }

    /// The name a surface shows under the character, "" when nobody knows it.
    pub fn display_name(&self, dir: &str) -> String {
        self.name(dir).unwrap_or_else(|| default_name(dir)).to_string()
    }

    /// The directory the companion wears: a configured directory as it is,
    /// `"leader"` as the party's active leader, and Mog whenever the answer is
    /// not a directory this build can load.
    pub fn companion_dir(&self, setting: &str) -> String {
        match setting {
            "leader" => leader_char_id(&self.party).unwrap_or_else(|| MOG.to_string()),
            dir if valid_dir(dir) => dir.to_string(),
            _ => MOG.to_string(),
        }
    }
}

/// The name the two Moogles go by when the party does not name them.
pub fn default_name(dir: &str) -> &'static str {
    match dir {
        MOG => "Mog",
        MOOGLE => "Moogle",
        _ => "",
    }
}

/// The setting as [`unit_tiers`] wants it: `"leader"` stays a keyword (the party
/// decides who it is), a directory stays itself, and anything else is Mog.
pub fn setting_for_tiers(setting: &str) -> &str {
    if setting == "leader" {
        "leader"
    } else if valid_dir(setting) {
        setting
    } else {
        MOG
    }
}

/// Asks each address in turn until one answers with a party. The curated list is
/// optional: a dashboard that serves the party but not the other characters
/// still dresses the sessions from the party alone.
pub async fn fetch(
    mission: &dyn MissionControl,
    bases: &[String],
    companion_setting: &str,
) -> Option<Catalogue> {
    let setting = setting_for_tiers(companion_setting);
    for base in bases {
        let Some(party) = mission.get(base, PARTY).await else { continue };
        if !party.is_object() {
            continue;
        }
        let curated = mission.get(base, CURATED).await.unwrap_or(Value::Null);
        return Some(Catalogue { tiers: unit_tiers(&party, &curated, setting), party });
    }
    None
}

#[cfg(test)]
pub(crate) mod fixture {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use serde_json::Value;

    use super::MissionControl;

    /// Answers from a table instead of the network, and remembers what was asked
    /// so a test can check the order of the addresses.
    #[derive(Default)]
    pub(crate) struct Fixture {
        answers: Mutex<HashMap<(String, String), Value>>,
        pub(crate) asked: Mutex<Vec<(String, String)>>,
    }

    impl Fixture {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        pub(crate) fn with(self, base: &str, path: &str, answer: Value) -> Self {
            self.answers
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert((base.to_string(), path.to_string()), answer);
            self
        }

        /// Mission Control goes down: every address stops answering.
        pub(crate) fn forget(&self) {
            self.answers.lock().unwrap_or_else(|p| p.into_inner()).clear();
        }

        pub(crate) fn ask_count(&self) -> usize {
            self.asked.lock().unwrap_or_else(|p| p.into_inner()).len()
        }
    }

    impl MissionControl for Fixture {
        fn get<'a>(
            &'a self,
            base: &'a str,
            path: &'a str,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<Value>> + Send + 'a>> {
            let answer = self
                .answers
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(&(base.to_string(), path.to_string()))
                .cloned();
            {
                let mut asked = self.asked.lock().unwrap_or_else(|p| p.into_inner());
                asked.push((base.to_string(), path.to_string()));
            }
            Box::pin(async move { answer })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::Fixture;
    use super::*;
    use serde_json::json;

    fn party() -> Value {
        json!({ "active": "u1", "party": ["u1", "u2"], "members": [
            { "id": "u1", "character": "u1", "name": "Kelvin" },
            { "id": "u2", "character": "u2", "name": "Newton" }] })
    }

    fn curated() -> Value {
        json!({ "characters": [{ "id": "clive", "dir": "u9" }] })
    }

    const LOOPBACK: &str = "http://127.0.0.1:8811";
    const TAILNET: &str = "https://dashboard.invalid:8811";

    fn bases() -> Vec<String> {
        vec![LOOPBACK.to_string(), TAILNET.to_string()]
    }

    #[tokio::test]
    async fn the_first_address_that_answers_wins_and_the_others_are_not_asked() {
        let mission = Fixture::new()
            .with(LOOPBACK, PARTY, party())
            .with(LOOPBACK, CURATED, curated())
            .with(TAILNET, PARTY, json!({ "party": ["z9"], "members": [] }));
        let catalogue = fetch(&mission, &bases(), MOG).await.expect("a catalogue");
        assert_eq!(catalogue.tiers.party, ["u1", "u2"]);
        assert_eq!(catalogue.tiers.others, ["u9"]);
        assert_eq!(mission.ask_count(), 2, "the loopback answered: the tailnet is untouched");
    }

    #[tokio::test]
    async fn a_dead_loopback_falls_through_to_the_configured_address() {
        let mission = Fixture::new().with(TAILNET, PARTY, party());
        let catalogue = fetch(&mission, &bases(), MOG).await.expect("a catalogue");
        assert_eq!(catalogue.tiers.party, ["u1", "u2"]);
        assert!(catalogue.tiers.others.is_empty(), "no curated list: the party alone");
    }

    #[tokio::test]
    async fn no_answer_at_all_keeps_the_caller_on_its_last_good_list() {
        let mission = Fixture::new()
            .with(LOOPBACK, PARTY, json!("not an object"))
            .with(TAILNET, PARTY, json!([1, 2]));
        assert!(fetch(&mission, &bases(), MOG).await.is_none());
        assert!(fetch(&mission, &[], MOG).await.is_none(), "no address configured");
    }

    #[tokio::test]
    async fn the_leader_comes_from_the_party_and_falls_back_to_mog() {
        let mission = Fixture::new().with(LOOPBACK, PARTY, party());
        let catalogue = fetch(&mission, &bases(), "leader").await.expect("a catalogue");
        assert_eq!(catalogue.companion_dir("leader"), "u1");
        assert_eq!(catalogue.companion_dir(""), MOG);
        assert_eq!(catalogue.companion_dir("nonsense dir"), MOG);
        assert_eq!(catalogue.companion_dir(MOOGLE), MOOGLE);
        assert_eq!(catalogue.display_name("u2"), "Newton");
        assert_eq!(catalogue.display_name(MOG), "Mog");
        assert_eq!(catalogue.display_name("unknown"), "");
    }

    #[tokio::test]
    async fn the_party_member_nobody_likes_is_not_a_session_unit() {
        let mission = Fixture::new().with(LOOPBACK, PARTY, party());
        let catalogue = fetch(&mission, &bases(), "u2").await.expect("a catalogue");
        assert_eq!(catalogue.tiers.party, ["u1"], "the companion is not also a session's unit");
        assert_eq!(setting_for_tiers("u2"), "u2");
        assert_eq!(setting_for_tiers(""), MOG);
        assert_eq!(setting_for_tiers("leader"), "leader");
    }
}
