use anyhow::{Context, Result};
use gpui::{App, AppContext};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use theme::ThemeRegistry;

type Tokens = std::collections::BTreeMap<String, String>;

#[derive(serde::Deserialize)]
struct LegacyCssPalette {
    defaults: Tokens,
    colors: std::collections::BTreeMap<String, Vec<String>>,
    syntax: Tokens,
}

impl LegacyCssPalette {
    fn style(&self, overrides: &Tokens) -> Result<Value> {
        let mut values = self.defaults.clone();
        values.extend(overrides.clone());
        for (token, base, opacity) in [
            (
                "vscode-editor-selectionHighlightBackground",
                "vscode-editor-selectionBackground",
                0.55,
            ),
            (
                "vscode-editor-findMatchHighlightBackground",
                "vscode-editor-findMatchBackground",
                0.45,
            ),
        ] {
            if !values.contains_key(token) {
                let color = resolve_color(&values, base)?;
                let rgba = gpui::Rgba::try_from(color.as_str())?.opacity(opacity);
                values.insert(token.to_owned(), format!("#{:08x}", u32::from(rgba)));
            }
        }
        let color = |key: &str| resolve_color(&values, key);
        let mut style = json!({});
        for (token, roles) in &self.colors {
            let value = color(token)?;
            for role in roles {
                style[role] = json!(value);
            }
        }
        style["players"] = json!([{"cursor": color("vscode-editorCursor-foreground")?, "background": color("color2")?, "selection": color("vscode-editor-selectionBackground")?}]);
        for (scope, token) in &self.syntax {
            let mut rule = json!({"color":color(token)?});
            if let Some(flags) = values.get(&format!("{token}Style")) {
                for flag in flags.split_whitespace() {
                    match flag {
                        "bold" => rule["font_weight"] = json!(700),
                        "italic" => rule["font_style"] = json!("italic"),
                        _ => {}
                    }
                }
            }
            style["syntax"][scope] = rule;
        }
        Ok(style)
    }
}

fn resolve_color(values: &Tokens, key: &str) -> Result<String> {
    let mut value = values
        .get(key)
        .with_context(|| format!("Unknown theme token {key}"))?;
    for _ in 0..values.len() {
        if value.starts_with('#') {
            return Ok(value.clone());
        }
        value = values
            .get(value)
            .with_context(|| format!("Unknown theme token {value}"))?;
    }
    anyhow::bail!("Cyclic theme token {key}")
}

const BUILT_IN_THEMES: &[(&str, &[u8])] = &[
    (
        "monapad-dark.json",
        include_bytes!("../assets/themes/monapad-dark.json"),
    ),
    (
        "monapad-onyx.json",
        include_bytes!("../assets/themes/monapad-onyx.json"),
    ),
    (
        "monapad-ash.json",
        include_bytes!("../assets/themes/monapad-ash.json"),
    ),
    (
        "monapad-ayu.json",
        include_bytes!("../assets/themes/monapad-ayu.json"),
    ),
    (
        "monapad-ink.json",
        include_bytes!("../assets/themes/monapad-ink.json"),
    ),
];

// Only remove the exact sample files written by beta.26 through beta.29.
const LEGACY_EXAMPLE_HASHES: &[(&str, &str)] = &[
    (
        "monapad-ash.json",
        "c8f5436c09337c0d32036270880491ff69f06d1805e2e5f40ce25b439dab5099",
    ),
    (
        "monapad-ayu.json",
        "974a47232e7b0410c0fb3474b5f24aad13634d11548141d63a27c777286cba45",
    ),
    (
        "monapad-dark.json",
        "9def89b929583f733a935e88b5ff87fe9ad49cbfbde84dfee272490709684ce0",
    ),
    (
        "monapad-ink.json",
        "4cea8b8802fae0f74a2b834331bf9f25b75821ee7edd5e0c371afde8be4f4d8d",
    ),
    (
        "monapad-onyx.json",
        "90c5da1c979b8a92a644f1a01f34181500891c440b4d719d88ef94a5fb69a393",
    ),
];

fn remove_generated_examples(folder: &Path) {
    use sha2::{Digest, Sha256};
    use std::os::windows::fs::MetadataExt;
    let examples = folder.join("examples");
    const REPARSE_POINT: u32 =
        windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    if !fs::symlink_metadata(&examples)
        .is_ok_and(|m| m.is_dir() && m.file_attributes() & REPARSE_POINT == 0)
    {
        return;
    }
    for &(name, digest) in LEGACY_EXAMPLE_HASHES {
        let path = examples.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|m| {
            m.is_file() && m.len() < 8192 && m.file_attributes() & REPARSE_POINT == 0
        }) && fs::read(&path).is_ok_and(|bytes| format!("{:x}", Sha256::digest(bytes)) == digest)
        {
            let _ = fs::remove_file(path);
        }
    }
    let _ = fs::remove_dir(examples);
}

pub fn prepare_theme_folder(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    remove_generated_examples(folder);
    Ok(())
}

pub fn load(legacy: Option<PathBuf>, cx: &mut App) -> Result<()> {
    let folder = paths::themes_dir();
    prepare_theme_folder(folder)?;
    let registry = ThemeRegistry::global(cx);
    let bootstrap_themes = registry.list_names();
    for &(_, bytes) in BUILT_IN_THEMES {
        theme_settings::load_user_theme(&registry, bytes)?;
    }
    cx.set_global(theme_settings::FallbackThemeName("Monapad Dark"));
    registry.remove_user_themes(&bootstrap_themes);
    theme_settings::reload_theme(cx);
    let directories: Vec<_> = legacy
        .into_iter()
        .map(|dir| dir.join("themes"))
        .chain(std::iter::once(folder.clone()))
        .filter(|dir| dir.is_dir())
        .collect();
    for directory in &directories {
        watch_theme_edits(directory.clone(), cx);
    }
    cx.spawn(async move |cx| {
        let themes = cx
            .background_spawn(async move {
                directories
                    .iter()
                    .flat_map(|dir| entries(dir))
                    .filter_map(|path| read_theme_file(&path))
                    .collect::<Vec<_>>()
            })
            .await;
        cx.update(|cx| {
            for theme in themes {
                let _ = theme_settings::load_user_theme(&registry, &theme);
            }
            theme_settings::reload_theme(cx);
        });
    })
    .detach();
    Ok(())
}

fn read_theme_file(path: &Path) -> Option<Vec<u8>> {
    match path.extension()?.to_str()? {
        "css" => css_theme(path).ok(),
        "json" => fs::read(path).ok(),
        _ => None,
    }
}

fn watch_theme_edits(directory: PathBuf, cx: &mut App) {
    use futures::StreamExt;
    let fs = <dyn ::fs::Fs>::global(cx);
    cx.spawn(async move |cx| {
        let (mut events, _watcher) = fs
            .watch(&directory, std::time::Duration::from_millis(150))
            .await;
        while let Some(batch) = events.next().await {
            let directory = directory.clone();
            let themes = cx
                .background_spawn(async move {
                    batch
                        .into_iter()
                        .filter(|event| event.path.parent() == Some(directory.as_path()))
                        .filter_map(|event| read_theme_file(&event.path))
                        .collect::<Vec<_>>()
                })
                .await;
            if !themes.is_empty() {
                cx.update(|cx| {
                    let registry = ThemeRegistry::global(cx);
                    for bytes in themes {
                        let _ = theme_settings::load_user_theme(&registry, &bytes);
                    }
                    theme_settings::reload_theme(cx);
                });
            }
        }
    })
    .detach();
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect()
}

fn css_theme(path: &Path) -> Result<Vec<u8>> {
    let name = path
        .file_stem()
        .context("Missing theme name")?
        .to_string_lossy();
    let css = fs::read_to_string(path)?;
    let comments = regex::Regex::new(r"(?s)/\*.*?\*/")?;
    let css = comments.replace_all(&css, "");
    let declarations = regex::Regex::new(r"--([\w-]+)\s*:\s*([^;{}]+);")?;
    let vars = declarations
        .captures_iter(&css)
        .map(|m| {
            (
                m[1].to_string(),
                m[2].trim()
                    .trim_end_matches("!important")
                    .trim()
                    .to_string(),
            )
        })
        .collect::<std::collections::HashMap<_, _>>();
    let palette: LegacyCssPalette =
        serde_json::from_slice(include_bytes!("../assets/themes/legacy-css.json"))?;
    let mut overrides = Tokens::new();
    for (key, value) in vars {
        if let Some(alias) = value
            .strip_prefix("var(--")
            .and_then(|s| s.strip_suffix(')'))
        {
            overrides.insert(key, alias.to_owned());
        } else if key.ends_with("Style") || theme::try_parse_color(&value).is_ok() {
            overrides.insert(key, value);
        }
    }
    let style = palette.style(&overrides)?;
    Ok(serde_json::to_vec(
        &json!({"name":name,"author":"Monapad","themes":[{"name":name,"appearance":"dark","style":style}]}),
    )?)
}

pub fn load_fonts(cx: &App) -> Result<()> {
    const FONTS: &[&[u8]] = &[
        include_bytes!("../assets/font/Figtree-Bold.ttf"),
        include_bytes!("../assets/font/Figtree-Medium.ttf"),
        include_bytes!("../assets/font/Figtree-Regular.ttf"),
        include_bytes!("../assets/font/Iosevka-Bold.ttf"),
        include_bytes!("../assets/font/Iosevka-BoldItalic.ttf"),
        include_bytes!("../assets/font/Iosevka-Italic.ttf"),
        include_bytes!("../assets/font/Iosevka-Regular.ttf"),
        include_bytes!("../assets/font/migu-1m-bold-italic.ttf"),
        include_bytes!("../assets/font/migu-1m-bold.ttf"),
        include_bytes!("../assets/font/migu-1m-italic.ttf"),
        include_bytes!("../assets/font/migu-1m-regular.ttf"),
    ];
    let mut fonts = assets::Assets.font_bytes(cx)?;
    fonts.extend(FONTS.iter().map(|font| std::borrow::Cow::Borrowed(*font)));
    cx.text_system().add_fonts(fonts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_css_keeps_markdown_and_hover_colors_independent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Palette.css");
        fs::write(&path, ":root { --highlight: #010203; --heading1: #112233; --md-keyword: #445566; --vscode-editorLink-activeForeground: #778899; }").unwrap();
        let theme: Value = serde_json::from_slice(&css_theme(&path).unwrap()).unwrap();
        let style = &theme["themes"][0]["style"];
        assert_eq!(style["syntax"]["title.markup.h1"]["color"], "#112233");
        assert_eq!(style["syntax"]["title.markup.markdown"]["color"], "#445566");
        assert_eq!(style["link_text.hover"], "#778899");
        assert_eq!(style["text.accent"], "#010203");
    }

    #[test]
    fn legacy_match_backgrounds_follow_the_base_color_until_overridden() {
        let palette: LegacyCssPalette =
            serde_json::from_slice(include_bytes!("../assets/themes/legacy-css.json")).unwrap();
        let mut tokens = Tokens::from([
            ("selection".into(), "#4488cc80".into()),
            (
                "vscode-editor-findMatchBackground".into(),
                "#aa7744ff".into(),
            ),
        ]);
        let style = palette.style(&tokens).unwrap();
        assert_eq!(
            style["editor.document_highlight.bracket_background"],
            "#4488cc46"
        );
        assert_eq!(style["search.match_background"], "#aa774472");
        tokens.insert(
            "vscode-editor-selectionHighlightBackground".into(),
            "#184422".into(),
        );
        tokens.insert(
            "vscode-scrollbarSlider-activeBackground".into(),
            "#abcdef55".into(),
        );
        let style = palette.style(&tokens).unwrap();
        assert_eq!(
            style["editor.document_highlight.bracket_background"],
            "#184422"
        );
        assert_eq!(style["minimap.thumb.active_background"], "#abcdef55");
    }

    #[test]
    fn leaves_the_custom_theme_folder_empty_and_preserves_existing_files() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("themes");
        prepare_theme_folder(&folder).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let custom = folder.join("my-theme.json");
        fs::write(&custom, b"local changes").unwrap();
        prepare_theme_folder(&folder).unwrap();
        assert_eq!(fs::read(custom).unwrap(), b"local changes");
    }
}
