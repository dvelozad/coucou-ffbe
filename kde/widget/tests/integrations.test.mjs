// Integrations: GitHub's review requests and the user's open pull requests, and
// the phone KDE Connect knows about. Shapes and the few derived labels are in
// contents/code/integrations.js (kde/widget/tests/integrations.test.mjs).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../org.coucou.panel/contents/code/integrations.js", import.meta.url), "utf8")
    .replace(".pragma library", "");
const I = new Function(`${src}; return { DEFAULT_CAP, section, available, why, listOf, text,
    numberOrNull, take, ageText, refOf, clickable, interfaceMissing, rowCount, reviewRows, pullRows,
    checkTone, reviewKey, notifications, login, deviceRows, batteryText, deviceState };`)();

const now = new Date(2026, 11, 4, 9, 0, 0).getTime();   // Friday 4 Dec 2026, 09:00 local
const ago = (minutes) => new Date(now - minutes * 60000).toISOString();

const snapshot = {
    github: {
        available: true,
        why: "",
        login: "octocat",
        notifications: 3,
        asOf: ago(5),
        reviewRequests: [
            { repo: "owner/repo", number: 12, title: "Fix the thing", author: "ada",
              url: "https://github.com/owner/repo/pull/12", updatedAt: ago(10) },
            { repo: "other/proj", number: 9, title: "Older", author: "grace",
              url: "", updatedAt: ago(24 * 60) }
        ],
        myPullRequests: [
            { repo: "me/proj", number: 21, title: "Green", checks: "passing",
              reviewDecision: "approved", url: "https://github.com/me/proj/pull/21",
              updatedAt: ago(20) },
            { repo: "me/proj", number: 22, title: "Red", checks: "failing",
              reviewDecision: "changes_requested", url: "https://github.com/me/proj/pull/22",
              updatedAt: ago(30) },
            { repo: "me/proj", number: 23, title: "Waiting", checks: "pending",
              reviewDecision: "review_required", url: "javascript:alert(1)",
              updatedAt: ago(40) },
            { repo: "me/proj", number: 24, title: "Quiet", checks: "none",
              reviewDecision: "", url: "", updatedAt: "" }
        ]
    },
    phone: {
        available: true,
        why: "",
        asOf: ago(1),
        devices: [
            { id: "abcdef0123456789", name: "Pixel 7", reachable: true, paired: true, battery: 80 },
            { id: "0123456789abcdef", name: "Tablet", reachable: false, paired: true, battery: null },
            { id: "fedcba9876543210", name: "Old phone", reachable: false, paired: false, battery: 0 },
            { id: "aaaabbbbccccdddd", name: "Mystery", reachable: null, paired: null, battery: null }
        ]
    }
};

test("a section is there, absent, or present but not available", () => {
    assert.equal(I.section(snapshot, "github") !== null, true);
    assert.equal(I.section({}, "github"), null);
    assert.equal(I.section(null, "github"), null);
    assert.equal(I.section({ github: [] }, "github"), null);
    assert.equal(I.available(I.section(snapshot, "github")), true);
    const off = { available: false, why: "gh is not logged in" };
    assert.equal(I.available(off), false);
    assert.equal(I.why(off), "gh is not logged in");
    assert.equal(I.why({ available: true }), "");
    assert.deepEqual(I.take([1, 2, 3, 4], 2), [1, 2]);
    assert.deepEqual(I.take(null, 2), []);
    assert.equal(I.DEFAULT_CAP > 0, true);
    assert.equal(I.numberOrNull(null), null);
    assert.equal(I.numberOrNull(0), 0);
    assert.equal(I.numberOrNull("3"), null);
});

test("ages, and the empty string for a time that is not one", () => {
    assert.equal(I.ageText(new Date(now - 30 * 1000).toISOString(), now), "just now");
    assert.equal(I.ageText(new Date(now - 12 * 60000).toISOString(), now), "12 min ago");
    assert.equal(I.ageText(new Date(now - 3 * 3600000).toISOString(), now), "3 h ago");
    assert.equal(I.ageText(new Date(now - 2 * 86400000).toISOString(), now), "2 d ago");
    assert.equal(I.ageText("", now), "");
    assert.equal(I.ageText(null, now), "");
    assert.equal(I.ageText("not a date", now), "");
});

test("a row's reference and whether it may be opened", () => {
    assert.equal(I.refOf("owner/repo", 12), "owner/repo#12");
    assert.equal(I.refOf("owner/repo", null), "owner/repo");
    assert.equal(I.refOf("", 12), "#12");
    assert.equal(I.refOf(null, null), "");
    assert.equal(I.clickable("https://github.com/o/r/pull/1"), true);
    assert.equal(I.clickable(""), false);
    assert.equal(I.clickable("javascript:alert(1)"), false);
    assert.equal(I.clickable("https://example.com/o/r"), false);
});

test("an absent interface is told apart from a broken one", () => {
    assert.equal(I.interfaceMissing("org.freedesktop.DBus.Error.UnknownInterface", ""), true);
    assert.equal(I.interfaceMissing("org.freedesktop.DBus.Error.UnknownMethod",
                                    "No such interface \u201corg.coucou.Integrations1\u201d"), true);
    assert.equal(I.interfaceMissing("org.freedesktop.DBus.Error.UnknownMethod", "No such method"), false);
    assert.equal(I.interfaceMissing("org.coucou.Error.Invalid", "unknown method"), false);
    assert.equal(I.interfaceMissing("org.coucou.Error.Unavailable", ""), false);
    assert.equal(I.interfaceMissing(null, null), false);
});

test("review requests: newest first, a list that was not read stays null", () => {
    const rows = I.reviewRows(snapshot, now, 8);
    assert.equal(rows.count, 2);
    assert.equal(rows.more, 0);
    assert.deepEqual(rows.items[0], {
        repo: "owner/repo", ref: "owner/repo#12", title: "Fix the thing", author: "ada",
        url: "https://github.com/owner/repo/pull/12", when: "10 min ago", clickable: true
    });
    assert.equal(rows.items[1].clickable, false, "no URL, no click");
    assert.equal(rows.items[1].when, "24 h ago");
    // Capped, and the cap says how many are left.
    const capped = I.reviewRows(snapshot, now, 1);
    assert.equal(capped.items.length, 1);
    assert.equal(capped.more, 1);
    // A list the daemon could not read is null, not empty.
    const failed = { github: { available: true, why: "gh search prs failed", reviewRequests: null } };
    assert.equal(I.reviewRows(failed, now, 8), null);
    assert.equal(I.rowCount(I.reviewRows(failed, now, 8)), -1);
    // An empty list is "none", and a section not read yet is null too.
    assert.equal(I.reviewRows({ github: { reviewRequests: [] } }, now, 8).count, 0);
    assert.equal(I.reviewRows({}, now, 8), null);
    assert.equal(I.reviewRows({ github: { reviewRequests: "x" } }, now, 8), null);
});

test("my pull requests: the check dot, the review word, and the caps", () => {
    const rows = I.pullRows(snapshot, now, 8);
    assert.equal(rows.count, 4);
    assert.deepEqual(rows.items.map(r => r.checks), ["passing", "failing", "pending", "none"]);
    assert.deepEqual(rows.items.map(r => r.tone), ["positive", "negative", "neutral", "disabled"]);
    assert.deepEqual(rows.items.map(r => r.review), ["approved", "changes", "required", ""]);
    assert.equal(rows.items[0].clickable, true);
    assert.equal(rows.items[2].clickable, false, "a URL the daemon dropped is not opened");
    assert.equal(rows.items[3].when, "", "no time, no age");
    assert.equal(I.pullRows(snapshot, now, 2).more, 2);
    assert.equal(I.pullRows({ github: { myPullRequests: null } }, now, 2), null);
    assert.equal(I.pullRows({}, now, 2), null);
});

test("check states map to the dot's four tokens, and nothing else", () => {
    assert.equal(I.checkTone("passing"), "positive");
    assert.equal(I.checkTone("failing"), "negative");
    assert.equal(I.checkTone("pending"), "neutral");
    assert.equal(I.checkTone("none"), "disabled");
    assert.equal(I.checkTone("weird"), "disabled");
    assert.equal(I.checkTone(""), "disabled");
    assert.equal(I.reviewKey("approved"), "approved");
    assert.equal(I.reviewKey("changes_requested"), "changes");
    assert.equal(I.reviewKey("review_required"), "required");
    assert.equal(I.reviewKey(""), "");
    assert.equal(I.reviewKey(null), "");
});

test("the notification count is a number or nothing, never zero for unknown", () => {
    assert.equal(I.notifications(snapshot), 3);
    assert.equal(I.notifications({ github: { notifications: 0 } }), 0);
    assert.equal(I.notifications({ github: { notifications: null } }), null);
    assert.equal(I.notifications({ github: {} }), null);
    assert.equal(I.notifications({}), null);
    assert.equal(I.login(snapshot), "octocat");
    assert.equal(I.login({ github: { login: "someone\u0007" } }), "someone\u0007",
        "the daemon cleans text; the page does not edit it again");
    assert.equal(I.login({}), "");
});

test("devices: battery, state, and who may be pinged", () => {
    const rows = I.deviceRows(snapshot, 8);
    assert.equal(rows.count, 4);
    assert.deepEqual(rows.items.map(d => d.state), ["connected", "away", "unpaired", "unknown"]);
    assert.deepEqual(rows.items.map(d => d.batteryText), ["80 %", "", "0 %", ""]);
    assert.deepEqual(rows.items.map(d => d.canPing), [true, true, false, false]);
    assert.equal(rows.items[1].battery, null);
    assert.equal(I.batteryText(-1), "");
    assert.equal(I.batteryText(101), "");
    assert.equal(I.batteryText(null), "");
    assert.equal(I.batteryText(0), "0 %");
    assert.equal(I.deviceState({ paired: true, reachable: null }), "unknown");
    assert.equal(I.deviceState({ paired: false, reachable: true }), "unpaired");
    assert.equal(I.deviceState(null), "unknown");
    assert.equal(I.deviceRows({ phone: { devices: null } }, 8), null);
    assert.equal(I.deviceRows({}, 8), null);
    assert.equal(I.deviceRows(snapshot, 2).more, 2);
});
