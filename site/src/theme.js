// The overlay's themes (apps/axidps-overlay/page/ui.js THEMES), applied to the whole site.
// Loaded in <head> on every page so the theme you picked is there before the first paint.
(function () {
  const KEYS = ["bg", "bar", "raise", "raise-hi", "btn", "btn-hi", "line", "line-hi", "text", "title", "dim", "faint",
    "accent", "accent-hi", "accent-line", "accent-soft", "good", "bad", "tip"];
  const PLEX = '"IBM Plex Sans", system-ui, sans-serif', LATO = 'Lato, system-ui, sans-serif';
  const THEMES = [
    {id: "midnight", label: "Midnight", ground: "#0c0f15", t: ["#12151b", "#12151b", "#1a1e26", "#222833", "#232a35", "#2e3746",
      "#242a34", "#343c49", "#e8eaee", "#f2f4f7", "#8d96a5", "#646d7a", "#7aa2f7", "#a9c1ff", "#34456a",
      "rgba(122,162,247,.13)", "#9ece6a", "#f7768e", "#0b0d11"], font: PLEX, r: 10, rs: 6, bw: 1},
    {id: "glass", label: "Glass", ground: "#080d18", t: ["#0e1422", "#0e1422", "#1a2336", "#24304a", "#223050", "#2d3f66",
      "#2a3550", "#3d4c6e", "#f1f5fb", "#dfe7f5", "#9aa8c0", "#71809a", "#8ab4ff", "#bcd3ff", "#33507f",
      "rgba(138,180,255,.16)", "#7ee0a1", "#ff8fa3", "#0a0f1a"], font: PLEX, r: 14, rs: 8, bw: 1, glass: true},
    {id: "terminal", label: "Terminal", ground: "#020403", t: ["#040805", "#07100a", "#0a160d", "#0f2114", "#0c1a10", "#143020",
      "#173a22", "#24593a", "#b8f5c0", "#7dffa0", "#5f9a6a", "#3f6b49", "#39ff88", "#a4ffc6", "#1d5c34",
      "rgba(57,255,136,.12)", "#39ff88", "#ff5f56", "#020403"], font: '"Fira Code", monospace', r: 0, rs: 0, bw: 1, caps: true},
    {id: "ember", label: "Ember", ground: "#110d0b", t: ["#1a1512", "#241c17", "#211a15", "#2b221b", "#2e241d", "#3d3026",
      "#3a2e24", "#4d3d30", "#f0e6d8", "#e8c77f", "#a89580", "#7d6c5a", "#e8b04a", "#f6cd7d", "#5c4523",
      "rgba(232,176,74,.14)", "#a7c957", "#e86a5a", "#110d0b"], font: LATO, r: 3, rs: 2, bw: 1, caps: true},
    {id: "verdant", label: "Verdant", ground: "#0b110f", t: ["#121a17", "#18231f", "#1b2924", "#22332c", "#1f2c27", "#2a3b34",
      "#25342e", "#33463e", "#e2ece7", "#c9d8d1", "#8aa198", "#66796f", "#4fd1a5", "#8ee5c6", "#2a5446",
      "rgba(79,209,165,.14)", "#a3d977", "#f08a7e", "#0b110f"], font: PLEX, r: 10, rs: 6, bw: 1},
    {id: "frost", label: "Frost", ground: "#e6eaf0", light: true, t: ["#f5f7fa", "#e8ecf2", "#e9edf3", "#dfe5ee", "#e2e7ee", "#d4dbe5",
      "#cdd5df", "#b5c0ce", "#1d2430", "#2e3747", "#5c6878", "#808b9a", "#2f6fdb", "#1d55b5", "#a9c2ee",
      "rgba(47,111,219,.12)", "#2f8a3e", "#c8324a", "#ffffff"], font: LATO, r: 10, rs: 6, bw: 1},
    {id: "contrast", label: "Contrast", ground: "#000000", t: ["#000000", "#0d0d0d", "#0a0a0a", "#1a1a1a", "#141414", "#2a2a2a",
      "#5a5a5a", "#8a8a8a", "#ffffff", "#ffffff", "#d0d0d0", "#b0b0b0", "#ffd400", "#ffe866", "#8a7300",
      "rgba(255,212,0,.18)", "#3dff7a", "#ff4d6a", "#000000"], font: "system-ui, sans-serif", r: 0, rs: 0, bw: 2},
    {id: "obsidian", label: "Obsidian", ground: "#08070a", t: ["#0e0c12", "#0e0c12", "#17141c", "#201c27", "#1d1a23", "#2a2532",
      "#2a2531", "#3d3647", "#f2ecf2", "#ffffff", "#9a90a4", "#6e6478", "#ff6a1f", "#ffb36b", "#5a2a12",
      "rgba(255,106,31,.15)", "#9fd27a", "#ff7a8a", "#08070a"], font: PLEX, r: 14, rs: 4, bw: 1},
    {id: "break", label: "Break", ground: "#000000", t: ["#000000", "#000000", "#0a0a0a", "#141414", "#111111", "#1c1c1c",
      "#1f1f1f", "#333333", "#d9d4cc", "#f4efe6", "#8a857d", "#5c5c5c", "#e00000", "#ff3a3a", "#6e0000",
      "rgba(224,0,0,.14)", "#8fbf6a", "#ff4d4d", "#000000"], font: '"Fira Code", monospace', r: 0, rs: 0, bw: 1, caps: true},
  ];
  function apply(id) {
    const th = THEMES.find(t => t.id === id) || THEMES[0];
    const s = document.documentElement.style;
    th.t.forEach((v, i) => s.setProperty("--" + KEYS[i], v));
    s.setProperty("--ground", th.ground);
    s.setProperty("--on-accent", th.light ? "#ffffff" : th.t[18]);
    s.setProperty("--wfont", th.font);
    s.setProperty("--wr", th.r + "px");
    s.setProperty("--wrs", th.rs + "px");
    s.setProperty("--wbw", th.bw + "px");
    s.setProperty("--wcaps", th.caps ? "uppercase" : "none");
    s.setProperty("--wtrack", th.caps ? ".04em" : "0");
    document.documentElement.dataset.theme = th.id;
    document.documentElement.toggleAttribute("data-light", !!th.light);
    document.documentElement.toggleAttribute("data-glass", !!th.glass);
    try { localStorage.setItem("axidps-theme", th.id); } catch (_) {}
    document.dispatchEvent(new CustomEvent("axidps-theme", {detail: th}));
    return th;
  }
  let saved = "midnight";
  try { saved = localStorage.getItem("axidps-theme") || saved; } catch (_) {}
  // The site's own colour themes (not the overlay's axidpsThemes, which the theme editor page also loads).
  window.axidpsSiteTheme = {THEMES, apply, current: () => document.documentElement.dataset.theme};
  apply(saved);
})();
