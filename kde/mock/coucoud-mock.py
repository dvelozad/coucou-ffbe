#!/usr/bin/python3
"""coucoud-mock: a stand-in for coucoud that serves the frozen D-Bus contract.

It exists so UI work (the Plasma widget, the Coucou window) can start before the
real daemon is complete. It serves org.coucou.Daemon1, Sessions1, Approvals1,
Harnesses1 (contract 1.0) and Chat1, Storage1, Voice1 (contract 1.1) on
`org.coucou.Daemon` (or --name), object /org/coucou/Daemon, with the
introspection XML read from kde/dbus/ on every start so it cannot drift from
the contract.

    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario busy
    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario approval --request-after 2
    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario chat
    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario storage
    /usr/bin/python3 kde/mock/coucoud-mock.py --scenario voice

Every call is logged to stderr as one JSON line: method, caller executable and
arguments with text bodies reduced to lengths. Never pane text, never
environment values, never a file path or a transcript.

Only Gio/GLib from gi.repository is used; no pip packages.
"""

import argparse
import copy
import hashlib
import json
import os
import random
import re
import signal
import sys
import time
import traceback
import uuid
import warnings
import xml.etree.ElementTree as ET
from datetime import datetime, timedelta, timezone

import gi

gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
DBUS_DIR = os.path.normpath(os.path.join(HERE, "..", "dbus"))
DEFAULT_FIXTURE = os.path.join(HERE, "fixtures", "default.json")

CONTRACT = "1.10"
DEFAULT_NAME = "org.coucou.Daemon"
OBJECT_PATH = "/org/coucou/Daemon"

# Contract 1.0, "Behaviour the contract promises".
SHOWN_TIMEOUT = 0.8
CLICK_GUARD = 0.6
# Approvals1.xml: a presenter keeps its token alive with a Heartbeat every 5 s.
PRESENTER_TIMEOUT = 5.0
MAX_STEPS = 20
# CONTRACT.md 1.8: a persona is a paragraph, not a document.
MAX_PERSONA = 2000

# Contract 1.6: a typed answer is one field, a plan is Markdown a person reads.
MAX_ANSWER_TEXT = 2000
MAX_PLAN_TEXT = 12000

# Contract 1.1: the mock's own pace, chosen so a UI developer sees a stream
# without waiting. The real daemon's speed is whatever the provider does.
CHAT_STREAM_SECONDS = 2.0
DICTATION_TRANSCRIBE_SECONDS = 1.0
JOB_TICK_SECONDS = 0.12
# Contract 2.0: the mock's transcription finishes quickly; four at once is the
# daemon's own limit, mirrored so a UI sees the same refusal.
TRANSCRIBE_SECONDS = 0.4
MAX_TRANSCRIPTIONS = 4
MEDIA_EXTENSIONS = {".wav", ".m4a", ".mp4", ".mov", ".caf", ".aiff", ".aif",
                    ".mp3", ".flac", ".ogg", ".oga", ".opus", ".webm"}

# The fixture has no vocabulary or model list; these are the mock's synthetic
# defaults, shaped like Hex 3.6's JSON (snake_case stays inside the mock).
DEFAULT_VOCABULARY = [
    {"term": "Coucou", "soundsLike": []},
    {"term": "herdr", "soundsLike": ["hurter"]},
    {"term": "Kokkos", "soundsLike": []},
]
DEFAULT_MODELS = [
    {"id": "parakeet_unified_en", "name": "Parakeet Unified English",
     "languages": ["en"], "size": "731 MB",
     "installed": True, "selected": True},
    {"id": "parakeet_v2", "name": "Parakeet v2", "languages": ["en"],
     "size": "729 MB", "installed": True, "selected": False},
    {"id": "parakeet_v3", "name": "Parakeet v3",
     "languages": ["en", "fr", "de"], "size": "1.2 GB",
     "installed": False, "selected": False},
]

# Storage1's TransferOptions thresholds (CONTRACT.md, added in 1.1).
LARGE_BYTES = 500 * 1024 * 1024
RAW_LOG_BYTES = 50 * 1024 * 1024
RAW_EXTENSIONS = {".xtc", ".trr", ".dcd", ".lammpstrj", ".nc", ".h5", ".dump"}
RAW_LOG_PREFIX = "log.lammps"
DEFAULT_FILE_BYTES = 128 * 1024
DEFAULT_RECENT_LIMIT = 20
MAX_TRANSFER_FILES = 20

PROJECT_ID = re.compile(r"^[a-z0-9-]{1,40}$")

SCENARIOS = ("none", "calm", "busy", "approval", "question", "ask", "plan",
             "burst", "restart", "chat", "storage", "voice")

CALLER_CHECKED = {
    ("org.coucou.Daemon1", "SetSettings"),
    ("org.coucou.Sessions1", "Reply"),
    ("org.coucou.Sessions1", "SendKeys"),
    ("org.coucou.Sessions1", "DropFiles"),
    ("org.coucou.Sessions1", "Launch"),
    ("org.coucou.Approvals1", "Decide"),
    ("org.coucou.Approvals1", "Answer"),
    ("org.coucou.Approvals1", "DecideAlways"),
    ("org.coucou.Approvals1", "AnswerText"),
    ("org.coucou.Approvals1", "RemoveRule"),
    ("org.coucou.Harnesses1", "ApplyInstall"),
    ("org.coucou.Harnesses1", "ApplyRemove"),
    # Added in 1.1: anything that leaves the machine or starts a turn.
    ("org.coucou.Chat1", "Send"),
    ("org.coucou.Chat1", "Reset"),
    ("org.coucou.Chat1", "SetModel"),
    # Added in 1.8.
    ("org.coucou.Chat1", "Regenerate"),
    ("org.coucou.Chat1", "SetPersona"),
    ("org.coucou.Storage1", "SetProject"),
    ("org.coucou.Storage1", "FileTo"),
    ("org.coucou.Storage1", "Upload"),
    ("org.coucou.Storage1", "ShareLink"),
    ("org.coucou.Voice1", "StartDictation"),
    ("org.coucou.Voice1", "MeetingToProject"),
    ("org.coucou.Integrations1", "OpenUrl"),
    ("org.coucou.Integrations1", "Ping"),
    # Added in 2.0: everything that changes Hex's own state or reads a file.
    ("org.coucou.Voice1", "AddWord"),
    ("org.coucou.Voice1", "RemoveWord"),
    ("org.coucou.Voice1", "SetModel"),
    ("org.coucou.Voice1", "PasteLast"),
    ("org.coucou.Voice1", "Transcribe"),
}

SEND_KEYS = {"up", "down", "left", "right", "enter", "esc", "tab", "y", "n",
             "1", "2", "3", "4", "5", "6", "7", "8", "9"}

BUSY_STEPS = [
    "Read src/registry.rs",
    "Edit src/widget.qml",
    "Bash: cargo test -p coucou-widget",
    "Grep \"Changed\" kde/",
    "Write src/card.qml",
    "Bash: pytest -q",
    "Read kde/dbus/CONTRACT.md",
    "Edit kde/daemon/src/dbus.rs",
]
CALM_STEPS = ["Read README.md", "Edit notes.md", "Bash: make check", "Grep TODO"]
BUSY_FILES = ["src/widget.qml", "src/card.qml", "src/registry.rs", "in.gcmc",
              "analysis/fit_tail.py"]

# Synthetic, deliberately implausible commands: a UI developer reads them, they
# must never look like something a real agent just ran on this machine.
PERMISSIONS = [
    ("Bash", "cargo test --workspace"),
    ("Edit", "src/widget.qml"),
    ("WebFetch", "https://example.invalid/spec"),
    ("Bash", "rm -rf build/tmp-cache"),
]

QUESTIONS = [
    {"question": "Which branch should I target?", "multiSelect": False,
     "options": [
         {"label": "kde", "description": "The KDE rewrite"},
         {"label": "main", "description": "The shipping app"},
         {"label": "a new worktree", "description": "Try both in parallel"}]},
    {"question": "Which checks should run first?", "multiSelect": True,
     "options": [
         {"label": "unit tests", "description": "Fast, covers the registry"},
         {"label": "QML smoke test", "description": "Starts plasmawindowed"},
         {"label": "nothing yet", "description": "Inspect by hand first"}]},
]

# Contract 1.6: an ExitPlanMode request's plan, synthetic like the rest.
PLAN_TEXT = """## Plan

1. Read the approval queue and the contract.
2. Carry the plan beside a permission request.
3. Approve or keep planning, exactly as in the terminal.

This is mock text: no agent wrote it and nothing will run it."""

# One question, so "Other…" (AnswerText) fits: it answers a request with one
# question, while QUESTIONS above exercises several at once.
SINGLE_QUESTION = [
    {"question": "What should the branch be called?", "multiSelect": False,
     "options": [
         {"label": "feature/split", "description": "A feature branch"},
         {"label": "fix/cards", "description": "A small fix"}]},
]

# What a rule may never cover (CONTRACT.md 1.6). The pipe and compound checks
# are stricter than the contract's minimum: the match is only a prefix, so a
# rule for `cargo test` must not reach `cargo test | tee /etc/passwd`.
OPERATORS = frozenset({"<", ">", ">>", "|", "|&", "||", "&", "&&", "&>", ";"})
INTERPRETERS = frozenset({
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh", "python",
    "python2", "python3", "perl", "ruby", "node", "nodejs", "deno", "bun",
    "php", "lua", "rscript", "osascript", "pwsh", "powershell", "cmd",
    "sudo", "doas", "su", "env", "xargs", "eval", "exec", "source", ".",
    "nohup", "time", "nice", "ionice", "stdbuf", "timeout",
})


def shell_words(command):
    """Words and operators, quotes respected, nothing executed."""
    words, cur, quote = [], [], None
    i = 0
    while i < len(command):
        c = command[i]
        if quote:
            if c == quote:
                quote = None
            elif c == "\\" and quote == '"' and i + 1 < len(command):
                i += 1
                cur.append(command[i])
            else:
                cur.append(c)
        elif c in "'\"":
            quote = c
        elif c == "\\":
            if i + 1 < len(command):
                i += 1
                cur.append(command[i])
        elif c in "|&;<>":
            if cur:
                words.append("".join(cur))
                cur = []
            op = c
            nxt = command[i + 1] if i + 1 < len(command) else ""
            if nxt == c or (c == "&" and nxt == ">") or (c == "|" and nxt == "&"):
                op += nxt
                i += 1
            words.append(op)
        elif c.isspace():
            if cur:
                words.append("".join(cur))
                cur = []
        else:
            cur.append(c)
        i += 1
    if cur:
        words.append("".join(cur))
    return words


def _is_assignment(word):
    name, sep, _ = word.partition("=")
    return bool(sep) and bool(name) and (name[0].isalpha() or name[0] == "_") \
        and all(c.isalnum() or c == "_" for c in name)


def rule_pattern(tool, command):
    """The first two words for Bash (the whole command for an interpreter);
    the exact command for anything else."""
    trimmed = command.strip()
    if str(tool).lower() != "bash":
        return trimmed
    words = [w for w in shell_words(trimmed) if w not in OPERATORS]
    if not words:
        return ""
    if _is_assignment(words[0]):
        return trimmed
    first = os.path.basename(words[0]).lower()
    if first in INTERPRETERS:
        return trimmed
    return "%s %s" % (first, words[1]) if len(words) > 1 else trimmed


def _has_background(command):
    for i, c in enumerate(command):
        if c != "&":
            continue
        prev = command[i - 1] if i else " "
        nxt = command[i + 1] if i + 1 < len(command) else " "
        if prev in ">&|" or nxt in ">&":
            continue
        return True
    return False


def _inside_folder(target, cwd):
    if not cwd or not cwd.startswith("/"):
        return False
    if target.startswith("/"):
        folder = cwd.rstrip("/") or "/"
        return target == folder or target.startswith(folder + "/")
    if target.startswith("~"):
        return False
    depth = 0
    for part in target.split("/"):
        if part in ("", "."):
            continue
        if part == "..":
            depth -= 1
            if depth < 0:
                return False
        else:
            depth += 1
    return True


def _redirection_outside(words, cwd):
    for i, word in enumerate(words):
        if word not in (">", ">>", "&>"):
            continue
        target = words[i + 1] if i + 1 < len(words) else None
        if target is None or target.startswith("&") or target in OPERATORS:
            return target is None
        if not _inside_folder(target, cwd):
            return True
    return False


def rule_refusal(tool, command, cwd):
    """Why this command may never become a rule, or None when it may."""
    del tool
    trimmed = str(command).strip()
    if not trimmed:
        return "an empty command"
    if cwd and not cwd.startswith("/"):
        return "no project folder"
    words = shell_words(trimmed)
    plain = [w for w in words if w not in OPERATORS]
    base = [os.path.basename(w).lower() for w in plain]
    if any(w in ("rm", "rmdir") for w in base):
        return "a command that removes files"
    if any(w in ("sudo", "doas", "su") for w in base):
        return "a command that changes user"
    if any(w in ("curl", "wget", "ssh") for w in base):
        return "a command that reaches the network"
    if any(w == "dd" or w.startswith("mkfs") for w in base):
        return "a command that writes a device"
    if "git" in base and "push" in base[base.index("git") + 1:]:
        return "a push"
    if "|" in words or "|&" in words:
        return "a pipe"
    if any(w in (";", "&&", "||") for w in words) or _has_background(trimmed) \
            or "\n" in trimmed or "`" in trimmed or "$(" in trimmed:
        return "a compound command"
    if _redirection_outside(words, cwd):
        return "a redirection outside the project folder"
    return None


def clean_answer_text(text):
    """The typed answer with control characters gone (as separators), bounded."""
    out, used, space = [], 0, False
    for c in str(text):
        if used >= MAX_ANSWER_TEXT:
            break
        if ord(c) < 32 or ord(c) == 127 or c in ("\u2028", "\u2029"):
            space = True
            continue
        if space and out and used < MAX_ANSWER_TEXT:
            out.append(" ")
            used += 1
        space = False
        if used < MAX_ANSWER_TEXT:
            out.append(c)
            used += 1
    cleaned = "".join(out).strip()
    return cleaned or None


def clip_chars(text, limit):
    return text if len(text) <= limit else text[:limit] + "…"


def now_iso():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def iso_in(seconds):
    when = datetime.now(timezone.utc) + timedelta(seconds=float(seconds))
    return when.strftime("%Y-%m-%dT%H:%M:%SZ")


def die(message):
    print("coucoud-mock: %s" % message, file=sys.stderr, flush=True)
    raise SystemExit(2)


class MockError(Exception):
    """A fault that becomes org.coucou.Error.<kind> on the bus."""

    def __init__(self, kind, message):
        super().__init__(message)
        self.kind = kind
        self.message = message


class Request:
    """One approval or question. Mirrors CONTRACT.md's Request plus timers."""

    def __init__(self, rid, session, kind, tool, command, questions,
                 can_hand_back, ttl, plan=None, harness="", cwd=""):
        self.id = rid
        self.session = session
        self.kind = kind
        self.tool = tool
        self.command = command
        self.questions = questions
        self.plan = plan
        self.harness = harness
        self.cwd = cwd
        self.can_hand_back = bool(can_hand_back)
        self.created_at = now_iso()
        self.expires_at = iso_in(ttl)
        self.expires_mono = None  # set by Approvals.create from its own clock
        self.shown_at = None
        self.shown_token = None
        self.shown_deadline = None
        self.resolved = False
        self.outcome = None
        self.by = None
        self.answers = None

    def as_json(self):
        payload = {
            "id": self.id,
            "session": self.session,
            "kind": self.kind,
            "tool": self.tool,
            "command": self.command,
            "questions": self.questions,
            "createdAt": self.created_at,
            "expiresAt": self.expires_at,
            "canHandBack": self.can_hand_back,
        }
        # Only a plan carries its Markdown (CONTRACT.md, added in 1.6).
        if self.plan is not None:
            payload["plan"] = self.plan
        return payload


class Approvals:
    """The approval queue as a clock-driven state machine.

    Kept free of GLib so the timing rules can be tested directly: everything
    takes `now` (monotonic seconds) from the injected clock. The bus layer polls
    `tick`; the callbacks do the signalling and the session bookkeeping.
    """

    def __init__(self, requested, resolved, clock=time.monotonic):
        self._requested = requested
        self._resolved = resolved
        self._clock = clock
        self.requests = {}
        self.order = []
        self.presenters = {}
        self.rules = []
        self.seq = 0
        self.rule_seq = 0

    # -- presenters ---------------------------------------------------------
    def register(self, surface):
        self.seq += 1
        token = "p-%d-%s" % (self.seq, uuid.uuid4().hex[:8])
        self.presenters[token] = {"surface": surface, "last": self._clock()}
        return token

    def heartbeat(self, token):
        presenter = self.presenters.get(token)
        if presenter is None:
            return False
        presenter["last"] = self._clock()
        return True

    def unregister(self, token):
        return self.presenters.pop(token, None) is not None

    def presenter_alive(self, token, now=None):
        presenter = self.presenters.get(token)
        if presenter is None:
            return False
        now = self._clock() if now is None else now
        return now - presenter["last"] <= PRESENTER_TIMEOUT

    def live_presenters(self, now=None):
        now = self._clock() if now is None else now
        return {token: p for token, p in self.presenters.items()
                if now - p["last"] <= PRESENTER_TIMEOUT}

    # -- rules (CONTRACT.md 1.6) --------------------------------------------
    def matching_rule(self, harness, tool, command, cwd):
        if rule_refusal(tool, command, cwd) is not None:
            return None
        pattern = rule_pattern(tool, command)
        folder = str(cwd).rstrip("/") or str(cwd)
        for rule in self.rules:
            if (rule["harness"] == harness and rule["tool"] == tool
                    and rule["match"] == pattern and rule["cwd"] == folder):
                return rule
        return None

    def add_rule(self, harness, tool, command, cwd):
        refused = rule_refusal(tool, command, cwd)
        if refused is not None:
            raise MockError("Invalid", "no rule for %s" % refused)
        pattern = rule_pattern(tool, command)
        if not pattern:
            raise MockError("Invalid", "no command to match")
        folder = str(cwd).rstrip("/") or str(cwd)
        if not folder:
            raise MockError("Invalid", "no project folder")
        existing = self.matching_rule(harness, tool, command, folder)
        if existing is not None:
            return existing
        self.rule_seq += 1
        rule = {"id": "rule-%06x" % self.rule_seq, "harness": harness,
                "tool": tool, "match": pattern, "cwd": folder,
                "createdAt": now_iso()}
        self.rules.append(rule)
        return rule

    def rules_json(self):
        return json.dumps(self.rules, separators=(",", ":"))

    def remove_rule(self, rule_id):
        for index, rule in enumerate(self.rules):
            if rule["id"] == rule_id:
                del self.rules[index]
                return True
        return False

    # -- queue --------------------------------------------------------------
    def create(self, session, kind, tool, command="", questions=None, ttl=60.0,
               can_hand_back=True, plan=None, harness="", cwd=""):
        now = self._clock()
        self.seq += 1
        if plan is not None:
            plan = clip_chars(str(plan), MAX_PLAN_TEXT)
        request = Request("r-%d" % self.seq, session, kind, tool, command,
                          questions or [], can_hand_back, ttl, plan=plan,
                          harness=harness, cwd=cwd)
        # The injected clock owns every deadline; Request only formats them.
        request.expires_mono = now + float(ttl)
        self.requests[request.id] = request
        self.order.append(request.id)
        # Announce first: without a surface the request is resolved immediately
        # below, but a late subscriber still sees that it existed.
        self._requested(request)
        rule = (self.matching_rule(harness, tool, command, cwd)
                if kind == "permission" else None)
        if rule is not None:
            # The rule's click was the user's click: no presenter, no card.
            self._resolve(request, "rule", rule["id"])
        elif self.live_presenters(now):
            request.shown_deadline = now + SHOWN_TIMEOUT
        else:
            # No surface can show a card: back to the agent's terminal at once.
            self._resolve(request, "terminal", "terminal")
        return request

    def pending(self):
        return [self.requests[rid] for rid in self.order
                if not self.requests[rid].resolved]

    def shown(self, token, rid):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if not self.presenter_alive(token):
            raise MockError("Stale", "presenter token is not alive")
        if request.resolved:
            raise MockError("Stale", "request %s is already resolved" % rid)
        if request.shown_at is None:
            request.shown_at = self._clock()
            request.shown_token = token
        return True

    def decide(self, token, rid, decision):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if decision not in ("allow", "deny"):
            raise MockError("Invalid", "decision must be allow or deny")
        if not self.presenter_alive(token):
            return False
        if request.resolved or request.shown_at is None:
            return False
        if self._clock() - request.shown_at < CLICK_GUARD:
            return False
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, decision, surface)
        return True

    def decide_always(self, token, rid):
        """Allow with a click and record a rule for exactly this request.

        The reply is JSON in every case (CONTRACT.md 1.6): allowed says whether
        the click was accepted; rule is null when none could be made, with why.
        """
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if not self.presenter_alive(token):
            return {"allowed": False, "rule": None,
                    "why": "presenter token is not alive"}
        if request.resolved or request.shown_at is None:
            return {"allowed": False, "rule": None,
                    "why": "the request is not waiting for a card"}
        if self._clock() - request.shown_at < CLICK_GUARD:
            return {"allowed": False, "rule": None, "why": "clicked too soon"}
        surface = self.presenters.get(token, {}).get("surface", "")
        rule, why = None, ""
        if request.kind != "permission":
            why = ("a plan is approved for this request only"
                   if request.kind == "plan"
                   else "a question is answered, never allowed")
        elif not request.command:
            why = "no command to match"
        elif not request.cwd:
            why = "no project folder"
        else:
            refused = rule_refusal(request.tool, request.command, request.cwd)
            if refused is not None:
                why = refused
            else:
                rule = self.add_rule(request.harness, request.tool,
                                     request.command, request.cwd)
                why = "rule made"
        self._resolve(request, "allow", surface)
        return {"allowed": True, "rule": rule, "why": why}

    def answer(self, token, rid, answers):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if not isinstance(answers, dict) or not all(
                isinstance(k, str) and isinstance(v, str)
                for k, v in answers.items()):
            raise MockError("Invalid", "answers must be an object of strings")
        if request.kind != "question":
            raise MockError("Invalid", "request %s is not a question" % rid)
        if not self.presenter_alive(token):
            return False
        if request.resolved or request.shown_at is None:
            return False
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, "answered", surface)
        return True

    def answer_text(self, token, rid, text):
        """A question answered with what the user typed ("Other…")."""
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        cleaned = clean_answer_text(text)
        if cleaned is None:
            raise MockError("Invalid", "the text is empty")
        if request.kind != "question":
            raise MockError("Invalid", "request %s is not a question" % rid)
        if not self.presenter_alive(token):
            return False
        if request.resolved or request.shown_at is None:
            return False
        if self._clock() - request.shown_at < CLICK_GUARD:
            return False
        questions = request.questions or []
        if len(questions) != 1:
            raise MockError("Invalid", "AnswerText answers a request with one question")
        request.answers = {str(questions[0].get("question", "")): cleaned}
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, "answered", surface)
        return True

    def hand_back(self, token, rid):
        request = self.requests.get(rid)
        if request is None:
            raise MockError("NotFound", "no request %s" % rid)
        if request.resolved or request.shown_at is None:
            return False
        if not self.presenter_alive(token):
            return False
        surface = self.presenters.get(token, {}).get("surface", "")
        self._resolve(request, "terminal", surface)
        return True

    def tick(self):
        now = self._clock()
        for rid in list(self.order):
            request = self.requests.get(rid)
            if request is None or request.resolved:
                continue
            if (request.shown_at is None and request.shown_deadline is not None
                    and now >= request.shown_deadline):
                self._resolve(request, "terminal", "terminal")
                continue
            if now >= request.expires_mono:
                self._resolve(request, "expired", "")

    def _resolve(self, request, outcome, by):
        # Exactly once: every later call sees the flag and returns false.
        request.resolved = True
        request.outcome = outcome
        request.by = by
        self._resolved(request, outcome, by)


def split_delta_chunks(text, max_chunks=40):
    """Word-sized Delta chunks that join back into `text` exactly.

    Word by word is what the contract's Delta is for, and a UI that appends
    blindly must still end up with the whole answer. A long text gets grouped so
    the stream stays about two seconds whatever its length.
    """
    words = text.split(" ")
    if not text or not words:
        return []
    size = max(1, (len(words) + max_chunks - 1) // max_chunks)
    chunks = []
    for start in range(0, len(words), size):
        group = words[start:start + size]
        piece = " ".join(group)
        if start + size < len(words):
            piece += " "
        chunks.append(piece)
    return chunks


def is_raw_file(name, size):
    """True for the formats TransferOptions calls raw simulation output."""
    base = os.path.basename(name).lower()
    if os.path.splitext(base)[1] in RAW_EXTENSIONS:
        return True
    return base.startswith(RAW_LOG_PREFIX) and size > RAW_LOG_BYTES


def parse_transfer_options(text):
    """A TransferOptions JSON string, or the conservative defaults.

    Unknown keys are ignored: the contract lets objects gain fields.
    """
    options = {"confirmLarge": False, "confirmRaw": False, "overwrite": False}
    if text is None or text == "":
        return options
    value = parse_json_object(text, "options")
    for key in list(options):
        if key not in value:
            continue
        if not isinstance(value[key], bool):
            raise MockError("Invalid", "options.%s must be a boolean" % key)
        options[key] = value[key]
    return options


def _numbered_name(name, taken):
    """`name` with " (2)", " (3)"… before the extension until it is free."""
    stem, suffix = os.path.splitext(name)
    for number in range(2, 100):
        candidate = "%s (%d)%s" % (stem, number, suffix)
        if candidate.lower() not in taken:
            return candidate
    raise MockError("Refused", "%s has too many copies in the destination" % name)


def plan_transfer(files, existing, options):
    """Apply every TransferOptions rule and return the destinations.

    `files` is [{"from": path, "name": basename, "size": bytes}] and `existing`
    the names already in the destination directory, in any case. The rules run
    in the order the contract lists them: a case-only collision first (Dropbox
    would silently make a conflict copy), then the 500 MB threshold, then raw
    simulation output.
    """
    planned = []
    taken = {name.lower() for name in existing}
    exact = set(existing)
    for item in files:
        name = item["name"]
        clash = name.lower() in taken
        if clash and name not in exact:
            other = next(e for e in existing if e.lower() == name.lower())
            raise MockError(
                "Refused", "%s differs from %s only by case" % (name, other))
        if item["size"] > LARGE_BYTES and not options["confirmLarge"]:
            raise MockError(
                "Refused", "%s is larger than 500 MB; confirmLarge is required"
                % name)
        if is_raw_file(name, item["size"]) and not options["confirmRaw"]:
            raise MockError(
                "Refused", "%s is raw simulation output; confirmRaw is required"
                % name)
        if clash and name in exact and not options["overwrite"]:
            final = _numbered_name(name, taken)
        else:
            final = name
        taken.add(final.lower())
        exact.add(final)
        planned.append({"from": item["from"], "name": final,
                        "size": item["size"]})
    return planned


class Chat:
    """Conversations in memory, plus the model list from the fixture.

    Streaming is the bus layer's job (it owns the GLib timers); this holds the
    turns so History, Reset and the in-flight assistant turn agree.
    """

    def __init__(self, models, current, turns, models_of=None, persona=""):
        self.models = copy.deepcopy(models)
        self.current = current
        self.models_of_map = copy.deepcopy(models_of or {})
        self.persona = persona
        self.conversations = {"": copy.deepcopy(turns)}
        self.seq = 0
        for turn in self.conversations[""]:
            match = re.match(r"^t-(\d+)$", str(turn.get("id", "")))
            if match:
                self.seq = max(self.seq, int(match.group(1)))
        for model in self.models:
            model["current"] = model.get("id") == self.current

    def models_json(self):
        for model in self.models:
            model["current"] = model.get("id") == self.current
        return self.models

    def model(self, model_id):
        return next((m for m in self.models if m.get("id") == model_id), None)

    def models_of(self, provider):
        """The rows of one provider (contract 1.8), `current` on the chosen one.

        A provider the fixture does not describe still lists the rows of its own
        `models` entries, so a fixture written for 1.1 keeps working; a provider
        nowhere at all is None (the bus layer answers NotFound).
        """
        rows = self.models_of_map.get(provider)
        if rows is None:
            source = [m for m in self.models if m.get("provider") == provider]
            if not source:
                return None
            rows = [{"id": m["id"], "label": m.get("label") or m["id"]}
                    for m in source]
        return [{"id": row["id"], "label": row["label"],
                 "current": row["id"] == self.current} for row in rows]

    def next_id(self):
        self.seq += 1
        return "t-%d" % self.seq

    def turns(self, conversation):
        return self.conversations.setdefault(conversation, [])

    def add_turn(self, conversation, turn):
        self.turns(conversation).append(turn)
        return turn

    def history_json(self, conversation):
        return {"conversation": conversation, "model": self.current,
                "turns": self.turns(conversation)}

    def reset(self, conversation):
        self.conversations[conversation] = []

    def find_turn(self, conversation, turn_id):
        return next((t for t in self.turns(conversation)
                     if t.get("id") == turn_id), None)


def dictation_failure(error, target=""):
    """A VoiceResult that says no, in the shape the contract defines."""
    return {"ok": False, "target": target, "chars": 0,
            "delivered": "none", "error": error}


def load_fixture(path):
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, ValueError) as exc:
        die("cannot read fixture %s: %s" % (path, exc))
    if not isinstance(data, dict):
        die("fixture %s is not a JSON object" % path)
    snapshot = data.get("snapshot")
    if not isinstance(snapshot, dict):
        die("fixture has no snapshot object")
    for key in ("machines", "projects", "sessions", "pending"):
        if not isinstance(snapshot.get(key), list):
            die("fixture snapshot.%s must be a list" % key)
    if snapshot["pending"]:
        die("fixture snapshot.pending must be empty: the mock derives pending "
            "requests from its own approval queue")
    if not snapshot["sessions"]:
        die("fixture has no sessions")
    for session in snapshot["sessions"]:
        if not isinstance(session, dict) or not isinstance(session.get("id"), str):
            die("every fixture session needs a string id")
        if not isinstance(session.get("state"), str):
            die("session %s has no state" % session.get("id"))
    for machine in snapshot["machines"]:
        if not isinstance(machine, dict) or not isinstance(machine.get("id"), str):
            die("every fixture machine needs a string id")
    for harness in data.get("harnesses") or []:
        if not isinstance(harness, dict) or not isinstance(harness.get("id"), str):
            die("every fixture harness needs a string id")
    chat = data.get("chat")
    if not isinstance(chat, dict) or not isinstance(chat.get("models"), list):
        die("fixture has no chat.models list (contract 1.1)")
    if not chat["models"]:
        die("fixture chat.models is empty")
    for model in chat["models"]:
        if (not isinstance(model, dict) or not isinstance(model.get("id"), str)
                or not isinstance(model.get("available"), bool)
                or not isinstance(model.get("why"), str)):
            die("every chat model needs id, available and why")
    if chat.get("current") not in {m["id"] for m in chat["models"]}:
        die("fixture chat.current is not one of chat.models")
    if not isinstance(chat.get("answer"), str) or not chat["answer"]:
        die("fixture chat.answer must be a non-empty string")
    # Contract 1.8: the models inside a provider, and the persona.
    models_of = chat.get("modelsOf")
    if models_of is not None:
        if not isinstance(models_of, dict):
            die("fixture chat.modelsOf must be an object")
        for provider, rows in models_of.items():
            if not isinstance(rows, list) or not rows:
                die("fixture chat.modelsOf.%s must be a non-empty list" % provider)
            for row in rows:
                if (not isinstance(row, dict) or not isinstance(row.get("id"), str)
                        or not row["id"].startswith(provider + ":")
                        or not isinstance(row.get("label"), str)):
                    die("every chat.modelsOf row needs a string id <provider>:<model> and a label")
    if chat.get("persona") is not None:
        if not isinstance(chat["persona"], str) or len(chat["persona"]) > MAX_PERSONA:
            die("fixture chat.persona must be a string of at most %d characters"
                % MAX_PERSONA)
    storage = data.get("storage")
    if not isinstance(storage, dict) or not isinstance(storage.get("providers"), list):
        die("fixture has no storage.providers list (contract 1.1)")
    for provider in storage["providers"]:
        if not isinstance(provider, dict) or not isinstance(provider.get("id"), str):
            die("every storage provider needs a string id")
    if not isinstance(storage.get("recent"), list):
        die("fixture storage.recent must be a list")
    voice = data.get("voice")
    if not isinstance(voice, dict) or not isinstance(voice.get("transcript"), str):
        die("fixture has no voice.transcript string (contract 1.1)")
    for key in ("history", "meetings"):
        if not isinstance(voice.get(key), list):
            die("fixture voice.%s must be a list" % key)
    if voice.get("vocabulary") is not None:
        if not isinstance(voice["vocabulary"], list):
            die("fixture voice.vocabulary must be a list when given")
        for entry in voice["vocabulary"]:
            if (not isinstance(entry, dict)
                    or not isinstance(entry.get("term"), str)
                    or not isinstance(entry.get("soundsLike", []), list)):
                die("every voice.vocabulary entry needs a string term and a soundsLike list")
    if voice.get("models") is not None:
        if not isinstance(voice["models"], list):
            die("fixture voice.models must be a list when given")
        for entry in voice["models"]:
            if (not isinstance(entry, dict)
                    or not isinstance(entry.get("id"), str)
                    or not isinstance(entry.get("installed"), bool)):
                die("every voice.models entry needs a string id and an installed flag")
    return data


def load_introspection(directory):
    """Build one node from kde/dbus/*.xml.

    Reading the contract's own XML is the point: a mock with a hand-written
    interface would drift the day the XML changes.
    """
    try:
        names = sorted(n for n in os.listdir(directory) if n.endswith(".xml"))
    except OSError as exc:
        die("cannot read %s: %s" % (directory, exc))
    interfaces = []
    for name in names:
        try:
            tree = ET.parse(os.path.join(directory, name))
        except (OSError, ET.ParseError) as exc:
            die("cannot parse %s: %s" % (name, exc))
        for element in tree.getroot().findall("interface"):
            interfaces.append(ET.tostring(element, encoding="unicode"))
    if not interfaces:
        die("no D-Bus interfaces found in %s" % directory)
    try:
        node = Gio.DBusNodeInfo.new_for_xml("<node>%s</node>" % "".join(interfaces))
    except GLib.Error as exc:
        die("introspection XML rejected: %s" % exc.message)
    wanted = {"org.coucou.Daemon1", "org.coucou.Sessions1",
              "org.coucou.Approvals1", "org.coucou.Harnesses1",
              "org.coucou.Chat1", "org.coucou.Storage1", "org.coucou.Voice1"}
    missing = wanted - {iface.name for iface in node.interfaces}
    if missing:
        die("contract XML lacks %s" % ", ".join(sorted(missing)))
    return node


def parse_json_object(text, what):
    try:
        value = json.loads(text)
    except (TypeError, ValueError):
        raise MockError("Invalid", "%s is not JSON" % what)
    if not isinstance(value, dict):
        raise MockError("Invalid", "%s must be a JSON object" % what)
    return value


def _str_arg(value, what):
    if not isinstance(value, str):
        raise MockError("Invalid", "%s must be a string" % what)
    return value


def vocabulary_term(value):
    """A word the daemon would accept (CONTRACT.md, "Added in 2.0: voice")."""
    term = value.strip()
    if not term:
        raise MockError("Invalid", "a word is required")
    if term.startswith("-"):
        raise MockError("Invalid", "a word cannot start with -")
    if len(term) > 200 or any(ord(char) < 32 or ord(char) == 127 for char in term):
        raise MockError("Invalid", "the word is too long or has a control character")
    return term


class Mock:
    def __init__(self, fixture, args):
        self.name = args.name
        self.scenario = args.scenario
        self.allow = [os.path.realpath(p) for p in (args.allow or [])]
        self.rng = random.Random(args.seed)
        self.request_after = args.request_after
        self.request_every = args.request_every
        self.request_expiry = args.expires
        self.burst_sessions = args.burst_sessions

        snapshot = copy.deepcopy(fixture["snapshot"])
        self.sessions = snapshot["sessions"]
        self.by_id = {s["id"]: s for s in self.sessions}
        self.machines = snapshot["machines"]
        self.projects = snapshot["projects"]
        self.harnesses = copy.deepcopy(fixture.get("harnesses") or [])
        self.settings = copy.deepcopy(fixture.get("settings") or {})
        self.companion = copy.deepcopy(fixture.get("companion") or {})
        self.history = copy.deepcopy(fixture.get("history") or [])
        self.revision = int(snapshot.get("revision") or 0)

        chat_fixture = fixture["chat"]
        self.chat = Chat(chat_fixture["models"], chat_fixture["current"],
                         chat_fixture.get("turns") or [],
                         chat_fixture.get("modelsOf") or {},
                         chat_fixture.get("persona") or "")
        self.chat_answer = chat_fixture["answer"]
        self.chat_prompts = list(chat_fixture.get("prompts") or [])
        self.chat_fail = bool(getattr(args, "chat_fail", False))
        self.streams = {}
        self.busy = {}  # conversation id -> the turn streaming in it

        storage = copy.deepcopy(fixture["storage"])
        self.providers = storage["providers"]
        self.recents = storage["recent"]
        self.fake_sizes = storage.get("sizes") or {}
        self.existing = {directory: list(names) for directory, names
                         in (storage.get("existingByDir") or {}).items()}
        self.jobs = {}
        self._job_seq = 0

        voice = copy.deepcopy(fixture["voice"])
        self.voice = voice
        self.vocabulary = copy.deepcopy(voice.get("vocabulary") or DEFAULT_VOCABULARY)
        self.voice_models = copy.deepcopy(voice.get("models") or DEFAULT_MODELS)
        self.voice_state = {"state": "idle", "target": ""}
        self.meeting = {"state": "idle", "title": None, "elapsedSeconds": None,
                        "id": None, "startedAt": None}
        self._meeting_seq = len(voice.get("meetings") or [])
        self._meeting_timer = None
        self._transcription_loop = None
        self._transcribe_seq = 0
        self._transcriptions = 0

        if self.request_after is None:
            self.request_after = 2.0 if self.scenario == "question" else 20.0
        if self.request_every is None:
            self.request_every = 30.0 if self.scenario == "question" else 20.0

        self.conn = None
        self.owner_id = None
        self.loop = None
        self.exit_code = 0
        self.started_epoch = int(time.time())
        self._unowning = False
        self._scenario_started = False
        self._callers = {}
        self._diff_seq = 20
        self._approval_index = 0
        self._burst_emitted = 0
        self._previous_states = {}
        self._methods = {}
        self.approvals = Approvals(self.on_requested, self.on_resolved)

    # -- logging ------------------------------------------------------------
    def log(self, event, **fields):
        record = {"ev": event, "t": round(time.time(), 3)}
        record.update(fields)
        print("MOCK " + json.dumps(record, separators=(",", ":"), sort_keys=True),
              file=sys.stderr, flush=True)

    def after(self, seconds, function):
        def fire():
            function()
            return False
        GLib.timeout_add(max(1, int(float(seconds) * 1000)), fire)

    # -- bus setup ----------------------------------------------------------
    def start(self):
        try:
            self.conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        except GLib.Error as exc:
            self.log("fatal", error="no session bus: %s" % exc.message)
            return False
        node = load_introspection(DBUS_DIR)
        for interface in node.interfaces:
            for method in interface.methods:
                self._methods.setdefault(method.name, set()).add(interface.name)
            try:
                # register_object is deprecated but this PyGObject has no
                # register_object_with_closures; the warning would only noise
                # up the log a UI developer reads.
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore", DeprecationWarning)
                    self.conn.register_object(OBJECT_PATH, interface,
                                              self.on_method_call,
                                              self.on_get_property, None)
            except GLib.Error as exc:
                self.log("fatal", error="register %s: %s"
                         % (interface.name, exc.message))
                return False
        self.owner_id = Gio.bus_own_name_on_connection(
            self.conn, self.name, Gio.BusNameOwnerFlags.NONE,
            self.on_name_acquired, self.on_name_lost)
        # Shown timeouts and expiry run on a poll: one timer for all requests,
        # precise to 50 ms against an 800 ms deadline.
        GLib.timeout_add(50, self.approval_tick)
        self.log("start", name=self.name, scenario=self.scenario,
                 fixture_sessions=len(self.sessions),
                 caller_check=bool(self.allow))
        return True

    def on_name_acquired(self, _connection, _name):
        first = not self._scenario_started
        self._unowning = False
        self.log("name_acquired", name=self.name, first=first)
        if first:
            self._scenario_started = True
            self.start_scenario()
        else:
            # A UI sees the name reappear and takes a new Snapshot; bump the
            # revision so a UI that only reads TopologyChanged also refreshes.
            self.revision += 1
            self.emit_topology()

    def approval_tick(self):
        self.approvals.tick()
        return True

    def on_name_lost(self, _connection, _name):
        if self._unowning:
            self.log("name_lost", planned=True)
            return
        self.log("name_lost", planned=False)
        self.exit_code = 1
        if self.loop is not None:
            self.loop.quit()

    def stop(self, *_args):
        self.log("stop", emitted=self._burst_emitted)
        if self.loop is not None:
            self.loop.quit()

    # -- callers ------------------------------------------------------------
    def caller_info(self, sender):
        cached = self._callers.get(sender)
        if cached is not None:
            pid, exe = cached
        else:
            pid, exe = -1, ""
            if sender:
                try:
                    reply = self.conn.call_sync(
                        "org.freedesktop.DBus", "/org/freedesktop/DBus",
                        "org.freedesktop.DBus", "GetConnectionUnixProcessID",
                        GLib.Variant("(s)", (sender,)), None,
                        Gio.DBusCallFlags.NONE, 1000, None)
                    pid = int(reply.unpack()[0])
                except (GLib.Error, ValueError, TypeError):
                    pid = -1
            if pid > 0:
                try:
                    exe = os.readlink("/proc/%d/exe" % pid)
                except OSError:
                    exe = ""
            self._callers[sender] = (pid, exe)
        return {"sender": sender or "", "pid": pid, "exe": exe}

    def caller_allowed(self, caller):
        if not self.allow:
            return True
        return bool(caller["exe"]) and os.path.realpath(caller["exe"]) in self.allow

    # -- signal helpers -----------------------------------------------------
    def emit(self, interface, member, signature, values):
        try:
            self.conn.emit_signal(None, OBJECT_PATH, interface, member,
                                  GLib.Variant(signature, values))
        except GLib.Error as exc:
            self.log("emit_error", member=member, error=exc.message)

    def emit_changed(self, session):
        self.emit("org.coucou.Sessions1", "Changed", "(ss)",
                  (session["id"], json.dumps(session, separators=(",", ":"))))

    def emit_removed(self, session_id):
        self.emit("org.coucou.Sessions1", "Removed", "(s)", (session_id,))

    def emit_topology(self):
        self.emit("org.coucou.Sessions1", "TopologyChanged", "(t)",
                  (self.revision,))

    def emit_reaction(self, mood):
        self.emit("org.coucou.Daemon1", "Reaction", "(s)", (mood,))

    # -- approval callbacks -------------------------------------------------
    def on_requested(self, request):
        self.emit("org.coucou.Approvals1", "Requested", "(s)",
                  (json.dumps(request.as_json(), separators=(",", ":")),))
        session = self.by_id.get(request.session)
        if session is not None:
            self._previous_states[request.id] = (session.get("state"),
                                                 session.get("blockedOn"))
            session["state"] = "blocked"
            session["blockedOn"] = ("question" if request.kind == "question"
                                    else "approval")
            self.touch(session)
        self.emit_reaction("alert")

    def on_resolved(self, request, outcome, by):
        self.emit("org.coucou.Approvals1", "Resolved", "(sss)",
                  (request.id, outcome, by))
        session = self.by_id.get(request.session)
        previous = self._previous_states.pop(request.id, None)
        if session is not None and session.get("state") == "blocked":
            state, blocked_on = previous or ("working", None)
            session["state"] = state or "working"
            session["blockedOn"] = blocked_on
            self.touch(session)
        mood = {"allow": "happy", "deny": "gulp", "answered": "love",
                "expired": "dizzy", "terminal": "annoyed"}.get(outcome)
        if mood:
            self.emit_reaction(mood)

    # -- sessions -----------------------------------------------------------
    def touch(self, session, **changes):
        session.update(changes)
        session["lastActivity"] = now_iso()
        self.emit_changed(session)

    def append_step(self, session, kind, text):
        steps = session.setdefault("steps", [])
        steps.append({"at": now_iso(), "kind": kind, "text": text})
        if len(steps) > MAX_STEPS:
            del steps[:-MAX_STEPS]

    def session_or_404(self, session_id):
        session = self.by_id.get(_str_arg(session_id, "session"))
        if session is None:
            raise MockError("NotFound", "no session %s" % session_id)
        return session

    def reachable_sessions(self):
        reachable = {m["id"] for m in self.machines if m.get("reachable")}
        return [s for s in self.sessions
                if s.get("machine") in reachable and s.get("state") != "gone"]

    def next_diff_id(self):
        self._diff_seq += 1
        return self._diff_seq

    # -- scenarios ----------------------------------------------------------
    def start_scenario(self):
        self.log("scenario", name=self.scenario)
        if self.scenario == "calm":
            self.after(self.rng.uniform(1.0, 3.0), self.calm_step)
        elif self.scenario == "busy":
            self.start_busy()
        elif self.scenario == "approval":
            self.after(self.request_after, self.approval_step)
        elif self.scenario == "question":
            self.after(self.request_after, self.question_step)
        elif self.scenario == "ask":
            self.after(self.request_after, self.ask_step)
        elif self.scenario == "plan":
            self.after(self.request_after, self.plan_step)
        elif self.scenario == "burst":
            self.start_burst()
        elif self.scenario == "restart":
            self.start_restart()
        elif self.scenario == "chat":
            self.after(1.5, self.chat_cycle)
        elif self.scenario == "storage":
            self.after(2.0, self.storage_cycle)
        elif self.scenario == "voice":
            self.after(2.0, self.voice_cycle)

    def calm_step(self):
        pool = self.reachable_sessions()
        if pool:
            session = self.rng.choice(pool)
            state = session.get("state")
            if state == "working":
                if self.rng.random() < 0.25:
                    session["state"] = "done"
                    session["seen"] = False
                    session["blockedOn"] = None
                else:
                    self.append_step(session, "tool", self.rng.choice(CALM_STEPS))
            elif state == "done":
                if not session.get("seen") and self.rng.random() < 0.5:
                    session["seen"] = True
                else:
                    session["state"] = "idle"
            elif state == "error":
                session["state"] = "idle"
                session["blockedOn"] = None
            else:
                session["state"] = "working"
                session["blockedOn"] = None
                self.append_step(session, "note", "session resumed")
            self.touch(session)
        self.after(self.rng.uniform(4.0, 9.0), self.calm_step)

    def start_busy(self):
        pool = self.reachable_sessions()
        for session in pool[:5]:
            session["state"] = "working"
            self.append_step(session, "note", "started: %s" % session.get("title", ""))
            self.touch(session)
        self.after(0.3, self.busy_step)

    def busy_step(self):
        working = [s for s in self.reachable_sessions()
                   if s.get("state") == "working"]
        if not working:
            # Keep a long busy run busy: promote a finished or idle session.
            pool = [s for s in self.reachable_sessions()
                    if s.get("state") != "blocked"]
            if pool:
                session = self.rng.choice(pool)
                session["state"] = "working"
                self.append_step(session, "note", "started: %s"
                                 % session.get("title", ""))
                self.touch(session)
            self.after(self.rng.uniform(0.5, 1.5), self.busy_step)
            return
        session = self.rng.choice(working)
        self.append_step(session, "tool", self.rng.choice(BUSY_STEPS))
        usage = session.get("usage")
        if isinstance(usage, dict):
            context = usage.get("contextPct")
            if isinstance(context, (int, float)):
                usage["contextPct"] = min(99, int(context) + self.rng.randint(0, 2))
        if self.rng.random() < 0.15:
            diffs = session.setdefault("diffs", [])
            diffs.append({"id": self.next_diff_id(),
                          "file": self.rng.choice(BUSY_FILES),
                          "added": self.rng.randint(1, 20),
                          "removed": self.rng.randint(0, 6)})
            if len(diffs) > 5:
                del diffs[:-5]
        if self.rng.random() < 0.02:
            session["state"] = "done"
            session["seen"] = False
        self.touch(session)
        self.after(self.rng.uniform(0.25, 0.55), self.busy_step)

    def approval_step(self):
        pool = [s for s in self.reachable_sessions()
                if s.get("state") != "blocked"]
        if pool:
            session = self.rng.choice(pool)
            tool, command = PERMISSIONS[self._approval_index % len(PERMISSIONS)]
            self._approval_index += 1
            self.approvals.create(session["id"], "permission", tool, command,
                                  ttl=self.request_expiry,
                                  harness=session.get("harness", ""),
                                  cwd=session.get("cwd", ""))
        self.after(self.request_every, self.approval_step)

    def question_step(self):
        pool = [s for s in self.reachable_sessions()
                if s.get("state") != "blocked"]
        if pool:
            session = self.rng.choice(pool)
            self.approvals.create(session["id"], "question", "AskUserQuestion",
                                  "", questions=copy.deepcopy(QUESTIONS),
                                  ttl=self.request_expiry,
                                  harness=session.get("harness", ""),
                                  cwd=session.get("cwd", ""))
        self.after(self.request_every, self.question_step)

    def plan_step(self):
        pool = [s for s in self.reachable_sessions()
                if s.get("state") != "blocked"]
        if pool:
            session = self.rng.choice(pool)
            self.approvals.create(session["id"], "plan", "ExitPlanMode", "",
                                  plan=PLAN_TEXT, ttl=self.request_expiry,
                                  harness=session.get("harness", ""),
                                  cwd=session.get("cwd", ""))
        self.after(self.request_every, self.plan_step)

    def ask_step(self):
        pool = [s for s in self.reachable_sessions()
                if s.get("state") != "blocked"]
        if pool:
            session = self.rng.choice(pool)
            self.approvals.create(session["id"], "question", "AskUserQuestion",
                                  "", questions=copy.deepcopy(SINGLE_QUESTION),
                                  ttl=self.request_expiry,
                                  harness=session.get("harness", ""),
                                  cwd=session.get("cwd", ""))
        self.after(self.request_every, self.ask_step)

    def start_burst(self):
        harnesses = ["claude", "fcc-claude", "codex", "opencode", "agy"]
        labels = {"claude": "Claude Code", "fcc-claude": "Claude (fcc)",
                  "codex": "Codex", "opencode": "OpenCode", "agy": "Antigravity"}
        states = ["working", "working", "idle", "done"]
        units = ["u206003007", "u100008806", "u100046107", None]
        old_ids = [s["id"] for s in self.sessions]
        sessions = []
        for index in range(self.burst_sessions):
            harness = harnesses[index % len(harnesses)]
            workspace = "w%d" % (index % 8 + 1)
            sessions.append({
                "id": "local/%s/b%04d" % (harness, index),
                "machine": "local",
                "harness": harness,
                "harnessLabel": labels[harness],
                "kind": harness,
                "nativeId": "b%04d" % index,
                "pane": {"id": "%s:p%d" % (workspace, index % 4 + 1),
                         "workspace": workspace,
                         "tab": "%s:t1" % workspace},
                "project": "coucou" if index % 2 else "vecs",
                "title": "burst session %03d" % index,
                "cwd": "/home/dev/src/burst",
                "model": "mock-model",
                "state": states[index % len(states)],
                "blockedOn": None,
                "seen": index % 3 != 0,
                "startedAt": now_iso(),
                "lastActivity": now_iso(),
                "steps": [{"at": now_iso(), "kind": "tool",
                           "text": "step %d" % k} for k in range(3)],
                "diffs": [],
                "usage": {"contextPct": index % 100, "planPct": (index * 7) % 100,
                          "resetsAt": iso_in(3600)},
                "unit": units[index % len(units)],
                "sources": ["herdr"],
            })
        self.sessions = sessions
        self.by_id = {s["id"]: s for s in sessions}
        for session_id in old_ids:
            self.emit_removed(session_id)
        self.revision += 1
        self.emit_topology()
        for session in self.sessions:
            self.emit_changed(session)

        def tick():
            if not self.sessions:
                return False
            session = self.rng.choice(self.sessions)
            session["state"] = self.rng.choice(["working", "working", "idle", "done"])
            self.append_step(session, "tool", self.rng.choice(BUSY_STEPS))
            usage = session["usage"]
            usage["contextPct"] = min(99, usage["contextPct"] + 1)
            self.touch(session)
            self._burst_emitted += 1
            return True

        def report():
            self.log("rate", changes=self._burst_emitted, sessions=len(self.sessions))
            return True

        GLib.timeout_add(20, tick)  # 50 changes per second
        GLib.timeout_add(5000, report)

    def start_restart(self):
        def drop():
            self.log("scenario", action="drop_name")
            self._unowning = True
            if self.owner_id is not None:
                Gio.bus_unown_name(self.owner_id)
                self.owner_id = None

        def reclaim():
            self.log("scenario", action="reclaim_name")
            self.owner_id = Gio.bus_own_name_on_connection(
                self.conn, self.name, Gio.BusNameOwnerFlags.NONE,
                self.on_name_acquired, self.on_name_lost)

        self.after(6.0, drop)
        self.after(10.0, reclaim)

    # -- chat (contract 1.1) ------------------------------------------------
    def chat_cycle(self):
        """A demo conversation, so streaming can be watched without a caller."""
        if "" in self.busy:
            self.after(2.0, self.chat_cycle)
            return
        prompt = (self.rng.choice(self.chat_prompts) if self.chat_prompts
                  else "Hello.")
        self.start_chat_turn("", prompt, [], None)
        self.after(9.0, self.chat_cycle)

    def start_chat_turn(self, conversation, text, attachments, model,
                        append_user=True):
        """Append the user turn, then stream the canned answer as the next one.

        The assistant turn is in History from the start with `done: false`, so a
        view that refreshes while text arrives shows the same turn it is
        appending to. `append_user=False` answers a question already in the
        conversation (Regenerate).
        """
        model_id = (model or {}).get("id") or self.chat.current
        if append_user:
            self.chat.add_turn(conversation, {
                "id": self.chat.next_id(), "role": "user", "text": text,
                "attachments": list(attachments or [])})
        if self.chat_fail:
            turn = self.chat.next_id()
            self.after(0.05, lambda: self.emit(
                "org.coucou.Chat1", "Failed", "(ss)",
                (turn, "mock: chat is unavailable (--chat-fail)")))
            return turn
        entry = {"id": self.chat.next_id(), "role": "assistant", "text": "",
                 "model": model_id, "done": False}
        self.chat.add_turn(conversation, entry)
        chunks = split_delta_chunks(self.chat_answer)
        stream = {"turn": entry["id"], "conversation": conversation,
                  "model": model_id, "chunks": chunks, "index": 0,
                  "entry": entry, "timer": None}
        self.streams[entry["id"]] = stream
        self.busy[conversation] = entry["id"]
        interval = max(20, int(CHAT_STREAM_SECONDS * 1000 / max(1, len(chunks))))
        stream["timer"] = GLib.timeout_add(
            interval, lambda: self.chat_tick(entry["id"]))
        return entry["id"]

    def chat_tick(self, turn):
        stream = self.streams.get(turn)
        if stream is None:
            return False
        if stream["index"] >= len(stream["chunks"]):
            self.complete_chat_turn(turn, stopped=False)
            return False
        chunk = stream["chunks"][stream["index"]]
        stream["index"] += 1
        stream["entry"]["text"] += chunk
        self.emit("org.coucou.Chat1", "Delta", "(ss)", (turn, chunk))
        if stream["index"] >= len(stream["chunks"]):
            self.complete_chat_turn(turn, stopped=False)
            return False
        return True

    def complete_chat_turn(self, turn, stopped):
        stream = self.streams.pop(turn, None)
        if stream is None:
            return
        stream["entry"]["done"] = True
        self.busy.pop(stream["conversation"], None)
        payload = {"turn": turn, "model": stream["model"],
                   "text": stream["entry"]["text"]}
        if stopped:
            payload["stopped"] = True
        self.emit("org.coucou.Chat1", "Done", "(ss)",
                  (turn, json.dumps(payload, separators=(",", ":"))))

    # -- storage (contract 1.1) ---------------------------------------------
    def provider(self, provider_id):
        return next((p for p in self.providers if p.get("id") == provider_id),
                    None)

    def set_provider_state(self, provider, state):
        if provider is None or provider.get("state") == state:
            return
        provider["state"] = state
        self.emit("org.coucou.Storage1", "Changed", "()", ())

    def size_of(self, path):
        # The mock never stats a real file: a name in the fixture's sizes table
        # gets that size, everything else a small one.
        return int(self.fake_sizes.get(os.path.basename(path.rstrip("/")),
                                       DEFAULT_FILE_BYTES))

    def project_by_id(self, project_id):
        return next((p for p in self.projects if p.get("id") == project_id), None)

    def default_destination(self, project):
        cloud = project.get("cloud") or []
        if not cloud:
            raise MockError("Refused", "project %s has no cloud target"
                            % project.get("id"))
        entry = cloud[0]
        provider = self.provider(entry.get("provider"))
        if provider is None:
            raise MockError("Unavailable", "provider %s is not configured"
                            % entry.get("provider"))
        path = entry.get("path")
        if not isinstance(path, str) or not path:
            raise MockError("Unavailable", "project %s has an empty cloud path"
                            % project.get("id"))
        return provider, path

    def destination_dir(self, path, subdir):
        directory = path.strip("/")
        if subdir:
            subdir = subdir.strip("/")
            directory = (directory + "/" + subdir) if directory else subdir
        return directory

    def full_destination(self, provider, directory, name):
        root = (provider.get("remote") or provider.get("root") or "").rstrip("/")
        parts = [part for part in (directory.strip("/"), name) if part]
        if root.endswith(":"):
            return root + "/".join(parts)
        return root + "/" + "/".join(parts)

    def transfer_files(self, paths, provider, relative, directory, options):
        """Shared by FileTo and Upload: plan the copy, never touch a file."""
        if not isinstance(paths, list):
            raise MockError("Invalid", "paths must be a list")
        if not paths:
            raise MockError("Invalid", "paths is empty")
        if len(paths) > MAX_TRANSFER_FILES:
            raise MockError("Invalid", "at most %d files per transfer"
                            % MAX_TRANSFER_FILES)
        files = []
        for path in paths:
            if not isinstance(path, str) or not path:
                raise MockError("Invalid", "every path must be a non-empty string")
            name = os.path.basename(path.rstrip("/"))
            if not name:
                raise MockError("Invalid", "a path has no file name")
            files.append({"from": path, "name": name, "size": self.size_of(path)})
        existing = self.existing.setdefault(directory, [])
        planned = plan_transfer(files, existing, options)
        for item in planned:
            item["to"] = self.full_destination(provider, relative, item["name"])
        existing.extend(item["name"] for item in planned)
        return planned

    def validate_project(self, value):
        project_id = value.get("id")
        if not isinstance(project_id, str) or not PROJECT_ID.match(project_id):
            raise MockError("Invalid", "project id must match [a-z0-9-]{1,40}")
        label = value.get("label", project_id)
        if not isinstance(label, str) or not label:
            raise MockError("Invalid", "label must be a non-empty string")
        folders = value.get("folders") or []
        if not isinstance(folders, list) or not all(
                isinstance(folder, str) and os.path.isabs(folder)
                for folder in folders):
            raise MockError("Invalid", "folders must be absolute paths")
        labels = value.get("workspaceLabels") or []
        if not isinstance(labels, list) or not all(
                isinstance(item, str) for item in labels):
            raise MockError("Invalid", "workspaceLabels must be strings")
        cloud = value.get("cloud") or []
        if not isinstance(cloud, list):
            raise MockError("Invalid", "cloud must be a list")
        known = {provider.get("id") for provider in self.providers}
        clean = []
        for entry in cloud:
            if not isinstance(entry, dict):
                raise MockError("Invalid", "every cloud entry must be an object")
            provider_id = entry.get("provider")
            path = entry.get("path")
            if provider_id not in known:
                raise MockError("Invalid", "unknown cloud provider %s"
                                % provider_id)
            if not isinstance(path, str) or not path or os.path.isabs(path):
                raise MockError("Invalid", "cloud path must be relative")
            clean.append({"provider": provider_id, "path": path})
        return {"id": project_id, "label": label, "folders": list(folders),
                "workspaceLabels": list(labels), "cloud": clean}

    def start_transfer(self, paths, provider, directory, options, invocation):
        files = self.transfer_files(paths, provider, directory, directory,
                                    options)
        job = self.run_job(files, provider)
        invocation.return_value(GLib.Variant("(s)", (job,)))

    def run_job(self, files, provider=None):
        self._job_seq += 1
        job = "j-%d" % self._job_seq
        records = []
        done_files = 0
        bytes_done = 0
        for item in files:
            for fraction in (0.5, 1.0):
                records.append({"done": done_files, "file": item["name"],
                                "bytes": bytes_done + int(item["size"] * fraction)})
            done_files += 1
            bytes_done += item["size"]
        state = {"job": job, "files": files, "records": records,
                 "total": len(files), "totalBytes": bytes_done,
                 "provider": provider.get("id") if provider else None,
                 "previous": provider.get("state") if provider else None}
        self.jobs[job] = state
        if provider is not None:
            self.set_provider_state(provider, "syncing")
        GLib.timeout_add(int(JOB_TICK_SECONDS * 1000),
                         lambda: self.job_tick(job))
        return job

    def job_tick(self, job):
        state = self.jobs.get(job)
        if state is None:
            return False
        if not state["records"]:
            self.finish_job(job)
            return False
        record = state["records"].pop(0)
        payload = {"job": job, "done": record["done"], "total": state["total"],
                   "bytes": record["bytes"], "totalBytes": state["totalBytes"],
                   "file": record["file"]}
        self.emit("org.coucou.Storage1", "JobProgress", "(ss)",
                  (job, json.dumps(payload, separators=(",", ":"))))
        return True

    def finish_job(self, job):
        state = self.jobs.pop(job, None)
        if state is None:
            return
        payload = {"job": job, "ok": True,
                   "files": [{"from": f["from"], "to": f["to"]}
                             for f in state["files"]]}
        self.emit("org.coucou.Storage1", "JobDone", "(ss)",
                  (job, json.dumps(payload, separators=(",", ":"))))
        provider = self.provider(state["provider"]) if state["provider"] else None
        if provider is not None and not any(j["provider"] == provider["id"]
                                            for j in self.jobs.values()):
            self.set_provider_state(provider, state["previous"] or "uptodate")

    # -- voice (contract 1.1) -----------------------------------------------
    def voice_status_json(self):
        return {
            "hex": self.voice.get("hex", "missing"),
            "state": self.voice_state["state"],
            "target": self.voice_state["target"],
            "model": self.voice.get("model", ""),
            "shortcut": self.voice.get("shortcut", ""),
            "meeting": {"state": self.meeting["state"],
                        "title": self.meeting["title"],
                        "elapsedSeconds": self.meeting["elapsedSeconds"]},
        }

    def emit_voice(self):
        self.emit("org.coucou.Voice1", "StateChanged", "(s)",
                  (json.dumps(self.voice_status_json(), separators=(",", ":")),))

    def start_dictation(self, target):
        if self.voice_state["state"] != "idle":
            raise MockError("Refused", "a dictation is already in progress")
        if target not in ("", "chat"):
            if not target.startswith("session:"):
                raise MockError(
                    "Invalid", 'target must be "", "chat" or "session:<id>"')
            if not target[len("session:"):]:
                raise MockError("Invalid", "session: needs a session id")
            self.session_or_404(target[len("session:"):])
        self.voice_state = {"state": "recording", "target": target}
        self.emit_voice()

    def stop_dictation(self, wait=True):
        """Transcribe for a second, then deliver.

        The contract has StopDictation return the VoiceResult, so the bus
        handler waits; a nested main loop keeps signals and other calls flowing
        instead of blocking them with sleep().
        """
        if self.voice_state["state"] != "recording":
            return dictation_failure("not-recording")
        self.voice_state["state"] = "transcribing"
        self.emit_voice()
        box = {}

        def finish():
            box["result"] = self.finish_dictation()
            if self._transcription_loop is not None:
                self._transcription_loop.quit()
            return False

        GLib.timeout_add(int(DICTATION_TRANSCRIBE_SECONDS * 1000), finish)
        if not wait:
            return None
        loop = GLib.MainLoop()
        self._transcription_loop = loop
        GLib.timeout_add(int((DICTATION_TRANSCRIBE_SECONDS + 2.0) * 1000),
                         lambda: (loop.quit(), False)[1])
        loop.run()
        self._transcription_loop = None
        return box.get("result") or dictation_failure("timeout")

    def finish_dictation(self):
        if self.voice_state["state"] != "transcribing":
            return dictation_failure("cancelled")
        target = self.voice_state["target"]
        text = self.voice.get("transcript") or ""
        chars = len(text)
        delivered, error, ok = "none", None, True
        if not text.strip():
            ok, error = False, "no-speech"
        elif target == "":
            delivered = "pasted"
        elif target == "chat":
            if self.dictation_to_chat(text):
                delivered = "chat"
            else:
                ok, error = False, "chat-busy"
        elif target.startswith("session:"):
            session = self.by_id.get(target[len("session:"):])
            if session is None:
                ok, error = False, "session-gone"
            else:
                # Rule 9: typed into the pane, not submitted. The mock keeps the
                # transcript out of the step and out of its log.
                self.append_step(session, "dictation",
                                 "dictation: %d chars" % chars)
                self.touch(session)
                delivered = "session"
        result = {"ok": ok, "target": target, "chars": chars,
                  "delivered": delivered, "error": error}
        # The contract returns the text only to the caller, and only when the
        # target is the caller itself or the chat.
        if target in ("", "chat"):
            result["text"] = text
        self.voice_state = {"state": "idle", "target": ""}
        self.emit_voice()
        return result

    def dictation_to_chat(self, text):
        if "" in self.busy:
            return None
        return self.start_chat_turn("", text, [], None)

    def meeting_tick(self):
        if self.meeting["state"] != "recording":
            return False
        if self.meeting["elapsedSeconds"] is not None:
            self.meeting["elapsedSeconds"] += 1
            self.emit_voice()
        return True

    def recording_meeting(self, meeting_id):
        return next((m for m in self.voice.get("meetings") or []
                     if m.get("id") == meeting_id), None)

    def voice_cycle(self):
        """Record, deliver to the chat, repeat: the whole flow without a user."""
        if self.voice_state["state"] != "idle":
            self.after(1.0, self.voice_cycle)
            return
        self.start_dictation("chat")
        self.after(2.5, self.voice_cycle_stop)
        self.after(3.5, self.voice_cycle)

    def voice_cycle_stop(self):
        if self.voice_state["state"] == "recording":
            self.stop_dictation(wait=False)

    def storage_cycle(self):
        """A small fake transfer every ten seconds, for the job UI."""
        project = self.project_by_id("coucou") or next(
            (p for p in self.projects if p.get("cloud")), None)
        if project is not None:
            try:
                provider, path = self.default_destination(project)
                directory = self.destination_dir(path, "demo")
                name = "demo-%d.png" % (self._job_seq + 1)
                item = {"from": "/home/dev/demo/" + name, "name": name,
                        "size": 64 * 1024}
                item["to"] = self.full_destination(provider, directory, name)
                self.existing.setdefault(directory, []).append(name)
                self.run_job([item], provider)
            except MockError as exc:
                self.log("scenario", action="storage_skipped", error=exc.kind)
        self.after(10.0, self.storage_cycle)

    # -- method dispatch ----------------------------------------------------
    def on_method_call(self, conn, sender, path, interface, member, params,
                       invocation):
        caller = self.caller_info(sender)
        self.log("call", iface=interface, method=member, caller=caller,
                 args=self.safe_args(interface, member, params))
        handler = self.handler_for(interface, member)
        if handler is None or interface not in self._methods.get(member, ()):
            self.fail(invocation, "Invalid", "unknown method %s.%s"
                      % (interface, member))
            return
        try:
            if (interface, member) in CALLER_CHECKED and not self.caller_allowed(caller):
                self.log("refused", method=member, exe=caller["exe"])
                raise MockError("Refused", "caller %s is not allowed"
                                % (caller["exe"] or "unknown"))
            handler(params, invocation, caller)
        except MockError as exc:
            self.fail(invocation, exc.kind, exc.message)
        except Exception:  # never let one bad call kill a long-running mock
            self.log("internal_error", method=member,
                     trace=traceback.format_exc().replace("\n", " | "))
            self.fail(invocation, "Unavailable", "mock internal error")

    def fail(self, invocation, kind, message):
        try:
            invocation.return_dbus_error("org.coucou.Error." + kind, message)
        except GLib.Error:
            pass

    def handler_for(self, interface, member):
        """`h_<Interface>_<Method>`, else `h_<Method>`.

        Status and History exist on more than one interface, so the interface
        name comes first; the short name keeps the 1.0 handlers as they were.
        """
        prefix = interface.rsplit(".", 1)[-1]
        for name in ("h_%s_%s" % (prefix, member), "h_" + member):
            handler = getattr(self, name, None)
            if callable(handler):
                return handler
        return None

    def safe_args(self, interface, member, params):
        """Arguments for the log, with text bodies reduced to lengths.

        The interface matters: History exists on Sessions1, Chat1 and Voice1.
        """
        try:
            args = params.unpack()
        except Exception:
            return {}
        try:
            if interface == "org.coucou.Chat1" and member == "History":
                return {"conversationChars": len(str(args[0]))}
            if interface == "org.coucou.Chat1" and member == "Send":
                return {"conversationChars": len(str(args[0])),
                        "textChars": len(str(args[1])),
                        "attachments": len(args[2] or ()),
                        "model": args[3]}
            if interface == "org.coucou.Chat1" and member == "Reset":
                return {"conversationChars": len(str(args[0]))}
            if interface == "org.coucou.Chat1" and member == "Regenerate":
                return {"conversationChars": len(str(args[0]))}
            if interface == "org.coucou.Chat1" and member == "SetPersona":
                return {"personaChars": len(str(args[0]))}
            if interface == "org.coucou.Storage1" and member == "Recent":
                return {"project": args[0], "limit": args[1]}
            if interface == "org.coucou.Storage1" and member == "SetProject":
                try:
                    keys = sorted(json.loads(args[0]).keys())
                except (TypeError, ValueError):
                    keys = []
                return {"keys": keys}
            if interface == "org.coucou.Storage1" and member in ("FileTo",
                                                                 "Upload"):
                try:
                    keys = sorted(json.loads(args[-1]).keys())
                except (TypeError, ValueError):
                    keys = []
                if member == "FileTo":
                    return {"files": len(args[0]), "project": args[1],
                            "subdirChars": len(str(args[2])),
                            "options": keys}
                return {"files": len(args[0]),
                        "targetChars": len(str(args[1])), "options": keys}
            if interface == "org.coucou.Storage1" and member in ("ShareLink",
                                                                 "Reveal"):
                return {"pathChars": len(str(args[0]))}
            if interface == "org.coucou.Voice1" and member == "History":
                return {"queryChars": len(str(args[0])), "limit": args[1],
                        "withText": args[2]}
            if interface == "org.coucou.Voice1" and member == "Meetings":
                return {"queryChars": len(str(args[0])), "limit": args[1]}
            if interface == "org.coucou.Voice1" and member == "MeetingToProject":
                return {"meeting": args[0], "project": args[1]}
            if interface == "org.coucou.Voice1" and member in ("AddWord",
                                                              "RemoveWord"):
                return {"termChars": len(str(args[0]))}
            if interface == "org.coucou.Voice1" and member == "SetModel":
                return {"model": args[0]}
            if interface == "org.coucou.Voice1" and member == "Transcribe":
                return {"pathChars": len(str(args[0]))}
            if interface == "org.coucou.Voice1" and member == "SearchMeetings":
                return {"queryChars": len(str(args[0]))}
            if interface == "org.coucou.Voice1" and member == "OpenHex":
                return {"pane": args[0]}
            if interface == "org.coucou.Voice1" and member in (
                    "StartDictation", "StopDictation", "CancelDictation",
                    "RecordMeeting", "StopMeeting"):
                return {"target": args[0]} if args else {}
            if member == "RegisterPresenter":
                return {"surface": args[0]}
            if member in ("Heartbeat", "Shown"):
                return {"token": args[0], "request": args[1] if len(args) > 1 else None}
            if member == "DecideAlways":
                evidence = args[2] if len(args) > 2 else ""
                try:
                    ev = json.loads(evidence)
                    ev = {k: ev.get(k) for k in ("surface", "pointer",
                                                 "msSinceShown")}
                except (TypeError, ValueError):
                    ev = {"bytes": len(str(evidence))}
                return {"token": args[0], "request": args[1], "evidence": ev}
            if member == "AnswerText":
                return {"token": args[0], "request": args[1],
                        "textChars": len(str(args[2]))}
            if member == "RemoveRule":
                return {"rule": args[0]}
            if member in ("Decide", "Answer"):
                evidence = args[3] if len(args) > 3 else ""
                try:
                    ev = json.loads(evidence)
                    ev = {k: ev.get(k) for k in ("surface", "pointer",
                                                 "msSinceShown")}
                except (TypeError, ValueError):
                    ev = {"bytes": len(str(evidence))}
                if member == "Answer":
                    try:
                        answers = sorted(json.loads(args[2]).keys())
                    except (TypeError, ValueError):
                        answers = []
                    return {"token": args[0], "request": args[1],
                            "questions": answers, "evidence": ev}
                return {"token": args[0], "request": args[1],
                        "decision": args[2], "evidence": ev}
            if member in ("Get", "Focus", "MarkSeen"):
                return {"session": args[0]}
            if member == "ReadScreen":
                return {"session": args[0], "lines": args[1]}
            if member == "Transcript":
                return {"session": args[0], "limit": args[1]}
            if member == "Reply":
                return {"session": args[0], "textChars": len(str(args[1])),
                        "submit": args[2]}
            if member == "SendKeys":
                return {"session": args[0], "keys": list(args[1])}
            if member == "DropFiles":
                return {"session": args[0], "files": len(args[1])}
            if member == "Launch":
                try:
                    request = json.loads(args[0])
                except (TypeError, ValueError):
                    return {"bytes": len(str(args[0]))}
                return {"harness": request.get("harness"),
                        "machine": request.get("machine"),
                        "project": request.get("project"),
                        "workspace": request.get("workspace"),
                        "promptChars": len(str(request.get("prompt") or ""))}
            if member == "Resume":
                return {"history": args[0]}
            if member == "History":
                return {"queryChars": len(str(args[0])), "limit": args[1]}
            if member == "SetSettings":
                try:
                    keys = sorted(json.loads(args[0]).keys())
                except (TypeError, ValueError):
                    keys = []
                return {"keys": keys}
            if member in ("PreviewInstall", "ApplyInstall",
                          "PreviewRemove", "ApplyRemove"):
                return {"harness": args[0],
                        "fingerprint": args[1] if len(args) > 1 else None}
            return {}
        except (IndexError, TypeError):
            return {}

    def on_get_property(self, conn, sender, path, interface, prop):
        if interface == "org.coucou.Daemon1" and prop == "ContractVersion":
            return GLib.Variant("s", CONTRACT)
        return None

    def return_json(self, invocation, value):
        invocation.return_value(GLib.Variant(
            "(s)", (json.dumps(value, separators=(",", ":")),)))

    # -- Daemon1 ------------------------------------------------------------
    def h_Status(self, params, invocation, caller):
        self.return_json(invocation, {
            "version": "0.1.0-mock",
            "contract": CONTRACT,
            "started": self.started_epoch,
            "herdr": {"connected": True, "protocol": 1,
                      "machines": [{"id": m["id"], "label": m["label"],
                                    "reachable": m.get("reachable", False)}
                                   for m in self.machines]},
            "relay": {"listening": True},
            "presenters": len(self.approvals.live_presenters()),
            "hex": {"running": self.voice.get("hex") == "running",
                    "state": self.voice_state["state"]},
        })

    def h_GetSettings(self, params, invocation, caller):
        self.return_json(invocation, self.settings)

    def h_SetSettings(self, params, invocation, caller):
        changes = parse_json_object(params.unpack()[0], "changes")
        unknown = sorted(key for key in changes if key not in self.settings)
        if unknown:
            raise MockError("Invalid", "key not settable: %s" % unknown[0])
        self.settings.update(changes)
        self.emit("org.coucou.Daemon1", "SettingsChanged", "(s)",
                  (json.dumps(self.settings, separators=(",", ":")),))
        self.return_json(invocation, self.settings)

    def h_Companion(self, params, invocation, caller):
        pending = bool(self.approvals.pending())
        working = any(s.get("state") == "working" for s in self.sessions)
        state = "blocked" if pending else ("working" if working else "idle")
        mood = ("alert" if pending else ("happy" if working else "sleep"))
        self.return_json(invocation, {
            "state": state,
            "mood": mood,
            "companion": self.companion.get("companion") or {},
            "units": {s["id"]: s["unit"] for s in self.sessions if s.get("unit")},
        })

    # -- Sessions1 ----------------------------------------------------------
    def h_Integrations1_Snapshot(self, params, invocation, caller):
        self.return_json(invocation, {
            "github": {"available": True, "why": "", "login": "octocat",
                       "reviewRequests": [], "myPullRequests": [],
                       "notifications": 0, "asOf": "2026-12-04T09:02:10Z"},
            "phone": {"available": True, "why": "", "asOf": "2026-12-04T09:02:10Z",
                      "devices": []},
        })

    def h_Snapshot(self, params, invocation, caller):
        self.return_json(invocation, {
            "contract": CONTRACT,
            "revision": self.revision,
            "machines": self.machines,
            "projects": self.projects,
            "sessions": self.sessions,
            "pending": [r.as_json() for r in self.approvals.pending()],
        })

    def h_Get(self, params, invocation, caller):
        session = self.session_or_404(params.unpack()[0])
        self.return_json(invocation, session)

    def h_Transcript(self, params, invocation, caller):
        session_id, limit = params.unpack()
        session = self.session_or_404(session_id)
        items = [{"kind": "user", "at": "", "text": "Work on: %s" % session.get("title", "session")}]
        for step in session.get("steps", []):
            items.append({"kind": "tool", "at": step.get("at", ""), "tool": "Bash",
                          "text": step.get("text", ""), "result": "ok",
                          "detail": ["ok"], "more": 0})
        items.append({"kind": "assistant", "at": "", "text": "Done with **%d** steps." % (len(items) - 1)})
        self.return_json(invocation, {"source": "transcript", "items": items[-max(1, int(limit)):]})

    def h_ReadScreen(self, params, invocation, caller):
        session_id, lines = params.unpack()
        session = self.session_or_404(session_id)
        count = max(0, min(int(lines), 200))
        # Synthetic terminal text: the steps the fixture already holds. The
        # daemon never logs this; the mock does not either.
        text = ["$ %s" % session.get("title", "session")]
        for step in session.get("steps", [])[-count:]:
            text.append("%s: %s" % (step.get("kind", "?"), step.get("text", "")))
        text.append("")
        text.append("(mock terminal for %s)" % session_id)
        invocation.return_value(GLib.Variant("(s)", ("\n".join(text),)))

    def h_Focus(self, params, invocation, caller):
        session = self.session_or_404(params.unpack()[0])
        self.log("focus", session=session["id"], pane=(session.get("pane") or {}).get("id"))
        invocation.return_value(None)

    def h_Reply(self, params, invocation, caller):
        session_id, text, submit = params.unpack()
        session = self.session_or_404(session_id)
        text = _str_arg(text, "text")
        session["state"] = "working"
        session["blockedOn"] = None
        self.append_step(session, "prompt", text[:80])
        self.touch(session)
        invocation.return_value(None)

    def h_SendKeys(self, params, invocation, caller):
        session_id, keys = params.unpack()
        session = self.session_or_404(session_id)
        bad = [k for k in keys if k not in SEND_KEYS]
        if bad:
            raise MockError("Invalid", "unsupported key %s" % bad[0])
        self.append_step(session, "keys", " ".join(keys))
        self.touch(session)
        invocation.return_value(None)

    def h_DropFiles(self, params, invocation, caller):
        session_id, paths = params.unpack()
        session = self.session_or_404(session_id)
        if not isinstance(paths, list):
            raise MockError("Invalid", "paths must be a list")
        self.append_step(session, "files", "%d file(s) dropped" % len(paths))
        self.touch(session)
        invocation.return_value(None)

    def h_Launch(self, params, invocation, caller):
        request = parse_json_object(params.unpack()[0], "request")
        harness_id = _str_arg(request.get("harness"), "harness")
        harness = next((h for h in self.harnesses if h["id"] == harness_id), None)
        if harness is None:
            raise MockError("NotFound", "no harness %s" % harness_id)
        machine = request.get("machine") or "local"
        workspace = request.get("workspace") or "w1"
        project = request.get("project")
        cwd = request.get("cwd")
        for field, value in (("machine", machine), ("workspace", workspace)):
            if not isinstance(value, str):
                raise MockError("Invalid", "%s must be a string" % field)
        if not any(m["id"] == machine for m in self.machines):
            raise MockError("NotFound", "no machine %s" % machine)
        if project is not None and not isinstance(project, str):
            raise MockError("Invalid", "project must be a string or null")
        if cwd is not None and not isinstance(cwd, str):
            raise MockError("Invalid", "cwd must be a string or null")
        native = "mock-" + uuid.uuid4().hex[:8]
        session_id = "%s/%s/%s" % (machine, harness_id, native)
        session = {
            "id": session_id,
            "machine": machine,
            "harness": harness_id,
            "harnessLabel": harness.get("label", harness_id),
            "kind": harness.get("kind", harness_id),
            "nativeId": native,
            "pane": {"id": "%s:p%d" % (workspace, len(self.sessions) + 1),
                     "workspace": workspace, "tab": "%s:t1" % workspace},
            "project": project,
            "title": str(request.get("prompt") or "New session")[:80],
            "cwd": cwd,
            "model": None,
            "state": "working",
            "blockedOn": None,
            "seen": True,
            "startedAt": now_iso(),
            "lastActivity": now_iso(),
            "steps": [{"at": now_iso(), "kind": "note", "text": "launched"}],
            "diffs": [],
            "usage": None,
            "unit": None,
            "sources": ["hook"],
        }
        self.sessions.append(session)
        self.by_id[session_id] = session
        self.emit_changed(session)
        invocation.return_value(GLib.Variant("(s)", (session_id,)))

    def h_Resume(self, params, invocation, caller):
        history_id = _str_arg(params.unpack()[0], "history_id")
        item = next((h for h in self.history if h.get("id") == history_id), None)
        if item is None:
            raise MockError("NotFound", "no history item %s" % history_id)
        if not item.get("resumable"):
            raise MockError("Invalid", "history item %s is not resumable" % history_id)
        request = {"harness": item.get("harness"), "machine": "local",
                   "project": item.get("project"), "cwd": item.get("cwd"),
                   "workspace": "w1", "prompt": item.get("title")}
        fake_params = GLib.Variant("(s)", (json.dumps(request),))
        self.h_Launch(fake_params, invocation, caller)
        return

    def h_History(self, params, invocation, caller):
        query, limit = params.unpack()
        needle = str(query).lower()
        limit = max(0, min(int(limit) or 20, 100))
        items = [item for item in self.history
                 if not needle or needle in (item.get("title") or "").lower()
                 or needle in (item.get("cwd") or "").lower()]
        self.return_json(invocation, {"items": items[:limit],
                                      "more": len(items) > limit})

    def h_MarkSeen(self, params, invocation, caller):
        session = self.session_or_404(params.unpack()[0])
        if not session.get("seen"):
            session["seen"] = True
            self.touch(session)
        invocation.return_value(None)

    # -- Approvals1 ---------------------------------------------------------
    def h_Pending(self, params, invocation, caller):
        self.return_json(invocation,
                         [r.as_json() for r in self.approvals.pending()])

    def h_RegisterPresenter(self, params, invocation, caller):
        surface = _str_arg(params.unpack()[0], "surface")[:64]
        token = self.approvals.register(surface)
        invocation.return_value(GLib.Variant("(s)", (token,)))

    def h_Heartbeat(self, params, invocation, caller):
        token = params.unpack()[0]
        if not self.approvals.heartbeat(token):
            raise MockError("Stale", "unknown presenter token")
        invocation.return_value(None)

    def h_UnregisterPresenter(self, params, invocation, caller):
        self.approvals.unregister(params.unpack()[0])
        invocation.return_value(None)

    def h_Shown(self, params, invocation, caller):
        token, request_id = params.unpack()
        self.approvals.shown(token, request_id)
        invocation.return_value(None)

    def h_Decide(self, params, invocation, caller):
        token, request_id, decision, evidence = params.unpack()
        parse_json_object(evidence, "evidence")
        accepted = self.approvals.decide(token, request_id, decision)
        self.log("decide", request=request_id, decision=decision,
                 accepted=accepted, exe=caller["exe"])
        invocation.return_value(GLib.Variant("(b)", (accepted,)))

    def h_Answer(self, params, invocation, caller):
        token, request_id, answers, evidence = params.unpack()
        parse_json_object(evidence, "evidence")
        accepted = self.approvals.answer(token, request_id,
                                         parse_json_object(answers, "answers"))
        self.log("answer", request=request_id, accepted=accepted,
                 exe=caller["exe"])
        invocation.return_value(GLib.Variant("(b)", (accepted,)))

    def h_DecideAlways(self, params, invocation, caller):
        token, request_id, evidence = params.unpack()
        parse_json_object(evidence, "evidence")
        reply = self.approvals.decide_always(token, request_id)
        self.log("decide_always", request=request_id, allowed=reply["allowed"],
                 rule=(reply["rule"] or {}).get("id"), why=reply["why"],
                 exe=caller["exe"])
        invocation.return_value(GLib.Variant(
            "(s)", (json.dumps(reply, separators=(",", ":")),)))

    def h_AnswerText(self, params, invocation, caller):
        token, request_id, text, evidence = params.unpack()
        parse_json_object(evidence, "evidence")
        accepted = self.approvals.answer_text(token, request_id, text)
        # The text is the user's: only its length goes to the log.
        self.log("answer_text", request=request_id, textChars=len(str(text)),
                 accepted=accepted, exe=caller["exe"])
        invocation.return_value(GLib.Variant("(b)", (accepted,)))

    def h_Rules(self, params, invocation, caller):
        invocation.return_value(GLib.Variant(
            "(s)", (self.approvals.rules_json(),)))

    def h_RemoveRule(self, params, invocation, caller):
        rule_id = params.unpack()[0]
        removed = self.approvals.remove_rule(rule_id)
        self.log("remove_rule", rule=rule_id, removed=removed,
                 exe=caller["exe"])
        invocation.return_value(GLib.Variant("(b)", (removed,)))

    def h_HandBack(self, params, invocation, caller):
        token, request_id = params.unpack()
        accepted = self.approvals.hand_back(token, request_id)
        self.log("hand_back", request=request_id, accepted=accepted)
        invocation.return_value(None)

    # -- Harnesses1 ---------------------------------------------------------
    def h_List(self, params, invocation, caller):
        self.return_json(invocation, self.harnesses)

    def harness_or_404(self, harness_id):
        harness = next((h for h in self.harnesses
                        if h["id"] == _str_arg(harness_id, "harness")), None)
        if harness is None:
            raise MockError("NotFound", "no harness %s" % harness_id)
        return harness

    def plan(self, harness, install):
        target = "installed" if install else "missing"
        config = harness.get("configDir") or "~/.config"
        path = config + "/hooks.json"
        fingerprint = "sha256:" + hashlib.sha256(
            ("%s|%s|%s" % (harness["id"], harness.get("hooks"), target))
            .encode("utf-8")).hexdigest()
        if install:
            diff = ("--- a/%s\n+++ b/%s\n@@ -1,4 +1,8 @@\n {\n"
                    "   \"hooks\": {\n+    \"PermissionRequest\": [\n"
                    "+      {\"command\": \"/usr/libexec/coucou/coucou-hook\"}\n"
                    "+    ],\n     %s\n   }\n }\n"
                    % (path, path, "…other entries kept…"))
        else:
            diff = ("--- a/%s\n+++ b/%s\n@@ -1,8 +1,4 @@\n {\n"
                    "   \"hooks\": {\n-    \"PermissionRequest\": [\n"
                    "-      {\"command\": \"/usr/libexec/coucou/coucou-hook\"}\n"
                    "-    ],\n     %s\n   }\n }\n"
                    % (path, path, "…other entries kept…"))
        return {
            "harness": harness["id"],
            "fingerprint": fingerprint,
            "files": [{"path": path, "exists": True,
                       "backup": path + ".coucou-" + now_iso().replace(":", "-"),
                       "diff": diff}],
            "keeps": list(harness.get("otherHooks") or []),
        }

    def h_PreviewInstall(self, params, invocation, caller):
        harness = self.harness_or_404(params.unpack()[0])
        self.return_json(invocation, self.plan(harness, install=True))

    def h_ApplyInstall(self, params, invocation, caller):
        harness_id, fingerprint = params.unpack()
        harness = self.harness_or_404(harness_id)
        plan = self.plan(harness, install=True)
        if fingerprint != plan["fingerprint"]:
            raise MockError("Stale", "fingerprint does not match the plan")
        harness["hooks"] = "installed"
        self.emit("org.coucou.Harnesses1", "Changed", "()", ())
        self.return_json(invocation, harness)

    def h_PreviewRemove(self, params, invocation, caller):
        harness = self.harness_or_404(params.unpack()[0])
        if harness.get("hooks") != "installed":
            raise MockError("Invalid", "hooks are not installed")
        self.return_json(invocation, self.plan(harness, install=False))

    def h_ApplyRemove(self, params, invocation, caller):
        harness_id, fingerprint = params.unpack()
        harness = self.harness_or_404(harness_id)
        if harness.get("hooks") != "installed":
            raise MockError("Invalid", "hooks are not installed")
        plan = self.plan(harness, install=False)
        if fingerprint != plan["fingerprint"]:
            raise MockError("Stale", "fingerprint does not match the plan")
        harness["hooks"] = "missing"
        self.emit("org.coucou.Harnesses1", "Changed", "()", ())
        self.return_json(invocation, harness)

    # -- Chat1 --------------------------------------------------------------
    def h_Chat1_Models(self, params, invocation, caller):
        self.return_json(invocation, self.chat.models_json())

    def h_Chat1_ModelsOf(self, params, invocation, caller):
        provider = _str_arg(params.unpack()[0], "provider")
        rows = self.chat.models_of(provider)
        if rows is None:
            raise MockError("NotFound", "no models for provider %s" % provider)
        self.return_json(invocation, rows)

    def h_Chat1_Regenerate(self, params, invocation, caller):
        conversation = _str_arg(params.unpack()[0], "conversation")
        if conversation in self.busy:
            raise MockError("Refused", "a turn is already streaming in %s"
                            % (conversation or "the main conversation"))
        turns = self.chat.turns(conversation)
        question = next((i for i in range(len(turns) - 1, -1, -1)
                         if turns[i].get("role") == "user"), None)
        if question is None:
            raise MockError("Invalid", "there is nothing to regenerate")
        user = turns[question]
        del turns[question + 1:]
        turn = self.start_chat_turn(conversation, user.get("text") or "",
                                    user.get("attachments") or [], None,
                                    append_user=False)
        invocation.return_value(GLib.Variant("(s)", (turn,)))

    def h_Chat1_Persona(self, params, invocation, caller):
        invocation.return_value(GLib.Variant("(s)", (self.chat.persona,)))

    def h_Chat1_SetPersona(self, params, invocation, caller):
        text = _str_arg(params.unpack()[0], "text")
        if len(text) > MAX_PERSONA:
            raise MockError("Invalid", "the persona is longer than %d characters"
                            % MAX_PERSONA)
        self.chat.persona = text.strip()
        invocation.return_value(None)

    def h_Chat1_History(self, params, invocation, caller):
        conversation = _str_arg(params.unpack()[0], "conversation")
        self.return_json(invocation, self.chat.history_json(conversation))

    def h_Chat1_Send(self, params, invocation, caller):
        conversation, text, attachments, model_id = params.unpack()
        conversation = _str_arg(conversation, "conversation")
        text = _str_arg(text, "text")
        if not text.strip():
            raise MockError("Invalid", "text is empty")
        if not isinstance(attachments, list) or not all(
                isinstance(path, str) and path for path in attachments):
            raise MockError("Invalid", "attachments must be absolute paths")
        if model_id == "":
            model = self.chat.model(self.chat.current)
        else:
            model = self.chat.model(_str_arg(model_id, "model"))
            if model is None:
                raise MockError("Invalid", "no model %s" % model_id)
        if not model.get("available"):
            raise MockError("Unavailable", model.get("why") or "model unavailable")
        if conversation in self.busy:
            raise MockError("Refused", "a turn is already streaming in %s"
                            % (conversation or "the main conversation"))
        turn = self.start_chat_turn(conversation, text, attachments, model)
        invocation.return_value(GLib.Variant("(s)", (turn,)))

    def h_Chat1_Stop(self, params, invocation, caller):
        turn = _str_arg(params.unpack()[0], "turn")
        stream = self.streams.get(turn)
        if stream is None:
            # A turn that already finished is not an error: Stop is a button a
            # user can hit at the same moment the answer ends.
            known = any(self.chat.find_turn(conversation, turn)
                        for conversation in list(self.chat.conversations))
            if not known:
                raise MockError("NotFound", "no turn %s" % turn)
            invocation.return_value(None)
            return
        if stream["timer"] is not None:
            GLib.source_remove(stream["timer"])
            stream["timer"] = None
        self.complete_chat_turn(turn, stopped=True)
        invocation.return_value(None)

    def h_Chat1_Reset(self, params, invocation, caller):
        conversation = _str_arg(params.unpack()[0], "conversation")
        self.chat.reset(conversation)
        invocation.return_value(None)

    def h_Chat1_SetModel(self, params, invocation, caller):
        model_id = _str_arg(params.unpack()[0], "model")
        model = self.chat.model(model_id)
        if model is None:
            raise MockError("Invalid", "no model %s" % model_id)
        if not model.get("available"):
            raise MockError("Unavailable", model.get("why") or "model unavailable")
        self.chat.current = model_id
        invocation.return_value(None)

    # -- Storage1 -----------------------------------------------------------
    def h_Storage1_Status(self, params, invocation, caller):
        self.return_json(invocation, {"providers": self.providers})

    def h_Storage1_Projects(self, params, invocation, caller):
        self.return_json(invocation, self.projects)

    def h_Storage1_SetProject(self, params, invocation, caller):
        project = self.validate_project(
            parse_json_object(params.unpack()[0], "project"))
        existing = self.project_by_id(project["id"])
        if existing is None:
            self.projects.append(project)
        else:
            self.projects[self.projects.index(existing)] = project
        self.emit("org.coucou.Storage1", "Changed", "()", ())
        self.return_json(invocation, project)

    def h_Storage1_Recent(self, params, invocation, caller):
        project_id, limit = params.unpack()
        project_id = _str_arg(project_id, "project")
        limit = int(limit)
        if limit <= 0:
            limit = DEFAULT_RECENT_LIMIT
        limit = min(limit, 200)
        items = [item for item in self.recents
                 if not project_id or item.get("project") == project_id]
        items.sort(key=lambda item: item.get("modified") or "", reverse=True)
        self.return_json(invocation, items[:limit])

    def h_Storage1_FileTo(self, params, invocation, caller):
        paths, project_id, subdir, options_text = params.unpack()
        options = parse_transfer_options(options_text)
        project_id = _str_arg(project_id, "project")
        subdir = _str_arg(subdir, "subdir")
        project = self.project_by_id(project_id)
        if project is None:
            raise MockError("NotFound", "no project %s" % project_id)
        provider, path = self.default_destination(project)
        directory = self.destination_dir(path, subdir)
        self.start_transfer(paths, provider, directory, options, invocation)

    def h_Storage1_Upload(self, params, invocation, caller):
        paths, target, options_text = params.unpack()
        options = parse_transfer_options(options_text)
        target = _str_arg(target, "target")
        if ":" not in target:
            raise MockError("Invalid", 'target must look like "gdrive:Shared/x"')
        prefix, _, relative = target.partition(":")
        provider = next((p for p in self.providers
                         if p.get("id") == prefix
                         or str(p.get("remote") or "").rstrip(":") == prefix),
                        None)
        if provider is None:
            raise MockError("NotFound", "no provider %s" % prefix)
        # The whole target stays the bookkeeping key; only the part after the
        # remote prefix goes into the fake destination path.
        directory = target.rstrip("/")
        files = self.transfer_files(paths, provider, relative.strip("/"),
                                    directory, options)
        job = self.run_job(files, provider)
        invocation.return_value(GLib.Variant("(s)", (job,)))

    def h_Storage1_ShareLink(self, params, invocation, caller):
        path = _str_arg(params.unpack()[0], "path")
        if not path:
            raise MockError("Invalid", "path is empty")
        digest = hashlib.sha256(path.encode("utf-8")).hexdigest()[:12]
        # A reserved TLD: the link never resolves, so nobody mistakes it for a
        # real share.
        invocation.return_value(GLib.Variant(
            "(s)", ("https://example.invalid/s/" + digest,)))

    def h_Storage1_Reveal(self, params, invocation, caller):
        _str_arg(params.unpack()[0], "path")
        invocation.return_value(None)

    # -- Voice1 -------------------------------------------------------------
    def h_Voice1_Status(self, params, invocation, caller):
        self.return_json(invocation, self.voice_status_json())

    def h_Voice1_StartDictation(self, params, invocation, caller):
        self.start_dictation(_str_arg(params.unpack()[0], "target"))
        invocation.return_value(None)

    def h_Voice1_StopDictation(self, params, invocation, caller):
        self.return_json(invocation, self.stop_dictation(wait=True))

    def h_Voice1_CancelDictation(self, params, invocation, caller):
        if self.voice_state["state"] != "idle":
            self.voice_state = {"state": "idle", "target": ""}
            self.emit_voice()
        invocation.return_value(None)

    def h_Voice1_History(self, params, invocation, caller):
        query, limit, with_text = params.unpack()
        needle = str(query).lower()
        limit = int(limit)
        if limit <= 0:
            limit = DEFAULT_RECENT_LIMIT
        limit = min(limit, 200)
        items = []
        for entry in self.voice.get("history") or []:
            text = entry.get("text") or ""
            if needle and needle not in str(entry.get("app") or "").lower() \
                    and needle not in text.lower():
                continue
            item = {key: entry.get(key) for key in ("at", "app", "chars",
                                                    "words")}
            if with_text:
                item["text"] = text
            items.append(item)
        self.return_json(invocation, items[:limit])

    def h_Voice1_Meetings(self, params, invocation, caller):
        query, limit = params.unpack()
        needle = str(query).lower()
        limit = int(limit)
        if limit <= 0:
            limit = DEFAULT_RECENT_LIMIT
        limit = min(limit, 200)
        items = [meeting for meeting in self.voice.get("meetings") or []
                 if not needle or needle in str(meeting.get("title") or "").lower()]
        self.return_json(invocation, items[:limit])

    def h_Voice1_RecordMeeting(self, params, invocation, caller):
        if self.meeting["state"] == "recording":
            raise MockError("Refused", "a meeting is already recording")
        self._meeting_seq += 1
        self.meeting = {"state": "recording",
                        "title": "Meeting %d" % self._meeting_seq,
                        "elapsedSeconds": 0,
                        "id": "m-%d" % self._meeting_seq,
                        "startedAt": now_iso()}
        self.emit_voice()
        self._meeting_timer = GLib.timeout_add(1000, self.meeting_tick)
        invocation.return_value(None)

    def h_Voice1_StopMeeting(self, params, invocation, caller):
        if self.meeting["state"] != "recording":
            invocation.return_value(None)
            return
        if self._meeting_timer is not None:
            GLib.source_remove(self._meeting_timer)
            self._meeting_timer = None
        meeting = {"id": self.meeting["id"], "title": self.meeting["title"],
                   "startedAt": self.meeting["startedAt"],
                   "minutes": max(1, int(round(
                       (self.meeting["elapsedSeconds"] or 0) / 60.0)))}
        self.voice.setdefault("meetings", []).insert(0, meeting)
        self.meeting = {"state": "idle", "title": None, "elapsedSeconds": None,
                        "id": None, "startedAt": None}
        self.emit_voice()
        invocation.return_value(None)

    def h_Voice1_MeetingToProject(self, params, invocation, caller):
        meeting_id, project_id = params.unpack()
        meeting_id = _str_arg(meeting_id, "meeting")
        project_id = _str_arg(project_id, "project")
        meeting = self.recording_meeting(meeting_id)
        if meeting is None:
            raise MockError("NotFound", "no meeting %s" % meeting_id)
        project = self.project_by_id(project_id)
        if project is None:
            raise MockError("NotFound", "no project %s" % project_id)
        provider, path = self.default_destination(project)
        directory = self.destination_dir(path, "")
        slug = re.sub(r"[^a-z0-9]+", "-",
                      str(meeting.get("title") or meeting_id).lower()).strip("-")
        name = "%s.md" % (slug or meeting_id)
        item = {"from": "/home/dev/voice/%s.md" % meeting_id, "name": name,
                "size": 4096}
        item["to"] = self.full_destination(provider, directory, name)
        self.existing.setdefault(directory, []).append(name)
        job = self.run_job([item], provider)
        invocation.return_value(GLib.Variant("(s)", (job,)))

    def h_Voice1_OpenHex(self, params, invocation, caller):
        _str_arg(params.unpack()[0], "pane")
        self.log("voice", action="open_hex")
        invocation.return_value(None)

    # -- Voice1, contract 2.0 ------------------------------------------------
    def h_Voice1_Vocabulary(self, params, invocation, caller):
        self.return_json(invocation, self.vocabulary)

    def h_Voice1_AddWord(self, params, invocation, caller):
        term = vocabulary_term(_str_arg(params.unpack()[0], "word"))
        if not any(entry["term"].lower() == term.lower()
                   for entry in self.vocabulary):
            self.vocabulary.append({"term": term, "soundsLike": []})
        self.log("voice", action="add_word", termChars=len(term))
        invocation.return_value(GLib.Variant("(b)", (True,)))

    def h_Voice1_RemoveWord(self, params, invocation, caller):
        term = vocabulary_term(_str_arg(params.unpack()[0], "word"))
        for at, entry in enumerate(self.vocabulary):
            if entry["term"].lower() == term.lower():
                del self.vocabulary[at]
                self.log("voice", action="remove_word", termChars=len(term))
                invocation.return_value(GLib.Variant("(b)", (True,)))
                return
        raise MockError("NotFound", "no such word")

    def h_Voice1_Models(self, params, invocation, caller):
        self.return_json(invocation, self.voice_models)

    def h_Voice1_SetModel(self, params, invocation, caller):
        model_id = _str_arg(params.unpack()[0], "id").strip()
        model = next((m for m in self.voice_models if m["id"] == model_id), None)
        if model is None:
            raise MockError("NotFound", "no such model")
        if not model.get("installed"):
            raise MockError("Unavailable", "the model is not installed")
        for row in self.voice_models:
            row["selected"] = row["id"] == model_id
        self.log("voice", action="set_model", model=model_id)
        invocation.return_value(GLib.Variant("(b)", (True,)))

    def h_Voice1_Shortcut(self, params, invocation, caller):
        invocation.return_value(GLib.Variant(
            "(s)", (self.voice.get("shortcut") or "",)))

    def h_Voice1_PasteLast(self, params, invocation, caller):
        self.log("voice", action="paste_last")
        invocation.return_value(GLib.Variant("(b)", (True,)))

    def h_Voice1_Transcribe(self, params, invocation, caller):
        path = _str_arg(params.unpack()[0], "path").strip()
        if not path:
            raise MockError("Invalid", "no file")
        if not os.path.isabs(path):
            raise MockError("Invalid", "the file must be an absolute path")
        if os.path.splitext(path)[1].lower() not in MEDIA_EXTENSIONS:
            raise MockError("Invalid", "the file is not audio or video")
        if not os.path.isfile(path):
            raise MockError("NotFound", "no such file")
        if self._transcriptions >= MAX_TRANSCRIPTIONS:
            raise MockError("Unavailable", "too many transcriptions are running")
        self._transcriptions += 1
        self._transcribe_seq += 1
        job = "tr-%d" % self._transcribe_seq
        self.log("voice", action="transcribe", job=job, pathChars=len(path))

        def finish():
            self._transcriptions -= 1
            text = self.voice.get("transcript") or ""
            if text.strip():
                payload = {"ok": True, "chars": len(text), "text": text,
                           "error": None}
            else:
                payload = {"ok": False, "chars": 0, "error": "no-speech"}
            self.emit("org.coucou.Voice1", "Transcribed", "(ss)",
                      (job, json.dumps(payload, separators=(",", ":"))))
            return False

        GLib.timeout_add(int(TRANSCRIBE_SECONDS * 1000), finish)
        invocation.return_value(GLib.Variant("(s)", (job,)))

    def h_Voice1_SearchMeetings(self, params, invocation, caller):
        query = _str_arg(params.unpack()[0], "query").strip()
        if not query:
            raise MockError("Invalid", "no search text")
        needle = query.lower()
        items = [meeting for meeting in self.voice.get("meetings") or []
                 if needle in str(meeting.get("title") or "").lower()]
        self.return_json(invocation, items[:20])


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="A mock coucoud serving the frozen D-Bus contract.")
    parser.add_argument("--name", default=DEFAULT_NAME,
                        help="bus name (default %s)" % DEFAULT_NAME)
    parser.add_argument("--fixture", default=DEFAULT_FIXTURE,
                        help="fixture JSON (default fixtures/default.json)")
    parser.add_argument("--scenario", choices=SCENARIOS, default="none",
                        help="timed behaviour to run (default none: static)")
    parser.add_argument("--request-after", type=float, default=None,
                        help="seconds before the first approval/question")
    parser.add_argument("--request-every", type=float, default=None,
                        help="seconds between approval/question requests")
    parser.add_argument("--expires", type=float, default=60.0,
                        help="seconds before a request expires (default 60)")
    parser.add_argument("--burst-sessions", type=int, default=200,
                        help="sessions in --scenario burst (default 200)")
    parser.add_argument("--chat-fail", action="store_true",
                        help="every chat turn ends Failed instead of streaming")
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--allow", action="append", default=[],
                        metavar="EXE",
                        help="caller-checked methods accept only this executable "
                             "(repeatable; default: accept every caller and log it)")
    args = parser.parse_args(argv)
    if args.request_every is not None and args.request_every <= 0:
        parser.error("--request-every must be positive")
    if args.request_after is not None and args.request_after < 0:
        parser.error("--request-after must not be negative")
    if args.expires <= 0:
        parser.error("--expires must be positive")
    if args.burst_sessions < 0:
        parser.error("--burst-sessions must not be negative")

    fixture = load_fixture(args.fixture)
    mock = Mock(fixture, args)
    loop = GLib.MainLoop()
    mock.loop = loop

    signal.signal(signal.SIGINT, mock.stop)
    signal.signal(signal.SIGTERM, mock.stop)

    if not mock.start():
        return 1
    loop.run()
    return mock.exit_code


if __name__ == "__main__":
    sys.exit(main())
