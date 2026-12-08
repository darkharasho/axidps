# Cursor sets Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Cursors page's per-cursor picking with whole cursor sets: pick a set and every game cursor it names changes at once.

**Architecture:** The `axidps-cursors` crate learns the 24 cursor names and the 29-id table, reads any folder or pack as a set by file name, and turns `{set, colour, size}` into the same per-id DLL entries as today. The overlay host's `Cursors` keeps owning files, decoding and the shared file. The plugin page saves `{set, colours, size, recent}` and only ever sends a pick. The shm wire and DLL are unchanged.

**Tech Stack:** Rust (`axidps-cursors`, `axidps-overlay`), plain browser JS (plugin page, SDK, hub), `node --test`, `cargo test`.

**Spec:** `docs/superpowers/specs/2026-12-08-cursor-sets-design.md`

## Global Constraints

- The shm wire (`axidps_overlay_shm::cursors`, `VERSION = 1`) and the DLL don't change.
- The `cursors` permission stays built-in only (`plugin-host.js` `hasCursors`).
- No pack manifest change; packs keep their `cursors` list.
- The 24 names, in this order: Pointer, Attack, Interact, Talk, Inspect, Spirit, Friendly, Interact off, Text, Resize left-right, Resize up-down, Resize diagonal NE-SW, Resize diagonal NW-SE, Hand, Grab, Grab off, Target, Target off, Spirit blue, Rotate, Rotate friendly, Split, Brush, Dropper.
- Name matching ignores letter case, the extension, spaces, hyphens and underscores.
- Sizes: `SIZES = [32, 48, 64, 96, 128]`, default 48 (already in `lib.rs`).
- `recent` holds at most 7 set ids, newest first, and never `game`.
- The collapsed gallery shows at most 8 cards.
- Set ids: `game`, a plugin id, or `folder:<folder name>`.
- UI text is sentence case. The product is "AxiDPS". Reuse the hub's CSS variables and controls.
- The game's own cursor pictures (local reference copies) are never committed. The id table may be.
- Cargo runs at low priority: `nice -n 19 cargo …` with `CARGO_BUILD_JOBS=6`.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never write the owner's real name; use `darkharasho`.

## Review Focus

1. **A player whose pack is turned off or removed** keeps their saved `set`. The game's own cursors show, and the set comes back by itself when the pack returns. Test: Task 6 `pick_of_missing_set_writes_no_entries` and Task 8 `gallery: a missing chosen set is not shown`.
2. **Two files in one set that normalise to the same name** (`Attack.cur` and `attack.png`) must not fight. The first in list order wins: manifest order for packs, sorted file name for folders. Test: Task 1 `first_file_wins_a_name`.
3. **Re-importing Custom Cursors** replaces the "Custom Cursors" set rather than piling up `(2)` copies. Test: Task 5 `import_twice_replaces_the_set`.
4. **Migrating twice**, for example after the page reloads mid-way, must not create "My cursors (2)". The page saves `set` straight after the report, and migration only runs while `set` is absent. Test: Task 8 `needsMigration`.
5. **A set folder with odd files** (subfolders, `.txt`, a damaged `.cur`): the odd files are skipped, and a damaged matched file falls back to the game's cursor for that name with a problem, not a crash. Test: Task 3 `damaged_file_is_a_problem_not_a_crash`.

---

## File structure

`crates/axidps-cursors/src/`:

| File | Responsibility |
|---|---|
| `names.rs` (new) | The 24 names, the id table, name normalising, and reading a list of file names as a set's cursors and pointer colours. |
| `sets.rs` (new) | The sets on this install (game, packs, own folders), the folder stamp, and turning a set + colour + size into DLL entries. |
| `migrate.rs` (new) | Old per-id `choices` → a set (an exact pack, or a new "My cursors" folder). |
| `image.rs` | + `encode_cur`. |
| `choice.rs` | Keeps `parse` (for migration). `entries` becomes the single-file `entry()` helper. |
| `folder.rs` | `list`/`list_pack` → `thumb()` helper, + `add_folder` (copy a picked folder in) and `unique_dir`. |
| `import.rs` | Writes into the "Custom Cursors" set folder. |
| `host.rs` | The new page protocol and state. |

Overlay glue: `apps/axidps-overlay/src/main.rs` (folder picker for "Add your own"), `page/plugin-host.js` (message checks, "Get more"), `page/ui.js` (`openStore` env hook), `sdk/axidps.js` (`axidps.cursors.*`).

Plugin page: `apps/axidps-overlay/plugins/axidps.cursors/` `model.js` (pure), `cursors.js` (DOM), `cursors.html`, `axidps-plugin.json`.

Docs: `docs/guide/cursors.md` and `docs/plugins/README.md` ("Cursor packs").

---

### Task 1: Names, the id table and reading a set's files

**Files:**
- Create: `crates/axidps-cursors/src/names.rs`
- Modify: `crates/axidps-cursors/src/lib.rs` (add `pub mod names;`)

**Interfaces:**
- Produces:
  - `pub const NAMES: [&str; 24]`, in the Global Constraints order.
  - `pub const TABLE: [(u64, usize); 29]`: game cursor id → index into `NAMES`, rows in the spec table's order.
  - `pub fn name_of(id: u64) -> Option<&'static str>`
  - `pub fn norm(s: &str) -> String`: lowercase, the extension dropped, and spaces, `-` and `_` removed.
  - `pub fn match_name(stem: &str) -> Option<usize>`
  - `pub struct Colour { pub key: String, pub label: String, pub file: usize }`. `file` is an index into the input list.
  - `pub struct SetFiles { pub cursors: [Option<usize>; 24], pub colours: Vec<Colour>, pub pointer_only: bool }`. `cursors[0]` is the default colour's file.
  - `pub fn read_set(files: &[String]) -> SetFiles`. `files` are names or pack-relative paths; only the last path part counts.
  - `impl SetFiles { pub fn covers(&self) -> usize }`: the number of names with a file.

- [ ] **Step 1: Write the failing tests** in `names.rs` `mod tests`:

```rust
#[test] fn table_has_29_ids_and_every_name() {
    assert_eq!(TABLE.len(), 29);
    for i in 0..24 { assert!(TABLE.iter().any(|&(_, n)| n == i), "{}", NAMES[i]); }
    assert_eq!(name_of(0x3806be9f46cb78b7), Some("Pointer"));
    assert_eq!(name_of(0xe62b1c2c6b83ba83), Some("Resize left-right"));
    assert_eq!(name_of(0x65788bf3833ea81a), Some("Dropper"));
    assert_eq!(name_of(1), None);
}
#[test] fn names_match_loosely() {
    assert_eq!(match_name("InteractOff.cur"), Some(7));
    assert_eq!(match_name("interact-off.png"), Some(7));
    assert_eq!(match_name("Resize_diagonal_NE-SW"), Some(11));
    assert_eq!(match_name("Ring White"), None);
}
#[test] fn named_set_with_colours() {
    let f: Vec<String> = ["cursors/Attack.cur", "cursors/Pointer.cur", "cursors/Pointer white.cur",
        "cursors/Pointer blue.cur", "cursors/readme.cur"].map(String::from).into();
    let s = read_set(&f);
    assert!(!s.pointer_only);
    assert_eq!(s.cursors[1], Some(0));
    assert_eq!(s.cursors[0], Some(1));
    assert_eq!(s.colours.iter().map(|c| (c.key.as_str(), c.label.as_str(), c.file)).collect::<Vec<_>>(),
        [("standard", "Standard", 1), ("white", "White", 2), ("blue", "Blue", 3)]);
    assert_eq!(s.covers(), 2);
}
#[test] fn colours_without_a_plain_pointer() {
    let s = read_set(&["Pointer white.cur".into(), "Attack.cur".into()]);
    assert_eq!(s.colours[0].key, "white");
    assert_eq!(s.cursors[0], Some(0));
}
#[test] fn pointer_only_set() {
    let s = read_set(&["Ring White.cur".into(), "Ring Gold.cur".into()]);
    assert!(s.pointer_only);
    assert_eq!(s.colours.iter().map(|c| (c.key.as_str(), c.label.as_str())).collect::<Vec<_>>(),
        [("ringwhite", "Ring White"), ("ringgold", "Ring Gold")]);
    assert_eq!(s.cursors[0], Some(0));
    assert_eq!(s.covers(), 1);
}
#[test] fn first_file_wins_a_name() {
    let s = read_set(&["Attack.cur".into(), "attack.png".into()]);
    assert_eq!(s.cursors[1], Some(0));
}
#[test] fn empty_set() {
    let s = read_set(&[]);
    assert!(s.colours.is_empty() && s.cursors.iter().all(Option::is_none) && s.covers() == 0);
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `nice -n 19 cargo test -p axidps-cursors names`
Expected: compile errors (module missing).

- [ ] **Step 3: Implement `names.rs`.** The rules:
  - A `Pointer <word>` stem (norm starts with `pointer` and is longer) is a colour with key `norm(word)` and label `<word>` with its first letter in capitals.
  - The plain `Pointer` file is key `standard`, label `Standard`, and comes first.
  - Other colours keep their list order.
  - Pointer-only applies when no file matches any of the 24 names and none is a `Pointer <word>`. Then every file is a colour, with key `norm(stem)` and label the stem as written.
  - Files with a duplicate colour key are dropped.
  - The table hex values are copied verbatim from the spec.

- [ ] **Step 4: Run the tests and make sure they pass**

Run: `nice -n 19 cargo test -p axidps-cursors names`
Expected: 7 passed.

- [ ] **Step 5: Commit**

```bash
git add crates/axidps-cursors/src/names.rs crates/axidps-cursors/src/lib.rs
git commit -m "Cursors: the 24 cursor names, the game id table and reading a set's files"
```

---

### Task 2: Writing a .cur, and one file to one entry

**Files:**
- Modify: `crates/axidps-cursors/src/image.rs`, `crates/axidps-cursors/src/choice.rs`

**Interfaces:**
- Produces:
  - `pub fn encode_cur(img: &Image) -> Vec<u8>`: one 32 bpp entry with the image's hotspot and an all-zero AND mask. It reuses the shape of the test helpers `cur`/`dib32`; move them out of `#[cfg(test)]` as private helpers.
  - `pub fn entry(id: u64, path: &Path, size: u32, hotspot: Option<(u32, u32)>) -> Result<Entry, String>` in `choice.rs`. It holds the body of today's per-choice loop: read, decode by `cursor_ext`, `pick`, `scale`, clamp the hotspot. The errors are `"not a cursor file"`, `"file missing"`, or the decode error.
  - `choice::entries` is deleted. Its callers move to `sets::entries` (Task 3).

- [ ] **Step 1: Write the failing tests**

```rust
// image.rs tests
#[test] fn encode_cur_round_trips() {
    let img = Image { w: 3, h: 2, hot_x: 2, hot_y: 1, bgra: (0..24).collect() };
    let back = decode(&encode_cur(&img), "cur").unwrap();
    assert_eq!(back, vec![img]);
}
// choice.rs tests (replace missing_file_falls_back and the other entries() tests)
#[test] fn entry_scales_and_keeps_or_overrides_the_hotspot() {
    let d = tempfile::tempdir().unwrap();
    write_cur(d.path(), "a.cur", 32, (2, 2));
    let e = entry(1, &d.path().join("a.cur"), 48, None).unwrap();
    assert_eq!((e.id, e.w, e.h, e.hot_x, e.hot_y), (1, 48, 48, 3, 3));
    assert_eq!(entry(1, &d.path().join("a.cur"), 48, Some((99, 5))).unwrap().hot_x, 47);
    assert_eq!(entry(1, &d.path().join("gone.cur"), 48, None).unwrap_err(), "file missing");
    assert_eq!(entry(1, &d.path().join("a.txt"), 48, None).unwrap_err(), "not a cursor file");
}
```

- [ ] **Step 2: Run them and watch them fail.** Run: `nice -n 19 cargo test -p axidps-cursors -- encode_cur entry_` (they don't compile yet).
- [ ] **Step 3: Implement both functions and remove `choice::entries` with its tests.** `parse` and `Choice` stay.
- [ ] **Step 4: Run** `nice -n 19 cargo test -p axidps-cursors`. Expected: everything passes except `host.rs` tests that call `entries`. Mark those `#[ignore]` with `// Task 6` until Task 6 rewrites them.
- [ ] **Step 5: Commit** with the message "Cursors: write .cur files; one file to one DLL entry".

---

### Task 3: The sets on this install, and a pick to DLL entries

**Files:**
- Create: `crates/axidps-cursors/src/sets.rs`
- Modify: `crates/axidps-cursors/src/lib.rs`, `crates/axidps-cursors/src/folder.rs`

**Interfaces:**
- Consumes: `names::read_set`, `names::TABLE`, `choice::entry`, `pack::Pack`.
- Produces:
  - `pub enum Kind { Game, Pack, Folder }`
  - `pub struct Set { pub id: String, pub name: String, pub kind: Kind, pub files: Vec<(String, PathBuf)>, pub read: names::SetFiles }`. `files` uses the manifest order for packs and a sorted listing for folders.
  - `pub fn list(cursors_dir: &Path, packs: &[Pack]) -> Vec<Set>`. Game's own comes first, then packs in the given order, then each subfolder of `cursors_dir` sorted by name. The folder sets take `.cur`/`.png` files only and skip subfolders, and their id is `folder:<name>`. Loose files directly in `cursors_dir` are not a set.
  - `pub fn stamp(cursors_dir: &Path) -> Option<SystemTime>`: the latest mtime of `cursors_dir` and its direct subfolders.
  - `impl Set { pub fn colour<'a>(&'a self, key: Option<&str>) -> Option<&'a names::Colour> }`: the named colour, else the first.
  - `pub fn entries(set: &Set, colour: Option<&str>, size: u32) -> (Vec<Entry>, BTreeMap<u64, String>)`. For each `TABLE` row it takes the file for that name. Pointer rows use the chosen colour's file. It calls `choice::entry(id, path, size, None)`. Rows with no file are skipped. An error goes into problems keyed by id. Game's own gives no entries.
  - `folder.rs`: `pub fn thumb(path: &Path, side: u32) -> Result<String, String>` (a PNG data URL of the image picked for `side`, scaled). `list`/`list_pack`/`FileInfo` are deleted once Task 6 no longer uses them; for now they stay.

- [ ] **Step 1: Write the failing tests** in `sets.rs` (use `image::tests::{cur, dib32}` to write files):

```rust
#[test] fn lists_game_packs_then_folders() {
    // cursors_dir has: loose.cur, "Zed/Attack.cur", "Alpha/Pointer.cur", "Alpha/notes.txt", "Alpha/sub/Talk.cur"
    // one pack p.x "Pack X" with cursors/Attack.cur
    let ids: Vec<_> = list(&dir, &[pack]).iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids, ["game", "p.x", "folder:Alpha", "folder:Zed"]);
    let alpha = &list(&dir, &[pack])[2];
    assert_eq!(alpha.files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Pointer.cur"]);
    assert_eq!(alpha.name, "Alpha");
}
#[test] fn entries_fill_every_id_sharing_a_name() {
    // folder set with Pointer.cur, Pointer white.cur (different pixels), Resize left-right.cur
    let (es, problems) = entries(&set, Some("white"), 48);
    let ids: Vec<u64> = es.iter().map(|e| e.id).collect();
    assert_eq!(ids, [0x64ee0a1310ad472b, 0x0f5a70cd968590c8, 0x3806be9f46cb78b7, 0x8c7e288f86c7eae1, 0xe62b1c2c6b83ba83]);
    assert!(problems.is_empty());
    // the three pointer entries carry the white file's pixels, not the plain one's
}
#[test] fn unknown_colour_falls_back_to_the_first() { /* entries(&set, Some("nope"), 48) uses Pointer.cur */ }
#[test] fn game_set_has_no_entries() { assert!(entries(&list(&dir, &[])[0], None, 48).0.is_empty()); }
#[test] fn damaged_file_is_a_problem_not_a_crash() {
    // folder set with Attack.cur = b"garbage"
    let (es, problems) = entries(&set, None, 48);
    assert!(es.is_empty());
    assert!(problems.contains_key(&0xc61bf5c62d2e6dd8));
}
#[test] fn stamp_changes_when_a_set_folder_changes() {
    // stamp, sleep 10 ms, write a file into an existing subfolder, set its mtime later with
    // std::fs::File::set_modified, stamp again: different
}
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p axidps-cursors sets`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement `sets.rs` and `folder::thumb`.**
- [ ] **Step 4: Run** `nice -n 19 cargo test -p axidps-cursors`. Expected: PASS (ignored host tests stay ignored).
- [ ] **Step 5: Commit** with the message "Cursors: list the cursor sets and turn a pick into DLL entries".

---

### Task 4: Adding your own folder, and moving old choices over

**Files:**
- Create: `crates/axidps-cursors/src/migrate.rs`
- Modify: `crates/axidps-cursors/src/folder.rs`, `crates/axidps-cursors/src/lib.rs`

**Interfaces:**
- Consumes: `sets::{Set, list}`, `names::{TABLE, NAMES, name_of}`, `choice::{parse, Choice}`, `image::{decode, pick, scale, encode_cur}`.
- Produces:
  - `folder::unique_dir(parent: &Path, name: &str) -> PathBuf`: `name`, else `name (2)`, `name (3)`, and so on, for the first one that doesn't exist.
  - `folder::add_folder(src: &Path, cursors_dir: &Path) -> Result<String, String>`. It copies every `.cur`/`.png` directly inside `src` into `unique_dir(cursors_dir, <src folder name>)` and returns the new folder's name. It fails with `"no .cur or .png files in that folder"`, and creates nothing, when there is nothing to copy. A `src` already inside `cursors_dir` returns its own name without copying.
  - `pub struct Migrated { pub set: String, pub colour: Option<String>, pub size: u32 }`
  - `pub fn migrate(choices: &Value, sets: &[Set], cursors_dir: &Path) -> Result<Migrated, String>`:
    - `size` is the most common size among the choices. A tie goes to the earliest in `SIZES`. With no choices it is `DEFAULT_SIZE`.
    - **Exact pack:** a pack set and colour are exact when, for every `TABLE` id, the pack's file for that id (by `sets::entries` logic, but paths only) equals the choice's `(plugin, file)`. "Absent" must match "absent". No choice may carry a `hotspot`, and no choice may name an id outside `TABLE`. Packs are tried in list order and colours in order; the first exact one wins.
    - **Otherwise:** a new folder `unique_dir(cursors_dir, "My cursors")`. For each `NAMES` entry, the first `TABLE` id that has a choice gives the file. It is copied as `<Name>.<ext>`. A choice with a `hotspot` is instead decoded, picked and scaled to its size, given that hotspot, and written with `encode_cur` as `<Name>.cur`. Unreadable files are skipped. The result is `folder:<folder name>` with colour `Some("standard")` when a Pointer file was written.
    - If no choice names a `TABLE` id: `Migrated { set: "game", colour: None, size }`, and no folder is created.
    - Pack files are read from the `Set.files` paths. Folder choices (no `plugin`) are read from `cursors_dir.join(file)`.

- [ ] **Step 1: Write the failing tests** in `migrate.rs`:

```rust
#[test] fn exact_pack_becomes_the_set() {
    // pack p.x lists cursors/Pointer.cur, cursors/Pointer white.cur, cursors/Attack.cur
    // choices: every Pointer id -> {plugin:"p.x", file:"cursors/Pointer white.cur", size:64},
    //          attack id -> {plugin:"p.x", file:"cursors/Attack.cur", size:64}
    assert_eq!(migrate(&choices, &sets, &dir).unwrap(),
        Migrated { set: "p.x".into(), colour: Some("white".into()), size: 64 });
    assert!(!dir.join("My cursors").exists());
}
#[test] fn one_pointer_from_a_pack_is_not_the_whole_pack() {
    // choices: only the 64ee… pointer id -> p.x Pointer white
    let m = migrate(&choices, &sets, &dir).unwrap();
    assert_eq!(m.set, "folder:My cursors");
    assert!(dir.join("My cursors/Pointer.cur").is_file());
    assert!(!dir.join("My cursors/Attack.cur").exists());
}
#[test] fn hotspot_is_baked_into_a_cur() {
    // folder choice {file:"a.png", size:48, hotspot:[5,6]} on the attack id
    migrate(&choices, &sets, &dir).unwrap();
    let img = &decode(&std::fs::read(dir.join("My cursors/Attack.cur")).unwrap(), "cur").unwrap()[0];
    assert_eq!((img.w, img.hot_x, img.hot_y), (48, 5, 6));
}
#[test] fn most_common_size_and_first_id_wins_a_name() { /* two Inspect ids with different files: 374f… wins */ }
#[test] fn unknown_ids_only_gives_game() { /* choices only on id 0000000000000001 -> set "game", no folder */ }
#[test] fn second_migration_gets_a_new_folder() { /* run twice -> "folder:My cursors (2)" */ }
// folder.rs
#[test] fn add_folder_copies_cursor_files_only() { /* src has a.cur, b.txt, sub/c.cur -> cursors_dir/src-name/a.cur only */ }
#[test] fn add_folder_name_clash_and_empty() { /* second add -> "Name (2)"; empty src -> Err, nothing created */ }
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p axidps-cursors -- migrate add_folder`. Expected: FAIL.
- [ ] **Step 3: Implement `migrate.rs`, `unique_dir` and `add_folder`.**
- [ ] **Step 4: Run** `nice -n 19 cargo test -p axidps-cursors`. Expected: PASS.
- [ ] **Step 5: Commit** with the message "Cursors: add a folder as a set; move old per-cursor choices to a set".

---

### Task 5: Custom Cursors import makes a set

**Files:**
- Modify: `crates/axidps-cursors/src/import.rs`

**Interfaces:**
- Consumes: `names::name_of`, `image::encode_cur`, `folder::unique_dir`.
- Produces: `pub struct Report { pub set: String, pub size: u32, pub copied: Vec<String>, pub skipped: Vec<String> }`. `choices` is removed.
  - `pub fn import(game_dir: &Path, cursors_dir: &Path) -> Result<Report, String>`
  - The target is `cursors_dir/Custom Cursors/`. Existing `.cur`/`.png` files in it are deleted first, so a re-import replaces the set. Other files are left alone.
  - Each Custom Cursors entry is matched by its preview picture to an id (as today), then by `name_of`. An id not in the table is skipped with `"<file>: a cursor AxiDPS doesn't know yet"`.
  - The first entry for a name wins.
  - With a non-zero hotspot, the file is written as `<Name>.cur` through decode, pick, scale to the snapped size, the hotspot scaled from Custom Cursors' `width` to the snapped size, then `encode_cur`. Otherwise the file is copied as `<Name>.<ext>`.
  - `size` is the most common snapped size (the same tie rule as migrate).
  - `set` is `"folder:Custom Cursors"`.
  - `copy_in` is no longer needed; delete it.

- [ ] **Step 1: Rewrite the tests.** Keep the existing `game()` fixture, but compute the preview pixels so ids 11 and 22 hash to two `TABLE` ids. Add a third preview that hashes to an unknown id. A table id can't be hashed backwards, so add `#[cfg(test)] pub(crate) static TEST_TABLE_EXTRA: Mutex<Vec<(u64, usize)>>` in `names.rs`, which `name_of` also checks under `cfg(test)`. The fixture registers its two computed ids as Attack and Talk.

```rust
#[test] fn import_makes_the_custom_cursors_set() {
    let r = import(g.path(), &dir).unwrap();
    assert_eq!(r.set, "folder:Custom Cursors");
    assert!(dir.join("Custom Cursors/Attack.cur").is_file());
    let talk = &decode(&std::fs::read(dir.join("Custom Cursors/Talk.cur")).unwrap(), "cur").unwrap()[0];
    assert_eq!((talk.w, talk.hot_x, talk.hot_y), (48, 5, 6)); // 50 px, hotspot 5,6 -> snapped 48
    assert!(r.skipped.iter().any(|s| s.contains("doesn't know yet")));
    assert!(r.skipped.iter().any(|s| s.contains("file missing")));
}
#[test] fn import_twice_replaces_the_set() {
    import(g.path(), &dir).unwrap();
    std::fs::write(dir.join("Custom Cursors/Old.cur"), b"x").unwrap();
    import(g.path(), &dir).unwrap();
    assert!(!dir.join("Custom Cursors/Old.cur").exists());
    assert!(!dir.join("Custom Cursors (2)").exists());
}
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p axidps-cursors import`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `nice -n 19 cargo test -p axidps-cursors`. Expected: PASS.
- [ ] **Step 5: Commit** with the message "Cursors: Custom Cursors import makes a Custom Cursors set".

---

### Task 6: The host speaks sets

**Files:**
- Modify: `crates/axidps-cursors/src/host.rs` (rewrite the module doc and tests), `crates/axidps-cursors/src/folder.rs` (delete `list`, `list_pack` and `FileInfo` if unused)

**Interfaces:**
- Consumes: Tasks 1–5.
- Produces the page → host messages (the `cursors` value):
  - `{"pick": {"set": "<id>", "colour": "<key>" | null, "size": 48}}` applies straight away.
  - `{"migrate": {<old choices>}}` runs `migrate::migrate`. The report is `{"migrated": {"set", "colour", "size"}}` or `{"error": "…"}`.
  - `{"action": "import" | "open" | "refresh"}` work as today. The import report is `{"imported": {"set", "size", "copied", "skipped"}}` or `{"error": "…"}`. "open" now opens the cursors folder and creates it if needed.
  - `pub fn add_folder(&mut self, src: &Path, now_ms: u64) -> String` is called by main.rs (Task 7) and returns the state. The report is `{"added": "folder:<name>"}` or `{"error": "…"}`.
- Produces the host → page state:

```json
{"sets": [{"id", "name", "kind": "game"|"pack"|"folder", "covers": 24, "pointerOnly": false,
           "colours": 6, "card": ["<thumb>", "<thumb>", "<thumb>"]}],
 "chosen": {"id", "colours": [{"key", "label", "thumb"}], "colour": "<key>"|null,
            "cursors": [{"name", "thumb", "own": true}]},
 "game": ["<thumb>" | null, ...24],
 "problems": {"<name>": "file missing"}, "cc": {"found", "enabled"}, "report": null}
```

  - `card` holds the Pointer (the default colour), Attack and Talk at 32 px. A name the set lacks uses the game's thumb (`null` when unseen).
  - `chosen.cursors` lists all 24 names in order at 64 px. `own: false` and the game's thumb are used where the set has no file.
  - `chosen` is `null` when the picked set doesn't exist. Then no entries are written, and `pick` is still remembered, so the set comes back when its pack does.
  - `game[i]` is the 32 px thumb of the first `TABLE` id for name `i` that's been seen.
  - Thumbs are cached per `(set id, file path)` and rebuilt on relist.
- Relist happens when `sets::stamp` changes (checked each `FOLDER_CHECK_MS`) and on `set_packs`.
- An id the DLL reports that isn't in `TABLE` is logged once per session with `println!("cursors: unknown game cursor {:016x}", id)`.

- [ ] **Step 1: Rewrite the host tests.** Delete the ignored ones from Task 2.

```rust
#[test] fn pick_writes_entries_for_every_id_of_the_set() {
    // folder set "Mine" with Attack.cur; on_page({"pick":{"set":"folder:Mine","colour":null,"size":64}})
    // wire::read(&shm(&t), now) -> entries for c61bf5c62d2e6dd8 only, 64x64
    // state.chosen.id == "folder:Mine", state.chosen.cursors[1].own == true, [2].own == false
}
#[test] fn pick_of_missing_set_writes_no_entries() {
    // pick folder:Gone -> wire::read count 0, state.chosen == null; then create Gone/Attack.cur,
    // tick past FOLDER_CHECK_MS -> entries appear without another pick
}
#[test] fn sets_in_state() { /* game first; a pack from set_packs; covers/pointerOnly/colours */ }
#[test] fn migrate_reports_and_picks_nothing_itself() { /* report.migrated.set; wire unchanged until a pick */ }
#[test] fn add_folder_reports_the_new_set() { /* report.added == "folder:<name>"; the set appears in sets */ }
#[test] fn import_reports_the_set() { /* report.imported.set == "folder:Custom Cursors" */ }
#[test] fn seen_cursors_fill_game_pictures() { /* write_seen one TABLE id -> game[i] is a data URL, others null */ }
```

- [ ] **Step 2: Run** `nice -n 19 cargo test -p axidps-cursors host`. Expected: FAIL.
- [ ] **Step 3: Implement.** The `Cursors` fields change:
  - `choices: Value` becomes `pick: Option<(String, Option<String>, u32)>`.
  - `files`/`pack_files` become `sets: Vec<sets::Set>` plus a thumb cache.
  - Add `logged_unknown: HashSet<u64>`.
- [ ] **Step 4: Run** `nice -n 19 cargo test -p axidps-cursors && nice -n 19 cargo clippy -p axidps-cursors -- -D warnings`. Expected: PASS, no warnings.
- [ ] **Step 5: Commit** with the message "Cursors host: pick a set; migrate, add and import report sets".

---

### Task 7: Overlay glue: folder picker, message checks, SDK, Get more

**Files:**
- Modify: `apps/axidps-overlay/src/main.rs` (the cursors block near line 1623, plus a picker like `log_dir_choose` near line 1823)
- Modify: `apps/axidps-overlay/page/plugin-host.js` (the `case "cursors"` checks near line 907 and the forwarding near line 2142)
- Modify: `apps/axidps-overlay/page/ui.js` (the `env` object near line 6702)
- Modify: `apps/axidps-overlay/sdk/axidps.js` (`cursors:` near line 682)
- Test: `apps/axidps-overlay/sdk/axidps.test.js`, `apps/axidps-overlay/page/plugin-host.test.js`

**Interfaces:**
- Consumes: Task 6 messages and `Cursors::add_folder`.
- Produces the SDK (built-in plugins only):
  - `axidps.cursors.pick({set, colour, size})` posts `{type: "cursors", pick: {set: String, colour: String|null, size: Number}}`.
  - `axidps.cursors.migrate(choices)` posts `{migrate: choices}`.
  - `axidps.cursors.add()` posts `{action: "add"}`.
  - `axidps.cursors.more()` posts `{action: "more"}`.
  - `import()`, `openFolder()` and `refresh()` stay. `set(choices)` is removed.
- `plugin-host.js` accepts exactly one of `pick` / `migrate` / `action`:
  - `pick`: `set` is a string of 1–200 characters, `colour` is a string or null, and `size` is a number.
  - `migrate`: a plain object within `MAX_SETTINGS`.
  - `action`: one of `import | open | refresh | add | more`.
  - `more` is not sent to the host. It calls `env.openStore("cursors")`. Everything else is forwarded as `{cursors: {…}}`.
- `ui.js` env: `openStore: sec => { saved.storeSection = sec; save(); hubGo(<the hub window>, "store"); }`. Use the same path `hubFind` uses for "Get more cursors".
- `main.rs`: a `cursors` message `{action: "add"}` is taken out before `on_page`, while a click is allowed (`notify::copy_allowed`, as for the log folder). It opens `rfd::FileDialog::new().set_title("Folder of cursors").pick_folder()` on a thread. When a folder comes back, it calls `c.add_folder(&p, now)` and sends the state with `axidps.cursors(...)`. A closed picker does nothing.

- [ ] **Step 1: Write the failing tests**

```js
// sdk/axidps.test.js — replace "cursors posts choices and actions…"
test("cursors posts picks, migrations and actions", () => {
  sdk.cursors.pick({ set: "p.x", colour: "white", size: 64 });
  assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", pick: { set: "p.x", colour: "white", size: 64 } });
  sdk.cursors.migrate({ "0000000000000001": { file: "a.cur" } });
  assert.deepStrictEqual(last().migrate, { "0000000000000001": { file: "a.cur" } });
  for (const [fn, action] of [["import", "import"], ["openFolder", "open"], ["refresh", "refresh"], ["add", "add"], ["more", "more"]]) {
    sdk.cursors[fn](); assert.deepStrictEqual(last(), { axidps: 1, type: "cursors", action });
  }
  assert.strictEqual(sdk.cursors.set, undefined);
});
// page/plugin-host.test.js
test("cursors messages: pick, migrate and actions are checked; more opens the store", () => {
  // valid({type:"cursors", pick:{set:"game", colour:null, size:48}}) true
  // valid with both pick and action -> false; pick.set "" -> false; action "nope" -> false
  // dispatch {action:"more"} from axidps.cursors -> env.openStore called with "cursors", toHost not called
  // dispatch {pick:…} -> toHost got {"cursors":{"pick":…}}
});
```

- [ ] **Step 2: Run** `node --test apps/axidps-overlay/sdk/axidps.test.js apps/axidps-overlay/page/plugin-host.test.js`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement the JS parts, then the `main.rs` picker.**
- [ ] **Step 4: Verify.**

Run: `node --test apps/axidps-overlay/page/*.test.js apps/axidps-overlay/sdk/*.test.js` and `cd apps/axidps-overlay && nice -n 19 cargo build && nice -n 19 cargo clippy -- -D warnings`.
Expected: all pass, and it builds with no warnings.

- [ ] **Step 5: Commit** with the message "Overlay: cursor set picks, Add your own folder picker, Get more from the page".

---

### Task 8: The page model

**Files:**
- Rewrite: `apps/axidps-overlay/plugins/axidps.cursors/model.js`, `apps/axidps-overlay/plugins/axidps.cursors/model.test.js`

**Interfaces:**
- Consumes: the Task 6 state shape.
- Produces `cursorsModel` (a global and `module.exports`):
  - `SIZES`, `DEFAULT_SIZE`, `MAX_CARDS = 8`, `MAX_RECENT = 7`.
  - `settingsOf(raw) -> {set, colours, size, recent, choices, imported}`. It cleans the saved settings: a bad size becomes 48; colours must be an object of strings; recent is an array of strings capped at 7. `choices` and `imported` are kept untouched.
  - `needsMigration(s) -> bool`: `s.set` is absent and `choices` has at least one key.
  - `shouldAutoImport(s, state) -> bool`: `state.cc.found`, not `s.imported`, `s.set` absent, and no choices.
  - `withPick(s, setId) -> s'`: sets `set`, and puts `setId` at the front of `recent` (except `"game"`), deduplicated and capped. `colours` is kept.
  - `withColour(s, key) -> s'`: `colours[s.set] = key`.
  - `cardLine(set) -> string`:
    - `game`: "The standard cursors".
    - `pointerOnly`: "Pointer only".
    - `folder`: "Your files · N of 24".
    - `covers === 24`: "All 24 cursors".
    - Otherwise "N of 24 cursors".
    - Add " · K colours" when `colours > 1`.
  - `gallery(sets, shownRecent, chosen, opts) -> [set]`, where `opts = {all: bool, query: string}`.
    - With a query: every set whose name contains it (case-insensitive), with Game's own first and the rest by name.
    - With `all`: Game's own, then the rest by name.
    - Otherwise: Game's own, then the `shownRecent` ids that exist, up to 8 cards. If `chosen` exists and isn't among them, it replaces the last card (or is added when there's room).
  - `colourLine(chosen) -> string`:
    - `game`: "The game's pointer".
    - One colour: "This set has one pointer".
    - Otherwise "<label> · K colours in this set".
  - `badge(set) -> "All 24" | "N of 24"`

- [ ] **Step 1: Write the failing tests** in `model.test.js`:

```js
const sets = [{ id: "game", name: "Game's own", kind: "game", covers: 0, pointerOnly: false, colours: 1 },
  { id: "p.t", name: "Tyria cursors", kind: "pack", covers: 24, pointerOnly: false, colours: 6 },
  { id: "p.r", name: "Ring cursors", kind: "pack", covers: 1, pointerOnly: true, colours: 4 },
  { id: "folder:Mine", name: "Mine", kind: "folder", covers: 9, pointerOnly: false, colours: 1 },
  ...Array.from({ length: 10 }, (_, i) => ({ id: "p." + i, name: "Pack " + i, kind: "pack", covers: 22, pointerOnly: false, colours: 1 }))];
const ids = l => l.map(s => s.id);

test("settingsOf cleans bad values and keeps old choices", () => {
  assert.deepStrictEqual(M.settingsOf({ size: 50, recent: "x", choices: { a: 1 } }),
    { set: null, colours: {}, size: 48, recent: [], choices: { a: 1 }, imported: false });
});
test("needsMigration and shouldAutoImport", () => {
  assert.strictEqual(M.needsMigration(M.settingsOf({ choices: { a: {} } })), true);
  assert.strictEqual(M.needsMigration(M.settingsOf({ set: "game", choices: { a: {} } })), false);
  assert.strictEqual(M.shouldAutoImport(M.settingsOf({}), { cc: { found: true } }), true);
  assert.strictEqual(M.shouldAutoImport(M.settingsOf({ set: "game" }), { cc: { found: true } }), false);
});
test("withPick puts the set first in recent, never game, at most 7", () => {
  let s = M.settingsOf({});
  for (const id of ["p.0", "p.1", "p.2", "p.3", "p.4", "p.5", "p.6", "p.7", "p.0", "game"]) s = M.withPick(s, id);
  assert.strictEqual(s.set, "game");
  assert.deepStrictEqual(s.recent, ["p.0", "p.7", "p.6", "p.5", "p.4", "p.3", "p.2"]);
});
test("cardLine", () => {
  assert.deepStrictEqual(sets.slice(0, 4).map(M.cardLine),
    ["The standard cursors", "All 24 cursors · 6 colours", "Pointer only · 4 colours", "Your files · 9 of 24"]);
});
test("gallery: collapsed is game then recent, chosen takes the last place", () => {
  assert.deepStrictEqual(ids(M.gallery(sets, ["p.t", "gone"], "p.t", {})), ["game", "p.t"]);
  const recent = ["p.0", "p.1", "p.2", "p.3", "p.4", "p.5", "p.6"];
  assert.deepStrictEqual(ids(M.gallery(sets, recent, "p.9", {})), ["game", "p.0", "p.1", "p.2", "p.3", "p.4", "p.5", "p.9"]);
  assert.deepStrictEqual(ids(M.gallery(sets, ["p.t"], "folder:Mine", {})), ["game", "p.t", "folder:Mine"]);
});
test("gallery: a missing chosen set is not shown", () => {
  assert.deepStrictEqual(ids(M.gallery(sets, [], "p.gone", {})), ["game"]);
});
test("gallery: all and search sort by name after game", () => {
  assert.deepStrictEqual(ids(M.gallery(sets, [], null, { all: true })).slice(0, 4), ["game", "folder:Mine", "p.0", "p.1"]);
  assert.deepStrictEqual(ids(M.gallery(sets, [], null, { query: "RING" })), ["p.r"]);
  assert.deepStrictEqual(ids(M.gallery(sets, [], null, { query: "zzz" })), []);
});
test("colourLine and badge", () => {
  assert.strictEqual(M.colourLine({ id: "game", colours: [] }), "The game's pointer");
  assert.strictEqual(M.colourLine({ id: "p.x", colours: [{ key: "standard", label: "Standard" }] }), "This set has one pointer");
  assert.strictEqual(M.colourLine({ id: "p.x", colour: "white", colours: [{ key: "standard", label: "Standard" }, { key: "white", label: "White" }] }),
    "White · 2 colours in this set");
  assert.deepStrictEqual([M.badge(sets[1]), M.badge(sets[3])], ["All 24", "9 of 24"]);
});
```

- [ ] **Step 2: Run** `node --test apps/axidps-overlay/plugins/axidps.cursors/model.test.js`. Expected: FAIL.
- [ ] **Step 3: Implement `model.js`.** It loads in the browser as a global and in Node through `module.exports`, as today.
- [ ] **Step 4: Run the same command.** Expected: PASS.
- [ ] **Step 5: Commit** with the message "Cursors page model: settings, recent, gallery order and labels".

---

### Task 9: The page

**Files:**
- Rewrite: `apps/axidps-overlay/plugins/axidps.cursors/cursors.html`, `apps/axidps-overlay/plugins/axidps.cursors/cursors.js`
- Modify: `apps/axidps-overlay/plugins/axidps.cursors/axidps-plugin.json` (`"version": "2.0.0"`, `"description": "pick a cursor set"`)
- Modify: `apps/axidps-overlay/page/ui.js` near line 4469: remove the separate "Get more cursors" row below the page, which is now the page's own button. Keep the `hub-model.js` search entry; it still opens the store directly.
- Modify: `apps/axidps-overlay/page/hub-model.js` SETTINGS: add `["Cursor set", "plugin:axidps.cursors", "", "cursor set pack mouse pointer theme change"]`, plus "Pointer colour" and "Cursor size" with the same page. Check how existing plugin-page entries are written and match them.

**Interfaces:**
- Consumes: Task 7 SDK and Task 8 model.
- Behaviour, top to bottom, with the exact copy from the spec's "The page" section:
  1. **Header:** "Cursors" and "Pick a cursor set, and every cursor in the game changes to match."
  2. **Cursor set:** a heading with a "Search sets" input and the buttons "Add your own" (`axidps.cursors.add()`) and "Get more" (`axidps.cursors.more()`). Then a card gallery from `M.gallery(state.sets, shownRecent, settings.set, {all, query})`:
     - `shownRecent` is a copy of `settings.recent` taken the first time settings arrive. It is not updated on clicks, so cards never move while the player is on the page.
     - Each card shows its three `card` thumbs (a "?" placeholder for null), its name and `M.cardLine`. The chosen card has a check and `border-color: var(--accent)`.
     - "Show all N sets" appears only when there are more than 8 sets; "Show fewer" goes back.
     - When a search finds nothing: `No set called "x". Look in the Marketplace` with the last words as a link to `axidps.cursors.more()`.
  3. **Try it:** six spots (Pointer, Attack, Interact, Talk, Hand, Text) on a dark game-like panel. On hover, an `<img>` of `chosen.cursors[i].thumb` follows the mouse inside the spot, drawn at the chosen size. CSS `cursor: url()` is not used, because Servo support isn't assumed.
  4. **Look:**
     - **Pointer:** swatches for `chosen.colours` (only when there are 2 or more) with the subline `M.colourLine`. Clicking a swatch does `withColour`, saves and picks.
     - **Size:** a slider over `SIZES`, with the pointer shown small and at the chosen size.
  5. **In this set:** a collapsed row "See every cursor", subline "Cursors the set doesn't have stay the game's own", badge `M.badge`. Open, it shows a read-only grid of `chosen.cursors`: each cell has the picture, the name, and the set name or "Game's own" (dimmed when `own` is false).
  6. **More:**
     - "Your own sets": "Sets added from a folder. Name each file after its cursor, like Attack.cur, and it's found automatically", button "Open folder".
     - "Custom Cursors": "Bring over a set from the Custom Cursors addon", button "Import", shown only when `state.cc.found`. Keep the existing "Custom Cursors is also running…" note when `cc.enabled`.
- **Flow:**
  - On the first settings: if `M.needsMigration`, call `axidps.cursors.migrate(choices)`. Otherwise pick `{set: settings.set || "game", colour: colours[set] || null, size}`.
  - On a `migrated`, `imported` or `added` report: `withPick(report set)`, take the size from the report when it has one, save and pick.
  - An `error` report shows in the report line: "Couldn't import: …", "Couldn't add that folder: …" or "Couldn't move your cursors over: …". On a migration error, settle on `set: "game"` so it doesn't retry every load.
  - Auto-import runs when `M.shouldAutoImport`, as today.
  - **Picking a card:** take a snapshot of the settings, then `withPick`, save, pick, and show an in-page toast "Switched to <name>." with an **Undo** button for 6 s. Undo restores the snapshot, saves and picks. Picking a colour or size shows no toast.

- [ ] **Step 1: Build the page.** Every string must match the spec exactly.
- [ ] **Step 2: Update the browser demo's fake state.** `sampleCursors()` in `page/ui.js` (near line 6709) builds today's `{files, game, packs}`. Rewrite it to the Task 6 state shape so the workbench can show the page:
  - 11 sets: Game's own, a full pack, a pointer-only pack with 4 colours, a folder with 9 of 24, and enough packs to pass 8 so "Show all" appears.
  - `chosen` is the full pack with 3 colours.
  - `cc: {found: true, enabled: false}`.
  In the demo there is no host, so a pick changes only the page's own settings; that is enough to check the layout.
- [ ] **Step 3: Check it in the workbench.** Run:

```sh
CARGO_BUILD_JOBS=6 nice -n 19 cargo build -p axidps-app
O=apps/axidps-overlay
target/debug/axidps plugin preview --page $O/page --sdk $O/sdk --plugins $O/plugins
```

  Open the address it prints, pick Page → Cursors, and check:
  - the six sections render in two themes;
  - picking a card gives the toast, and Undo works;
  - "Show all 11 sets" / "Show fewer" work;
  - a search with no match shows the Marketplace line;
  - colour swatches and the size slider respond.
  Expected: no console errors.
- [ ] **Step 4: Run all JS tests.** Run `node --test apps/axidps-overlay/page/*.test.js apps/axidps-overlay/sdk/*.test.js apps/axidps-overlay/plugins/*/*.test.js`. Expected: PASS.
- [ ] **Step 5: Commit** with the message "Cursors page: pick a set, try it, pointer colour and size, Undo".

---

### Task 10: Docs

**Files:**
- Rewrite: `docs/guide/cursors.md`
- Modify: `docs/plugins/README.md` (section "Cursor packs")

- [ ] **Step 1: Rewrite `docs/guide/cursors.md`** to cover:
  - picking a set, with Undo;
  - pointer colours and size;
  - "Your own sets": Add your own, Open folder, the naming rule with all 24 names in a list, `Pointer <word>` for colours, and pointer-only folders;
  - Custom Cursors import, which makes a "Custom Cursors" set;
  - what happens when a set's plugin is turned off or its folder deleted;
  - that existing setups are moved over and nothing is deleted.
  Keep the folder paths already in the file.
- [ ] **Step 2: Update the "Cursor packs" section of `docs/plugins/README.md`:**
  - Name files after the 24 cursors; the matching rule ignores case, spaces, `-` and `_`.
  - `Pointer <word>` adds a pointer colour.
  - A pack where no file matches a name is pointer-only, with each file a colour.
  - No manifest change.
- [ ] **Step 3: Check.** Run `python3 -I tools/public-check` (what CI runs) and `git diff --stat`. Expected: the public check passes.
- [ ] **Step 4: Commit** with the message "Docs: cursor sets".

---

## Finishing

- [ ] Run everything:
  - `nice -n 19 cargo test -p axidps-cursors`
  - `cd apps/axidps-overlay && nice -n 19 cargo test && nice -n 19 cargo clippy -- -D warnings`
  - `node --test apps/axidps-overlay/page/*.test.js apps/axidps-overlay/sdk/*.test.js apps/axidps-overlay/plugins/*/*.test.js`
  Expected: everything passes.
- [ ] Open a PR from a feature branch (never push the work straight to main). The PR text must not contain the real name.
