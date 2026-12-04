// The approval card's pure half: what kind of request it holds, the rule an
// "always allow" click would make (mirroring the daemon's pattern_of), the
// typed answer cleaned the way the daemon cleans it, and the sentence a reply
// from DecideAlways becomes. Nothing here decides anything; the card and the
// rules page read these results.
.pragma library

// CONTRACT.md 1.6: a typed answer is bounded here, and the daemon applies the
// same bound again on its side.
var MAX_ANSWER = 2000;

var OPERATORS = ["<", ">", ">>", "|", "|&", "||", "&", "&&", "&>", ";"];

// The daemon's `is_interpreter` list (kde/daemon/src/approvals/rules.rs): a
// rule may never cover only the first two words of one of these, because the
// rest of the command is code it would run.
var INTERPRETERS = [
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh",
    "python", "python2", "python3", "perl", "ruby", "node", "nodejs",
    "deno", "bun", "php", "lua", "rscript", "osascript", "pwsh",
    "powershell", "cmd", "sudo", "doas", "su", "env", "xargs", "eval",
    "exec", "source", ".", "nohup", "time", "nice", "ionice", "stdbuf",
    "timeout"
];

// ── The request ───────────────────────────────────────────────────────────────

function kindOf(request) {
    return request ? String(request.kind || "") : "";
}

function isPermission(request) {
    return kindOf(request) === "permission";
}

function isQuestion(request) {
    return kindOf(request) === "question";
}

/** A plan is decided like a permission request, but never becomes a rule. */
function isPlan(request) {
    return kindOf(request) === "plan";
}

/**
 * A question answered with one text field: exactly one question. The daemon's
 * AnswerText refuses a request with several, because the text would answer
 * questions the user never saw.
 */
function singleQuestion(request) {
    return isQuestion(request) && Array.isArray(request.questions)
        && request.questions.length === 1;
}

/** The Markdown a plan carries, or "" for any other request. */
function planText(request) {
    return isPlan(request) ? String(request.plan === undefined || request.plan === null ? "" : request.plan) : "";
}

// ── The rule an "always allow" click would make ───────────────────────────────

/**
 * The daemon's pattern_of(): the command's first two words for Bash, the whole
 * command for an interpreter or a leading `VAR=value`, and the exact command
 * for every other tool. Shown before the click so the user reads the rule, not
 * a promise that it is narrower than it is.
 */
function rulePattern(tool, command) {
    var trimmed = String(command === undefined || command === null ? "" : command).trim();
    if (asciiLower(String(tool === undefined || tool === null ? "" : tool)) !== "bash")
        return trimmed;
    var words = tokens(trimmed).filter(function (word) { return OPERATORS.indexOf(word) < 0; });
    if (words.length === 0)
        return "";
    if (isAssignment(words[0]))
        return trimmed;
    var first = asciiLower(basename(words[0]));
    if (INTERPRETERS.indexOf(first) >= 0)
        return trimmed;
    return words.length > 1 ? first + " " + words[1] : trimmed;
}

/** The project folder a rule is bound to, without the trailing slash. */
function ruleFolder(cwd) {
    var trimmed = String(cwd === undefined || cwd === null ? "" : cwd).trim();
    if (trimmed.length > 1)
        return trimmed.replace(/\/+$/, "");
    return trimmed;
}

/**
 * The rule draft for a permission request, as the daemon would store it, or
 * null when there is nothing to bind (no command, no folder, not a permission).
 * `harness` and `cwd` come from the session, which is where the card has them.
 */
function ruleDraft(request, harness, cwd) {
    if (!isPermission(request))
        return null;
    var tool = String(request.tool === undefined || request.tool === null ? "" : request.tool);
    var command = String(request.command === undefined || request.command === null ? "" : request.command);
    var match = rulePattern(tool, command);
    var folder = ruleFolder(cwd);
    if (match === "" || folder === "")
        return null;
    return {
        harness: String(harness === undefined || harness === null ? "" : harness),
        tool: tool,
        match: match,
        cwd: folder
    };
}

/** Words and operators, quotes respected, nothing executed (the daemon's tokens). */
function tokens(command) {
    var out = [], cur = "", quote = null;
    var chars = Array.from(String(command === undefined || command === null ? "" : command));
    for (var i = 0; i < chars.length; ++i) {
        var c = chars[i];
        if (quote !== null) {
            if (c === quote) {
                quote = null;
            } else if (c === "\\" && quote === '"') {
                i += 1;
                if (i < chars.length)
                    cur += chars[i];
            } else {
                cur += c;
            }
            continue;
        }
        if (c === "'" || c === '"') {
            quote = c;
        } else if (c === "\\") {
            i += 1;
            if (i < chars.length)
                cur += chars[i];
        } else if ("|&;<>".indexOf(c) >= 0) {
            if (cur !== "") {
                out.push(cur);
                cur = "";
            }
            var op = c;
            var next = i + 1 < chars.length ? chars[i + 1] : "";
            if (next === c || (c === "&" && next === ">") || (c === "|" && next === "&")) {
                op += next;
                i += 1;
            }
            out.push(op);
        } else if (/\s/.test(c)) {
            if (cur !== "") {
                out.push(cur);
                cur = "";
            }
        } else {
            cur += c;
        }
    }
    if (cur !== "")
        out.push(cur);
    return out;
}

function basename(word) {
    var at = word.lastIndexOf("/");
    if (at >= 0 && at + 1 < word.length)
        return word.slice(at + 1);
    return word;
}

function isAssignment(word) {
    var at = word.indexOf("=");
    if (at <= 0)
        return false;
    var name = word.slice(0, at);
    if (!/^[A-Za-z_]/.test(name))
        return false;
    return /^[A-Za-z0-9_]+$/.test(name);
}

/** Rust's to_ascii_lowercase(): only A-Z move, so names match the daemon's. */
function asciiLower(text) {
    return String(text).replace(/[A-Z]/g, function (c) { return c.toLowerCase(); });
}

// ── The typed answer ─────────────────────────────────────────────────────────

/**
 * The text the daemon would accept from "Other…": control characters removed
 * and acting as word separators, runs of space collapsed, trimmed, and at most
 * MAX_ANSWER characters. "" means "nothing to send".
 */
function cleanAnswer(text) {
    var chars = Array.from(String(text === undefined || text === null ? "" : text));
    var out = "", used = 0, space = false;
    for (var i = 0; i < chars.length; ++i) {
        if (used >= MAX_ANSWER)
            break;
        var c = chars[i];
        if (isControl(c)) {
            space = true;
            continue;
        }
        if (space && out !== "" && used < MAX_ANSWER) {
            out += " ";
            used += 1;
        }
        space = false;
        if (used < MAX_ANSWER) {
            out += c;
            used += 1;
        }
    }
    return out.trim();
}

function isControl(c) {
    return /[\u0000-\u001f\u007f-\u009f]/.test(c) || c === "\u2028" || c === "\u2029";
}

// ── What a DecideAlways reply says ───────────────────────────────────────────

/**
 * The sentence for the notice after an "always allow" click. `reply` is the
 * daemon's `{allowed, rule, why}`; null means the call itself failed and the
 * request was not decided. `allowed` is true whenever the click was accepted,
 * even when no rule was made: the request was allowed once, and `why` says
 * why no rule was remembered.
 */
function alwaysText(reply) {
    if (!reply || typeof reply !== "object")
        return "Coucou did not answer; the request was not decided.";
    var why = String(reply.why === undefined || reply.why === null ? "" : reply.why).trim();
    if (reply.allowed !== true)
        return why !== "" ? "Not allowed: " + why + "." : "Not allowed.";
    var rule = reply.rule;
    if (rule && typeof rule === "object") {
        var match = String(rule.match === undefined || rule.match === null ? "" : rule.match);
        var cwd = String(rule.cwd === undefined || rule.cwd === null ? "" : rule.cwd);
        return "Remembered: " + match + " in " + cwd + ".";
    }
    return why !== "" ? "Allowed once. No rule was made: " + why + "."
                      : "Allowed once. No rule was made.";
}

/** What a failed Rules/RemoveRule call means, in words. The daemon's own sentence wins. */
function failureText(name, message) {
    var said = String(message === undefined || message === null ? "" : message).trim();
    switch (String(name || "")) {
    case "org.coucou.Error.Refused":
        return said !== "" ? said : "Coucou refused the change from this window.";
    case "org.coucou.Error.NotFound":
        return said !== "" ? said : "That rule is no longer there.";
    case "org.coucou.Error.Invalid":
        return said !== "" ? said : "Coucou cannot use that rule.";
    case "org.coucou.Error.Stale":
        return said !== "" ? said : "The rules changed while this page was open; the list has been reloaded.";
    default:
        return said !== "" ? said
            : "Coucou did not answer (" + (String(name || "") || "no error name") + ").";
    }
}

/**
 * When a rule was made: a relative reading plus the local date and minute.
 * An unreadable timestamp is shown as it came, never guessed.
 */
function ruleWhen(iso, nowMs) {
    var text = String(iso === undefined || iso === null ? "" : iso);
    var at = Date.parse(text);
    if (isNaN(at))
        return text;
    var seconds = Math.max(0, Math.round((Number(nowMs) - at) / 1000));
    var ago = seconds < 60 ? "just now"
            : seconds < 3600 ? Math.round(seconds / 60) + " min ago"
            : seconds < 48 * 3600 ? Math.round(seconds / 3600) + " h ago"
            : Math.round(seconds / 86400) + " d ago";
    var date = new Date(at);
    var pad = function (n) { return (n < 10 ? "0" : "") + n; };
    return ago + " · " + date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-"
        + pad(date.getDate()) + " " + pad(date.getHours()) + ":" + pad(date.getMinutes());
}

