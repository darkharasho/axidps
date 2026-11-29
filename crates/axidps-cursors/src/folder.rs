//! The player's cursors folder: every `.cur` and `.png` in it, with a small preview.

use std::path::Path;

/// One file: its name, a 32 px preview as a data URL, or why it can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub thumb: Option<String>,
    pub error: Option<String>,
}

/// The `.cur` and `.png` files directly in `dir` (any letter case), sorted by name.
pub fn list(dir: &Path) -> Vec<FileInfo> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<FileInfo> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()) && e.path().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let ext = crate::cursor_ext(&name)?;
            let shown = std::fs::read(e.path())
                .map_err(|err| err.to_string())
                .and_then(|b| crate::image::decode(&b, ext))
                .and_then(|imgs| {
                    let img = crate::image::pick(&imgs, 32).ok_or("no images")?;
                    Ok(crate::image::png_data_url(&crate::image::scale(img, 32)))
                });
            Some(match shown {
                Ok(t) => FileInfo { name, thumb: Some(t), error: None },
                Err(err) => FileInfo { name, thumb: None, error: Some(err) },
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::tests::{cur, dib32, png_bytes};

    #[test]
    fn list_skips_other_files_and_reports_bad() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.cur"), cur(&[(2, 2, 0, 0, dib32(2, 2, &[255; 16]))])).unwrap();
        std::fs::write(d.path().join("b.PNG"), png_bytes(1, 1, &[1, 2, 3, 4])).unwrap();
        std::fs::write(d.path().join("c.txt"), b"x").unwrap();
        std::fs::write(d.path().join("d.cur"), b"garbage").unwrap();
        std::fs::create_dir(d.path().join("e.cur")).unwrap();
        let l = list(d.path());
        assert_eq!(l.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.cur", "b.PNG", "d.cur"]);
        assert!(l[0].thumb.as_deref().is_some_and(|t| t.starts_with("data:image/png;base64,")));
        assert!(l[0].error.is_none() && l[1].error.is_none());
        assert!(l[2].thumb.is_none() && l[2].error.is_some());
        assert!(list(&d.path().join("missing")).is_empty());
    }
}
