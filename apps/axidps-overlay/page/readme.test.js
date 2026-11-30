const test = require("node:test");
const assert = require("node:assert");
const R = require("./readme.js");

const PNG = "data:image/png;base64,iVBORw0KGgo=";
const r = (md, image) => R.render(md, {image: image || (() => null)});

// Every tag in the output is one the renderer makes, with only its own attributes; an img's src
// is a data:image URL; nothing has an href or an on* handler.
const TAGS = new Set(["h1", "h2", "h3", "h4", "h5", "h6", "p", "strong", "em", "del", "code", "pre", "ul", "ol", "li",
  "blockquote", "hr", "br", "table", "thead", "tbody", "tr", "th", "td", "div", "span", "img"]);
const ATTRS = new Set(["class", "src", "alt", "title", "data-tip", "data-lang", "start"]);
function assertSafe(html) {
  for (const m of html.matchAll(/<\/?([a-zA-Z0-9-]+)((?:\s+[a-z-]+="[^"]*")*)\s*\/?>/g)) {
    assert.ok(TAGS.has(m[1].toLowerCase()), `tag <${m[1]}> in ${html}`);
    for (const a of m[2].matchAll(/([a-z-]+)="([^"]*)"/g)) {
      assert.ok(ATTRS.has(a[1]), `attribute ${a[1]} in ${html}`);
      if (a[1] === "src") assert.match(a[2], R.DATA_IMAGE);
    }
  }
  // Every "<" starts one of those tags: no stray markup the regex above didn't see.
  const tags = [...html.matchAll(/<\/?([a-zA-Z0-9-]+)((?:\s+[a-z-]+="[^"]*")*)\s*\/?>/g)].length;
  assert.strictEqual((html.match(/</g) || []).length, tags, html);
}

test("headings, paragraphs and emphasis", () => {
  const html = r("# Title\n\nSome **bold**, *it*, _also_, ~~gone~~ and `co*de*`.\n\nSecond\nline\n\nSub\n---");
  assert.strictEqual(html, "<h1>Title</h1><p>Some <strong>bold</strong>, <em>it</em>, <em>also</em>, " +
    "<del>gone</del> and <code>co*de*</code>.</p><p>Second line</p><h2>Sub</h2>");
  assert.strictEqual(r("### Three ###"), "<h3>Three</h3>");
  assert.strictEqual(r("snake_case_name"), "<p>snake_case_name</p>");
  assert.strictEqual(r("\\*not\\*"), "<p>*not*</p>");
  assert.strictEqual(r("a  \nb"), "<p>a<br>b</p>");
});

test("fenced and indented code keep their text, escaped", () => {
  assert.strictEqual(r("```js\nconst a = '<b>';\n  x **y**\n```"),
    '<pre data-lang="js"><code>const a = &#39;&lt;b&gt;&#39;;\n  x **y**</code></pre>');
  assert.strictEqual(r("~~~\n<script>alert(1)</script>\n~~~"), "<pre><code>&lt;script&gt;alert(1)&lt;/script&gt;</code></pre>");
  assert.strictEqual(r("    indented <i>\n    more"), "<pre><code>indented &lt;i&gt;\nmore</code></pre>");
  // An unclosed fence runs to the end.
  assert.strictEqual(r("```\nopen"), "<pre><code>open</code></pre>");
});

test("lists: tight, loose, ordered, nested and task boxes", () => {
  assert.strictEqual(r("- a\n- b\n  - c\n  - d\n- e"), "<ul><li>a</li><li>b<ul><li>c</li><li>d</li></ul></li><li>e</li></ul>");
  assert.strictEqual(r("1. one\n2. two"), "<ol><li>one</li><li>two</li></ol>");
  assert.strictEqual(r("3) three\n4) four"), '<ol start="3"><li>three</li><li>four</li></ol>');
  assert.strictEqual(r("- a\n\n- b"), "<ul><li><p>a</p></li><li><p>b</p></li></ul>");
  assert.strictEqual(r("* a\nlazy"), "<ul><li>a lazy</li></ul>");
  assert.match(r("- [x] done\n- [ ] todo"), /<li class="task"><span class="rbox on">.<\/span> done<\/li><li class="task"><span class="rbox">.<\/span> todo<\/li>/);
  assert.strictEqual(r("- a\n\npara"), "<ul><li>a</li></ul><p>para</p>");
  assert.strictEqual(r("1. a\n   - b"), "<ol><li>a<ul><li>b</li></ul></li></ol>");
});

test("tables with alignment", () => {
  const html = r("| Name | Size |\n|:-----|-----:|\n| a `|` b | **2** |\n| c |");
  assert.strictEqual(html, '<div class="rtable"><table><thead><tr><th class="al-l">Name</th><th class="al-r">Size</th></tr></thead>' +
    '<tbody><tr><td class="al-l">a <code>|</code> b</td><td class="al-r"><strong>2</strong></td></tr>' +
    '<tr><td class="al-l">c</td><td class="al-r"></td></tr></tbody></table></div>');
});

test("blockquotes and rules", () => {
  assert.strictEqual(r("> quoted\n> **more**\n\n---"), "<blockquote><p>quoted <strong>more</strong></p></blockquote><hr>");
  assert.strictEqual(r("> > deep"), "<blockquote><blockquote><p>deep</p></blockquote></blockquote>");
});

test("links show where they go and never navigate", () => {
  assert.strictEqual(r("[site](https://dps.report \"Logs\")"),
    '<p><span class="rlink" data-tip="Logs · https://dps.report">site</span></p>');
  assert.strictEqual(r("<https://a.example/x>"), '<p><span class="rlink" data-tip="https://a.example/x">https://a.example/x</span></p>');
  assert.strictEqual(r("see https://a.example/x."), '<p>see <span class="rlink" data-tip="https://a.example/x">https://a.example/x</span>.</p>');
  assert.strictEqual(r("[ref][r]\n\n[r]: https://r.example 'T'"), '<p><span class="rlink" data-tip="T · https://r.example">ref</span></p>');
  assert.strictEqual(r("[x](<a b>)"), '<p><span class="rlink" data-tip="a b">x</span></p>');
  assert.strictEqual(r("[not a link]"), "<p>[not a link]</p>");
});

test("images come from the resolver, by src as written; unresolved ones show their alt text", () => {
  const asked = [];
  const img = src => { asked.push(src); return src === "shot.png" ? PNG : null; };
  assert.strictEqual(r("![A shot](shot.png \"Title\")", img), `<p><img class="rimg" src="${PNG}" alt="A shot" title="Title"></p>`);
  assert.strictEqual(r("![Missing](<docs/x y.png>)", img), '<p><span class="rimg none">Missing</span></p>');
  assert.deepStrictEqual(asked, ["shot.png", "docs/x y.png"]);
  assert.strictEqual(r("![](none.png)"), '<p><span class="rimg none">Image</span></p>');
  // A badge: an image inside a link.
  assert.strictEqual(r("[![ci](ci.png)](https://ci.example)", img),
    '<p><span class="rlink" data-tip="https://ci.example"><span class="rimg none">ci</span></span></p>');
  assert.deepStrictEqual(R.imageSources("![a](one.png)\n\n- ![b](<two.png>)\n\n```\n![c](code.png)\n```"), ["one.png", "two.png"]);
});

test("a resolver's answer that isn't a data:image URL is not used", () => {
  for (const bad of ["https://evil.example/x.png", "javascript:alert(1)", "data:text/html;base64,PHNjcmlwdD4=",
    'data:image/png;base64,AAA" onerror="alert(1)', "data:image/svg+xml;base64,PHN2Zz4=", 42, {}]) {
    const html = r("![alt](x.png)", () => bad);
    assert.strictEqual(html, '<p><span class="rimg none">alt</span></p>', String(bad));
  }
  assert.strictEqual(r("![alt](x.png)", () => { throw new Error("no"); }), '<p><span class="rimg none">alt</span></p>');
});

test("XSS: raw HTML is dropped, script and style with their content", () => {
  const cases = [
    "<script>alert(1)</script>",
    "Hi <script>alert(1)</script> there",
    "<SCRIPT src=//evil.example/x.js></SCRIPT>",
    "<script>\nalert(1)\n</script>\n\nafter",
    "<img src=x onerror=alert(1)>",
    "text <img src=x onerror=\"alert(1)\"> more",
    "<a href=\"javascript:alert(1)\">click</a>",
    "<iframe src=\"https://evil.example\"></iframe>",
    "<style>body{display:none}</style>",
    "<!-- <script>alert(1)</script> -->",
    "<svg onload=alert(1)><circle/></svg>",
    "<div onclick=\"alert(1)\">\n\n**md** inside\n\n</div>",
    "<scr<script>ipt>alert(1)</script>",
    "<script>never closed",
  ];
  for (const md of cases) {
    const html = r(md);
    assertSafe(html);
    assert.doesNotMatch(html, /<script|<img|<iframe|<svg|<a\b|<style/i, md);
    assert.doesNotMatch(html, /alert\(1\)<\/|display:none/, md);
  }
  assert.strictEqual(r("Hi <script>alert(1)</script> there"), "<p>Hi  there</p>");
  assert.strictEqual(r("<div onclick=\"alert(1)\">\n\n**md** inside\n\n</div>"), "<p><strong>md</strong> inside</p>");
  assert.strictEqual(r("a < b > c & d"), "<p>a &lt; b &gt; c &amp; d</p>");
});

test("XSS: javascript: and other links never become live", () => {
  for (const md of ["[click](javascript:alert(1))", "[click](JaVaScRiPt:alert(1))", "<javascript:alert(1)>",
    "[x](data:text/html;base64,PHNjcmlwdD4=)", "[x](vbscript:msgbox)", "[ref]\n\n[ref]: javascript:alert(1)"]) {
    const html = r(md);
    assertSafe(html);
    assert.doesNotMatch(html, /href/i, md);
  }
  // The target is only text in the tooltip.
  assert.strictEqual(r("[click](javascript:alert(1))"), '<p><span class="rlink" data-tip="javascript:alert(1)">click</span></p>');
});

test("XSS: quotes in alt, src and title can't break out of an attribute", () => {
  const evil = [
    '![a" onerror="alert(1)](x.png)',
    "![a' onerror='alert(1)](x.png)",
    '![alt](x.png "t\\" onerror=\\"alert(1)")',
    "![alt](x.png 't\" onmouseover=\"alert(1)')",
    '![alt](<x" onerror="alert(1).png>)',
    '[link](https://a.example "t\\" onclick=\\"alert(1)")',
    '[link](https://a.example/"onmouseover="alert(1))',
    '<https://a.example/"onmouseover="alert(1)>',
    'https://a.example/"onmouseover="alert(1)',
    "```\" onerror=\"alert(1)\n```",
  ];
  for (const md of evil) {
    for (const res of [() => PNG, () => null]) {
      const html = r(md, res);
      assertSafe(html);
      assert.doesNotMatch(html, /"\s*on[a-z]+=/i, md);
    }
  }
  assert.strictEqual(r('![a" onerror="alert(1)](x.png)', () => PNG),
    `<p><img class="rimg" src="${PNG}" alt="a&quot; onerror=&quot;alert(1)"></p>`);
});

test("odd input doesn't throw", () => {
  for (const md of [null, undefined, "", "\u0000\u0001", "[", "![", "`", "| a |\n|---|", "- ", ">", "#", "***", "[a](", "[a](b",
    "<", "a\r\nb\rc", "\t- tab", "[".repeat(200) + "x" + "]".repeat(200), "> ".repeat(50) + "x", "- ".repeat(50) + "x"]) {
    assert.strictEqual(typeof R.render(md), "string");
    assertSafe(R.render(md));
  }
  assert.strictEqual(r("a\r\nb"), "<p>a b</p>");
});
