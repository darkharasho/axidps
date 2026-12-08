//! The player's cursors folder: previews of cursor files and adding a folder as a set.

use std::path::{Path, PathBuf};

/// A PNG data URL of the image picked for `side`, scaled to `side`.
pub fn thumb(path: &Path, side: u32) -> Result<String, String> {
    let ext = path.file_name().and_then(|n| n.to_str()).and_then(crate::cursor_ext).ok_or("not a cursor file")?;
    let bytes = std::fs::read(path).map_err(|_| "file missing".to_string())?;
    let imgs = crate::image::decode(&bytes, ext)?;
    let img = crate::image::pick(&imgs, side).ok_or("no images")?;
    Ok(crate::image::png_data_url(&crate::image::scale(img, side)))
}

/// `parent/name`, else `parent/name (2)`, `name (3)` and so on: the first that doesn't exist.
pub fn unique_dir(parent: &Path, name: &str) -> PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2u32..).map(|n| parent.join(format!("{name} ({n})"))).find(|p| !p.exists()).unwrap()
}

/// Copies the `.cur` and `.png` files directly in `src` into a new set folder in `cursors_dir`,
/// named after `src` (a clash gets ` (2)` and so on), and returns the folder's name. A `src`
/// already inside `cursors_dir` is its own set and isn't copied.
pub fn add_folder(src: &Path, cursors_dir: &Path) -> Result<String, String> {
    let name = src.file_name().and_then(|n| n.to_str()).ok_or("not a folder")?.to_string();
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    if src.parent().is_some_and(|p| same(p, cursors_dir)) && src.is_dir() {
        return Ok(name);
    }
    let files: Vec<PathBuf> = std::fs::read_dir(src)
        .map_err(|_| "can't read that folder".to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).and_then(crate::cursor_ext).is_some())
        .collect();
    if files.is_empty() {
        return Err("no .cur or .png files in that folder".into());
    }
    let dest = unique_dir(cursors_dir, &name);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    for f in &files {
        if let Err(e) = std::fs::copy(f, dest.join(f.file_name().unwrap())) {
            let _ = std::fs::remove_dir_all(&dest);
            return Err(e.to_string());
        }
    }
    Ok(dest.file_name().and_then(|n| n.to_str()).unwrap_or(&name).to_string())
}

/// Why `name` can't name a set folder, or None. The page checks the same.
pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("give the set a name");
    }
    if name.chars().count() > 60 {
        return Some("that name is too long");
    }
    if name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)) {
        return Some("a name can't have \\ / : * ? \" < > |");
    }
    if name.starts_with('.') {
        return Some("a name can't start with a dot");
    }
    None
}

/// Renames the set folder `from` in `cursors_dir` to `to` (trimmed) and returns the new name.
/// Another set already called that (in any case) is an error; a change of case alone is fine.
pub fn rename_set(cursors_dir: &Path, from: &str, to: &str) -> Result<String, String> {
    let to = to.trim();
    if let Some(p) = name_problem(to) {
        return Err(p.into());
    }
    let src = cursors_dir.join(from);
    if name_problem(from).is_some() || !src.is_dir() {
        return Err("that set isn't there any more".into());
    }
    if to == from {
        return Ok(to.into());
    }
    let clash = std::fs::read_dir(cursors_dir).into_iter().flatten().flatten().any(|e| {
        e.path().is_dir()
            && e.file_name().to_str().is_some_and(|n| n != from && n.to_lowercase() == to.to_lowercase())
    });
    if clash {
        return Err(format!("there's already a set called {to}"));
    }
    std::fs::rename(&src, cursors_dir.join(to)).map_err(|e| e.to_string())?;
    Ok(to.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32};

    #[test]
    fn thumb_is_a_png_data_url_or_an_error() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.cur"), cur(&[(2, 2, 0, 0, dib32(2, 2, &[255; 16]))])).unwrap();
        std::fs::write(d.path().join("b.cur"), b"garbage").unwrap();
        assert!(thumb(&d.path().join("a.cur"), 24).unwrap().starts_with("data:image/png;base64,"));
        assert!(thumb(&d.path().join("b.cur"), 24).is_err());
        assert!(thumb(&d.path().join("c.cur"), 24).is_err());
    }

    #[test]
    fn add_folder_copies_cursor_files_only() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("mine");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.cur"), b"x").unwrap();
        std::fs::write(src.join("b.txt"), b"x").unwrap();
        std::fs::write(src.join("sub/c.cur"), b"x").unwrap();
        let cd = d.path().join("cursors");
        std::fs::create_dir(&cd).unwrap();
        assert_eq!(add_folder(&src, &cd).unwrap(), "mine");
        let got: Vec<_> = std::fs::read_dir(cd.join("mine")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(got, ["a.cur"]);
    }

    #[test]
    fn add_folder_name_clash_and_empty() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("mine");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(src.join("a.png"), b"x").unwrap();
        let cd = d.path().join("cursors");
        std::fs::create_dir(&cd).unwrap();
        assert_eq!(add_folder(&src, &cd).unwrap(), "mine");
        assert_eq!(add_folder(&src, &cd).unwrap(), "mine (2)");
        assert!(cd.join("mine (2)/a.png").is_file());
        let empty = d.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        assert_eq!(add_folder(&empty, &cd).unwrap_err(), "no .cur or .png files in that folder");
        assert!(!cd.join("empty").exists());
        // Already a set folder: no copy.
        assert_eq!(add_folder(&cd.join("mine"), &cd).unwrap(), "mine");
        assert!(!cd.join("mine (3)").exists());
        assert_eq!(unique_dir(&cd, "mine"), cd.join("mine (3)"));
    }

    #[test]
    fn rename_set_checks_the_name_and_clashes() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("My cursors")).unwrap();
        std::fs::create_dir_all(d.path().join("Gold")).unwrap();
        assert_eq!(rename_set(d.path(), "My cursors", "  Shiny  ").unwrap(), "Shiny");
        assert!(d.path().join("Shiny").is_dir() && !d.path().join("My cursors").exists());
        assert!(rename_set(d.path(), "Shiny", "gold").unwrap_err().contains("already"));
        assert_eq!(rename_set(d.path(), "Shiny", "shiny").unwrap(), "shiny", "case only");
        assert!(rename_set(d.path(), "shiny", "a/b").is_err());
        assert!(rename_set(d.path(), "shiny", "").is_err());
        assert!(rename_set(d.path(), "shiny", ".x").is_err());
        assert!(rename_set(d.path(), "Nope", "Fine").unwrap_err().contains("isn't there"));
        assert!(rename_set(d.path(), "../x", "Fine").is_err());
    }
}
