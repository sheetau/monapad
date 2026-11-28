use gpui::SharedString;
use serde_json::Value;
use std::sync::OnceLock;
use ui::{ContextMenu, IconPosition, PopoverMenu, prelude::*};

gpui::actions!(monapad, [ChooseLanguage]);
const CATALOGS: &[(&str, &str, &str)] = &[
    ("en-US", "English", include_str!("../locales/en-US.json")),
    ("ja-JP", "日本語", include_str!("../locales/ja-JP.json")),
    ("de-DE", "Deutsch", include_str!("../locales/de-DE.json")),
    ("es-ES", "Español", include_str!("../locales/es-ES.json")),
    ("it-IT", "Italiano", include_str!("../locales/it-IT.json")),
    ("pt-BR", "Português", include_str!("../locales/pt-BR.json")),
    ("zh-CN", "简体中文", include_str!("../locales/zh-CN.json")),
];
static LANGUAGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LABELS: [OnceLock<Value>; CATALOGS.len()] = [const { OnceLock::new() }; CATALOGS.len()];

pub fn initialize() {
    let id = std::fs::read_to_string(paths::config_dir().join("language"))
        .unwrap_or_else(|_| sys_locale::get_locale().unwrap_or_default());
    let lang = id.split(['-', '_']).next().unwrap_or("en");
    let index = CATALOGS
        .iter()
        .position(|(key, _, _)| key.starts_with(lang))
        .unwrap_or(0);
    LANGUAGE.store(index, std::sync::atomic::Ordering::Relaxed);
}
pub fn apply_ui_fonts(cx: &mut gpui::App) {
    use gpui::UpdateGlobal;
    let families: &[&str] = match CATALOGS[LANGUAGE.load(std::sync::atomic::Ordering::Relaxed)].0 {
        "en-US" | "de-DE" | "ja-JP" => &["Yu Gothic UI", "Meiryo", "Hiragino Sans"],
        "zh-CN" => &["Microsoft YaHei UI", "Yu Gothic UI"],
        _ => &["Segoe UI", "Arial"],
    };
    settings::SettingsStore::update_global(cx, |store, cx| {
        store.update_default_settings(cx, |defaults| {
            defaults.theme.ui_font_fallbacks = Some(
                families
                    .iter()
                    .map(|family| settings::FontFamilyName((*family).into()))
                    .collect(),
            );
        });
    });
}

pub fn language_id() -> &'static str {
    CATALOGS[LANGUAGE.load(std::sync::atomic::Ordering::Relaxed)].0
}

pub fn label(key: &'static str) -> SharedString {
    text(key).into()
}

pub fn text(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

pub fn lookup(key: &'static str) -> Option<&'static str> {
    fn label(index: usize, key: &str) -> Option<&'static str> {
        let table = LABELS[index].get_or_init(|| {
            serde_json::from_str(CATALOGS[index].2).expect("bundled translations")
        });
        table.get(key)?.as_str()
    }
    let lang = LANGUAGE.load(std::sync::atomic::Ordering::Relaxed);
    label(lang, key).or_else(|| label(0, key))
}
fn select(index: usize, window: &mut Window, cx: &mut App) {
    let id = CATALOGS[index].0;
    match std::fs::write(paths::config_dir().join("language"), id) {
        Ok(()) => {
            LANGUAGE.store(index, std::sync::atomic::Ordering::Relaxed);
            apply_ui_fonts(cx);
            keymap_editor::KeymapEventChannel::trigger_keymap_changed(cx);
            cx.refresh_windows();
        }
        Err(error) => {
            let _ = window.prompt(
                gpui::PromptLevel::Warning,
                "Monapad",
                Some(&error.to_string()),
                &[crate::locale::text("common.ok")],
                cx,
            );
        }
    }
}

pub fn choose(ws: &mut workspace::Workspace, window: &mut Window, cx: &mut App) {
    let names = CATALOGS.iter().map(|(_, name, _)| (*name).into()).collect();
    crate::choice_picker::show(ws, names, window, cx, select);
}

pub fn language_menu(menu: ContextMenu) -> ContextMenu {
    let mut menu = crate::appearance::choice_menu(menu);
    let selected = LANGUAGE.load(std::sync::atomic::Ordering::Relaxed);
    for (index, &(_, name, _)) in CATALOGS.iter().enumerate() {
        menu = menu.toggleable_entry(
            name,
            index == selected,
            IconPosition::Start,
            None,
            move |window, cx| select(index, window, cx),
        );
    }
    menu
}

pub fn dropdown(cx: &App) -> impl IntoElement + use<> {
    let (_, language, _) = CATALOGS[LANGUAGE.load(std::sync::atomic::Ordering::Relaxed)];
    crate::appearance::choice_row(
        "settings.language",
        &ChooseLanguage,
        PopoverMenu::new("ui-language")
            .trigger(crate::appearance::choice_button(
                "ui-language-value",
                language,
                &ChooseLanguage,
                cx,
            ))
            .menu(|window, cx| {
                Some(ContextMenu::build(window, cx, |menu, _, _| {
                    language_menu(menu)
                }))
            }),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn formatting_keeps_user_text_verbatim_when_reordering_fields() {
        let message = ui::format_message(
            "{count} — {name} ({count})",
            &[("name", &"note-{count}.txt"), ("count", &7)],
        );
        assert_eq!(message, "7 — note-{count}.txt (7)");
    }
}
