// A plugin's README, as the Plugins tab's plugin page shows it: a safe subset of Markdown turned
// into HTML. Headings, paragraphs, bold/italic/strikethrough/code, fenced and indented code, lists
// (nested, task boxes), tables, blockquotes, rules, links and images.
// Safety: every piece of text is escaped and raw HTML is dropped (tags removed, script/style and
// comments with their content), so the only tags in the output are the ones made here. Links show
// where they go (data-tip, the hub's tooltip) but have no href, so nothing navigates. Images come
// only from `opts.image(src)`, which returns a `data:image/...;base64,` URL or null (then the alt
// text stands in); anything else it returns is ignored.
// Plain browser JS; a global in the page, module.exports in Node.
const axidpsReadme = (() => {
  const esc = s => String(s ?? "").replace(/[&<>"']/g, c =>
    ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c]));
  const DATA_IMAGE = /^data:image\/(?:png|jpeg|gif|webp);base64,[A-Za-z0-9+/]+=*$/;
  const MAX_DEPTH = 8;
  const MAX_TIP = 300;
  // Elements dropped with everything inside them.
  const DROP_WITH_BODY = /<(script|style|iframe|textarea|title|noscript|template|object|svg|math)\b[^>]*>[\s\S]*?<\/\1\s*>/gi;
  const COMMENT = /<!--[\s\S]*?(?:-->|$)/g;
  const TAG = /^<\/?[A-Za-z][A-Za-z0-9-]*(?:\s+[^<>]*)?\/?>/;
  const PUNCT = /[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~]/;

  // ---- inline ----------------------------------------------------------------------------------

  // A link destination and optional title at s[i] (just after "("): {dest, title, end} with end
  // just past ")", or null.
  function linkTail(s, i) {
    const n = s.length;
    while (i < n && /[ \t\n]/.test(s[i])) i++;
    let dest = "";
    if (s[i] === "<") {
      const j = s.indexOf(">", i + 1);
      if (j < 0 || s.slice(i + 1, j).includes("\n")) return null;
      dest = s.slice(i + 1, j);
      i = j + 1;
    } else {
      let depth = 0;
      while (i < n && !/[ \t\n]/.test(s[i])) {
        if (s[i] === "\\" && i + 1 < n) { dest += s[i + 1]; i += 2; continue; }
        if (s[i] === "(") depth++;
        else if (s[i] === ")") { if (!depth) break; depth--; }
        dest += s[i++];
      }
    }
    while (i < n && /[ \t\n]/.test(s[i])) i++;
    let title = "";
    const q = s[i];
    if (q === '"' || q === "'" || q === "(") {
      const close = q === "(" ? ")" : q;
      const j = s.indexOf(close, i + 1);
      if (j < 0) return null;
      title = s.slice(i + 1, j);
      i = j + 1;
      while (i < n && /[ \t\n]/.test(s[i])) i++;
    }
    if (s[i] !== ")") return null;
    return {dest: dest.trim(), title, end: i + 1};
  }

  // The index of the "]" closing the "[" at s[i], skipping code spans and escapes; -1 if none.
  function closeBracket(s, i) {
    let depth = 0;
    for (let j = i; j < s.length; j++) {
      const c = s[j];
      if (c === "\\") { j++; continue; }
      if (c === "`") {
        const run = /^`+/.exec(s.slice(j))[0];
        const k = s.indexOf(run, j + run.length);
        if (k > 0) { j = k + run.length - 1; continue; }
      }
      if (c === "[") depth++;
      else if (c === "]" && --depth === 0) return j;
    }
    return -1;
  }

  // Plain text of inline Markdown (an image's alt text): markup and tags dropped.
  function plain(s) {
    return String(s).replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/<[^>]*>/g, "")
      .replace(/[*_~`]+/g, "").replace(/\\(.)/g, "$1").trim();
  }

  function linkTip(dest, title) {
    const d = String(dest || "").slice(0, MAX_TIP);
    return title ? `${String(title).slice(0, MAX_TIP)} · ${d}` : d;
  }

  function inline(src, ctx, depth = 0) {
    const s = String(src);
    const parts = [];
    const hold = html => { parts.push(html); return "\u0000" + (parts.length - 1) + "\u0001"; };
    let out = "";
    const n = s.length;
    for (let i = 0; i < n;) {
      const c = s[i];
      if (c === "\\" && i + 1 < n && PUNCT.test(s[i + 1])) { out += hold(esc(s[i + 1])); i += 2; continue; }
      if (c === "\\" && s[i + 1] === "\n") { out += hold("<br>"); i += 2; continue; }
      if (c === "`") {
        const run = /^`+/.exec(s.slice(i))[0];
        const j = s.indexOf(run, i + run.length);
        // A run of backticks closed by one of the same length (and not a longer one).
        if (j >= 0 && s[j + run.length] !== "`") {
          let code = s.slice(i + run.length, j).replace(/\n/g, " ");
          if (/^ .*\S.* $/.test(code)) code = code.slice(1, -1);
          out += hold(`<code>${esc(code)}</code>`);
          i = j + run.length;
          continue;
        }
        out += hold(esc(run));
        i += run.length;
        continue;
      }
      if ((c === "!" && s[i + 1] === "[") || c === "[") {
        const open = c === "!" ? i + 1 : i;
        const close = closeBracket(s, open);
        if (close > 0) {
          const text = s.slice(open + 1, close);
          let dest = null, title = "", end = close + 1;
          if (s[close + 1] === "(") {
            const t = linkTail(s, close + 2);
            if (t) ({dest, title, end} = t);
          } else {
            // [text][ref], [text][] and [ref]
            const m = /^\[([^\]]*)\]/.exec(s.slice(close + 1));
            const label = (m && m[1].trim() ? m[1] : text).trim().toLowerCase().replace(/\s+/g, " ");
            const def = ctx.refs.get(label);
            if (def) { dest = def.dest; title = def.title; end = close + 1 + (m ? m[0].length : 0); }
          }
          if (dest !== null) {
            if (c === "!") out += hold(image(dest, plain(text), title, ctx));
            else if (depth < MAX_DEPTH) {
              out += hold(`<span class="rlink" data-tip="${esc(linkTip(dest, title))}">${inline(text, ctx, depth + 1)}</span>`);
            } else out += hold(esc(plain(text)));
            i = end;
            continue;
          }
        }
        out += hold(esc(c));
        i++;
        continue;
      }
      if (c === "<") {
        const rest = s.slice(i);
        const auto = /^<([A-Za-z][A-Za-z0-9+.-]{1,31}:[^\s<>]*)>/.exec(rest) || /^<([^\s<>@]+@[^\s<>@]+\.[^\s<>@]+)>/.exec(rest);
        if (auto) {
          out += hold(`<span class="rlink" data-tip="${esc(linkTip(auto[1]))}">${esc(auto[1])}</span>`);
          i += auto[0].length;
          continue;
        }
        const tag = TAG.exec(rest);
        if (tag) { i += tag[0].length; continue; } // raw HTML: dropped
        out += hold("&lt;");
        i++;
        continue;
      }
      if ((c === "h" || c === "w") && (i === 0 || /[\s(*_~]/.test(s[i - 1]))) {
        const m = /^(?:https?:\/\/|www\.)[^\s<>]+/.exec(s.slice(i));
        if (m) {
          const url = m[0].replace(/[.,:;!?'"*_~)]+$/, "");
          out += hold(`<span class="rlink" data-tip="${esc(linkTip(url))}">${esc(url)}</span>`);
          i += url.length;
          continue;
        }
      }
      out += c;
      i++;
    }
    let html = esc(out);
    // Hard breaks: two spaces at the end of a line.
    html = html.replace(/ {2,}\n/g, "<br>").replace(/\n/g, " ");
    html = html.replace(/\*\*(?=\S)([\s\S]*?\S)\*\*/g, "<strong>$1</strong>")
      .replace(/(^|[^\w])__(?=\S)([\s\S]*?\S)__(?!\w)/g, "$1<strong>$2</strong>")
      .replace(/~~(?=\S)([\s\S]*?\S)~~/g, "<del>$1</del>")
      .replace(/\*(?=[^\s*])([^*]*?[^\s*])\*/g, "<em>$1</em>")
      .replace(/\*(?=[^\s*])([^\s*])\*/g, "<em>$1</em>")
      .replace(/(^|[^\w])_(?=[^\s_])([^_]*?[^\s_]|[^\s_])_(?!\w)/g, "$1<em>$2</em>");
    // Put the held pieces back (they never contain markers of their own that aren't theirs).
    for (let k = 0; k < 4 && html.includes("\u0000"); k++) {
      html = html.replace(/\u0000(\d+)\u0001/g, (_, j) => parts[+j]);
    }
    return html;
  }

  function image(src, alt, title, ctx) {
    let data = null;
    try { data = ctx.image ? ctx.image(src) : null; } catch (e) { data = null; }
    const t = title ? ` title="${esc(title)}"` : "";
    if (typeof data === "string" && DATA_IMAGE.test(data)) {
      return `<img class="rimg" src="${esc(data)}" alt="${esc(alt)}"${t}>`;
    }
    return `<span class="rimg none"${t}>${esc(alt || "Image")}</span>`;
  }

  // ---- blocks ----------------------------------------------------------------------------------

  const FENCE = /^ {0,3}(`{3,}|~{3,})\s*([^`\s]*)[^`]*$/;
  const HEADING = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/;
  const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
  const QUOTE = /^ {0,3}> ?/;
  const ITEM = /^( {0,3})([-*+]|\d{1,9}[.)])([ \t]+|$)/;
  const SETEXT = /^ {0,3}(=+|-+)[ \t]*$/;
  const REFDEF = /^ {0,3}\[([^\]]+)\]:[ \t]*<?([^\s>]+)>?(?:[ \t]+(?:"([^"]*)"|'([^']*)'|\(([^)]*)\)))?[ \t]*$/;
  const blank = l => !l.trim();
  const indentOf = l => /^ */.exec(l)[0].length;

  const isRow = l => l.includes("|");
  function cells(line) {
    let t = line.trim();
    if (t.startsWith("|")) t = t.slice(1);
    if (t.endsWith("|") && !t.endsWith("\\|")) t = t.slice(0, -1);
    const out = [];
    let cur = "", code = false;
    for (let i = 0; i < t.length; i++) {
      const ch = t[i];
      if (ch === "\\" && t[i + 1] === "|") { cur += "|"; i++; continue; }
      if (ch === "`") code = !code;
      if (ch === "|" && !code) { out.push(cur.trim()); cur = ""; continue; }
      cur += ch;
    }
    out.push(cur.trim());
    return out;
  }
  const DELIM = /^ *\|? *:?-+:? *(?:\| *:?-+:? *)*\|? *$/;

  // Does `line` start a block other than a paragraph (so it ends one)?
  function starts(line, next) {
    return FENCE.test(line) || HEADING.test(line) || RULE.test(line) || QUOTE.test(line) || ITEM.test(line)
      || (isRow(line) && next !== undefined && DELIM.test(next) && cells(next).length === cells(line).length);
  }

  function blocks(lines, ctx, depth, tight) {
    const out = [];
    const P = text => tight ? inline(text, ctx) : `<p>${inline(text, ctx)}</p>`;
    let i = 0;
    while (i < lines.length) {
      const line = lines[i];
      if (blank(line)) { i++; continue; }
      let m;
      if ((m = FENCE.exec(line))) {
        const fence = m[1], lang = m[2], ind = indentOf(line), body = [];
        i++;
        while (i < lines.length && !new RegExp(`^ {0,3}${fence[0] === "`" ? "`" : "~"}{${fence.length},}\\s*$`).test(lines[i])) {
          body.push(lines[i].replace(new RegExp(`^ {0,${ind}}`), ""));
          i++;
        }
        i++;
        out.push(`<pre${lang ? ` data-lang="${esc(lang.slice(0, 40))}"` : ""}><code>${esc(body.join("\n"))}</code></pre>`);
        continue;
      }
      if (indentOf(line) >= 4) {
        const body = [];
        while (i < lines.length && (indentOf(lines[i]) >= 4 || blank(lines[i]))) { body.push(lines[i].slice(4)); i++; }
        while (body.length && blank(body[body.length - 1])) body.pop();
        out.push(`<pre><code>${esc(body.join("\n"))}</code></pre>`);
        continue;
      }
      if ((m = HEADING.exec(line))) {
        const h = m[1].length;
        out.push(`<h${h}>${inline(m[2] || "", ctx)}</h${h}>`);
        i++;
        continue;
      }
      if (RULE.test(line)) { out.push("<hr>"); i++; continue; }
      if (QUOTE.test(line)) {
        const body = [];
        while (i < lines.length && !blank(lines[i]) && (QUOTE.test(lines[i]) || !starts(lines[i], lines[i + 1]))) {
          body.push(lines[i].replace(QUOTE, ""));
          i++;
        }
        out.push(`<blockquote>${depth < MAX_DEPTH ? blocks(body, ctx, depth + 1, false) : esc(body.join(" "))}</blockquote>`);
        continue;
      }
      if ((m = ITEM.exec(line))) {
        const ordered = /\d/.test(m[2]);
        const kind = ordered ? m[2].slice(-1) : m[2];
        const start = ordered ? parseInt(m[2], 10) : 1;
        const items = [];
        let loose = false;
        while (i < lines.length) {
          const im = ITEM.exec(lines[i]);
          if (!im || (/\d/.test(im[2]) ? im[2].slice(-1) : im[2]) !== kind || indentOf(lines[i]) > m[1].length + 3) break;
          // Content starts after the marker and its spaces (a blank first line: two past the marker).
          const pad = im[3].length > 4 || !im[3].length ? 1 : im[3].length;
          const content = im[1].length + im[2].length + pad;
          const body = [lines[i].slice(Math.min(lines[i].length, content))];
          i++;
          while (i < lines.length) {
            const l = lines[i];
            if (blank(l)) {
              // A blank line belongs to the item when what follows is indented under it.
              let k = i;
              while (k < lines.length && blank(lines[k])) k++;
              if (k < lines.length && indentOf(lines[k]) >= content) {
                body.push(...lines.slice(i, k).map(() => ""));
                i = k;
                loose = true;
                continue;
              }
              break;
            }
            if (indentOf(l) >= content) { body.push(l.slice(content)); i++; continue; }
            // A lazy continuation of the item's paragraph.
            if (!starts(l, lines[i + 1]) && !blank(body[body.length - 1])) { body.push(l.trim()); i++; continue; }
            break;
          }
          items.push(body);
          // A blank line between items makes the list loose.
          if (i < lines.length && blank(lines[i])) {
            let k = i;
            while (k < lines.length && blank(lines[k])) k++;
            const nm = k < lines.length && ITEM.exec(lines[k]);
            if (nm && (/\d/.test(nm[2]) ? nm[2].slice(-1) : nm[2]) === kind && indentOf(lines[k]) <= m[1].length + 3) {
              loose = true;
              i = k;
            }
          }
        }
        const lis = items.map(body => {
          let box = "";
          const tm = /^\[([ xX])\][ \t]+/.exec(body[0]);
          if (tm) {
            box = `<span class="rbox${tm[1] === " " ? "" : " on"}">${tm[1] === " " ? "☐" : "☑"}</span> `;
            body = [body[0].slice(tm[0].length)].concat(body.slice(1));
          }
          const inner = depth < MAX_DEPTH ? blocks(body, ctx, depth + 1, !loose) : esc(body.join(" "));
          return `<li${box ? ' class="task"' : ""}>${box}${inner}</li>`;
        }).join("");
        out.push(ordered ? `<ol${start !== 1 ? ` start="${start}"` : ""}>${lis}</ol>` : `<ul>${lis}</ul>`);
        continue;
      }
      if (isRow(line) && i + 1 < lines.length && DELIM.test(lines[i + 1]) && cells(lines[i + 1]).length === cells(line).length) {
        const head = cells(line);
        const align = cells(lines[i + 1]).map(d => d.startsWith(":") && d.endsWith(":") ? "c" : d.endsWith(":") ? "r" : d.startsWith(":") ? "l" : "");
        const cl = k => align[k] ? ` class="al-${align[k]}"` : "";
        i += 2;
        const rows = [];
        while (i < lines.length && !blank(lines[i]) && isRow(lines[i])) {
          rows.push(cells(lines[i]));
          i++;
        }
        out.push(`<div class="rtable"><table><thead><tr>${head.map((c, k) => `<th${cl(k)}>${inline(c, ctx)}</th>`).join("")}</tr></thead>` +
          `<tbody>${rows.map(r => `<tr>${head.map((_, k) => `<td${cl(k)}>${inline(r[k] || "", ctx)}</td>`).join("")}</tr>`).join("")}` +
          `</tbody></table></div>`);
        continue;
      }
      // A paragraph, up to a blank line or another block; a === or --- line under it makes it a heading.
      const para = [line.replace(/^ +/, "")];
      i++;
      let setext = 0;
      while (i < lines.length && !blank(lines[i])) {
        const sm = SETEXT.exec(lines[i]);
        if (sm) { setext = sm[1][0] === "=" ? 1 : 2; i++; break; }
        if (starts(lines[i], lines[i + 1])) break;
        para.push(lines[i].replace(/^ +/, ""));
        i++;
      }
      const text = para.join("\n");
      out.push(setext ? `<h${setext}>${inline(text, ctx)}</h${setext}>` : P(text));
    }
    return out.join("");
  }

  // Raw HTML that would span lines (comments, script and the like with their content) goes before
  // the line-by-line pass, outside fenced code; reference definitions are collected and dropped.
  function prepare(md, refs) {
    const lines = String(md ?? "").replace(/[\u0000\u0001]/g, "").replace(/\r\n?/g, "\n").replace(/\t/g, "    ").split("\n");
    const out = [];
    let chunk = [], fence = null;
    const flush = () => {
      if (!chunk.length) return;
      const text = chunk.join("\n").replace(COMMENT, "").replace(DROP_WITH_BODY, "")
        // An opening script/style tag with no close: everything after it goes.
        .replace(/<(script|style|iframe|textarea|noscript|template)\b[\s\S]*$/i, "");
      out.push(...text.split("\n"));
      chunk = [];
    };
    for (const l of lines) {
      const fm = FENCE.exec(l);
      if (fence) {
        out.push(l);
        if (new RegExp(`^ {0,3}${fence[0] === "`" ? "`" : "~"}{${fence.length},}\\s*$`).test(l)) fence = null;
        continue;
      }
      if (fm) { flush(); fence = fm[1]; out.push(l); continue; }
      const rd = REFDEF.exec(l);
      if (rd) {
        const label = rd[1].trim().toLowerCase().replace(/\s+/g, " ");
        if (!refs.has(label)) refs.set(label, {dest: rd[2], title: rd[3] ?? rd[4] ?? rd[5] ?? ""});
        continue;
      }
      chunk.push(l);
    }
    flush();
    // A line that was only an HTML tag (or several) is dropped, so it doesn't leave a blank paragraph.
    return out.map(l => /^\s*(?:<\/?[A-Za-z][A-Za-z0-9-]*(?:\s+[^<>]*)?\/?>\s*)+$/.test(l) ? "" : l);
  }

  // README Markdown -> HTML. opts.image(src): the src as written in the README -> a data:image URL,
  // or null while it isn't there (or never will be).
  function render(md, opts) {
    const refs = new Map();
    const lines = prepare(md, refs);
    const ctx = {refs, image: opts && typeof opts.image === "function" ? opts.image : null};
    return blocks(lines, ctx, 0, false);
  }

  // Every image src the README asks for, as written (trimmed, angle brackets removed): what the page
  // can ask the host for ahead of rendering.
  function imageSources(md) {
    const refs = new Map(), seen = [];
    const ctx = {refs, image: src => { if (!seen.includes(src)) seen.push(src); return null; }};
    blocks(prepare(md, refs), ctx, 0, false);
    return seen;
  }

  return {render, imageSources, DATA_IMAGE};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsReadme;
