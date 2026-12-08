//! The 24 cursor names, the game's cursor id table, and reading a list of file names as a
//! set's cursors and pointer colours. Pure: no files are opened.

/// The 24 cursor names a set can cover, in a fixed order. Index 0 is the pointer.
pub const NAMES: [&str; 24] = [
    "Pointer",
    "Attack",
    "Interact",
    "Talk",
    "Inspect",
    "Spirit",
    "Friendly",
    "Interact off",
    "Text",
    "Resize left-right",
    "Resize up-down",
    "Resize diagonal NE-SW",
    "Resize diagonal NW-SE",
    "Hand",
    "Grab",
    "Grab off",
    "Target",
    "Target off",
    "Spirit blue",
    "Rotate",
    "Rotate friendly",
    "Split",
    "Brush",
    "Dropper",
];

/// Game cursor id to an index into [`NAMES`]. Some names have more than one game id.
pub const TABLE: [(u64, usize); 29] = [
    (0x64ee0a1310ad472b, 0), // Pointer; public-check:ok
    (0x0f5a70cd968590c8, 0), // Pointer; public-check:ok
    (0x3806be9f46cb78b7, 0), // Pointer; public-check:ok
    (0xc61bf5c62d2e6dd8, 1), // Attack; public-check:ok
    (0xc3d9512fc058cd50, 2), // Interact; public-check:ok
    (0x9dbd987cdb1de658, 3), // Talk; public-check:ok
    (0x374f02c42f5d4dae, 4), // Inspect; public-check:ok
    (0xce9dcd8c8d1f79d6, 4), // Inspect; public-check:ok
    (0xfce15d230aafad9b, 5), // Spirit; public-check:ok
    (0x52081c68b9837c9b, 6), // Friendly; public-check:ok
    (0x1f432632a79cb891, 7), // Interact off; public-check:ok
    (0x017b197969325416, 8), // Text; public-check:ok
    (0x8c7e288f86c7eae1, 9), // Resize left-right; public-check:ok
    (0xe62b1c2c6b83ba83, 9), // Resize left-right; public-check:ok
    (0x46d9345379eb88d0, 10), // Resize up-down; public-check:ok
    (0xf357748950ff6400, 10), // Resize up-down; public-check:ok
    (0x85621d6bfbbebbf9, 11), // Resize diagonal NE-SW; public-check:ok
    (0x2434298d898e1e0b, 12), // Resize diagonal NW-SE; public-check:ok
    (0xb7c29d80eda0e1c8, 13), // Hand; public-check:ok
    (0xfc0cdda62157dce6, 14), // Grab; public-check:ok
    (0x7c0dfbee4d037f70, 15), // Grab off; public-check:ok
    (0x6abd9409acb2cd74, 16), // Target; public-check:ok
    (0xe2a2c6039199d13a, 17), // Target off; public-check:ok
    (0x529949a89a54c2b5, 18), // Spirit blue; public-check:ok
    (0xba0dac23fbe4e9b7, 19), // Rotate; public-check:ok
    (0x2243550f0a206bc6, 20), // Rotate friendly; public-check:ok
    (0xdd335997ef270f6f, 21), // Split; public-check:ok
    (0x1ff47adae94a662c, 22), // Brush; public-check:ok
    (0x65788bf3833ea81a, 23), // Dropper; public-check:ok
];

/// Extra (id, name index) pairs for tests that need ids we can compute (ids are one-way hashes).
#[cfg(test)]
pub(crate) static TEST_TABLE_EXTRA: std::sync::Mutex<Vec<(u64, usize)>> = std::sync::Mutex::new(Vec::new());

/// The name for a game cursor id, or None for an id we don't know.
pub fn name_of(id: u64) -> Option<&'static str> {
    #[cfg(test)]
    if let Some(&(_, n)) = TEST_TABLE_EXTRA.lock().unwrap().iter().find(|&&(i, _)| i == id) {
        return Some(NAMES[n]);
    }
    TABLE.iter().find(|&&(i, _)| i == id).map(|&(_, n)| NAMES[n])
}

/// The file name without folders and without a `.cur` or `.png` extension.
fn stem(path: &str) -> &str {
    let last = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let lower = last.to_ascii_lowercase();
    if lower.ends_with(".cur") || lower.ends_with(".png") {
        &last[..last.len() - 4]
    } else {
        last
    }
}

/// Lowercase, extension dropped, spaces, `-` and `_` removed.
pub fn norm(s: &str) -> String {
    stem(s)
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The index into [`NAMES`] a file stem matches, ignoring case, extension, spaces, `-` and `_`.
pub fn match_name(stem: &str) -> Option<usize> {
    let n = norm(stem);
    NAMES.iter().position(|name| norm(name) == n)
}

/// One pointer colour of a set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colour {
    pub key: String,
    pub label: String,
    /// An index into the list given to [`read_set`].
    pub file: usize,
}

/// What a list of files gives a set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetFiles {
    /// Per name, the index of its file in the input list. `[0]` is the default colour's file.
    pub cursors: [Option<usize>; 24],
    /// The pointer colours, `standard` first when there is a plain pointer.
    pub colours: Vec<Colour>,
    /// True when no file is a known name or a `Pointer <word>`: every file is then a colour.
    pub pointer_only: bool,
}

impl SetFiles {
    /// How many of the 24 names have a file.
    pub fn covers(&self) -> usize {
        self.cursors.iter().flatten().count()
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Reads file names (or pack-relative paths; only the last part counts) as a set. The first
/// file wins a name or a colour key that two files share.
pub fn read_set(files: &[String]) -> SetFiles {
    let mut cursors = [None; 24];
    let mut standard: Option<usize> = None;
    let mut others: Vec<Colour> = Vec::new();
    let mut matched = false;
    for (i, f) in files.iter().enumerate() {
        let st = stem(f);
        if let Some(n) = match_name(st) {
            matched = true;
            if cursors[n].is_none() {
                cursors[n] = Some(i);
            }
            if n == 0 && standard.is_none() {
                standard = Some(i);
            }
            continue;
        }
        let key = norm(st);
        if key.len() > "pointer".len() && key.starts_with("pointer") {
            matched = true;
            // The word as written: after "Pointer" and any separators.
            let word = st[7.min(st.len())..].trim_start_matches([' ', '-', '_']);
            if !others.iter().any(|c| c.key == key["pointer".len()..]) {
                others.push(Colour {
                    key: key["pointer".len()..].to_string(),
                    label: capitalise(word),
                    file: i,
                });
            }
        }
    }
    let mut colours = Vec::new();
    let pointer_only = !matched && !files.is_empty();
    if pointer_only {
        for (i, f) in files.iter().enumerate() {
            let st = stem(f);
            let key = norm(st);
            if !key.is_empty() && !colours.iter().any(|c: &Colour| c.key == key) {
                colours.push(Colour { key, label: st.to_string(), file: i });
            }
        }
    } else {
        if let Some(file) = standard {
            colours.push(Colour { key: "standard".into(), label: "Standard".into(), file });
        }
        colours.extend(others);
    }
    if let Some(first) = colours.first() {
        cursors[0] = Some(first.file);
    }
    SetFiles { cursors, colours, pointer_only }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn table_has_29_ids_and_every_name() {
        assert_eq!(TABLE.len(), 29);
        for i in 0..24 { assert!(TABLE.iter().any(|&(_, n)| n == i), "{}", NAMES[i]); }
        assert_eq!(name_of(0x3806be9f46cb78b7), Some("Pointer")); // public-check:ok
        assert_eq!(name_of(0xe62b1c2c6b83ba83), Some("Resize left-right")); // public-check:ok
        assert_eq!(name_of(0x65788bf3833ea81a), Some("Dropper")); // public-check:ok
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
}
