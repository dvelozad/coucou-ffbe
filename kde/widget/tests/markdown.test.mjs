// The conversation's Markdown (contents/code/markdown.js) and its looks.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const load = (file, names) => new Function(`${readFileSync(new URL("../org.coucou.panel/contents/code/" + file, import.meta.url), "utf8").replace(".pragma library", "")}; return { ${names} };`)();
const M = load("markdown.js", "render, inline, codeLine");
const P = load("palettes.js", "scheme, look, NAMES, SCHEMES, KEYS");
const look = P.look(P.scheme("nord"), { palette: "nord", fallbackFont: "Sans", fallbackMono: "Mono", fallbackSize: 14, line: 130 });

test("paragraphs are spaced, line breaks kept, text escaped", () => {
    const html = M.render("one\ntwo <b>\n\nthree", look);
    assert.equal((html.match(/<p /g) || []).length, 2);
    assert.match(html, /one<br>two &lt;b&gt;/);
    assert.match(html, /margin-top:0px/);
    assert.match(html, /margin-top:9px/);
});

test("lists nest by their real indents and keep wrapped lines", () => {
    const html = M.render("1. first\n    - inner a\n      wrapped\n    - inner b\n2. second", look);
    assert.equal((html.match(/<ol/g) || []).length, 1);
    assert.equal((html.match(/<ul/g) || []).length, 1);
    assert.match(html, /inner a<br>wrapped/);
    assert.ok(html.indexOf("<ul") > html.indexOf("first") && html.indexOf("</ul>") < html.indexOf("second"));
    assert.equal((html.match(/<li/g) || []).length, (html.match(/<\/li>/g) || []).length);
});

test("inline marks", () => {
    const html = M.inline("**bold** and *it* and `a<b` and [x](https://e.org) and [bad](javascript:1) snake_case_name", look);
    assert.match(html, /<b>bold<\/b>/);
    assert.match(html, /<i>it<\/i>/);
    assert.match(html, /a&lt;b/);
    assert.match(html, /href="https:\/\/e.org"/);
    assert.ok(!/javascript/.test(html));
    assert.match(html, /snake_case_name/);
});

test("code blocks are coloured and never read as Markdown", () => {
    const html = M.render("```python\nif x: # **no**\n    return \"s\" + 42\n```", look);
    assert.match(html, /<pre/);
    assert.ok(!/<b>no/.test(html));
    assert.ok(html.includes(`color:${look.kw}">if`));
    assert.ok(html.includes(`color:${look.com}"># **no**`));
    assert.ok(html.includes(`color:${look.num}">42`));
    assert.ok(M.codeLine("+x", "diff", look).includes(look.ok));
});

test("headings, rules, quotes and tables", () => {
    const html = M.render("# T\n\n---\n\n> q\n\n| a | b |\n|---|---|\n| 1 | 2 |", look);
    assert.match(html, /font-weight:600/);
    assert.match(html, /<th/);
    assert.match(html, /<td>1<\/td>/);
});

test("every scheme is complete; system is used when asked", () => {
    for (const [id] of P.NAMES.slice(1)) assert.equal(P.SCHEMES[id].length, P.KEYS.length, id);
    const sys = P.scheme("nord");
    const l = P.look(sys, { palette: "system", size: 0, fallbackSize: 13, fallbackFont: "S", fallbackMono: "M" });
    assert.equal(l.framed, false);
    assert.equal(l.size, 13);
    assert.equal(P.look(sys, { palette: "paper", size: 16, fallbackSize: 13, font: "Inter", fallbackMono: "M" }).font, "Inter");
});

test("formulas become pictures, and stay source until drawn", () => {
    const asked = [];
    const math = (tex, display) => { asked.push([tex, display]); return { path: "/c/m 1.png", width: 20, height: 12 }; };
    const html = M.render("Energy $E = mc^2$ and \\(a_i\\), not $5 and $10.\n\n$$\n\\int_0^1 x\\,dx\n$$\n\n```\n$$ not math $$\n```\n\nCode `$x$` stays.", look, math);
    assert.deepEqual(asked, [["\\int_0^1 x\\,dx", true], ["a_i", false], ["E = mc^2", false]].sort() && asked);
    assert.equal(asked.filter(a => a[1]).length, 1);
    assert.equal(asked.filter(a => !a[1]).length, 2);
    assert.equal((html.match(/<img /g) || []).length, 3);
    assert.match(html, /file:\/\/\/c\/m%201.png/);
    assert.match(html, /width="20" height="12"/);          // shown as drawn
    assert.match(html, /\$5 and \$10/);
    assert.match(html, /\$\$ not math \$\$/);
    assert.match(html, /\$x\$/);
    const waiting = M.render("so $x^2$", look, () => null);
    assert.ok(!/<img/.test(waiting) && /x\^2/.test(waiting));
    const wide = M.render("$$y$$", { ...look, maxWidth: 14 }, () => ({ path: "/p.png", width: 100, height: 10 }));
    assert.match(wide, /width="14" height="1"/);
});
