// Markdown to the rich text Qt draws, with the spacing, list indents and code
// colours chosen here instead of Qt's own Markdown reader (deep indents, no
// room between paragraphs, no code colours). Pure functions.
//
//   render(text, look, math) -> HTML
//   math(tex, display) -> { path, width, height } (pixels), or
//                         null while it is being drawn or when it cannot be
//   look: { text, dim, link, heading, codeBg, codeText, quote, rule,
//           kw, str, com, num, ok, bad, mono, size, monoSize, line }
.pragma library

function esc(text) {
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

var KEYWORDS = /^(?:if|else|elif|for|while|do|done|then|fi|in|return|function|def|class|import|from|export|const|let|var|fn|pub|use|mod|impl|struct|enum|match|async|await|try|catch|except|finally|raise|throw|new|switch|case|break|continue|with|as|lambda|yield|static|void|int|float|double|char|bool|true|false|True|False|None|null|nil|self|this|echo|cd|sudo|set|unset|local|end|type|interface|package|func|go|defer|where|select|insert|update|delete|create|table)$/;

/** One line of code, coloured: comments, strings, numbers, keywords. */
function codeLine(line, lang, look) {
    if (lang === "diff" || lang === "patch") {
        var c = /^\+/.test(line) ? look.ok : /^-/.test(line) ? look.bad : /^@@/.test(line) ? look.kw : "";
        return c ? '<span style="color:' + c + '">' + esc(line) + "</span>" : esc(line);
    }
    var out = "", i = 0, n = line.length;
    var hash = !/^(?:c|cpp|c\+\+|js|javascript|ts|typescript|java|rust|rs|go|css|json|qml|kotlin|swift)$/.test(lang);
    while (i < n) {
        var ch = line[i], rest = line.slice(i), m;
        if ((hash && ch === "#" && (i === 0 || /\s/.test(line[i - 1]))) || rest.slice(0, 2) === "//") {
            out += '<span style="color:' + look.com + '">' + esc(rest) + "</span>";
            break;
        }
        if (ch === '"' || ch === "'" || ch === "`") {
            var j = i + 1;
            while (j < n && line[j] !== ch) j += line[j] === "\\" ? 2 : 1;
            j = Math.min(n, j + 1);
            out += '<span style="color:' + look.str + '">' + esc(line.slice(i, j)) + "</span>";
            i = j;
            continue;
        }
        if ((m = /^[A-Za-z_][A-Za-z0-9_]*/.exec(rest))) {
            out += KEYWORDS.test(m[0]) ? '<span style="color:' + look.kw + '">' + m[0] + "</span>" : m[0];
            i += m[0].length;
            continue;
        }
        if ((m = /^(?:0x[0-9a-fA-F]+|\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/.exec(rest)) && (i === 0 || !/[A-Za-z_]/.test(line[i - 1]))) {
            out += '<span style="color:' + look.num + '">' + m[0] + "</span>";
            i += m[0].length;
            continue;
        }
        out += esc(ch);
        i += 1;
    }
    return out;
}

/** A formula: its picture when there is one, its source until then. */
function mathHtml(tex, display, look, math) {
    var got = math ? math(tex, display) : null;
    if (!got || !got.path) {
        return '<span style="' + mono(look) + ";color:" + look.codeText + ";background-color:" + look.codeBg + '">&nbsp;'
             + esc(tex) + "&nbsp;</span>";
    }
    var w = Number(got.width), h = Number(got.height);
    var room = Number(look.maxWidth) || 0;
    if (room > 0 && w > room) { h = h * room / w; w = room; }
    return '<img src="file://' + encodeURI(String(got.path)) + '" width="' + Math.round(w) + '" height="' + Math.round(h)
         + '" style="vertical-align:middle">';
}

function mono(look) {
    return "font-family:'" + look.mono + "';font-size:" + look.monoSize + "px";
}

/** Inline marks: code, bold, italic, strike, links. */
function inline(text, look, math) {
    var codes = [];
    // Code spans first, kept aside so nothing inside them is touched.
    var s = String(text).replace(/`([^`\n]+)`/g, function (_, code) {
        codes.push('<span style="' + mono(look) + ";color:" + look.codeText + ";background-color:" + look.codeBg + '">&nbsp;'
                   + esc(code) + "&nbsp;</span>");
        return "\u0001" + (codes.length - 1) + "\u0002";
    });
    // Formulas next: \\( … \\) and $ … $ (not "$5 and $10": no space inside the marks).
    function keep(tex) { codes.push(mathHtml(tex, false, look, math)); return "\u0001" + (codes.length - 1) + "\u0002"; }
    s = s.replace(/\\\((.+?)\\\)/g, function (_, tex) { return keep(tex); });
    s = s.replace(/(^|[^\\$\w])\$([^\s$](?:[^$\n]*?[^\s$\\])?)\$(?![\w$])/g, function (all, pre, tex) {
        return /^[\d.,]+$/.test(tex) ? all : pre + keep(tex);
    });
    s = esc(s);
    s = s.replace(/\[([^\]\n]+)\]\(([^)\s]+)\)/g, function (_, label, url) {
        if (!/^(https?:|mailto:|file:)/i.test(url)) return label;
        return '<a href="' + url.replace(/"/g, "%22") + '" style="color:' + look.link + '">' + label + "</a>";
    });
    s = s.replace(/(^|[\s(])((?:https?:\/\/)[^\s<)]+[^\s<).,;:!?])/g, function (_, pre, url) {
        return pre + '<a href="' + url.replace(/"/g, "%22") + '" style="color:' + look.link + '">' + url + "</a>";
    });
    s = s.replace(/\*\*([^*\n]+(?:\*[^*\n]+)*)\*\*/g, "<b>$1</b>");
    s = s.replace(/(^|[^\w*])\*([^*\s][^*\n]*?)\*(?![\w*])/g, "$1<i>$2</i>");
    s = s.replace(/(^|[^\w_])_([^_\s][^_\n]*?)_(?![\w_])/g, "$1<i>$2</i>");
    s = s.replace(/~~([^~\n]+)~~/g, "<s>$1</s>");
    return s.replace(/\u0001(\d+)\u0002/g, function (_, k) { return codes[Number(k)]; });
}

function para(html, look, top) {
    return '<p style="margin-top:' + top + "px;margin-bottom:0px;line-height:" + look.line + '%">' + html + "</p>";
}

/** Lines of a list -> nested <ul>/<ol>. Each: { depth, ordered, start, html }. */
function listHtml(entries, look) {
    var out = "", stack = [];
    function open(e) {
        var tag = e.ordered ? "ol" : "ul";
        out += "<" + tag + (e.ordered && e.start !== 1 ? ' start="' + e.start + '"' : "")
             + ' style="margin-top:' + (stack.length === 0 ? Math.round(look.size * 0.3) : 0) + 'px;margin-bottom:0px;margin-left:' + (-20 - 14 * stack.length)
             + 'px;-qt-list-indent:' + (stack.length + 1) + '">';
        stack.push(tag);
    }
    entries.forEach(function (e) {
        var depth = Math.min(e.depth, stack.length);   // never skip a level
        while (stack.length > depth + 1) out += "</li></" + stack.pop() + ">";
        if (stack.length === depth + 1) out += "</li>";
        else open(e);
        out += '<li style="margin-top:' + Math.round(look.size * 0.12) + 'px;line-height:' + look.line + '%">' + e.html;
    });
    while (stack.length) out += "</li></" + stack.pop() + ">";
    return out;
}

function tableHtml(rows, look, math) {
    var out = '<table cellspacing="0" cellpadding="5" style="margin-top:6px;border-color:' + look.rule + '" border="1">';
    rows.forEach(function (cells, r) {
        out += "<tr>";
        cells.forEach(function (cell) {
            out += (r === 0 ? '<th align="left" bgcolor="' + look.codeBg + '">' : "<td>") + inline(cell, look, math) + (r === 0 ? "</th>" : "</td>");
        });
        out += "</tr>";
    });
    return out + "</table>";
}

function cells(line) {
    return line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map(function (c) { return c.trim(); });
}

/** Display formulas ($$ … $$, \\[ … \\]) out of the text, outside code: each becomes a line of its own. */
function liftDisplays(text, found) {
    var parts = text.split(/(^[ \t]*(?:```|~~~)[^\n]*\n[\s\S]*?^[ \t]*(?:```|~~~)[ \t]*$)/m);
    for (var k = 0; k < parts.length; k += 2) {
        parts[k] = parts[k].replace(/\$\$([\s\S]+?)\$\$|\\\[([\s\S]+?)\\\]/g, function (_, a, b) {
            found.push(String(a || b).trim());
            return "\n\n\u0003" + (found.length - 1) + "\u0004\n\n";
        });
    }
    return parts.join("");
}

function render(text, look, math) {
    var displays = [];
    var lines = liftDisplays(String(text || "").replace(/\r/g, ""), displays).split("\n");
    var out = "", i = 0, first = true;
    // Room between blocks follows the text size.
    var gap = Math.round(look.size * 0.62);
    function top(px) { var t = first ? 0 : px; first = false; return t; }
    while (i < lines.length) {
        var line = lines[i], m;
        if (line.trim() === "") { i += 1; continue; }

        if ((m = /^\s*\u0003(\d+)\u0004\s*$/.exec(line))) {
            // Set in from the left, as a display is (Qt's rich text will not centre a picture).
            out += '<p style="margin-top:' + top(gap + 2) + "px;margin-bottom:2px;margin-left:" + Math.round(look.size * 1.6) + 'px">'
                 + mathHtml(displays[Number(m[1])], true, look, math) + "</p>";
            i += 1;
            continue;
        }
        // A fenced block of code.
        if ((m = /^\s*(```|~~~)\s*([\w+#.-]*)/.exec(line))) {
            var lang = m[2].toLowerCase(), body = [];
            i += 1;
            while (i < lines.length && !/^\s*(```|~~~)\s*$/.test(lines[i])) { body.push(lines[i]); i += 1; }
            i += 1;
            out += '<table width="100%" cellspacing="0" cellpadding="7" style="margin-top:' + top(gap) + 'px" bgcolor="' + look.codeBg
                 + '"><tr><td><pre style="margin:0px;white-space:pre-wrap;' + mono(look) + ";color:" + look.codeText + '">'
                 + body.map(function (l) { return codeLine(l, lang, look); }).join("\n") + "</pre></td></tr></table>";
            continue;
        }
        if ((m = /^(#{1,6})\s+(.*?)\s*#*$/.exec(line))) {
            var size = Math.round(look.size * (m[1].length === 1 ? 1.3 : m[1].length === 2 ? 1.17 : 1.06));
            out += '<p style="margin-top:' + top(gap + 5) + "px;margin-bottom:1px;font-size:" + size + "px;font-weight:600;color:"
                 + look.heading + '">' + inline(m[2], look, math) + "</p>";
            i += 1;
            continue;
        }
        if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
            out += '<table width="100%" cellspacing="0" cellpadding="0" style="margin-top:' + top(8) + 'px"><tr><td bgcolor="'
                 + look.rule + '" height="1"></td></tr></table>';
            i += 1;
            continue;
        }
        // A table: a header row, then |---|---|.
        if (line.indexOf("|") >= 0 && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(lines[i + 1])) {
            var rows = [cells(line)];
            i += 2;
            while (i < lines.length && lines[i].indexOf("|") >= 0 && lines[i].trim() !== "") { rows.push(cells(lines[i])); i += 1; }
            first = false;
            out += tableHtml(rows, look, math);
            continue;
        }
        if (/^\s*>/.test(line)) {
            var quote = [];
            while (i < lines.length && /^\s*>/.test(lines[i])) { quote.push(lines[i].replace(/^\s*>\s?/, "")); i += 1; }
            out += '<table cellspacing="0" cellpadding="0" style="margin-top:' + top(6) + 'px"><tr><td bgcolor="' + look.rule
                 + '" width="3"></td><td style="padding-left:8px;color:' + look.quote + '">' + para(inline(quote.join("\n"), look, math).replace(/\n/g, "<br>"), look, 0)
                 + "</td></tr></table>";
            continue;
        }
        // A list: items, their wrapped lines, and deeper items.
        var item = /^(\s*)([-*+•]|\d+[.)])\s+(.*)$/;
        if (item.test(line)) {
            var entries = [], base = -1;
            while (i < lines.length) {
                var mm = item.exec(lines[i]);
                if (mm) {
                    var indent = mm[1].replace(/\t/g, "    ").length;
                    if (base < 0) base = indent;
                    var ordered = /\d/.test(mm[2]);
                    entries.push({ depth: Math.max(0, Math.round((indent - base) / 2)), ordered: ordered,
                                   start: ordered ? parseInt(mm[2], 10) : 1, text: mm[3] });
                } else if (lines[i].trim() !== "" && /^\s+/.test(lines[i]) && entries.length) {
                    entries[entries.length - 1].text += "\n" + lines[i].trim();
                } else if (lines[i].trim() === "" && i + 1 < lines.length && item.test(lines[i + 1])) {
                    // A blank line between items keeps the list going.
                } else {
                    break;
                }
                i += 1;
            }
            // Depths as steps of the indents really used (2 or 4 spaces alike).
            var levels = entries.map(function (e) { return e.depth; }).filter(function (d, k, a) { return a.indexOf(d) === k; }).sort(function (a, b) { return a - b; });
            entries.forEach(function (e) { e.depth = levels.indexOf(e.depth); e.html = inline(e.text, look, math).replace(/\n/g, "<br>"); });
            first = false;
            out += listHtml(entries, look);
            continue;
        }
        // A paragraph: its lines joined, until a blank line or another block.
        var text = [line.trim()];
        i += 1;
        while (i < lines.length && lines[i].trim() !== "" && !/^\s*(```|~~~|#{1,6}\s|>|\u0003)/.test(lines[i]) && !item.test(lines[i])) {
            text.push(lines[i].trim());
            i += 1;
        }
        out += para(inline(text.join("\n"), look, math).replace(/\n/g, "<br>"), look, top(gap));
    }
    return out;
}
