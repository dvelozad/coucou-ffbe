// The conversation's Markdown (contents/code/markdown.js) and its looks.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const load = (file, names) => new Function(`${readFileSync(new URL("../org.coucou.panel/contents/code/" + file, import.meta.url), "utf8").replace(".pragma library", "")}; return { ${names} };`)();
const M = load("markdown.js", "render, inline, codeLine");
const P = load("palettes.js", "scheme, look, NAMES, SCHEMES, KEYS");
const look = P.look(P.scheme("nord"), { palette: "nord", fallbackFont: "Sans", fallbackMono: "Mono", fallbackSize: 14, line: 130 });

test("paragraphs are joined and spaced; text is escaped", () => {
    const html = M.render("one\ntwo <b>\n\nthree", look);
    assert.equal((html.match(/<p /g) || []).length, 2);
    assert.match(html, /one two &lt;b&gt;/);
    assert.match(html, /margin-top:0px/);
    assert.match(html, /margin-top:7px/);
});

test("lists nest by their real indents and keep wrapped lines", () => {
    const html = M.render("1. first\n    - inner a\n      wrapped\n    - inner b\n2. second", look);
    assert.equal((html.match(/<ol/g) || []).length, 1);
    assert.equal((html.match(/<ul/g) || []).length, 1);
    assert.match(html, /inner a wrapped/);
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
