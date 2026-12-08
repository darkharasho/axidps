//! A player's theme as a plugin pack: the three repo files and a zip of them, checked by the
//! same functions `axidps plugin check` runs, so a pack that passes here loads in the game.

use crate::manifest::problems;
use crate::scan::check_content;
use serde_json::{json, Value};
use std::io::{Cursor, Write};

/// The files of a theme pack, and the zip holding them.
pub struct Pack {
    pub manifest: Vec<u8>,
    pub theme: Vec<u8>,
    pub readme: Vec<u8>,
    pub zip: Vec<u8>,
}

/// The pack's README. Names only the login.
pub fn readme(label: &str, login: &str, _plugin_id: &str) -> String {
    // A label can carry newlines; keep it to one line so it can't open markdown blocks.
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    format!(
        "# {label}\n\nA theme for [AxiDPS](https://dps.axi.link), made with the AxiDPS theme editor by {login}.\n\n## Install\n\nIn AxiDPS, open **Marketplace \u{203a} Themes** and search for \"{label}\". Or open\n**Appearance \u{203a} Import theme\u{2026}** and pick `themes/{{theme-id}}.json` from this repository.\n"
    )
}

/// Builds and checks a theme pack. Err holds the check's problem lines.
pub fn theme_pack(
    theme: &Value,
    plugin_id: &str,
    version: &str,
    login: &str,
) -> Result<Pack, Vec<String>> {
    let id = theme.get("id").and_then(Value::as_str).unwrap_or("");
    let label = theme.get("label").and_then(Value::as_str).unwrap_or("");
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(vec![format!("themes: id \"{id}\" is not a plain file name")]);
    }
    let theme_path = format!("themes/{id}.json");
    let manifest = json!({
        "id": plugin_id,
        "name": label,
        "version": version,
        "author": login,
        "api": 2,
        "summary": "A theme from the AxiDPS theme editor",
        "windows": [],
        "themes": [theme_path],
    });
    let manifest = to_bytes(&manifest)?;
    let theme_bytes = to_bytes(theme)?;
    let readme = readme(label, login, plugin_id).replace("{theme-id}", id).into_bytes();

    let dir = tempfile::tempdir().map_err(|e| vec![format!("cannot make a temp folder: {e}")])?;
    let io = |e: std::io::Error| vec![format!("cannot write the pack: {e}")];
    std::fs::create_dir(dir.path().join("themes")).map_err(io)?;
    std::fs::write(dir.path().join(crate::MANIFEST_FILE), &manifest).map_err(io)?;
    std::fs::write(dir.path().join(&theme_path), &theme_bytes).map_err(io)?;
    std::fs::write(dir.path().join("README.md"), &readme).map_err(io)?;
    let m = problems(&manifest, dir.path())?;
    let (bad, _warnings) = check_content(dir.path(), &m);
    if !bad.is_empty() {
        return Err(bad);
    }

    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (name, bytes) in [
        (crate::MANIFEST_FILE, &manifest),
        (theme_path.as_str(), &theme_bytes),
        ("README.md", &readme),
    ] {
        let zerr = |e: &dyn std::fmt::Display| vec![format!("cannot zip the pack: {e}")];
        w.start_file(name, opts).map_err(|e| zerr(&e))?;
        w.write_all(bytes).map_err(|e| zerr(&e))?;
    }
    let zip = w.finish().map_err(|e| vec![format!("cannot zip the pack: {e}")])?.into_inner();
    Ok(Pack { manifest, theme: theme_bytes, readme, zip })
}

fn to_bytes(v: &Value) -> Result<Vec<u8>, Vec<String>> {
    let mut b = serde_json::to_vec_pretty(v).map_err(|e| vec![e.to_string()])?;
    b.push(b'\n');
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn night() -> Value {
        let mut v: Value = serde_json::from_str(include_str!("pack_fixture.json")).unwrap();
        v["id"] = json!("night");
        v["label"] = json!("Midnight");
        v
    }

    #[test]
    fn pack_passes_check() {
        let p = theme_pack(&night(), "someone.night-theme", "1.0.0", "someone").unwrap();
        let mut ar = zip::ZipArchive::new(Cursor::new(p.zip.clone())).unwrap();
        let mut names: Vec<String> = ar.file_names().map(String::from).collect();
        names.sort();
        assert_eq!(names, ["README.md", "axidps-plugin.json", "themes/night.json"]);
        let mut s = String::new();
        ar.by_name("axidps-plugin.json").unwrap().read_to_string(&mut s).unwrap();
        let m: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(m["themes"], json!(["themes/night.json"]));
        assert_eq!(m["author"], "someone");
        assert_eq!(m["name"], "Midnight");
    }

    #[test]
    fn pack_refuses_contrast() {
        let mut t = night();
        t["colours"]["text"] = t["colours"]["bg"].clone();
        let e = theme_pack(&t, "someone.night-theme", "1.0.0", "someone").err().unwrap();
        assert!(e.iter().any(|l| l.contains("contrast:")), "{e:?}");
    }

    #[test]
    fn readme_has_only_login() {
        let r = readme("Midnight", "someone", "someone.night-theme");
        let want = "# Midnight\n\nA theme for [AxiDPS](https://dps.axi.link), made with the AxiDPS theme editor by someone.\n\n## Install\n\nIn AxiDPS, open **Marketplace \u{203a} Themes** and search for \"Midnight\". Or open\n**Appearance \u{203a} Import theme\u{2026}** and pick `themes/{theme-id}.json` from this repository.\n";
        assert_eq!(r, want);
    }

    #[test]
    fn readme_label_is_one_line() {
        let r = readme("Mid\n\n# Night", "someone", "x");
        assert!(r.starts_with("# Mid # Night\n\n"), "{r}");
    }

    #[test]
    fn pack_zip_is_identical_across_runs() {
        let a = theme_pack(&night(), "someone.night-theme", "1.0.0", "someone").unwrap();
        let b = theme_pack(&night(), "someone.night-theme", "1.0.0", "someone").unwrap();
        assert_eq!(a.zip, b.zip);
    }
}
