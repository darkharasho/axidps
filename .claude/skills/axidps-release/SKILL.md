---
name: axidps-release
description: Cut an axidps release end to end - check the docs cover what's shipping, write the RELEASE_NOTES.md section, tag, sign with tools/sign-release, check it published, and redeploy the dps.axi.link docs. Use whenever someone says "release", "cut a release", "ship it", "tag v1.0.x" or asks for release notes for axidps.
---

# axidps release

The workflow details live in `docs/RELEASING.md`; this is the order to do things in. Releasing is
outward-facing (players update, Discord gets the notes), so only start when the user asked for it.

## 1. What's shipping

```bash
git fetch -q origin --tags
PREV=$(git -c versionsort.suffix=-rc tag --sort=-v:refname | grep -v -- - | head -1)   # last stable tag
git -c versionsort.suffix=-rc tag --sort=-v:refname | head -5   # newest tags, pre-releases too (v1.2.0 above v1.2.0-rc.5)
git log --oneline "$PREV"..origin/main
```

**Pick the version from the newest tag, not the last stable one.** If release candidates
(`v1.2.0-rc.N`) sit above the last stable tag, this release continues that line: the next
`-rc.N`, or the final `v1.2.0` that rolls the candidates in. Never a lower number such as `v1.1.8`:
players on the test channel already run `1.2.0-rc.N`, which outranks it, so they would never get
it. Ask the user which one if it isn't clear.

Read each PR (`gh pr view <n>`) for what changed for players and for plugin authors. Make sure
every PR meant for this release is merged.

## 2. Docs: update them if needed

dps.axi.link renders `docs/` (pages listed in `site/build.mjs` `SECTIONS`), so the site is only
as current as the repo docs and the last deploy. For each change in the release, check that the
docs say it:

| Change | Docs to check |
| --- | --- |
| Windows, settings, hub, Options pages | `docs/guide/overlay.md` |
| Custom window stats or settings | `docs/custom-windows-stats.md` (every key in `axidpsCustom.STATS`, boons via the table), `docs/guide/overlay.md` "Your own windows" |
| Healing, sharing, cursors, logs, install | `docs/guide/<page>.md` |
| Plugin API, events, manifest fields | `docs/plugins/api.md` (overview table) and the page under `docs/plugins/api/`, `docs/plugins/README.md` |
| Permissions (new, or a level changed) | `docs/plugins/permissions.md`, `docs/plugins/README.md` manifest table, `.claude/skills/axidps-plugin/SKILL.md` |
| A new docs page | add it to `site/build.mjs` `SECTIONS` |

A quick check for stats: every catalog key should appear in the stats doc.

```bash
node -e 'const C=require("./apps/axidps-overlay/page/custom.js"),d=require("fs").readFileSync("docs/custom-windows-stats.md","utf8");console.log(Object.keys(C.STATS).filter(k=>!k.startsWith("boon")&&!d.includes("`"+k+"`")))'
```

Fix gaps in a docs PR and merge it before tagging, so the tagged commit's docs match. Build the
site locally to check: `npm ci` at the repo root, then `cd site && npm ci && npm run build`.

## 3. Release notes

Add a section at the top of `RELEASE_NOTES.md` (above the previous version):

```
Version v<x.y.z> — <Month D, YYYY>

<one line: what this release brings>

## New
- **Short name.** What players can do now, and where to find it (hub, Windows, Meter). (#PR)

## Fixed
- **Short name.** What was wrong and what works now. (#PR)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.
```

Write for players, not developers; plugin-author items go in one "For plugin authors" bullet.
The workflow posts this section to Discord as it is at publish time, so get it right before tagging.
Grep the notes for the owner's real name (never on GitHub); use darkharasho.

## 4. Tag

Commit the notes to `main` as "Release notes: v<x.y.z>", push, then tag that commit:

```bash
git tag v<x.y.z> && git push origin v<x.y.z>
```

Show the run with a CI watcher (workflow `release.yml`, branch = the tag).

## 5. Sign and check

When `finalize` is done, `publish` waits for the signature (that "failure" is expected):

```bash
tools/sign-release v<x.y.z>
```

It reruns the failed jobs. Then check: the release is not a draft and is Latest, it has the
installer, the AppImage, `SHA256SUMS` and `SHA256SUMS.sig`, and the `publish`, `mirror` and
`discord` jobs are green. Grep the notes and logs for the owner's real name.

## 6. Deploy the docs site

If any `docs/` or `site/` file changed since the last deploy (or you aren't sure), redeploy:

```bash
npm ci                     # repo root: gw2-class-icons for the site
cd site && npm ci && npm run deploy   # builds dist/, then wrangler deploy
```

Then fetch a changed page (e.g. `curl -s https://dps.axi.link/docs/plugins/permissions/`) and
check the new text is there.

## 7. After

Tester replies in Discord (telling someone their request shipped) go out as the axidps bot and
only with the user's OK. Update any memory notes that said "ships in the next release".
