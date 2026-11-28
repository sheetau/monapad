use anyhow::{Context, Result, ensure};
use rusty_leveldb::{DB, Options};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

pub type Values = BTreeMap<String, String>;
const KEYS: &[&str] = &[
    "editorSettings",
    "lang",
    "recentFiles",
    "selectedFontFamily",
    "monacoFontSizePersistent",
    "tabSize",
    "theme",
    "monapadSidePanelWidth",
];

pub fn read(profile: &Path) -> Result<Values> {
    let source = profile.join("Local Storage/leveldb");
    if !source.join("CURRENT").is_file() {
        return Ok(Values::new());
    }
    // LevelDB performs recovery on open. Only give it a disposable copy.
    let copy = tempfile::tempdir()?;
    let mut total = 0u64;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !entry.file_type()?.is_file()
            || !(name_str == "CURRENT"
                || name_str.starts_with("MANIFEST-")
                || name_str.split_once('.').is_some_and(|(number, ext)| {
                    number.parse::<u64>().is_ok() && matches!(ext, "log" | "ldb" | "sst")
                }))
        {
            continue;
        }
        total = total.saturating_add(entry.metadata()?.len());
        ensure!(
            total <= 128 * 1024 * 1024,
            "Legacy preferences exceed the import size limit"
        );
        fs::copy(entry.path(), copy.path().join(name))?;
    }
    let mut db = DB::open(
        copy.path(),
        Options {
            create_if_missing: false,
            ..Options::default()
        },
    )
    .context("Read the previous Monapad preferences")?;
    let mut values = Values::new();
    for &name in KEYS {
        let mut key = b"_file://\0\x01".to_vec();
        key.extend(name.as_bytes());
        if let Some(bytes) = db.get(&key)
            && let Some(value) = decode(&bytes)
        {
            values.insert(name.into(), value);
        }
    }
    Ok(values)
}

fn decode(bytes: &[u8]) -> Option<String> {
    let (&format, data) = bytes.split_first()?;
    match format {
        1 => Some(data.iter().copied().map(char::from).collect()),
        0 if data.len() % 2 == 0 => String::from_utf16(
            &data
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .ok(),
        _ => None,
    }
}

pub fn editor_options(values: &Values) -> Value {
    values
        .get("editorSettings")
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

pub fn apply(values: &Values, settings: &mut Value) {
    let options = editor_options(values);
    if let Some(enabled) = options["lineHighlight"].as_bool() {
        settings["current_line_highlight"] = json!(if enabled { "all" } else { "none" });
    }
    if let Some(enabled) = options["minimap"].as_bool() {
        settings["minimap"]["show"] = json!(if enabled { "always" } else { "never" });
    }
    for (source, dest) in [("lineNumbers", "line_numbers"), ("folding", "folds")] {
        if let Some(value) = options[source].as_bool() {
            settings["gutter"][dest] = value.into();
        }
    }
    if let Some(value) = options["statusBarVisible"].as_bool() {
        settings["status_bar"]["experimental.show"] = value.into();
    }
    if let Some(font) = values.get("selectedFontFamily").filter(|s| !s.is_empty()) {
        settings["buffer_font_family"] = json!(font);
    }
    for (source, dest, min, max) in [
        ("tabSize", "tab_size", 1, 10),
        ("monacoFontSizePersistent", "buffer_font_size", 6, 96),
    ] {
        if let Some(n) = values.get(source).and_then(|s| s.parse::<u32>().ok()) {
            settings[dest] = n.clamp(min, max).into();
        }
    }
    if let Some(width) = values
        .get("monapadSidePanelWidth")
        .and_then(|s| s.parse::<u32>().ok())
    {
        settings["project_panel"]["default_width"] = width.clamp(200, 300).into();
    }
    if let Some(theme) = values.get("theme") {
        let theme = match theme.as_str() {
            "onyx" => "Monapad Onyx",
            "dark" => "Monapad Dark",
            "ash" => "Monapad Ash",
            "ayu" => "Monapad Ayu",
            "ink" => "Monapad Ink",
            name if retired_theme(name) => "Monapad Dark",
            name => name.trim_end_matches(".css"),
        };
        settings["theme"] = json!(theme);
    }
}

pub fn retired_theme(name: &str) -> bool {
    name.starts_with("vscode:") || name.starts_with("VS Code · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chromium_strings_from_a_copy_of_leveldb() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Local Storage/leveldb");
        fs::create_dir_all(&dir).unwrap();
        let mut db = DB::open(&dir, Options::default()).unwrap();
        db.put(b"_file://\0\x01lang", b"\x01ja-JP").unwrap();
        let mut utf16 = vec![0];
        utf16.extend("游ゴシック".encode_utf16().flat_map(u16::to_le_bytes));
        db.put(b"_file://\0\x01selectedFontFamily", &utf16).unwrap();
        db.flush().unwrap();
        let values = read(tmp.path()).unwrap();
        assert_eq!(values["lang"], "ja-JP");
        assert_eq!(values["selectedFontFamily"], "游ゴシック");
        assert!(db.get(b"_file://\0\x01lang").is_some());
    }
}
