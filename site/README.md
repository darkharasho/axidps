# dps.axi.link

The axidps website: the landing page (`src/`) and the docs, rendered from `../docs` at build time.
It is served by Cloudflare as a static-assets Worker on the `dps.axi.link` custom domain.

```bash
npm install
npm run build    # writes dist/
npm run dev      # build, then serve dist/ with wrangler on localhost
npm run deploy   # build, then publish to dps.axi.link (needs `wrangler login`)
```

- `build.mjs` lists the doc pages and their URLs (`SECTIONS`). A new page in `docs/` shows up once it's added
  there. Links between docs become site URLs; links to anything else in the repo go to GitHub.
- `src/hub.js` is the hub demo, drawn like the overlay's sidebar hub (`apps/axidps-overlay/page`, mockup
  `docs/design/hub-mock.html`). Its icons come from the overlay's `icons-lucide.js`: the build writes the ones hub.js
  names into `dist/hub-icons.js`.
- `src/theme.js` holds the overlay's seven themes (copied from `apps/axidps-overlay/page/ui.js`). Keep them in
  step when a theme changes.
- The class icons come from the root `node_modules/gw2-class-icons` (`npm install` at the repo root).
