# Release Notes

Each stable release needs a section here: the release workflow uses it as the release notes and
posts it to Discord. Pre-releases may have one; without it they get a placeholder.

Version v1.7.22 — December 30, 2026

Each window can now choose whether siege, gates, walls, guards and NPCs count in WvW.

## New

- **Choose what a window counts in WvW.** Open a window's page in the hub and look under **Advanced** for **Counts**. **Same as Combat & logs** is how it has always worked, **Players only** leaves out siege and guards, and **Everything** includes siege, gates, walls, guards and NPCs. To have both at once, make an editable copy of Meter and set the copy to Everything: your usual Meter stays players only, and the copy shows who is helping with a tower or a keep lord. It works for mitigation windows too. Saved logs still follow Combat & logs. (#224)

## Fixed

- **Settings search opens Advanced.** Searching for a setting under Advanced on a window's page now opens that section and takes you to it. (#224)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.21 — December 30, 2026

AxiDPS on Windows can now repair itself when an update doesn't finish.

## Fixed

- **Repairs itself after a broken update (Windows).** If an update was cut short, for example because the PC shut down, some of AxiDPS's files could be left damaged and the overlay might never come up. AxiDPS now checks its files each time it starts. If any are missing or damaged, it tells you, downloads them again and repairs itself when you close the game. This works from this version on. If your overlay is broken now, download and run the installer once. (#223)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.20 — December 28, 2026

Keeps AxiDPS's saved fight results in step with AxiBridge 3.37.1.

## Fixed

- **Sigils in AxiBridge.** Fights saved by AxiDPS now tell sigil hits apart from skills with the same name, such as Sigil of Fire and the engineer's Flame Blast. Update AxiBridge to 3.37.1 as well. (#222)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.19 — December 28, 2026

Set the size of plugin windows, and find AxiDPS in the Windows Start menu.

## New

- **Plugin window sizes.** Every plugin window except pop-ups now has **Width** and **Height** on its page in the hub: Auto fits the plugin's content, Fixed takes a size you set. **Use for all tables** includes plugin windows too. (#219)
- **For plugin authors.** Add `"rows": true` to a manifest window that lists players, and its page gets **Rows before scroll** and **Compact rows**, like a built-in table's. The window's `look` event carries its own `rows` and `compact`. (#219)

## Fixed

- **AxiDPS in the Start menu (Windows).** Our notes told you to open AxiDPS from the Start menu, but the installer never put it there. It does now, and this update adds it for you. If you delete the shortcut, updates won't bring it back. (#220)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.18 — December 27, 2026

AxiDPS now works with more than one Guild Wars 2 install.

## Fixed

- **Standalone and Steam side by side.** If you had two installs of the game, playing one could remove AxiDPS from the other, and it wouldn't start there again. AxiDPS now stays in every install you've played with it open, updates them all, and puts them all back as they were if you uninstall it. If it has already gone missing from one, or you're adding a second install: start the game from that install, open AxiDPS from the Start menu, wait about 30 seconds, then close the game. It's there from the next start. (#218)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.17 — December 26, 2026

AxiDPS can now tell plugins who on your side is throwing siege in WvW.

## New

- **Siege throws for plugins.** When someone on your side places siege in WvW, AxiDPS now knows who and which kind, in a fight or not. The first plugin to use it is Siege Watch, a live list of who's throwing siege, which is on its way to the Marketplace. Squad mates show by name, other allies stay unnamed, and enemy siege is never shown. (#217)

## For plugin authors

- **Combat feed.** A new `siege` event says who on your side placed a build site and which kind. Check `(axidps.combatTypes || []).includes("siege")` before relying on it. The combat permission's description now mentions siege too. (#217)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.16 — December 26, 2026

Team Breakdown follows the fight you pick.

## Fixed

- **Team Breakdown and past fights.** Picking an older fight in the Fights window changed the meter, but Team Summary and Team Breakdown kept showing the latest fight. They now show the picked fight's allies and enemies, with their specializations, damage, downs and deaths. Fights saved before this update don't have those numbers, so they show "No fight yet" there. (#216)

## For plugin authors

- **Players feed.** While a past fight is picked, the `players` event carries that fight's fighters, and its id in `past`. Players in range now keep their rows, and `fight.active` still says whether the squad is fighting now. (#216)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.15 — December 26, 2026

No more false "AxiDPS isn't loaded" warning on Windows.

## Fixed

- **False "AxiDPS isn't loaded in Guild Wars 2" warning.** On Windows, the warning could pop up while the game was closing, or while the overlay was turned off, even though AxiDPS was working. Once AxiDPS has loaded, neither sets it off any more. (#215)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.14 — December 26, 2026

The game starts again for players whose Windows isn't on the C: drive.

## Fixed

- **"3D output initialization failed" at start.** With Windows installed on a drive other than C:, Guild Wars 2 wouldn't start once AxiDPS was installed. AxiDPS now finds Windows on any drive. If it still can't load what it needs, its log says which file it tried and why. (#214)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.13 — December 26, 2026

See how many times each Marketplace item has been downloaded.

## New

- **Download counts in the Marketplace.** Every plugin, cursor pack and theme shows its download count under its button, and beside the trust label on its own page. Updates count as downloads too, and the counts refresh once a day. (#200)

## Fixed

- **Plugin pages cut off in the hub.** A plugin's page in the hub could open too wide, so text didn't wrap and buttons on the right were hidden. (#181)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.12 — December 26, 2026

Hitting a critter no longer blows up your damage.

## Fixed

- **Huge hits on critters.** With **WvW guards and NPCs** on, a hit on a mosquito could add hundreds of thousands to your damage. In one fight a single hit counted for 380k, a third of the player's total. Damage to critters no longer counts in the meter, on any map, and hitting one doesn't keep a WvW fight going. Guards, lords and other NPCs count as before. Fights saved before this update keep their old numbers. (#213)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.11 — December 25, 2026

WvW fights end when the enemies stop again, and footer totals can show any stat.

## New

- **Footer totals for any stat.** In a window's settings under Advanced, **Which totals** now has **More stats**, so the footer can total stats the window has no column for, like downs, kills and deaths in a damage table. A total you picked stays listed after its column is removed. (#210)

## Fixed

- **WvW fights that never ended.** After a squad wiped and ran back, the meter could stay "in combat" for minutes, and fights didn't end when the enemies stopped. Empty hits from something the game never named kept counting as fighting. Now only players, and guards or siege if you count them, keep a fight going. (#211)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.10 — December 24, 2026

Pets and minions now count for their owner's cleanses and strips.

## Changed

- **Pet and minion cleanses and strips.** Cleanses and boon strips done by pets, spirits and other minions now count for the player who owns them, the same as Elite Insights 3.32 and later. A Druid's Frost Spirit and bear add to the Druid's cleanses, and a pet cleansing its owner counts as the owner's self-cleanse. The live meter and saved fights count them the same way. **Pet cl** and **Pet str** still show the arcdps meter's "from npcs" numbers, which are now mostly included in **Cleanses** and **Strips**, so don't add them together. (#207, #208)
- **For plugin authors:** `cleanses`, `cleanses_self` and `strips` in the fight feeds now include pets' and minions' removals; `cleanses_npc` and `strips_npc` overlap them.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.9 — December 23, 2026

A Mitigation column for support players, and what plugins need to count downed healing.

## New

- **Mitigation column.** Add **Mitigation** to any table from its column picker: strikes on the player that were blocked, evaded or hit invulnerability, added up in one number. It works for past fights too. (#206)
- **For plugin authors.** Relayed `heal` events in the combat feed now carry `sender` (who relayed that copy) and `downed` (whether they saw the target downed). Each heal-sharing squad mate relays the heals they give and receive, so take the healer's own copy to count a heal once. (#206)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.8 — December 22, 2026

AxiDPS shows up in game right away again for players with leftover Nexus files.

## Fixed

- **Overlay took minutes to appear.** If your game folder still had `addons\ArcDPS.dll` from an old Nexus install, AxiDPS waited three minutes at every launch for Nexus to load it before starting the overlay, and the tray could warn that AxiDPS wasn't loaded. It now waits only when Nexus is actually running, so the overlay is there in seconds. (#205)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.7 — December 20, 2026

In WvW and PvP, the meter's downs and kills match arcdps again.

## Fixed

- **Too many kills in WvW and PvP.** The meter counted every enemy clone, pet, minion and guard that died as a kill, so kills ran far above arcdps and could even top downs. Downs and kills now count enemy players only, as your logs already did. (#204)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.6 — December 20, 2026

AxiDPS uses much less memory in long sessions with plugins on.

## Fixed

- **Memory keeps climbing with plugins on.** Plugins that redraw every second or read combat events left old data behind that was never cleared, so AxiDPS could grow past 1.2 GB in half an hour of fights. It now clears it every minute and stays around the same size all session: about half as much after 30 minutes. Plugins don't need to change anything. (#203)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.5 — December 20, 2026

Healing from squadmates on the arcdps healing addon holds up on a shaky connection, and the relay lets you back in straight away after a crash.

## Fixed

- **Healing from arcdps healing addon users.** When your connection kept stalling, AxiDPS took up to 45 seconds to notice, and the heals arcdps healing addon users sent in that time were lost. Your logs could show them with only a small part of their healing. It now notices within seconds while heals are coming in and reconnects. (#202)
- **Back on the relay after a crash.** If AxiDPS or the game closed without saying goodbye, the relay could refuse you as "already in the room" for several minutes after you came back. It now lets you straight back in once the old connection has gone quiet. This fix is on the relay itself, so it already works on any version.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.4 — December 18, 2026

A small update that helps track down the character outline flickering when you zoom all the way out.

## Changed

- **Outline flicker, zoomed out.** With the camera zoomed all the way out, parts of your character's outline can blink off. AxiDPS now notes in its debug log which pieces of your character weren't outlined and how far away the camera was, so the next update can fix it. Nothing changes on screen yet. (#201)
- **Healing sharing guide.** The guide now explains how the relay counts players per day and per month: it keeps a hash of your account name that changes each day and month, never the name itself. (#199)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.3 — December 15, 2026

Choose which game modes save logs, and give each mode its own log folder.

## New

- **Save logs per game mode.** **Combat & Logs → Logs** has **Save WvW logs**, **Save PvE logs** and **Save PvP logs**. Turn one off and fights in that mode save no log, but they still show in the meter. All three are on by default. (#198)
- **A folder per game mode.** Turn on **Folder per game mode** in the same place, and WvW, PvE and PvP logs each go in their own folder (`WvW`, `PvE`, `PvP`) inside your log folder. It's off by default, so log uploaders keep finding your logs where they are now. If you turn it on, point your uploader and Elite Insights at the new folders. Past fights stay listed either way. (#198)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.2 — December 15, 2026

Plugin pages in the hub are steadier: the sidebar stays put and long pages show in full.

## Fixed

- **The sidebar stays open on plugin pages.** **View** no longer folds the hub's sidebar to icons. It stays open, and the plugin's page fills the rest of the hub.
- **Long plugin pages show in full.** A plugin page taller than the hub was cut off at the bottom. Now the whole page shows, and the hub scrolls it with one scroll bar.
- **For plugin authors.** A hub page's frame is now about 750 px wide at the hub's full size, and its height can be up to 8000 px. The hub scrolls it, so leave out your own scroll bar under `body.axidps-page`.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.1 — December 14, 2026

Plugin pages in the hub get much more room.

## New

- **View and About for plugin pages.** A plugin that shows its own page in the hub, such as a marker pack browser, now opens on **View**: just the plugin, with the hub's sidebar folded to icons so the page is much wider. Point at the sidebar to unfold it. **About** has the plugin's details, windows, settings, hotkeys and notifications. Searching settings for one of a plugin's rows opens About.
- **For plugin authors.** A hub page's frame is now about 940 px wide at the hub's full size, and the hub scrolls the page. Leave out your own fixed width and scroll bar under `body.axidps-page`.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.7.0 — December 12, 2026

You can now keep several players' Details open at once by pinning them.

## New

- **Pin a player in Details.** Click the pin on a Details window's title bar to keep that player there. The next player you click opens in a new Details window, so you can compare up to 4 pinned players side by side. Pinned windows drag by their title bar and close with their ✕. (#197)
- **For plugin authors.** Fight feeds now carry `pins` (and `held_pins`), each pinned player's breakdown in the same shape as `detail`. (#197)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.9 — December 12, 2026

AxiDPS uses much less memory in fights when combat plugins like Death Recap are on, and you can choose how many rows each table shows before it scrolls.

## New

- **Rows before scroll, for each table.** Choose how many players a table shows before the mouse wheel scrolls it. Find it under **Windows**, then the window, then **Display**. **Auto** follows **Players per table**. The Details window now follows **Players per table** too, instead of always showing 12. (#195)

## Fixed

- **Memory climbing in fights.** With a combat plugin such as Death Recap on, AxiDPS's memory could climb past 1 GB during long fights. AxiDPS now passes each combat event to plugins only once, and only to the plugin windows that use them. (#196)
- **For plugin authors.** Combat batches now go only to windows with an `on("combat")` handler. The SDK sets this up for you; see the protocol page if you don't use the SDK. (#196)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.8 — December 12, 2026

Every window now has the same window settings: which way it grows, its title bar and a see-through background.

## New

- **Grows up or down, for every window.** **Rows grow** is now **Grows**, and every window you can move has it: Timeline, Fight, chart and number windows, your own windows and plugin windows. Pick **Up** to keep a window's bottom edge in place as it changes size. Find it on the window's page in the hub. (#194)
- **Title bar and see-through background, for every window.** Before, only Fights and plugin windows had these. Now every window has them, in the **Window** box on its page. The title bar still shows while you arrange windows. (#194)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.7 — December 12, 2026

Team Breakdown and plugin notices now know when the fight is really over, and the WvW meter counts only enemy players by default.

## Changed

- **WvW guards and siege off by default.** **WvW guards and NPCs** and **WvW siege, gates and walls** now start off, so the meter shows damage to and from enemy players only. Turn them on in **Options** if you want guard, gate, wall and siege damage counted. If you already changed either setting, your choice is kept. (#193)

## Fixed

- **Out of combat too long.** In WvW, Team Breakdown kept saying specializations would show "when the fight ends" long after the fighting had stopped, and plugin notices stayed held back. AxiDPS now counts you as fighting only while the squad has hit or been hit by enemy players in the last 5 seconds (or guards and siege, if you turned those settings on). (#193)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.6 — December 12, 2026

A fix for players who start the game from Gw2Launcher.

## Fixed

- **Gw2Launcher.** When the game was started from Gw2Launcher (or another multi-account launcher), AxiDPS didn't start with it and showed "AxiDPS isn't loaded in Guild Wars 2". AxiDPS now finds its settings folder however the game is started. If you copied the axidps folder into Gw2Launcher's account folder to work around this, you can delete that copy. (#192)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.5 — December 11, 2026

A fix for healing that went missing in other players' logs.

## Fixed

- **Healing in other players' logs.** In busy fights AxiDPS kept losing its connection to the healing stats server, so players who log with arcdps and the healing addon saw only about half of your healing. The connection now holds, and your healing reaches their logs in full. (#191)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.4 — December 11, 2026

A small touch-up to the sample rows.

## Changed

- **Sample rows.** The example rows in the Appearance preview and the theme editor use new sample names. (#190)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.3 — December 10, 2026

A fix for stray outline dots in fights.

## Fixed

- **Teal dots around your character.** In fights, some skill effects drew small sparkles around you and the outline ringed each one in teal. Only your body, gear and cape are outlined now. (#189)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.2 — December 10, 2026

A fix for WvW plugins that show your supply.

## Fixed

- **Your supply in WvW plugins.** Plugins that read your carried supply saw nothing until you picked up or spent some, because entering a WvW map mixed your supply up with everyone else's nearby. Your supply now shows as soon as the map loads. (#188)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.1 — December 10, 2026

Boss logs for six more PvE encounters.

## New

- **More boss logs.** Ai (Sunqua Peak), Kanaxai (Silent Surf challenge mode), Cerus and Deimos, Eparch (Lonely Tower) and Kaineng Overlook now get boss logs of their own, with Kill or Fail in the fight list. These fights are won when the boss gives up rather than dies, so the log waits a few seconds after that moment to make sure the fight is over before it ends. Conjured Amalgamate and Harvest Temple still get ordinary map logs. (#184)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.6.0 — December 10, 2026

Boss logs in PvE: one log per encounter, ready for Elite Insights and dps.report.

## New

- **Boss logs.** In raids, strikes, challenge mode fractals and the training area, pulling a boss starts a log of its own and ends it on the kill, wipe or reset. The log carries the boss, so Elite Insights and dps.report read the encounter and whether you won. Boss logs save at any squad size, even solo. A few bosses aren't covered yet (Conjured Amalgamate, Harvest Temple, Ai, Kanaxai, Cerus, Deimos, Eparch, Kaineng Overlook); they still get ordinary map logs. See the logs guide on dps.axi.link. (#182)
- **Boss damage on the meter.** While a boss log records, the meter counts your damage to the boss only, as arcdps does, once your squad has hit it. Damage you take is counted as before. (#182)
- **Boss names, kills and fails.** Boss logs show the encounter's name in the fight list, with " · Kill" or " · Fail" at the end of the line. For plugin authors: past fights carry a new `result` field. (#182)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.5.3 — December 10, 2026

Profiles that switch by game mode, and two look fixes.

## New

- **Profiles by game mode.** Each profile on the Profiles page has WvW, PvP and PvE buttons. Tie a profile to a mode and it switches in when you enter that mode; leaving brings back the profile you had. A profile tied to a character and a mode switches in only for that character in that mode. **Hide in PvP matches** is now a "PvP" profile with every window closed, made for you if it was on. Search settings for "Switch profile by game mode". (#180)

## Fixed

- **Behind name row bars in bars windows.** In windows with the bars look (like a PvP team window), the bar filled the whole row whatever Row bars said, so a theme set to **Behind name** looked like **Whole row**. Behind name and Line now draw on the name only, as in tables. Thanks BreakN. (#183)
- **Dots around your character.** In fights, some skill effects linked to your character got the character outline, leaving rings of dots around you. Effects no longer get outlined; capes still do.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.5.2 — December 9, 2026

Your team's WvW upgrades now reach plugins.

## Fixed

- **WvW upgrades on your own objectives.** Plugins on the WvW feed saw no upgrades (tactics) on your own team's objectives, even when some were slotted. AxiDPS was dropping that part of the game data. Each objective now lists its slotted upgrades. (#179)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.5.1 — December 9, 2026

A plugin pulled from the store now stops within the hour.

## Fixed

- **Revoked plugins stop sooner.** AxiDPS now checks the plugin store every hour instead of every six. If a plugin is revoked for breaking the rules, it turns off within the hour even if it's already running, and its card says why. (#178)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.5.0 — December 9, 2026

Plugins play fair: AxiDPS now has tenets that every plugin is held to.

## New

- **AxiDPS tenets.** A new page at https://dps.axi.link/docs/tenets/ sets out what an overlay may and may not do in a fight: it doesn't tell you to act right now, doesn't show what the game wouldn't, and doesn't show the enemy's make-up mid-fight. Every plugin in the store is reviewed against it. (#177)
- **No plugin pop-ups or sounds in a fight.** While you're fighting, plugin notices and sounds are held back, so nothing interrupts you. (#177)
- **For plugin authors.** The `fight` permission now gets the fight feed 3 seconds late. The live feed needs the new deeper permission `fight-live`, given only after review (plugins that name it need AxiDPS 1.5.0 or later). Toasts and sounds are dropped while the player is in a fight. See Permissions and trust in the docs. (#177)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.4.0 — December 9, 2026

AxiDPS now works in PvP matches.

## New

- **PvP matches.** A whole match counts as one fight: leaving combat, dying and running back don't split it. It ends a minute after your team stops fighting, or when you leave the map. Your team shows on the meter with your squad, and every match is saved as a log, even in solo queue. The Heart of the Mists still works like PvE. (#176)
- **Better condition damage estimates in PvP.** In matches AxiDPS now reads each player's PvP amulet, rune and sigils instead of their PvE gear. (#176)
- **Hide in PvP matches.** A new option next to "Hide with the world map" hides AxiDPS's windows during a match. It's off by default. (#176)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.18 — December 9, 2026

A fix for AxiDPS not showing up on some Windows PCs.

## Fixed

- **AxiDPS didn't show on some Windows PCs.** If another program had left a Wine setting in the Windows registry, AxiDPS took the PC for Linux and never connected to the game, so nothing appeared. It now checks properly and starts as it should.
- **WvW upgrade logging.** The debug log for missing WvW upgrades now only records your team's objectives on the map you're on, so it stays short enough to be useful.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.17 — December 9, 2026

Better logging to track down missing WvW upgrades.

## Fixed

- **WvW upgrades missing for some objectives.** Some players see no upgrades (tactics) for an objective that has them. AxiDPS's debug log now records what it sends about WvW objectives and when an upgrade is removed, so we can find out why. Nothing changes in game.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.16 — December 9, 2026

Notification and hotkey settings now stay the way you set them.

## Fixed

- **Notification settings turned themselves back on.** **Plugin notices**, **Plugin sounds**, the notice volume and each plugin's own notice and sound settings went back to their defaults every time AxiDPS started. They now stay as you set them. (#175)
- **Changed hotkeys went back to their defaults.** Hotkeys you changed, for AxiDPS and for plugins, now stay changed after a restart. (#175)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.15 — December 8, 2026

Publish your themes to the Marketplace, make them on the website, and a clear message when a game update stops AxiDPS.

## New

- **Publish your themes.** The theme editor has a new **Publish…** button that puts your theme in the Marketplace from your own GitHub account. Sign in once with a code, and AxiDPS makes the theme's page, uploads it and adds it to the Marketplace. Change the theme and **Publish…** again to send an update to everyone who has it. Sign out under Accounts. See "Publish a theme" at https://dps.axi.link. (#171)
- **Theme editor on the website.** Make a theme at https://dps.axi.link/theme-editor without starting the game, then bring it in with **Import theme…**. (#172)
- **Roomier theme editor.** The editor now fills the page, with the settings on one side and a full-height sample on the other, so labels no longer wrap. (#173)

## Fixed

- **"No fight yet" after a game update, with no reason given.** When a Guild Wars 2 update stops AxiDPS from reading the game, windows now say "Guild Wars 2 just updated. AxiDPS needs an update for fights and logs." instead of waiting for a fight that never starts. AxiDPS also finds what it reads in a way that survives more game updates. (#174)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.14 — December 8, 2026

Fights and logs work again after today's game update, and you can now make your own themes.

## New

- **Make your own themes.** Appearance has a new **My themes** group. Start from **New theme**, or use **Make an editable copy** on any theme, then change colours, bars, names, the title bar, shape and effects while a live sample (and your real windows, if the theme is in use) update as you go. **Fill in the rest** builds a whole palette from a background and an accent, and the readability check points out hard-to-read colours with a **Fix it** button. Share a theme with **Copy code** or **Save file…**, and bring one in with **Import theme…**. See "Make a theme" at https://dps.axi.link. (#169)

## Fixed

- **No fights or logs after today's game update.** The game update on December 8 moved the parts of the game AxiDPS reads to know who you are, so the Meter stayed on "No fight yet" and no logs were saved. AxiDPS now reads the new game build, including the second update that afternoon.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.13 — December 8, 2026

The Marketplace now tells you when an install or update doesn't work.

## Fixed

- **Updates that did nothing.** If an install or update failed, the button flickered and went back to UPDATE without saying why. The Marketplace now shows a short message with the reason, on cursor, theme and plugin cards, in Updates and for Update all. (Ring cursors 2.0.0 was one of these. Ring cursors 2.0.1 fixes it, so update it from the Marketplace.) (#170)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.12 — December 8, 2026

Pick a whole cursor set at once, and the AxiDPS button now matches the game's menu icons.

## New

- **Cursor sets.** The Cursors page (hub → Plugins → Cursors) now picks a whole set: click a card and every game cursor changes to match, with **Undo** to go back. Hover the **Try it** spots to see the cursors before you play, and pick a **Pointer** colour and **Size** under Look. **Add your own** turns a folder of `.cur` files into a set, and **Get more** opens the Marketplace's cursor packs. A pack's **…** menu has Update and Remove. Your current cursors move over to a set by themselves the first time you start. (#165)
- **For theme and plugin authors:** themes can use `"format": 2`, which adds optional keys for bar colours, a glass finish, bar strength, your own row's bar, class colours and class-coloured names. Plugin windows get the theme's class colours too. Old themes look the same. Cursor packs now show up only as sets on the Cursors page. See the plugin docs at https://dps.axi.link. (#167, #165)

## Fixed

- **AxiDPS button size and place.** The button was bigger than the game's menu icons, and since today's Hall of Monuments update it covered the new icon (v1.3.11 moved it clear, but too far). It's now the same size as the game's icons, lined up with them, in the slot right after the last one, at every interface size. (#168)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.11 — December 8, 2026

The AxiDPS button moves over for the new Hall of Monuments icon.

## Fixed

- **AxiDPS button and the Hall of Monuments.** Today's Guild Wars 2 update added a Hall of Monuments icon to the game's menu bar at the top left, and the AxiDPS button sat on top of it. The button now sits one slot further right, after the new icon, at every interface size. (#166)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.10 — December 8, 2026

A fix for getting cursor and theme packs from the Marketplace.

## Fixed

- **Cursor and theme packs in the Marketplace.** Clicking GET on a pack in Cursors or Themes did nothing, and Update and Remove didn't work on those packs either. They work now. (#163)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.9 — December 7, 2026

A fix for WvW logs that lost their squad when you changed maps.

## Fixed

- **Logs after a map change.** A fight that ended as you left a WvW map could be saved with no squad, your own side listed as enemies and none of your damage (AxiBridge showed it as "no squad, 100+ enemies"). The game sends the next map's details a few seconds before the map change itself, and those got mixed into the fight. AxiDPS now ends the fight the moment your character leaves the map, so the log keeps your squad, your damage and the right enemies. (#162)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.8 — December 7, 2026

A fix for the character outline lighting up effects around you.

## Fixed

- **Character outline on effects.** The outline could draw rings around effects near your character, such as a mount's dust trail or glowing skill effects. It now outlines only your character, gear and cape.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.7 — December 7, 2026

Better WvW data for plugins, and the Obsidian lava line on uneven merged windows.

## Fixed

- **WvW objectives after a restart.** WvW plugins showed an empty map after AxiDPS restarted until objectives changed hands. AxiDPS now resends the current map's objectives and upgrades every 30 seconds, so the map fills in within about 30 seconds. (#160)
- **WvW upgrade names.** WvW plugins could show the wrong tactic or improvement for a slotted upgrade. They now get the same upgrade ids as the GW2 API. (#160)
- **Obsidian lava line on uneven merged windows.** In a merged window where one column is stacked taller than the rest, the lava line showed only under the tallest column. Each bottom edge now gets its own line. (#161)
- **For plugin authors.** The `wvw` feed sends WvW upgrades as GW2 API upgrade ids, each slot has a `kind` ("tactic" or "improvement"), and `tactics` is `null` while unknown and `[]` when known to be empty. Resent owner and progress never count as a flip. Plugins with the `enemies` permission also get the upgrades slotted in other teams' objectives, without cooldowns. (#160)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.6 — December 7, 2026

A fix for the Obsidian theme in merged windows.

## Fixed

- **Obsidian lava line in merged windows.** The Obsidian theme drew its lava line under every pane of a merged window. It now draws one line along the bottom of the whole window. (#159)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.5 — December 7, 2026

A smoother overlay, especially the hub.

## Fixed

- **Hub lag.** Hovering the hub's sidebar and switching pages could lag, most of all while moving with Tag Compass on. The overlay now skips frames where nothing changed and no longer waits on the graphics card for each frame. Fight updates no longer redraw every hub page. (#158)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.5-rc.1 — December 7, 2026

Test build: smoother overlay, especially the hub.

## Fixed

- **Hub lag.** Hovering the hub's sidebar and switching pages could lag, most of all while moving with Tag Compass on. The overlay now skips frames where nothing changed and no longer waits on the graphics card for each frame. Fight updates no longer redraw every hub page. (#158)

## Get it

This is a test build. Turn on **Test builds** in the hub's Software update to get it.

Version v1.3.4 — December 7, 2026

Each plugin's page in the hub shows only its own settings again.

## Fixed

- **Settings from other plugins.** Scrolling down a plugin's page in the hub (Cursors, Character outline and others) could show the settings of other plugins, such as Squad Cooldowns or Tag colours, under its own. Each page now shows only its own settings. (#157)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.3 — December 7, 2026

Find the AxiDPS Discord from the hub.

## New

- **Join our Discord.** Software update has a new **Discord** row next to Welcome tour. **Join** opens the AxiDPS Discord in your browser, where you can ask questions, report bugs and hear about new versions first. Settings search finds it too. (#156)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.2 — December 6, 2026

The Marketplace now lists what other players use most first.

## New

- **Sort the Marketplace.** Plugins, cursors and themes are now listed by **Popular** by default, so what other players use most comes first. Switch **Sort** to **Newest** to see the latest additions first. The banner at the top takes turns showing the newest plugin and a popular one each time you open the Marketplace. Popularity comes from how often each plugin is downloaded from the store; AxiDPS sends nothing about you. (#154)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.1 — December 6, 2026

Players who leave the squad before a fight ends keep their stats in the log.

## Fixed

- **Squad leavers lost their stats.** If someone joined the squad during a fight and left before the log was saved, the log treated them as an outside ally, and log tools such as Elite Insights dropped everything they did, kills and downs included. They now keep their place in the squad and all their stats. (#153)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.3.0 — December 6, 2026

The plugin store is now the Marketplace, with sections for plugins, cursors and themes.

## New

- **Marketplace.** The hub's plugin store is now the **Marketplace**, with three sections: **Plugins**, **Cursors** and **Themes**. Packs that only hold themes or cursors carry a **No code** badge, because they can't run anything. Cursor packs show a few of their cursors as previews. (#152)
- **Theme packs.** Themes can now come as packs from the Marketplace, some with their own fonts. They show up under Appearance → Theme next to the built-in themes, and **Get more themes** and **Get more cursors** take you straight to the right section. The hub itself always keeps its own look; a theme changes your overlay windows. If you switch a pack off, its windows go back to Midnight until you switch it on again. (#152)
- **For plugin authors:** theme packs are plugins with `api: 2`, `themes` and optional `fonts` (`.woff2` or `.ttf`) in the manifest. Every theme is checked for valid colours and readable text contrast, in `axidps plugin check` and in the registry alike. See Theme packs in the plugin docs and the sample in `docs/plugins/theme-example`. (#152)

## Fixed

- **Hub tooltips under Frost.** Tooltips in the hub were hard to read with the Frost theme. They now always use the hub's own colours. (#152)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.14 — December 6, 2026

Two new themes: Obsidian and Break.

## New

- **Obsidian theme.** Dark volcanic glass with a glowing lava edge along the bottom of each window. Bars are glassy, in each player's class colour. Pick it in the hub under Appearance → Theme. (#151)
- **Break theme.** Black metal: pure black windows, a carved serif title over a red-hot line, blood-red bars and bleached class icons. Your own row burns brighter. Pick it in the hub under Appearance → Theme. (#151)
- **For plugin authors:** the Cinzel font is now bundled with the SDK fonts. (#151)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.13 — December 6, 2026

Details shows one row per skill.

## Fixed

- **One row per skill in Details.** The game logs a few skills under two IDs with the same name, such as Guardian spear's Daybreaking Slash, so Details showed them as two rows, one without an icon. They now share one row that counts every hit and cast, and clicking it charts all of them. This works for live fights and saved ones. (#148)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.12 — December 6, 2026

Plugins can add their own cursors, and plugin pop-ups can show tooltips without catching clicks.

## New

- **Cursor packs.** A plugin can now bring a set of cursors. Install one from the **Plugin store** and its cursors show up on the **Cursors** page under the pack's name, next to the ones in your cursor folder. A plugin's page says how many cursors it adds. If you remove or turn off the pack, the cursor you picked from it shows as missing until you pick another. For plugin authors: list `.cur` or `.png` files in the new `cursors` field of `axidps-plugin.json`; a cursor pack needs no windows. See [plugins](https://dps.axi.link/docs/plugins/). (#147)
- **Tooltips on click-through pop-ups.** Plugin pop-ups that let clicks pass through to the game now react when you hover over them, so they can show a tooltip. Clicks and the scroll wheel still go to the game. (#146)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.11 — December 6, 2026

Plugins can now show each team's damage, downs and deaths in WvW.

## New

- **Damage, downs and deaths per player for plugins.** The anonymous players list that WvW plugins read now gives each player's damage to other teams, downs and deaths in the current fight, so the **Team Breakdown** plugin can show them per team and per class. Damage only counts what your game client sees: strikes near you, plus condition damage on you or on squadmates who share it. For plugin authors: rows in the `players` feed have new `damage`, `downs` and `deaths` fields, see [fight feeds](https://dps.axi.link/docs/plugins/api/fight-feeds/). (#145)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.10 — December 6, 2026

The hub is easier to find your way around, and quicker to undo a slip.

## Changed

- **Plainer wording.** Labels, buttons and page names in the hub are in plain sentence case ("Software update", "Make an editable copy"), help lines are shorter, and **Other addons** lists addons by their names instead of their file names. (#144)
- **One home for each setting.** **Combat** groups its settings under Fights, WvW fights and Logs. **Software update** puts the two automatic-update switches together under **Automatic updates**, and **Advanced** keeps only test builds and developer settings. A window's columns are one row with a **Reset** button, and the welcome tour is on **Software update**. (#144)
- **Menus for long choices.** Click keys, **Where Details opens** and where notices show are now a pop-up menu instead of a row of buttons. (#144)
- **Undo instead of "Are you sure?".** Resetting a window's columns, **Use the defaults** and switching profiles happen at once, with an **Undo** button for a few seconds. Removing things still asks first. (#144)
- **Enter and Esc.** In a question, Enter picks the main answer (never a Remove or Reset) and Esc cancels. Both close an open menu. (#144)
- **The hub remembers its page.** It opens where you left it, even after a restart. (#144)
- **Smaller touches.** Pages slide in as you move between them, the **Appearance** sample stays in sight as you scroll, hotkeys have a **Reset** to their default, the window count only shows near the limit, and the **Plugin store** says when it can't be reached, with **Try again**. (#144)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.9 — December 5, 2026

AxiDPS and the arcdps healing stats addon now share healing with each other.

## New

- **Healing with arcdps healing stats users.** With **Share healing and condi damage** on (the default), AxiDPS now also connects to the arcdps healing stats addon's server. Squadmates running that addon show up in your healing tables, and your healing and barrier show up in theirs. Squadmates who run AxiDPS still share exact numbers with each other, and nobody is counted twice. This uses the addon's current format for now, until a shared format is agreed. The [healing guide](https://dps.axi.link/docs/guide/healing/) lists exactly what is sent. (#143)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.8 — December 5, 2026

AxiDPS now tells you when an update is waiting for a game restart.

## Changed

- **Updates say when to restart the game.** A downloaded update now reads "Version *x* is ready: restart the game to install it" in **Software Update**. After **Update now**, the game keeps running the older in-game part until you restart it, so the card shows **Restart the game to finish updating** instead of "Up to date". (#142)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.7 — December 5, 2026

Arrange your tables your way, let clicks through to the game, and find your logs in one place.

## New

- **Move and resize columns.** While you arrange windows, drag a column header sideways to move it, or drag its right edge to resize it. This works in every table, built-in or your own. Each window keeps its own order and widths. **Columns → Reset…** on a table's page puts them back. (#139)
- **Whole-row bars.** **Appearance → Row bars** has a third choice, **Whole row**. It runs the class-colour bar behind the entire row, numbers included, in every table. (#137)
- **Click through windows.** **Windows → Layout → Click through windows**: pick Alt, Ctrl, Shift or two of them together. Clicks, scrolling and hovering then go past AxiDPS's windows to the game. Hold the keys to use a window. Arrange and the hub always take clicks. Off by default. (#138)
- **Where notices show.** **Windows → Notifications → Where notices show** places plugins' notices under the target (as before), at the top right, above the skill bar or above the minimap. A bell on the screen in miniature marks the spot. (#141)
- **Open and choose your log folder.** **Combat & Logs → Log folder** shows the folder your logs really go to. **Open Folder** opens it, and **Choose Folder…** picks another one. (#140)

## Changed

- **Logs have their own folder.** AxiDPS now saves logs in `Documents\Guild Wars 2\axidps\logs`. The `.zevtc` files go in its `zevtc` folder, and AxiDPS's own `.axlog` files go in its `axlog` folder. Nothing goes in arcdps's `arcdps.cbtlogs` any more. If Elite Insights or a log uploader watches `arcdps.cbtlogs`, point it at `axidps\logs` instead, or at `axidps\logs\zevtc` for tools that don't look in subfolders. Logs you already have stay where they are and still show among past fights. AxiBridge v3.35.0 finds the new folders by itself. (#140)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.6 — December 5, 2026

The overlay no longer grows by gigabytes over a long session in developer mode.

## Fixed

- **Overlay memory kept growing in developer mode.** Developer mode also started the overlay's developer-tools server, which keeps a copy of every live update the overlay shows. In WvW that added up to about 9 GB an hour. The developer tools are now their own **Developer tools** switch under **Developer mode**, off by default. With it off, the overlay stays around 700 MB. Turn it on only while you're debugging a plugin; memory still grows while it's on. (#136)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.5 — December 5, 2026

AxiBridge opens AxiDPS fights faster again.

## Fixed

- **AxiBridge re-analysed every AxiDPS fight.** Each `.axlog` AxiDPS saves carries the fight's finished stats so AxiBridge doesn't have to work them out again. Since AxiBridge v3.29.0 it ignored them, because AxiDPS was saving them in an older format. AxiDPS now saves them in the format AxiBridge reads. Stats were always right; fights recorded from this version on just load faster. Older `.zevtc` logs are unchanged and still open everywhere. (#135)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.4 — December 4, 2026

WvW windows can stay out of the way when you're not in WvW.

## New

- **Only in WvW.** Every window's page in the hub (**Windows**, then the window) has an **Only in WvW** switch under **Show on screen**. Turned on, the window shows only on WvW maps and in Armistice Bastion, and hides everywhere else. It still shows while you arrange windows. For plugin authors: a window with `"wvw": true` in its manifest starts with the switch on. (#134)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.3 — December 4, 2026

Back-to-back WvW fights now get a log each, instead of being saved together in one long log.

## Fixed

- **Several WvW fights saved as one log.** A fight only ended once every squad member had left combat. In a big squad someone nearly always still is, or is hitting a guard, so one evening's 16 fights could end up in 8 logs. A WvW fight now ends 30 s after your squad last hit, or was hit by, an enemy player, and the next enemy starts a new log. No fight was ever lost, just joined to the next. (#133)

## New

- **End when enemies stop.** On the hub's **Combat & Logs** page: how long after the last enemy hit a WvW fight ends (Off, or 5 to 120 s; 30 by default). With **WvW guards and NPCs** on, the default, hitting guards counts as fighting too; turn it off to split fights at the enemy players only. Off keeps the old behaviour. (#133)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.2 — December 4, 2026

Logs go back to arcdps's folder, where uploaders look, and store screenshots can be seen full size.

## New

- **Store screenshots.** A plugin's page in the **Plugin Store** shows one screenshot large, with ‹ › arrows to step through the rest and small ones below to pick from. Press the large one to see it full size; Esc or a click outside closes it. (#132)

## Fixed

- **Logs are back in arcdps's folder.** Since v1.2.0 your fight logs (`.zevtc`) went to a new `Guild Wars 2\axidps\logs` folder, so Elite Insights and uploaders watching arcdps's folder didn't see them. They now go to `Guild Wars 2\addons\arcdps\arcdps.cbtlogs` again. Only AxiDPS's own `.axlog` files stay in `axidps\logs`. Logs saved by v1.2.0 and v1.2.1 still show in Past fights. A folder you chose in the hub still gets both. (#131)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.1 — December 4, 2026

Two fixes: AxiDPS starts with the game again after an AxiOM update on Linux, and bars windows stop repeating the damage.

## Fixed

- **AxiDPS didn't start with the game after an AxiOM update (Linux).** When AxiOM updated AxiDPS, the game kept looking for the old copy AxiOM had just deleted, so AxiDPS (and your custom cursors) didn't start until you opened it from AxiOM once. It now finds the new copy by itself. If AxiDPS didn't start for you after updating to v1.2.0, open it from AxiOM once and this won't happen again. (#129)
- **Bars windows showed the damage twice.** With Damage, DPS and Damage (% share) as columns, a bar read `245k (483/s, 245k (85%))`. It now reads `245k (483/s, 85%)`: a number already on the bar isn't repeated. (#129)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.2.0 — December 4, 2026

Row bars for every theme, every stat on a bars window, and fight logs in their own folder.

## New

- **Row bars for every theme.** Under **Appearance → Windows**, **Row bars** picks the class-colour bar behind each player: **Full** fills the row behind the name, **Line** draws a thin line under it. Each theme keeps its own choice, so Terminal can have full bars while Glass keeps its line. The Appearance sample shows the style you'll get. (#127)
- **Bars show every column.** A custom window shown as **Bars** puts all its columns on the bar, as arcdps does: Damage, DPS and Damage % read `278.9k (9,891/s, 20%)`. (#127)
- **Your squad is saved with each fight.** The `.axlog` beside each log now records who was in the squad, their subgroup and role over time, ready checks, your target and players' stats, along with the fight's results. AxiBridge uses these to find your commander even when nobody has the commander tag, and to show a fight without analysing it again. (#122, #125, #126)

## Changed

- **Fight logs have their own folder.** AxiDPS now saves fights to `Documents\Guild Wars 2\axidps\logs` instead of arcdps's log folder. Point Elite Insights or your log uploader at the new folder. Fights already saved in arcdps's folder still show in Past fights. A folder you set in Options still wins. If you also run arcdps, it keeps saving its own logs to its own folder. (#124)

## Fixed

- **Boon icons cut in half in narrow columns.** Dragging a boon generation column narrow pushed the icon past the cell edge. The icon now always shows whole. (#127)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.7 — December 3, 2026

Fight reports name your commander again.

## Fixed

- **"Unknown" commander in fight reports.** Logs often had no commander in them, so tools that read them, such as AxiBridge's Discord and web reports, showed "Unknown". The commander's tag was dropped when they went out of view or you changed maps, and since December 1 the tag was no longer marked as the commander's. Logs now keep the tag, and your squad's commander is marked from the squad roster. Logs recorded before this update stay as they are. (#121)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.6 — December 3, 2026

Fights end when they should again in busy WvW squads.

## Fixed

- **Fights that never ended.** If a squad member went out of view, logged off or left the squad while still in combat, the fight waited for them to leave combat, which never happened. The fight then ran on for many minutes, the meter stayed "in combat", and the log covered several fights at once. Players who leave now stop holding the fight open, and it ends when the rest of the squad is out of combat. (#119)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.5 — December 3, 2026

Install updates without leaving the game, colour your boon table from red to green, and column resizing that works in game.

## New

- **Update now.** When an update is waiting for the game to close, Software Update in the hub now offers **Update now** if the new version works with the in-game part that's already loaded. It asks first: the fight in progress is split in two and the overlay disappears for a few seconds. The in-game part updates the next time you start the game. (#110)
- **Percentages from red to green.** Custom tables have a new **Percentages** option under Advanced: **Plain** (the default) or **Red to green**, which colours boon uptime, generation and other percentage columns by their value, like arcdps. The colours follow your theme and stay readable on it. (#118)
- **For plugin authors:** the `wvw` feed now has your carried supply (`you.supply`) and your team's tactic cooldowns (`objectives[].tactics`). Plugins can show boon and condition icons with `axidps.buffIcon` and `axidps.BUFFS`, like `specIcon` for classes. The plugin API reference is now split into pages, one for each area. (#112, #111, #113)

## Fixed

- **Resizing table columns.** Dragging a column's edge in a custom table, such as the boon table, did nothing in game: the grips were drawn outside the window. They now sit on the header edges and resize the column. (#117)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.4 — December 3, 2026

Windows that grow upwards, column header alignment, a resizable Fights window, and a WvW option to skip logs of small skirmishes.

## New

- **Rows that grow up.** On a window's page, under Size, **Rows grow** can now be **Up**: the window keeps its bottom edge in place and grows upwards, like arcdps. Down is still the default. A joined window grows up only when every table in it is set to Up. (#109)
- **Column header alignment.** Appearance → Titles has a new **Column headers** choice: Left, Centre or Right (the default, as before). The Name column stays on the left. (#109)
- **Resize the Fights window.** The Fights window now has **Width** and **Height** controls like the tables, so it can sit beside your other windows. With a fixed height the list stays open and fills the window. (#109)
- **Enemies for a log.** On Combat & Logs, set how many enemy players a WvW fight needs before AxiDPS saves a log, from 1 to 50, like arcdps. Only enemies your squad actually fought count, not everyone in view. It's Off by default, and it doesn't apply outside WvW. A smaller fight still shows in the live meter; it just isn't saved. (#108)
- **For plugin authors:** the basic `wvw` feed now includes the current matchup without an API key: `you` (your team, colour and world) and `worlds` (each colour's world id). See the plugin API docs. (#107)

## Changed

- **Drag windows by their title bar** is now on by default for new installs. If you already use AxiDPS, your setting stays as it is; turn it on under Windows → Advanced. (#109)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.3 — December 3, 2026

Marker Packs trails no longer cover your character, pack icons are sharper, and Tag Colours' Size leaves the squad panel's tag alone.

## New

- **Trails clear around your character.** Trails that plugins draw in the world (a marker pack's paths, say) fade out within about 2 metres of your character, so they don't cover it. It's on by default; turn it off in the hub under Appearance → Game world → **Clear trails around your character**. (#88)

## Fixed

- **Sharper marker pack icons.** Big pack icons such as banners were blurry and jagged, and icons drawn small shimmered. They're now kept at higher resolution and drawn smoothly at any size. (#88)
- **Tag Colours' Size and the squad panel.** With Size above 100%, the commander tag in the corner of the squad panel grew too. Now only tags in the world grow; the squad panel's tag keeps the game's size. (#91)
- **Turning on your own copy of a store plugin.** If you had a sideloaded copy of a store plugin, its store entry only offered **Replace mine**, so there was no way to turn your copy on. It now has **Open** as well. (#89)
- **Sideloaded plugin windows.** The DEV badge on a sideloaded plugin's window made the window wider. It no longer changes the window's size. (#90)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.2 — December 2, 2026

Plugins that store files or draw in the game world work again, so Marker Packs can install packs and show markers.

## Fixed

- **Plugins that store files or draw markers.** Plugins couldn't save files, download, or draw icons and trails in the game world: their requests got no answer. In Marker Packs this kept the Install buttons greyed out and showed no markers. They work now. (#87)
- **For plugin authors:** the store can now show hidden plugins and preview versions to testers only. Testers are listed in the registry with their dev key, and `axidps plugin dev-key` says whether you're one. See "Store testers" in the permissions docs. (#86)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.1 — December 2, 2026

The screen picture on the hub's Windows page is easier to read, and plugin windows can open their plugin's page in the hub.

## Fixed

- **Windows page screen picture.** Out of combat, small windows showed as thin slivers with their names cut off, and one near the bottom edge could stick out of the picture. Every window is now drawn big enough for its name and stays inside the screen. (#84)
- **For plugin authors:** `axidps.window.toggle` with the id of one of your hub pages now opens the hub on your plugin's page, so a window can send players to a browser or editor there (where text fields take typed keys). See the plugin API docs. (#85)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.1.0 — December 2, 2026

A new hub: a sidebar with a page for every area, window and plugin, and a search for any setting. Plus fights that survive a short pause, a Barrier (BPS) column, profile codes you can share, and the tour now ends in Arrange.

## New

- **A new hub.** The Windows, Plugins and Options tabs are now one sidebar. Windows, Appearance (with a live sample meter), Profiles and the Plugin Store sit at the top. Each installed plugin has its own page with its switch, updates, windows, settings, hotkeys and what it can see. Hotkeys, Combat & Logs, Notifications, Accounts, Other Addons and Software Update are under General. Back and forward buttons move between pages, and Arrange is a click away from any of them. (#77)
- **Search settings.** Type in the box at the top of the sidebar to find any setting, window, hotkey, plugin or store plugin. Press Enter or click a result to go to its page, where the setting lights up. (#77)
- **Fights survive a short pause.** When the squad leaves combat, a fight now waits 5 seconds for it to come back before ending, so one fight doesn't get split into two logs. Set the wait from 0 to 30 seconds with **Keep a fight going** on the hub's Combat & Logs page; 0 ends the fight at once, like arcdps. (#79)
- **Barrier (BPS) column.** Your own windows can show barrier given, with barrier per second in brackets. (#79)
- **Share profiles.** On the Profiles page, Export copies a profile as a text code, and Import adds one from your clipboard as a new profile, its custom windows included. (#79)
- **More see-through windows.** Window opacity now goes down to 20%. (#79)
- **The tour ends in Arrange.** The welcome tour runs a little slower and finishes in Arrange, so you can put your windows where you want them right away. It only counts as seen once it finishes or you skip it, and existing players see the new tour once. (#79)

## Fixed

- **Breakdown after a waypoint.** Waypointing or zoning wiped the player breakdown in Details. It now keeps showing the last fight until the next one has numbers. (#81)
- **Joining windows.** Windows only join when their edges touch or overlap, not when they're just snapped next to each other. With **Drag windows by their title bar** on, you can pull a table out of a joined window by its title bar without opening Arrange. (#79)
- **Copied windows.** A copy of a window keeps the original's header, footer, width and fight setting. Removing a custom window removes it from every profile. (#79)
- **Empty rows.** With "Keep every row" on, empty rows are now blank instead of having a dashed outline. (#79)
- **Your cape in a crowd.** In a big stack, your cape could blink out of your character outline. It now stays.
- **For plugin authors:** text fields on a plugin's hub page now take typed keys; manifests can set a short `summary` for the sidebar; and the live feed has `held_detail` and `held_ms` for the last fight's breakdown. See the plugin API docs. (#77, #80, #81)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.29 — December 2, 2026

Logs keep your squadmates' condition damage on siege and structures, and the character outline stays on you in a stack.

## Fixed

- **Condition damage on siege and structures in logs.** Squadmates running AxiDPS share their exact condition damage with you. When it landed on gates, walls or siege, your logs could drop it, so in those fights their condition damage could show up far lower in the log than on your meter. Your logs now keep it all, with any damage that can't be matched to a target listed under "Unmatched target". Gate hits are also shared in a way other players can match more often. (#78)
- **Character outline in a stack.** In a WvW blob, your character outline could also draw on a player standing next to you. It now stays on your character only.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.28 — December 2, 2026

Boon table columns are easier to resize, and boon icon headers are bigger.

## Fixed

- **Resizing columns.** In your own table windows, the column edge was hard to grab and stopped following the mouse at the window's edge. Each header now has a divider you can grab that lights up on hover, and the column follows the mouse all the way. Resize with the windows unlocked as usual, not while arranging them, where a drag moves the whole window. (#76)
- **Boon icon headers.** The boon icons in column headers were tiny, especially with compact rows. They're bigger now. (#76)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.27 — December 2, 2026

Your character outline stays on while you're mounted.

## Fixed

- **Character outline on mounts.** On a mount, the outline could vanish when zoomed out, flicker while leaping, or only cover part of your character after remounting. It now stays on your whole character, mounted or not.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.26 — December 2, 2026

Plugins can read their own files and your logs again.

## Fixed

- **Plugins reading files and logs.** Plugins couldn't read files they had saved or fetch your arcdps logs, so features built on them quietly did nothing, such as the Install button in Marker Packs. Both work now. (#75)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.25 — December 2, 2026

Plugins that use your GW2 API key load without review, and plugins can follow WvW objectives live.

## New

- **GW2 API plugins without the wait.** A plugin that reads your account through the GW2 API now works as soon as you enable it, without waiting for verification. It still only gets a limited key that lasts an hour, with just the API permissions shown on its card, never your key itself. (#70)
- **For plugin authors:** a new basic `wvw` permission and event, with who owns each WvW objective on your map and when it flipped, straight from the game with no GW2 API delay. Pop-up windows can also place themselves anywhere on screen (`axidps.window.place`). See the plugin docs. (#70, #72)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.24 — December 2, 2026

arcdps-style damage % and boon bars, commanders in your logs, and several API keys.

## New

- **Damage % share.** Turn on **Damage % share** for the Meter (hub, Windows, Meter) and each damage cell shows its share of the squad's damage, as in arcdps: `1.2M (9%)`. With My subgroup only, it's the share of your subgroup. Custom windows get two new stats for it: **Damage (% share)** and **Damage (DPS, % share)**, which shows `1.2M (9.8k, 9%)`. (#68)
- **Boon bars.** A custom window's boon cells can sit on coloured uptime bars, as in arcdps's boon table: set **Boon cells** to **Bars** in its settings. (#66)
- **Several GW2 API keys.** Options holds a list of named keys instead of one. Plugins get the key for the account you're playing. Your existing key moves into the list. (#64)
- **For plugin authors:** plugins can draw icons and trails in the game world (`axidps.world.layer`), hotkeys can pass the key through to the game (`passThrough`), and the `game` event now has your character name and shard. See the plugin docs. (#62, #65)

## Fixed

- **Commanders in logs.** A commander who tagged up before a fight now shows in that fight's log, so log tools such as AxiBridge can see who was commanding. Logs saved before this version can't be fixed. (#67)
- **Fights window options.** Hiding the Fights window's title bar or turning on its see-through background now survives a restart. (#63)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.23 — December 2, 2026

Redrawn boon and condition icons, and a new files permission for plugins.

## New

- **Plugins can keep files.** A plugin with the new `files` permission gets its own folder on your PC, up to 1 GB. It can download files from its approved `network` hosts into it, or ask you to pick a file, and read them back. It can't touch anything else on disk. The permission shows as "Downloads and keeps files on your PC (up to 1 GB)", and when you uninstall the plugin you are offered to delete its folder, with its size shown. Plugin authors: see `axidps.files` in the plugin docs.

## Changed

- **Redrawn boon and condition icons.** The Details window now uses the sharper boon and condition icons from the gw2-class-icons 0.4.0 set, drawn as SVGs and kept in their proper proportions. Superspeed keeps its game icon. (#61)

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.22 — December 1, 2026

Custom windows can now be an arcdps-style boon table, and sideloaded plugins are marked so you can't miss them.

## New

- **Subgroup rows.** A custom window's **Each row is** setting has two new choices. **A subgroup** shows one row per subgroup: fight stats are added up, boon uptime is averaged over the subgroup's players and generation is summed. **Both** shows each subgroup's row with its players listed under it, ranked within their subgroup.
- **Boon icons as headers.** The new **Boon headers** setting shows each boon column's icon in place of its short name (`Mgt`, `Qck`). Boons windows now show the icon beside each boon's name too.
- **Shorter names.** **Name length** cuts player names to 1 to 12 letters, or leaves them in full.
- **Column widths.** Drag the right edge of any column header in the window, Name included, to make it wider or narrower. The width scales with the text size and compact mode. **Reset widths** in the window's settings goes back to the usual sizes.
- **Up to 16 columns.** A custom window can now have 16 columns, so all 13 squad boons fit. **+ Every boon's uptime** in the column picker adds the ones not shown yet.

## Changed

- **Sideloaded plugins are marked loudly.** A plugin loaded with a developer pass (developer mode only) now has an orange border, a striped title bar and a `DEV · SIDELOADED` badge. The hub shows it on the plugin's row and page and counts sideloaded plugins in its header, and the log notes it. Store plugins look as before.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.21 — December 1, 2026

Fixes for the Cursors plugin and for a crash at login on some computers.

## Fixed

- **Cursors no longer flicker back to the game's.** With the Cursors plugin on, the cursor you picked kept switching back to the game's own cursor for a moment, often while moving the mouse or when the game rebuilt its cursor. AxiDPS now also swaps the cursor the game gives its window, and never lets the game's cursor through while it works out which cursor is which. (#56)
- **No more launcher crash at login.** On some computers the Guild Wars 2 launcher loads `d3d11.dll` and unloads it again a moment later. AxiDPS was still starting up inside it, so the launcher crashed as soon as AxiDPS was installed. AxiDPS now stays loaded until the game closes.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.20 — December 1, 2026

New columns for custom windows, and barrier per second in the Healing window.

## New

- **Avoided strikes as columns.** Custom windows can now show **Block**, **Evade**, **Miss**, **Invuln** and **Intr'd** columns: how many strikes on each player were blocked, evaded, missed (the attacker was blinded) or hit invulnerability, and how many times the player was interrupted. Before, these were only in Details. Find them under **+ Add a column**.
- **Barrier per second.** The Healing window has a new **Barrier per second** switch in its settings (hub, Windows tab) that adds a **BPS** column after HPS. BPS can also be added to custom windows.
- Plugins get the new stats as `blocked`, `evaded`, `missed`, `invulned`, `interrupted` and `bps`.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.19 — December 1, 2026

A fix for the welcome tour on wide screens.

## Fixed

- **Welcome tour on ultrawide screens.** On screens wider than 2048 pixels, a window on the far right (like Support) never appeared during the tour; only its caption did. It now comes out where the tour can show it, then goes back to its own place when the tour ends.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.18 — December 1, 2026

A welcome tour for new installs.

## New

- **Welcome tour.** The first time you're in the world after installing AxiDPS, the AxiDPS logo opens in the middle of the screen and the main windows come out of it one at a time, each with a line on what it shows. The logo then moves to the AxiDPS button's place at the top left. **Esc** or a click skips it. It plays once; to see it again, open the hub's **Options → Windows** and click **Show it again** next to Welcome tour.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.17 — November 30, 2026

AxiDPS gets out of the way of your map.

## Fixed

- **Windows hide when you open the world map.** AxiDPS windows stayed on top of the map and caught your clicks. They now hide while the map is open and come back when you close it. The hub stays if it's open, and nothing hides while you're arranging windows. Turn it off in **Options → Hide with the world map** if you'd rather keep them.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.16 — November 30, 2026

Squad mates out of range keep their subgroup.

## Fixed

- **Subgroup moves reach plugins even when you're far away.** If a squad mate out of range moved to another subgroup or left the squad, plugins like Stab Watch kept them in their old group. They now follow the move wherever they are.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.15 — November 30, 2026

Commander tags that stay put, and a choice of log folder.

## Fixed

- **Commander tags no longer vanish.** Plugins like Tag Compass lost the commander a few seconds after they tagged up, and squad mates standing still dropped out of the position feed. Both now stay until you actually change maps.
- **Marking the commander no longer untags them.** Putting another marker on the commander kept the marker but forgot they were the commander.

## Improved

- **No log when you only fought what you don't count.** In WvW and Armistice Bastion, if your squad only hit gadgets or NPCs you've switched off, no log is saved. A fight with an enemy player in it is saved in full, as before.
- **Choose where logs go.** **Options → Counting and logs** has a Logs section: copy a folder's path, then press **Paste folder**. AxiDPS makes the folder if needed and uses it straight away. **Use default** goes back to the arcdps.cbtlogs folder. On Windows, the tray's **Open fight logs folder** opens the folder in use.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.14 — November 30, 2026

Change AxiDPS's own keys.

## Improved

- **Move AxiDPS's keys.** If another addon already uses Alt+Shift+M, H or L, change them in **Options → Hotkeys**: click **Set** beside open the hub, hide the overlay or move windows, then press the new key. The axidps button at the top of the screen still opens the hub with a click, whatever key you pick.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.13 — November 30, 2026

Sharper class icons in plugins.

## Improved

- **Sharp class icons for plugins.** Plugins can now draw class icons as vector images, so they stay crisp at any size instead of blurring when shown large. **Death Recap** uses them for the icon on its card.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.12 — November 30, 2026

Plugins can now pop up a card in the middle of the screen for a moment.

## New

- **Pop-up windows for plugins.** A plugin can show a short-lived card near the top-middle of the screen, then hide it again. Clicks pass straight through to the game, and it steps aside while the hub, Arrange or the world map is open. Each one has an on/off switch in the **Windows** tab. The first plugin to use it is **Death Recap**, in the Plugins tab: when you go down, it shows what hit you.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.11 — November 30, 2026

A fix for Guild Wars 2 crashing at start when DXVK is installed on Windows.

## Fixed

- **No more crash at start with DXVK on Windows.** With DXVK in the game folder (its `dxgi.dll`, and its `d3d11.dll` loaded by Nexus), the game crashed a few seconds after it opened, every time. AxiDPS used to make a small test device of its own to find where to draw the overlay, and on this setup that crashed. It now draws through the game's own display setup, so it no longer makes that test device.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.10 — November 30, 2026

Healing sharing gets its own address, and shared heals now follow the sender's combat.

## Changed

- **A new home for healing sharing.** AxiDPS now shares healing through `relay.axi.link`. Older versions keep working and still see everyone; nothing to set up.

## Fixed

- **Shared heals count only while the sender is in combat.** Like the healing addon, AxiDPS now stops counting a squadmate's shared heals once they leave combat, and starts again when they re-enter. Heals topped up out of combat no longer pad the numbers.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.9 — November 30, 2026

Tidier windows: a one-line Healing footer, a little room under every table, and a setting for corner rounding.

## Changed

- **The Healing footer is one line again.** The second "Sharing: …" line is gone. A small mark at the right of the footer reads **Sharing**, or **Sharing +2** when two squadmates are sharing, with a light: green when connected, grey when idle, red while reconnecting. Hover it to see who's sharing. Turning the footer off hides the mark too.
- **Room under the rows.** Table windows leave a little space below their last row, so a window with its footer turned off doesn't end right on the last name.
- **A tidier Plugins tab.** A tag filter in the side column narrows the list (click a tag again to clear it). Rows are slimmer and end in a chevron that opens the plugin's page, where Turn off, Remove and Reload now live. An update shows the version you have and the new one.

## Added

- **Corners**, in Options → Look: Theme's, Square, Slight, Round or Rounder. The blurred background behind each window follows it. Picking a theme goes back to that theme's own corners.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.8 — November 30, 2026

A new look for the plugin store: every plugin gets its own page.

## Added

- **A page for every plugin.** Click a plugin in the Plugins tab to open its page: its README from the plugin's repo, screenshots, how far AxiDPS trusts it, what it can do and which sites it talks to. **Back** or Esc returns to the list where you left it.
- **A tidier plugin list.** Each plugin is a row with a thumbnail (or its icon), the author, a one-line description and its trust, and the version and main button on the right.
- READMEs and pictures come from the plugin's repo at the exact version the store lists. AxiDPS checks each file against the signed store index before showing it, and keeps a copy so it isn't fetched again.

## For plugin authors

- Add `"thumbnail"` and up to 6 `"screenshots"` to your plugin's entry in axidps-plugins, as paths in your repo. Your README.md shows on the page, with images from your repo. See https://github.com/darkharasho/axidps-plugins/blob/main/docs/publishing.md#store-page-thumbnail-screenshots-and-readme

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.7 — November 30, 2026

More for plugins: hotkeys, notices and sounds, squad roles and the ready check, your current target, and GW2 API access without handing out your key.

## Added

- **Hotkeys for plugins.** A new page, Options → Hotkeys, lists AxiDPS's own keys and the hotkeys of every running plugin. **Set** waits for the next key you press and **Clear** unbinds it. A key belongs to one hotkey at a time, and a plugin only hears its own keys.
- **Plugin notices and sounds.** Plugins can show a short notice at the top of the screen, with the plugin's name on it, and play a sound. The Plugins tab has switches for **Plugin notices** and **Plugin sounds**, plus a **Sound volume** slider.
- **Copying from plugins.** A plugin can put text on your clipboard, but only right after you click in its window.
- **Your GW2 API key, kept by AxiDPS.** Save it once in Options → GW2 API key. Plugins that ask for the new **GW2 API** permission get a short-lived token limited to the API permissions they list on their card, and never your key itself.

## For plugin authors

- **`game` permission:** works for any plugin. It gives the map and mode, whether you're in the world, map open, typing, in combat, your mount, the UI size and scale, and the screen size. It gives no positions.
- **Squad roles and the ready check:** the squad feed's rows now include each member's role (commander, lieutenant, member, invited, applied) and their ready-check answer, with the ready check itself on top.
- **Your current target:** the combat feed sends a `target` event when your target changes.
- **Hotkeys:** a manifest can list up to 8 `hotkeys` with an optional default key. A press arrives as a `hotkey` event.
- **Notices, sounds and copying:** `axidps.toast(text, kind)`, `axidps.sound(name)` and `axidps.copy(text)` need no permission. `axidps.sound` plays a built-in tone or a 16-bit WAV from the plugin's folder.
- **Channels:** a manifest can list up to 8 named `channels`. `axidps.send(channel, data)` reaches every other plugin that lists the same channel.
- **GW2 API tokens:** `gw2api` is a deeper permission. The manifest lists the scopes the plugin uses, and `axidps.gw2api.token()` returns a one-hour subtoken limited to them.
- Each is covered in the plugin docs: https://github.com/darkharasho/axidps/tree/main/docs/plugins

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.6 — November 30, 2026

A fix for the action camera.

## Fixed

- **Scrolling in action camera moves the camera again.** With the action camera on, the mouse wheel could scroll an AxiDPS list under the middle of the screen instead of zooming the camera. AxiDPS now leaves the mouse to the game whenever the game hides the cursor.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.5 — November 29, 2026

Switches for arcdps, its plugins and Nexus, and clearer word when AxiDPS can't set itself up in the game.

## Added

- **Turn arcdps, its plugins or Nexus off from the hub.** Options → arcdps & Nexus lists arcdps and every arcdps plugin in your game folder, each with a switch, plus Nexus when it's installed. Switching one off takes effect the next time you start the game. Nothing is deleted, and uninstalling AxiDPS turns everything back on.

## Fixed

- **AxiDPS follows the game folder you actually play from.** If Guild Wars 2 runs from a different folder than the one AxiDPS set up, it moves itself there once the game closes, and puts the old folder back as it was.
- **AxiDPS tells you when it isn't working in the game.** If the game runs without AxiDPS loaded, or AxiDPS stops reaching the overlay, the tray shows it at the top of its menu and Windows shows a notification. The tray also gets **Open app log**.
- **The installer says what setting up the game folder did,** for example that the game was running or the folder needs administrator access, instead of leaving it unsaid.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.4 — November 29, 2026

A simpler fight picker in the hub.

## Changed

- **The hub's fight picker is just the selector.** It shows the fight you're looking at, with buttons to step to an older or newer one, like the top of the Fights window. The list of fights is in the Fights window.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.3 — November 29, 2026

Fixes for a stuck overlay, the AxiDPS button on scaled screens, and a tidier fight list.

## Fixed

- **The overlay recovers by itself if it crashes.** A rare bug in the browser engine AxiDPS draws with could freeze the overlay: its windows stayed on screen, but nothing in them responded until you restarted the game. The overlay now restarts on its own after a moment.
- **The AxiDPS button no longer sits on top of the game's icons** when Guild Wars 2's "Use DPI Scaling" option is on. AxiDPS now takes that scaling into account when it places its button and keeps its windows clear of the game's UI.

## Changed

- **Past fights are from this session only.** The fight picker lists the fights since you started the game, not every fight from earlier days.
- **A shorter fight list in the hub.** It shows Live and your newest five fights. **All fights** opens the Fights window with the full list, which now scrolls.
- **More options for the Fights window.** You can hide its title bar or make its background see-through, as you can for plugin windows.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.2 — November 29, 2026

A fix for the overlay not showing up in game for some players.

## Fixed

- **The overlay now shows without other tools running.** Guild Wars 2 only shares its game state (MumbleLink) when another program has set it up first, which Blish HUD, TacO, Nexus or Mumble usually do. Without one of them, AxiDPS never saw that you were in a map, so its windows stayed hidden. AxiDPS now sets MumbleLink up itself.
- **A backstop.** If MumbleLink still isn't there, the overlay shows once you've been in a map for 10 seconds.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.1 — November 29, 2026

AxiDPS now tells you when another addon gets in the way of one of its features, and can switch that addon off for you.

## What's new

- **Addon clash notes.** If Commander Tag Accessibility or arcdps Player Outline is running while AxiDPS's matching feature is on, the hub shows a note saying which addon is clashing.
- **Turn it off.** The note has a **Turn it off** button. Nothing changes while you play: the other addon is switched off the next time you start the game. Changed your mind? **Undo** cancels it before you restart.
- **Getting it back.** AxiDPS renames the other addon's file to end in `.axidps-off`. To use that addon again, rename the file back, or reinstall the addon.

## Get it

AxiDPS updates itself. You can also install it from **AxiOM**, or download it from https://dps.axi.link.

Version v1.0.0 — November 29, 2026

AxiDPS 1.0 is out, and open to everyone: a live combat meter, log recorder and plugin overlay for Guild Wars 2, built for WvW squads.

## What you get

- **A live meter over the game.** Damage, support, defense, healing and barrier, a fight summary, a damage timeline and per-player details with boons, in windows you place yourself. Build your own windows from any stats you pick.
- **Logs with no setup.** Every fight is saved as a standard `.zevtc` log in the arcdps log folder, so Elite Insights and your uploaders pick it up as they already do.
- **Healing built in.** Healing and barrier come included, and squadmates running AxiDPS can share theirs with each other.
- **Plugins.** Install windows from the in-game store, or write your own in HTML and JavaScript. Each runs in a sandbox with only the permissions you allow.
- **Linux and Steam Deck.** Runs under Proton as an AppImage, with the same meter, logs and plugins as Windows.
- **Your own cursors.** Swap the game's mouse cursors for your own, or bring over a Custom Cursors setup in one click.

## Good to know

- AxiDPS is built for WvW. It records on other maps too, but doesn't detect PvE bosses yet, so keep arcdps for raid, strike and fractal logs for now.
- It updates itself. Stable installs only get stable releases; turn on **Test builds** in the hub's Options > Updates to try pre-releases.

## Get it

Install it from **AxiOM**, or download it from https://dps.axi.link. The guide is at https://dps.axi.link/docs/guide/.
