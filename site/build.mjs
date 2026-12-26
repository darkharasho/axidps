// Builds dps.axi.link into ./dist: the landing page from ./src, and the docs rendered from ../docs.
//   node build.mjs
import {cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync} from "node:fs";
import {dirname, join, posix, relative, resolve} from "node:path";
import {fileURLToPath} from "node:url";
import MarkdownIt from "markdown-it";
import hljs from "highlight.js";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..");
const DOCS = join(ROOT, "docs");
const OUT = join(HERE, "dist");
const SRC = join(HERE, "src");
const REPO = "https://github.com/darkharasho/axidps";
const DISCORD = "https://discord.gg/UjzMXMGXEg";

// The overlay's Lucide icons (apps/axidps-overlay/page/icons-lucide.js), name → SVG element list.
const LUCIDE_SRC = readFileSync(join(ROOT, "apps/axidps-overlay/page/icons-lucide.js"), "utf8");
const LUCIDE = new Map([...LUCIDE_SRC.matchAll(/^\s*"([a-z0-9-]+)": (\[.*\]),/gm)].map(m => [m[1], JSON.parse(m[2])]));
const lucideSvg = els => `<svg class="picon" viewBox="0 0 24 24" aria-hidden="true">${els.map(([tag, at]) =>
  `<${tag}${Object.entries(at).map(([k, v]) => ` ${k}="${esc(String(v))}"`).join("")}/>`).join("")}</svg>`;
// The plugin icons page: its table of names becomes a grid, each name with its icon in front.
const withIcons = html => html.replace(/<div class="table"><table>[\s\S]*?<\/table><\/div>/, table => {
  const names = [...table.matchAll(/<td><code>([a-z0-9-]+)<\/code><\/td>/g)].map(m => m[1]);
  return `<ul class="picons">${names.map(n => `<li>${LUCIDE.has(n) ? lucideSvg(LUCIDE.get(n)) : ""}<code>${n}</code></li>`).join("")}</ul>`;
});

// The docs, in nav order. `file` is relative to docs/; `url` is where it lives on the site.
const SECTIONS = [
  {title: "AxiDPS", pages: [
    {file: "tenets.md", url: "/docs/tenets/", nav: "Tenets"},
  ]},
  {title: "User guide", pages: [
    {file: "guide/README.md", url: "/docs/guide/", nav: "Overview"},
    {file: "guide/install.md", url: "/docs/guide/install/", nav: "Installing and updating"},
    {file: "guide/overlay.md", url: "/docs/guide/overlay/", nav: "The overlay"},
    {file: "custom-windows-stats.md", url: "/docs/guide/custom-windows/", nav: "Custom window stats"},
    {file: "guide/themes.md", url: "/docs/guide/themes/", nav: "Make a theme"},
    {file: "guide/healing.md", url: "/docs/guide/healing/", nav: "Healing and sharing"},
    {file: "guide/cursors.md", url: "/docs/guide/cursors/", nav: "Cursors"},
    {file: "guide/logs.md", url: "/docs/guide/logs/", nav: "Logs"},
    {file: "guide/troubleshooting.md", url: "/docs/guide/troubleshooting/", nav: "Troubleshooting"},
  ]},
  {title: "Plugins", pages: [
    {file: "plugins/README.md", url: "/docs/plugins/", nav: "Writing plugins"},
    {file: "plugins/api.md", url: "/docs/plugins/api/", nav: "API reference"},
    {file: "plugins/api/sdk.md", url: "/docs/plugins/api/sdk/", nav: "The SDK", sub: true},
    {file: "plugins/api/fight-feeds.md", url: "/docs/plugins/api/fight-feeds/", nav: "Fight feeds", sub: true},
    {file: "plugins/api/game-feeds.md", url: "/docs/plugins/api/game-feeds/", nav: "Game feeds", sub: true},
    {file: "plugins/api/hotkeys-channels-gw2api.md", url: "/docs/plugins/api/hotkeys-channels-gw2api/", nav: "Hotkeys, channels, GW2 API", sub: true},
    {file: "plugins/api/world-and-files.md", url: "/docs/plugins/api/world-and-files/", nav: "Icons, world and files", sub: true},
    {file: "plugins/icons.md", url: "/docs/plugins/icons/", nav: "Plugin icons", sub: true},
    {file: "plugins/api/theming.md", url: "/docs/plugins/api/theming/", nav: "Theming", sub: true},
    {file: "plugins/api/protocol.md", url: "/docs/plugins/api/protocol/", nav: "Wire protocol", sub: true},
    {file: "plugins/permissions.md", url: "/docs/plugins/permissions/", nav: "Permissions and trust"},
  ]},
];
const PAGES = SECTIONS.flatMap(s => s.pages.map(p => ({...p, section: s.title})));
const BY_FILE = new Map(PAGES.map(p => [p.file, p]));

const esc = s => s.replace(/[&<>"]/g, c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;"})[c]);
// GitHub's heading ids, so the docs' existing #anchors keep working.
const slug = (text, seen) => {
  let s = text.toLowerCase().trim().replace(/<[^>]+>/g, "").replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s/g, "-");
  const n = seen.get(s) || 0; seen.set(s, n + 1);
  return n ? `${s}-${n}` : s;
};

function renderer(page) {
  const md = new MarkdownIt({html: true, linkify: true, typographer: false,
    highlight(code, lang) {
      if (lang === "mermaid") return `<pre class="mermaid">${esc(code)}</pre>`;
      if (lang && hljs.getLanguage(lang)) return `<pre class="hl"><code>${hljs.highlight(code, {language: lang}).value}</code></pre>`;
      return `<pre class="hl"><code>${esc(code)}</code></pre>`;
    }});
  const seen = new Map(), toc = [], ids = [];
  md.core.ruler.push("anchors", state => {
    const t = state.tokens;
    for (let i = 0; i < t.length; i++) {
      if (t[i].type !== "heading_open") continue;
      const text = t[i + 1].children.filter(c => c.type === "text" || c.type === "code_inline").map(c => c.content).join("");
      const id = slug(text, seen);
      t[i].attrSet("id", id); ids.push(id);
      const level = Number(t[i].tag.slice(1));
      if (level === 2 || level === 3) toc.push({level, id, text});
    }
  });
  // Relative links: other docs become site URLs, anything else in the repo goes to GitHub.
  const fromDir = posix.dirname(page.file);
  const link = href => {
    if (/^([a-z]+:|#|\/\/)/i.test(href)) return href;
    const [path, hash] = href.split("#");
    if (!path) return href;
    const target = posix.normalize(posix.join(fromDir, path));
    const doc = BY_FILE.get(target) || BY_FILE.get(posix.join(target, "README.md"));
    if (doc) return doc.url + (hash ? "#" + hash : "");
    if (target.startsWith("assets/")) return "/docs/" + target;
    const repoPath = posix.join("docs", target);
    const kind = path.endsWith("/") || !/\.[a-z0-9]+$/i.test(path) ? "tree" : "blob";
    return `${REPO}/${kind}/main/${repoPath.replace(/\/$/, "")}${hash ? "#" + hash : ""}`;
  };
  const rule = (name, attr) => {
    const orig = md.renderer.rules[name] || ((tk, i, o, e, self) => self.renderToken(tk, i, o));
    md.renderer.rules[name] = (tokens, i, opts, env, self) => {
      const tk = tokens[i], v = tk.attrGet(attr);
      if (v) tk.attrSet(attr, link(v));
      if (name === "link_open" && /^https?:/.test(tk.attrGet("href"))) tk.attrSet("rel", "noopener");
      return orig(tokens, i, opts, env, self);
    };
  };
  rule("link_open", "href"); rule("image", "src");
  // Tables scroll on their own on narrow screens instead of widening the page.
  md.renderer.rules.table_open = () => '<div class="table"><table>';
  md.renderer.rules.table_close = () => "</table></div>";
  return {md, toc, ids};
}

// The API reference was one page; its sub pages took its sections. Old links like
// /docs/plugins/api/#the-wvw-feed go to the sub page that now has that heading.
function movedAnchors(page) {
  const map = {};
  for (const p of PAGES) {
    if (!p.file.startsWith(page.file.replace(/\.md$/, "/"))) continue;
    const r = renderer(p);
    r.md.render(readFileSync(join(DOCS, p.file), "utf8"));
    for (const id of r.ids) map[id] ??= p.url + "#" + id;
  }
  return map;
}

const head = (title, desc) => `<!doctype html>
<html lang="en" data-theme="midnight">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title>
<meta name="description" content="${esc(desc)}">
<link rel="icon" href="/favicon.ico" sizes="any">
<link rel="icon" href="/assets/mark.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/assets/apple-touch-icon.png">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Archivo:wdth,wght@62..125,400..900&family=IBM+Plex+Mono:wght@400;500&family=IBM+Plex+Sans:wght@400;500;600&display=swap">
<link rel="stylesheet" href="/site.css">
<link rel="stylesheet" href="/docs.css">
<script src="/theme.js"></script>
</head>`;

const header = active => `<a class="skip" href="#main">Skip to content</a>
<header class="top">
  <a class="brand" href="/" aria-label="axidps home"><svg class="mark" viewBox="30 34 216 216" width="28" height="28" aria-hidden="true"><mask id="axidps-cut-head" maskUnits="userSpaceOnUse" x="-50" y="-50" width="356" height="356"><rect x="-50" y="-50" width="356" height="356" fill="white"/><g transform="translate(256 104) scale(-0.62,0.62)"><path d="M216,32H152a8,8,0,0,0-6.34,3.12l-64,83.21L72,108.69a16,16,0,0,0-22.64,0l-12.69,12.7a16,16,0,0,0,0,22.63l20,20-28,28a16,16,0,0,0,0,22.63l12.69,12.68a16,16,0,0,0,22.62,0l28-28,20,20a16,16,0,0,0,22.64,0l12.69-12.7a16,16,0,0,0,0-22.63l-9.64-9.64,83.21-64A8,8,0,0,0,224,104V40A8,8,0,0,0,216,32ZM52.69,216,40,203.32l28-28L80.68,188Zm70.61-8L48,132.71,60.7,120,136,195.31ZM208,100.06l-81.74,62.88L115.32,152l50.34-50.34a8,8,0,0,0-11.32-11.31L104,140.68,93.07,129.74,155.94,48H208Z" fill="black" stroke="black" stroke-width="36" stroke-linejoin="round"/><path d="M141.66,201,129,213.66a8,8,0,0,1-11.32,0L92,188,58.35,221.66a8,8,0,0,1-11.32,0L34.34,209a8,8,0,0,1,0-11.31L68,164,42.34,138.36a8,8,0,0,1,0-11.32L55,114.34a8,8,0,0,1,11.32,0l75.3,75.3A8,8,0,0,1,141.66,201Z" fill="black" stroke="black" stroke-width="36"/></g></mask><g mask="url(#axidps-cut-head)"><path d="M224,104v48H48V104Z" class="mark-accent" opacity="0.45"/><path fill="currentColor" d="M224,96H184V56a8,8,0,0,0-8-8H56V40a8,8,0,0,0-16,0V216a8,8,0,0,0,16,0v-8h88a8,8,0,0,0,8-8V160h72a8,8,0,0,0,8-8V104A8,8,0,0,0,224,96ZM168,64V96H56V64ZM136,192H56V160h80Zm80-48H56V112H216Z"/></g><g transform="translate(256 104) scale(-0.62,0.62)"><path d="M141.66,201,129,213.66a8,8,0,0,1-11.32,0L92,188,58.35,221.66a8,8,0,0,1-11.32,0L34.34,209a8,8,0,0,1,0-11.31L68,164,42.34,138.36a8,8,0,0,1,0-11.32L55,114.34a8,8,0,0,1,11.32,0l75.3,75.3A8,8,0,0,1,141.66,201Z" class="mark-accent" opacity="0.45"/><path fill="currentColor" d="M216,32H152a8,8,0,0,0-6.34,3.12l-64,83.21L72,108.69a16,16,0,0,0-22.64,0l-12.69,12.7a16,16,0,0,0,0,22.63l20,20-28,28a16,16,0,0,0,0,22.63l12.69,12.68a16,16,0,0,0,22.62,0l28-28,20,20a16,16,0,0,0,22.64,0l12.69-12.7a16,16,0,0,0,0-22.63l-9.64-9.64,83.21-64A8,8,0,0,0,224,104V40A8,8,0,0,0,216,32ZM52.69,216,40,203.32l28-28L80.68,188Zm70.61-8L48,132.71,60.7,120,136,195.31ZM208,100.06l-81.74,62.88L115.32,152l50.34-50.34a8,8,0,0,0-11.32-11.31L104,140.68,93.07,129.74,155.94,48H208Z"/></g></svg><span>axidps</span></a>
  <button class="nav-toggle" type="button" aria-expanded="false" aria-controls="docnav">Contents</button>
  <nav aria-label="Main">
    <a href="/docs/guide/"${active === "User guide" ? ' aria-current="true"' : ""}>Guide</a>
    <a href="/docs/plugins/"${active === "Plugins" ? ' aria-current="true"' : ""}>Plugins</a>
    <a href="/docs/plugins/api/">API</a>
    <a href="/theme-editor/"${active === "Theme editor" ? ' aria-current="true"' : ""}>Theme editor</a>
    <a href="${REPO}">GitHub</a>
    <a href="${DISCORD}">Discord</a>
  </nav>
  <a class="btn btn-small" href="${REPO}/releases">Download</a>
</header>`;

const footer = `<footer class="foot">
  <p><svg class="mark" viewBox="30 34 216 216" width="20" height="20" aria-hidden="true"><mask id="axidps-cut-foot" maskUnits="userSpaceOnUse" x="-50" y="-50" width="356" height="356"><rect x="-50" y="-50" width="356" height="356" fill="white"/><g transform="translate(256 104) scale(-0.62,0.62)"><path d="M216,32H152a8,8,0,0,0-6.34,3.12l-64,83.21L72,108.69a16,16,0,0,0-22.64,0l-12.69,12.7a16,16,0,0,0,0,22.63l20,20-28,28a16,16,0,0,0,0,22.63l12.69,12.68a16,16,0,0,0,22.62,0l28-28,20,20a16,16,0,0,0,22.64,0l12.69-12.7a16,16,0,0,0,0-22.63l-9.64-9.64,83.21-64A8,8,0,0,0,224,104V40A8,8,0,0,0,216,32ZM52.69,216,40,203.32l28-28L80.68,188Zm70.61-8L48,132.71,60.7,120,136,195.31ZM208,100.06l-81.74,62.88L115.32,152l50.34-50.34a8,8,0,0,0-11.32-11.31L104,140.68,93.07,129.74,155.94,48H208Z" fill="black" stroke="black" stroke-width="36" stroke-linejoin="round"/><path d="M141.66,201,129,213.66a8,8,0,0,1-11.32,0L92,188,58.35,221.66a8,8,0,0,1-11.32,0L34.34,209a8,8,0,0,1,0-11.31L68,164,42.34,138.36a8,8,0,0,1,0-11.32L55,114.34a8,8,0,0,1,11.32,0l75.3,75.3A8,8,0,0,1,141.66,201Z" fill="black" stroke="black" stroke-width="36"/></g></mask><g mask="url(#axidps-cut-foot)"><path d="M224,104v48H48V104Z" class="mark-accent" opacity="0.45"/><path fill="currentColor" d="M224,96H184V56a8,8,0,0,0-8-8H56V40a8,8,0,0,0-16,0V216a8,8,0,0,0,16,0v-8h88a8,8,0,0,0,8-8V160h72a8,8,0,0,0,8-8V104A8,8,0,0,0,224,96ZM168,64V96H56V64ZM136,192H56V160h80Zm80-48H56V112H216Z"/></g><g transform="translate(256 104) scale(-0.62,0.62)"><path d="M141.66,201,129,213.66a8,8,0,0,1-11.32,0L92,188,58.35,221.66a8,8,0,0,1-11.32,0L34.34,209a8,8,0,0,1,0-11.31L68,164,42.34,138.36a8,8,0,0,1,0-11.32L55,114.34a8,8,0,0,1,11.32,0l75.3,75.3A8,8,0,0,1,141.66,201Z" class="mark-accent" opacity="0.45"/><path fill="currentColor" d="M216,32H152a8,8,0,0,0-6.34,3.12l-64,83.21L72,108.69a16,16,0,0,0-22.64,0l-12.69,12.7a16,16,0,0,0,0,22.63l20,20-28,28a16,16,0,0,0,0,22.63l12.69,12.68a16,16,0,0,0,22.62,0l28-28,20,20a16,16,0,0,0,22.64,0l12.69-12.7a16,16,0,0,0,0-22.63l-9.64-9.64,83.21-64A8,8,0,0,0,224,104V40A8,8,0,0,0,216,32ZM52.69,216,40,203.32l28-28L80.68,188Zm70.61-8L48,132.71,60.7,120,136,195.31ZM208,100.06l-81.74,62.88L115.32,152l50.34-50.34a8,8,0,0,0-11.32-11.31L104,140.68,93.07,129.74,155.94,48H208Z"/></g></svg> axidps is free software under the MIT license.</p>
  <nav aria-label="Footer"><a href="/">Home</a><a href="/docs/guide/">User guide</a><a href="/docs/plugins/">Plugins</a><a href="/theme-editor/">Theme editor</a><a href="${REPO}/releases">Releases</a><a href="${REPO}">Source</a><a href="${DISCORD}">Discord</a></nav>
  <p class="fine">Not affiliated with ArenaNet. Guild Wars 2 is a trademark of ArenaNet, LLC.</p>
</footer>`;

const sidebar = current => `<nav class="docnav" id="docnav" aria-label="Docs">
${SECTIONS.map(s => `  <p>${s.title}</p>
  <ul>${s.pages.map(p => `<li${p.sub ? ' class="sub"' : ""}><a href="${p.url}"${p.url === current ? ' aria-current="page"' : ""}>${p.nav}</a></li>`).join("")}</ul>`).join("\n")}
  <p>Theme</p>
  <div class="theme-mini" role="radiogroup" aria-label="Site theme"></div>
</nav>`;

function docPage(page) {
  const src = readFileSync(join(DOCS, page.file), "utf8");
  const {md, toc} = renderer(page);
  const rendered = md.render(src);
  const html = page.file === "plugins/icons.md" ? withIcons(rendered) : rendered;
  const title = (src.match(/^#\s+(.+)$/m) || [, page.nav])[1].replace(/`/g, "");
  const firstPara = (src.split(/\n\n/).find(b => b && !b.startsWith("#") && !b.startsWith("|") && !b.startsWith("```")) || "")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/[*`_]/g, "").replace(/\s+/g, " ").trim().slice(0, 160);
  const i = PAGES.indexOf(page), prev = PAGES[i - 1], next = PAGES[i + 1];
  const editUrl = `${REPO}/edit/main/docs/${page.file}`;
  const hasMermaid = html.includes('class="mermaid"');
  const moved = page.file === "plugins/api.md" ? movedAnchors(page) : null;
  return `${head(`${title}: axidps docs`, firstPara || `axidps ${page.section.toLowerCase()}: ${page.nav}`)}
<body class="docs">
${header(page.section)}
<div class="doc-shell">
${sidebar(page.url)}
<main id="main" class="doc">
  <p class="crumb"><a href="${page.section === "Plugins" ? "/docs/plugins/" : "/docs/guide/"}">${page.section}</a></p>
  <article class="prose">
${html}
  </article>
  <nav class="pager" aria-label="Pages">
    ${prev ? `<a class="prev" href="${prev.url}"><small>Previous</small>${prev.nav}</a>` : "<span></span>"}
    ${next ? `<a class="next" href="${next.url}"><small>Next</small>${next.nav}</a>` : "<span></span>"}
  </nav>
  <p class="fine edit"><a href="${editUrl}">Edit this page on GitHub</a></p>
</main>
${toc.length > 2 ? `<aside class="toc" aria-label="On this page"><p>On this page</p><ul>${toc.map(h =>
    `<li class="l${h.level}"><a href="#${h.id}">${esc(h.text)}</a></li>`).join("")}</ul></aside>` : "<aside class=\"toc\"></aside>"}
</div>
${footer}
<script src="/docs.js" type="module"></script>
${moved ? `<script>
(() => { const m = ${JSON.stringify(moved)}, h = decodeURIComponent(location.hash.slice(1));
  if (h && !document.getElementById(h) && m[h]) location.replace(m[h]); })();
</script>` : ""}
${hasMermaid ? `<script type="module">
import mermaid from "https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.esm.min.mjs";
const light = document.documentElement.hasAttribute("data-light");
mermaid.initialize({startOnLoad: false, theme: light ? "neutral" : "dark", fontFamily: "IBM Plex Sans, sans-serif"});
let n = 0;
for (const pre of document.querySelectorAll("pre.mermaid")) {
  const {svg} = await mermaid.render("mmd" + n++, pre.textContent);
  const fig = document.createElement("figure");
  fig.className = "diagram"; fig.innerHTML = svg;
  pre.replaceWith(fig);
}
</script>` : ""}
</body>
</html>
`;
}

function docsIndex() {
  return `${head("axidps docs", "The axidps user guide and plugin documentation.")}
<body class="docs">
${header("")}
<main id="main" class="docs-home">
  <h1>Documentation</h1>
  <p class="lede">Everything about using axidps, and everything about building on it.</p>
  <div class="docs-split">
${SECTIONS.map(s => `    <section>
      <h2><a href="${s.pages[0].url}">${s.title}</a></h2>
      <ul>${s.pages.map(p => `<li><a href="${p.url}">${p.nav}</a></li>`).join("")}</ul>
    </section>`).join("\n")}
  </div>
</main>
${footer}
<script src="/docs.js" type="module"></script>
</body>
</html>
`;
}

function notFound() {
  return `${head("Page not found: axidps", "This page doesn't exist.")}
<body class="docs">
${header("")}
<main id="main" class="docs-home">
  <h1>Nothing here.</h1>
  <p class="lede">This page doesn’t exist, or it moved. Try the <a href="/docs/">docs</a> or the <a href="/">home page</a>.</p>
</main>
${footer}
</body>
</html>
`;
}

// ---------- write ----------
rmSync(OUT, {recursive: true, force: true});
mkdirSync(OUT, {recursive: true});
for (const f of ["index.html", "site.css", "docs.css", "theme.js", "landing.js", "scene.js", "docs.js", "hub.js"]) cpSync(join(SRC, f), join(OUT, f));
// The hub demo's icons: the overlay's own Lucide set (apps/axidps-overlay/page/icons-lucide.js) cut to the
// names hub.js quotes, as a module of SVG element lists. A name in an i("…") call must be in the set.
{
  const licence = LUCIDE_SRC.match(/\/\/ ISC License[\s\S]*?\n(?!\/\/)/)[0];
  const set = LUCIDE;
  // The theme editor page draws the hub's controls with the same icons (its G's icon("…") calls).
  const hub = readFileSync(join(SRC, "hub.js"), "utf8") + readFileSync(join(SRC, "theme-editor-page.js"), "utf8").replace(/\bicon\("/g, 'i("');
  for (const [, name] of hub.matchAll(/\bi\("([a-z0-9-]+)"/g)) {
    if (!set.has(name)) throw new Error(`hub.js uses icon "${name}", which icons-lucide.js doesn't have (tools/lucide-icons adds one)`);
  }
  const out = {};
  for (const [, name] of hub.matchAll(/"([a-z0-9-]+)"/g)) if (set.has(name)) out[name] = set.get(name);
  writeFileSync(join(OUT, "hub-icons.js"), `// Lucide icons (https://lucide.dev), from the overlay's set. Written by build.mjs.\n${licence}` +
    `export const ICONS = ${JSON.stringify(out)};\n`);
}
mkdirSync(join(OUT, "assets/spec"), {recursive: true});
cpSync(join(ROOT, "packaging/icon.svg"), join(OUT, "assets/icon.svg"));
cpSync(join(SRC, "assets/favicon.ico"), join(OUT, "favicon.ico"));
if (existsSync(join(SRC, "assets"))) cpSync(join(SRC, "assets"), join(OUT, "assets"), {recursive: true});
cpSync(join(DOCS, "assets"), join(OUT, "docs/assets"), {recursive: true});
const icons = join(ROOT, "node_modules/gw2-class-icons/wiki/40px");
for (const spec of ["Firebrand", "Berserker", "Scourge", "Spellbreaker", "Herald", "Tempest", "Chronomancer", "Druid",
  "Deadeye", "Scrapper", "Reaper", "Virtuoso", "Untamed", "Willbender", "Vindicator"]) {
  cpSync(join(icons, `${spec}.png`), join(OUT, `assets/spec/${spec}.png`));
}
// The theme editor (/theme-editor/): the overlay's own files, copied, never forked, so the site and the
// in-game hub run the same editor. A missing file fails the build. The editor's styles are inline in the
// overlay's index.html, between theme-editor-css:start and :end comments; every block goes to editor.css.
{
  const PAGE = join(ROOT, "apps/axidps-overlay/page"), TED = join(OUT, "theme-editor");
  mkdirSync(join(TED, "icons"), {recursive: true});
  mkdirSync(join(TED, "fonts"), {recursive: true});
  for (const f of ["themes.js", "themecheck.js", "theme-edit.js", "theme-editor.js"]) {
    if (!existsSync(join(PAGE, f))) throw new Error(`theme editor: apps/axidps-overlay/page/${f} is missing`);
    cpSync(join(PAGE, f), join(TED, f));
  }
  const html = readFileSync(join(PAGE, "index.html"), "utf8");
  const blocks = [];
  for (let at = 0;;) {
    const a = html.indexOf("/* theme-editor-css:start */", at);
    if (a < 0) break;
    const b = html.indexOf("/* theme-editor-css:end */", a);
    if (b < 0) throw new Error("theme editor: a theme-editor-css:start in index.html has no :end");
    blocks.push(html.slice(a + "/* theme-editor-css:start */".length, b).replace(/^\n/, "").replace(/\s+$/, ""));
    at = b;
  }
  if (!blocks.length) throw new Error("theme editor: no theme-editor-css blocks in apps/axidps-overlay/page/index.html");
  // The theme tokens the hub's rules read, as the hub window sets them (.win[data-id="hub"]), for the page's .tedpage.
  const hubWin = /\.win\[data-id="hub"\]\s*\{([^}]*)\}/.exec(html);
  const tokens = hubWin && hubWin[1].match(/--[\w-]+:[^;]+;/g);
  if (!tokens) throw new Error("theme editor: no .win[data-id=\"hub\"] token rule in apps/axidps-overlay/page/index.html");
  blocks.push(`  /* The hub window's theme tokens (.win[data-id="hub"]). */\n  .tedpage { ${tokens.join(" ")} }`);
  // The site already serves IBM Plex Sans (Google's woff2, the same weights); the overlay's TTF
  // @font-face rules would take it over for the whole page, so they stay out, and so do the files.
  const css = blocks.join("\n").split("\n").filter(l => !/^\s*@font-face\s*\{\s*font-family:\s*"IBM Plex Sans"/.test(l)).join("\n");
  if (!/@font-face/.test(css)) throw new Error("theme editor: editor.css lost its other @font-face rules");
  writeFileSync(join(TED, "editor.css"), `/* The theme editor's styles, cut from the overlay's index.html by build.mjs. */\n${css}\n`);
  // The sample's spec icons (theme-editor.js ROWS, loaded as icons/<spec>.png) and the fonts the overlay ships.
  for (const spec of ["Firebrand", "Deadeye", "Chronomancer", "Berserker", "Reaper", "Soulbeast", "Scrapper", "Tempest", "Herald"]) {
    cpSync(join(icons, `${spec}.png`), join(TED, `icons/${spec}.png`));
  }
  cpSync(join(PAGE, "fonts"), join(TED, "fonts"), {recursive: true, filter: f => !f.endsWith("README.md") && !/IBMPlexSans/.test(f)});
  // The website's own part: the host (theme-editor-page.js) and its load rules, in the site's page.
  for (const f of ["theme-editor-load.js", "theme-editor-page.js"]) cpSync(join(SRC, f), join(TED, f));
  const [extra, body] = readFileSync(join(SRC, "theme-editor.html"), "utf8").split("<!-- body -->");
  if (body === undefined) throw new Error("theme editor: site/src/theme-editor.html has no <!-- body --> marker");
  writeFileSync(join(TED, "index.html"), head("Theme editor: axidps", "Make an AxiDPS theme in your browser and import it in the game.")
    .replace("</head>", extra.replace(/^<!--[\s\S]*?-->\s*/, "").trim() + "\n</head>") +
    `\n<body class="docs">\n${header("Theme editor")}\n${body.trim()}\n${footer}\n</body>\n</html>\n`);
}
for (const page of PAGES) {
  const dir = join(OUT, page.url);
  mkdirSync(dir, {recursive: true});
  writeFileSync(join(dir, "index.html"), docPage(page));
}
mkdirSync(join(OUT, "docs"), {recursive: true});
writeFileSync(join(OUT, "docs/index.html"), docsIndex());
writeFileSync(join(OUT, "404.html"), notFound());
console.log(`built ${PAGES.length} doc pages into ${relative(process.cwd(), OUT) || "."}`);
