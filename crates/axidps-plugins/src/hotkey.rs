//! Plugin hotkeys: key names like `"Ctrl+Shift+K"` and the words the DLL matches key presses
//! against (`axidps_overlay_shm::HOTKEYS_OFF`): bits 0..7 the Windows virtual-key code, then
//! `CTRL`, `SHIFT` and `ALT`.

pub const CTRL: u32 = 1 << 8;
pub const SHIFT: u32 = 1 << 9;
pub const ALT: u32 = 1 << 10;

/// The keys a hotkey can use, by name, with their virtual-key codes. Letters and digits are
/// added in `vk`. The punctuation names are a US keyboard's.
const KEYS: &[(&str, u32)] = &[
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Up", 0x26),
    ("Down", 0x28),
    ("Left", 0x25),
    ("Right", 0x27),
    ("Space", 0x20),
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("Pause", 0x13),
    ("-", 0xBD),
    ("=", 0xBB),
    ("[", 0xDB),
    ("]", 0xDD),
    ("\\", 0xDC),
    (";", 0xBA),
    ("'", 0xDE),
    (",", 0xBC),
    (".", 0xBE),
    ("/", 0xBF),
    ("`", 0xC0),
];

fn vk(key: &str) -> Option<u32> {
    let b = key.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(u32::from(b[0]));
    }
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=24).contains(&n)
        && !key[1..].starts_with('0')
    {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = key.strip_prefix("Num").and_then(|n| n.parse::<u32>().ok())
        && n <= 9
        && key.len() == 4
    {
        return Some(0x60 + n);
    }
    KEYS.iter().find(|(n, _)| *n == key).map(|(_, v)| *v)
}

fn key_name(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(vk as u8).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x70 + 1)),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        _ => KEYS.iter().find(|(_, v)| *v == vk).map(|(n, _)| (*n).to_string()),
    }
}

/// The word for a key name: modifiers first, in any order, then one key (`"Ctrl+Shift+K"`,
/// `"F7"`, `"Alt+Num4"`). None for anything else.
pub fn parse(name: &str) -> Option<u32> {
    let mut parts: Vec<&str> = name.split('+').collect();
    let key = parts.pop()?;
    let mut w = vk(key)?;
    for m in parts {
        let bit = match m {
            "Ctrl" => CTRL,
            "Shift" => SHIFT,
            "Alt" => ALT,
            _ => return None,
        };
        if w & bit != 0 {
            return None;
        }
        w |= bit;
    }
    Some(w)
}

/// The name of a word, modifiers in the order Ctrl, Shift, Alt. None for a word `parse` never
/// gives.
pub fn name(w: u32) -> Option<String> {
    if w & !(0xff | CTRL | SHIFT | ALT) != 0 {
        return None;
    }
    let mut s = String::new();
    for (bit, m) in [(CTRL, "Ctrl+"), (SHIFT, "Shift+"), (ALT, "Alt+")] {
        if w & bit != 0 {
            s.push_str(m);
        }
    }
    s.push_str(&key_name(w & 0xff)?);
    Some(s)
}

/// axidps's own keys as they start: Alt+Shift+M (the hub), H (hide) and L (move windows). The
/// player can move them, but a plugin's default can't be one of them.
pub fn reserved(w: u32) -> bool {
    w & (CTRL | SHIFT | ALT) == SHIFT | ALT && matches!(w & 0xff, 0x4D | 0x48 | 0x4C)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for n in [
            "K", "Ctrl+Shift+K", "F7", "F24", "Alt+Num4", "Ctrl+Alt+Delete", "Shift+`", "9",
            "Ctrl+[", "Space",
        ] {
            let w = parse(n).unwrap_or_else(|| panic!("{n}"));
            assert_eq!(name(w).as_deref(), Some(n));
        }
        assert_eq!(parse("Shift+Ctrl+K"), parse("Ctrl+Shift+K"));
        assert_eq!(name(parse("Shift+Ctrl+K").unwrap()).as_deref(), Some("Ctrl+Shift+K"));
        assert_eq!(parse("Ctrl+K").unwrap(), CTRL | 0x4B);
    }

    #[test]
    fn rejects_the_rest() {
        for n in [
            "", "k", "Ctrl", "Ctrl+", "Ctrl+Ctrl+K", "Win+K", "F0", "F25", "F07", "Num10", "Escape",
            "KK", "Ctrl+K+J",
        ] {
            assert_eq!(parse(n), None, "{n}");
        }
        assert_eq!(name(0), None);
        // axidps's own keys are keys like any other; only a plugin's default can't be one.
        for n in ["Alt+Shift+M", "Shift+Alt+H", "Alt+Shift+L"] {
            assert!(reserved(parse(n).unwrap()), "{n}");
        }
        assert!(!reserved(parse("Ctrl+Alt+Shift+M").unwrap()), "only Alt+Shift+M itself is axidps's");
        assert_eq!(name(SHIFT | ALT | 0x4D).as_deref(), Some("Shift+Alt+M"));
        assert_eq!(name(1 << 20 | 0x4B), None);
    }
}
