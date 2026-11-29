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
- `src/theme.js` holds the overlay's seven themes (copied from `apps/axidps-overlay/page/ui.js`). Keep them in
  step when a theme changes.
- The class icons come from the root `node_modules/gw2-class-icons` (`npm install` at the repo root).
