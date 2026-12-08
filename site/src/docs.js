// Docs pages: the theme dots in the sidebar, the Contents button on small screens, and the
// "On this page" list following the section you're reading.
const {THEMES, apply, current} = window.axidpsSiteTheme;

const mini = document.querySelector(".theme-mini");
if (mini) {
  for (const th of THEMES) {
    const b = document.createElement("button");
    b.type = "button"; b.setAttribute("role", "radio"); b.setAttribute("aria-label", th.label); b.title = th.label;
    b.style.setProperty("--sw-bg", th.t[0]); b.style.setProperty("--sw-ac", th.t[12]);
    b.addEventListener("click", () => apply(th.id));
    b.dataset.theme = th.id;
    mini.append(b);
  }
  const sync = () => mini.querySelectorAll("button").forEach(b => b.setAttribute("aria-checked", b.dataset.theme === current()));
  document.addEventListener("axidps-theme", sync);
  sync();
}

const toggle = document.querySelector(".nav-toggle"), nav = document.getElementById("docnav");
if (toggle && nav) toggle.addEventListener("click", () => {
  const open = nav.classList.toggle("open");
  toggle.setAttribute("aria-expanded", open);
});
if (toggle && !nav) toggle.hidden = true;

const links = [...document.querySelectorAll(".toc a")];
if (links.length) {
  const heads = links.map(a => document.getElementById(a.hash.slice(1))).filter(Boolean);
  const onScroll = () => {
    let cur = heads[0];
    for (const h of heads) if (h.getBoundingClientRect().top < 140) cur = h;
    links.forEach(a => a.classList.toggle("here", a.hash.slice(1) === cur?.id));
  };
  addEventListener("scroll", onScroll, {passive: true});
  onScroll();
}
