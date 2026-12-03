//! A Camp unit for every session, and Coucou's own.
//!
//! The rule is a port of `windows/src/mochi/units.ts` (`unitTiers`,
//! `unitHash`, `assignUnits`) and the widget's copy in
//! `linux/plasma/org.coucou.lab/contents/code/lab.js`: every surface must pick
//! the same unit for the same session, so it is ported exactly rather than
//! rewritten. The tests pin the values the TypeScript produces for the same
//! fixtures.
//!
//! Why here and not in the widget: the character's wardrobe has to agree with
//! every row of the sessions list, and the daemon is the only place that sees
//! all of them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Mog, of Narshe: Coucou's default character (`sprite.ts`, `MOOGLES`).
pub const MOG: &str = "u206003007";
/// The classic FFBE Moogle, the other choice in the widget's menu.
pub const MOOGLE: &str = "u100008806";

/// A sprite directory as the API names them: `sprite.ts` refuses anything else.
pub fn valid_dir(dir: &str) -> bool {
    !dir.is_empty()
        && dir.len() <= 40
        && dir.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The two tiers to assign from, in the order a session should get one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitTiers {
    /// Party members other than the companion, as sprite directory names.
    pub party: Vec<String>,
    /// The other Camp characters that have art.
    pub others: Vec<String>,
}

impl UnitTiers {
    fn all(&self) -> Vec<&String> {
        self.party.iter().chain(self.others.iter()).collect()
    }
}

/// `GET /api/party`: `active`, `party` (member ids) and `members` (id plus the
/// sprite `character` and the Camp's `name`).
pub fn leader_id(party: &Value) -> Option<String> {
    let object = party.as_object()?;
    let order = object.get("party")?.as_array()?;
    let empty = Vec::new();
    let members = object.get("members").and_then(Value::as_array).unwrap_or(&empty);
    let has = |id: &str| members.iter().any(|m| member_id(m) == Some(id));
    let active = object.get("active").and_then(Value::as_str).filter(|s| !s.is_empty());
    match active {
        Some(id) if has(id) => Some(id.to_string()),
        _ => order.first().and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
    }
}

/// The directory the leader's sheets live in: its `character`, else its id.
pub fn leader_char_id(party: &Value) -> Option<String> {
    let id = leader_id(party)?;
    let empty = Vec::new();
    let members = party.get("members").and_then(Value::as_array).unwrap_or(&empty);
    let member = members.iter().find(|m| member_id(m) == Some(id.as_str()));
    match member.and_then(|m| m.get("character")).and_then(Value::as_str).filter(|c| !c.is_empty()) {
        Some(character) => Some(character.to_string()),
        None => Some(id),
    }
}

fn member_id(member: &Value) -> Option<&str> {
    member.as_object()?.get("id")?.as_str()
}

/// The party first, minus the companion, then the other characters with art.
///
/// `unit_tiers(party, curated, "leader")` resolves the leader from the party
/// API, exactly as the TypeScript does.
pub fn unit_tiers(party: &Value, curated: &Value, companion: &str) -> UnitTiers {
    let empty = Vec::new();
    let members: Vec<&Value> = party
        .get("members")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
        .iter()
        .filter(|m| m.is_object())
        .collect();
    let leader = if companion == "leader" { leader_char_id(party) } else { Some(companion.to_string()) };

    let party_order = party.get("party").and_then(Value::as_array).unwrap_or(&empty);
    let party: Vec<String> = unique(party_order.iter().filter_map(|id| dir_of(&members, id)))
        .into_iter()
        .filter(|dir| Some(dir) != leader.as_ref())
        .collect();

    let curated_list = curated.get("characters").and_then(Value::as_array).unwrap_or(&empty);
    let others: Vec<String> = unique(
        curated_list
            .iter()
            .filter(|c| c.is_object())
            .filter_map(|c| {
                let dir = c.get("dir").and_then(Value::as_str).filter(|s| !s.is_empty());
                let id = c.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
                dir.or(id).map(str::to_string)
            }),
    )
    .into_iter()
    .filter(|dir| Some(dir) != leader.as_ref() && !party.contains(dir))
    .collect();

    UnitTiers { party, others }
}

/// A member's sprite directory: its `character`, else the id it was listed by.
fn dir_of(members: &[&Value], id: &Value) -> Option<String> {
    // Member ids are strings in the API; a number or an object there is not a
    // session we can dress, and `String(id)` of one would invent a directory.
    let id = id.as_str()?;
    let character = members
        .iter()
        .find(|m| member_id(m) == Some(id))
        .and_then(|m| m.get("character"))
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty());
    Some(character.unwrap_or(id).to_string())
}

/// `[...new Set(list)]`, keeping the first place each value appears.
fn unique(list: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in list {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// The same number the TypeScript gets: `h = h * 31 + charCodeAt(i)`, mod 2³².
/// `encode_utf16` because that is what `charCodeAt` counts.
pub fn unit_hash(text: &str) -> u32 {
    let mut hash: u32 = 0;
    for unit in text.encode_utf16() {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(unit));
    }
    hash
}

/// Session id → unit directory. Sessions already assigned keep theirs; a new one
/// takes a free party member, then a free other, starting at a place that
/// depends only on its id, so the same session gets the same unit on every
/// machine and after a restart. With more sessions than units, units repeat.
pub fn assign_units(
    before: &BTreeMap<String, String>,
    sessions: &[String],
    tiers: &UnitTiers,
) -> BTreeMap<String, String> {
    let all = tiers.all();
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();

    for id in sessions {
        if let Some(unit) = before.get(id) {
            if all.iter().any(|candidate| *candidate == unit) {
                out.insert(id.clone(), unit.clone());
                taken.insert(unit.clone());
            }
        }
    }

    let mut sorted: Vec<&String> = sessions.iter().collect();
    sorted.sort();
    for id in sorted {
        if out.contains_key(id) || all.is_empty() {
            continue;
        }
        let mut pick: Option<String> = None;
        for tier in [&tiers.party, &tiers.others] {
            if tier.is_empty() {
                continue;
            }
            let start = (unit_hash(id) as usize) % tier.len();
            for step in 0..tier.len() {
                let candidate = &tier[(start + step) % tier.len()];
                if !taken.contains(candidate) {
                    pick = Some(candidate.clone());
                    break;
                }
            }
            if pick.is_some() {
                break;
            }
        }
        let unit = pick.unwrap_or_else(|| {
            let index = (unit_hash(id) as usize) % all.len();
            all[index].clone()
        });
        taken.insert(unit.clone());
        out.insert(id.clone(), unit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn api() -> Value {
        json!({ "active": "u1", "party": ["u1", "u2", "u3"], "members": [
            { "id": "u1", "character": "u1" },
            { "id": "u2", "character": "u2" },
            { "id": "u3", "character": "ravus" }] })
    }

    fn curated() -> Value {
        json!({ "characters": [
            { "id": "ravus", "dir": "ravus" },
            { "id": "clive", "dir": "u9" },
            { "id": "regis", "dir": "u8" }] })
    }

    fn tiers() -> UnitTiers {
        UnitTiers { party: vec!["u2".into(), "ravus".into()], others: vec!["u9".into(), "u8".into()] }
    }

    fn empty() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_party_comes_first_without_the_companion_and_without_repeats() {
        // Pinned against `windows/tests/units.test.mjs`'s fixture.
        assert_eq!(unit_tiers(&api(), &curated(), "u1"), tiers());
        assert_eq!(unit_tiers(&api(), &curated(), "leader"), tiers());
        // With the Moogle as companion, the whole party serves.
        assert_eq!(unit_tiers(&api(), &curated(), MOG).party, ids(&["u1", "u2", "ravus"]));
        assert_eq!(unit_tiers(&Value::Null, &Value::Null, MOG), UnitTiers::default());
    }

    #[test]
    fn the_leader_is_the_active_member_then_the_first_of_the_party() {
        assert_eq!(leader_id(&api()).as_deref(), Some("u1"));
        assert_eq!(leader_char_id(&api()).as_deref(), Some("u1"));
        let unknown_active = json!({ "active": "u7", "party": ["u2"], "members": [{ "id": "u2" }] });
        assert_eq!(leader_id(&unknown_active).as_deref(), Some("u2"));
        assert_eq!(leader_char_id(&unknown_active).as_deref(), Some("u2"));
        let empty_active = json!({ "active": "", "party": [], "members": [] });
        assert_eq!(leader_id(&empty_active), None);
    }

    #[test]
    fn the_hash_is_the_scripts() {
        // From `lab.js` (and `units.ts`) on the same strings.
        assert_eq!(unit_hash("w2:p4"), 111_447_811);
        assert_eq!(unit_hash("w4:p1"), 111_507_390);
        assert_eq!(unit_hash("w2:p4-and-a-long-pane-id-that-overflows"), 1_333_588_253);
        assert_eq!(unit_hash(""), 0);
    }

    #[test]
    fn sessions_take_party_units_first_all_different_while_there_are_enough() {
        let two = assign_units(&empty(), &ids(&["w2:p4", "w2:p5"]), &tiers());
        let mut values: Vec<&str> = two.values().map(String::as_str).collect();
        values.sort();
        assert_eq!(values, ["ravus", "u2"]);

        let four = assign_units(&empty(), &ids(&["w2:p4", "w2:p5", "w3:p1", "w4:p1"]), &tiers());
        let distinct: BTreeSet<&String> = four.values().collect();
        assert_eq!(distinct.len(), 4);

        let six = assign_units(&empty(), &ids(&["a:1", "a:2", "a:3", "a:4", "a:5", "a:6"]), &tiers());
        assert_eq!(six.len(), 6, "more sessions than units: units repeat");
    }

    #[test]
    fn the_assignments_are_the_scripts_own() {
        // Every value below is what `lab.js` returned for the same sequence
        // (`window/tests/units.test.mjs`'s "pick the same units" case).
        let mut assigned = empty();
        let rounds: [&[&str]; 4] = [
            &["w4:p1"],
            &["w2:p4", "w2:p5", "w3:p1", "w4:p1"],
            &["w2:p5", "w9:p9"],
            &["a", "b", "c", "d", "e", "f"],
        ];
        let expected: [&[(&str, &str)]; 4] = [
            &[("w4:p1", "u2")],
            &[("w2:p4", "ravus"), ("w2:p5", "u9"), ("w3:p1", "u8"), ("w4:p1", "u2")],
            &[("w2:p5", "u9"), ("w9:p9", "ravus")],
            &[
                ("a", "ravus"),
                ("b", "u2"),
                ("c", "u8"),
                ("d", "u9"),
                ("e", "ravus"),
                ("f", "u9"),
            ],
        ];
        for (panes, want) in rounds.iter().zip(expected) {
            assigned = assign_units(&assigned, &ids(panes), &tiers());
            let want: BTreeMap<String, String> = want.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            assert_eq!(assigned, want, "{panes:?}");
        }
    }

    #[test]
    fn a_session_keeps_its_unit_when_others_come_and_go() {
        let first = assign_units(&empty(), &ids(&["w4:p1"]), &tiers());
        let more = assign_units(&first, &ids(&["w1:p1", "w2:p4", "w4:p1"]), &tiers());
        assert_eq!(more.get("w4:p1"), first.get("w4:p1"));
        let alone = assign_units(&more, &ids(&["w4:p1"]), &tiers());
        assert_eq!(alone.get("w4:p1"), first.get("w4:p1"));
        assert_eq!(assign_units(&first, &ids(&["w4:p1"]), &UnitTiers::default()), empty(), "no units: no markers");
    }

    #[test]
    fn a_unit_that_lost_its_art_is_replaced_and_a_stale_entry_is_dropped() {
        let mut before = BTreeMap::new();
        before.insert("a".to_string(), "gone-from-the-tiers".to_string());
        let out = assign_units(&before, &ids(&["a"]), &tiers());
        assert!(
            tiers().all().iter().any(|unit| Some(unit.as_str()) == out.get("a").map(String::as_str)),
            "a champion whose art left gets a new unit"
        );

        let mut before = BTreeMap::new();
        before.insert("dead".to_string(), "u2".to_string());
        let out = assign_units(&before, &ids(&["a"]), &tiers());
        assert!(!out.contains_key("dead"), "a session that ended is not in the answer");
    }

    #[test]
    fn only_sprite_directories_are_accepted() {
        assert!(valid_dir(MOG));
        assert!(valid_dir("u2"));
        assert!(valid_dir("a-b_c"));
        assert!(!valid_dir(""));
        assert!(!valid_dir("a/b"));
        assert!(!valid_dir("../x"));
        assert!(!valid_dir("two words"));
        assert!(!valid_dir(&"x".repeat(41)));
    }
}
