use anyhow::Result;
use gpui::{App, UpdateGlobal};
use std::{
    io::{ErrorKind, Write},
    sync::Arc,
};

gpui::actions!(
    monapad,
    [
        SetWrapPreference,
        SetLineNumberPreference,
        ToggleFileIcons,
        SetMinimapPreference,
        ResetDisplaySettings,
        ResetWritingSettings,
        ResetAdvancedSettings
    ]
);

pub fn install(workspace: &mut workspace::Workspace) {
    use settings::Settings;
    crate::formatting::install(workspace);
    workspace.register_action(|_, _: &ResetDisplaySettings, w, cx| Group::Display.reset(w, cx));
    workspace.register_action(|_, _: &ResetWritingSettings, w, cx| Group::Writing.reset(w, cx));
    workspace.register_action(|_, _: &ResetAdvancedSettings, w, cx| Group::Advanced.reset(w, cx));
    workspace.register_action(|_, _: &ToggleFileIcons, _, cx| {
        let enabled = !workspace::item::ItemSettings::get_global(cx).file_icons;
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.tabs.get_or_insert_default().file_icons = Some(enabled);
        });
    });
    workspace.register_action(|_, _: &SetLineNumberPreference, _, cx| {
        let show = !editor::EditorSettings::get_global(cx).gutter.line_numbers;
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.editor.gutter.get_or_insert_default().line_numbers = Some(show);
        });
    });
    workspace.register_action(|_, _: &SetMinimapPreference, _, cx| {
        let show = match editor::EditorSettings::get_global(cx).minimap.show {
            editor::ShowMinimap::Never => editor::ShowMinimap::Always,
            _ => editor::ShowMinimap::Never,
        };
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.editor.minimap.get_or_insert_default().show = Some(show);
        });
    });
    workspace.register_action(|_, _: &SetWrapPreference, _, cx| {
        let wrap = if wrap_enabled(cx) {
            settings::SoftWrap::None
        } else {
            settings::SoftWrap::EditorWidth
        };
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.project.all_languages.defaults.soft_wrap = Some(wrap);
        });
    });
}

#[derive(Clone, Copy)]
pub enum Group {
    Display,
    Writing,
    Advanced,
}

impl Group {
    pub fn reset(self, window: &mut gpui::Window, cx: &mut App) {
        let markers: &[&str] = match self {
            Self::Display => &["hide-syntax-colors", "show-tab-paths"],
            Self::Writing => &["language", "japanese-word-segmentation", "new-tab-is-note"],
            Self::Advanced => &[],
        };
        for marker in markers {
            if let Err(error) = std::fs::remove_file(paths::config_dir().join(marker))
                && error.kind() != ErrorKind::NotFound
            {
                let _ = window.prompt(
                    gpui::PromptLevel::Warning,
                    "Monapad",
                    Some(&error.to_string()),
                    &[crate::locale::text("common.ok")],
                    cx,
                );
                return;
            }
        }
        match self {
            Self::Display => load_display_options(cx),
            Self::Writing => {
                crate::locale::initialize();
                crate::locale::apply_ui_fonts(cx);
                multi_buffer::set_word_segmenter(None);
            }
            Self::Advanced => {}
        }
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| match self {
            Self::Display => {
                file.tabs.get_or_insert_default().file_icons = None;
                file.editor.current_line_highlight = None;
                let gutter = file.editor.gutter.get_or_insert_default();
                gutter.folds = None;
                gutter.line_numbers = Some(false);
                file.project.all_languages.defaults.soft_wrap =
                    Some(settings::SoftWrap::EditorWidth);
                file.editor.minimap.get_or_insert_default().show =
                    Some(editor::ShowMinimap::Always);
                file.status_bar.get_or_insert_default().show = Some(false);
            }
            Self::Writing => {
                file.theme.buffer_font_family = Some(settings::FontFamilyName("Iosevka".into()));
                file.theme.buffer_font_size = Some(DEFAULT_EDITOR_FONT_SIZE.into());
                file.project.all_languages.defaults.tab_size = std::num::NonZeroU32::new(4);
                set_restore_mode(file, settings::RestoreOnStartupBehavior::LastSession);
                for language in ["Markdown", "Monapad"] {
                    file.project
                        .all_languages
                        .languages
                        .0
                        .entry(language.into())
                        .or_default()
                        .format_on_save = Some(settings::FormatOnSave::Off);
                }
            }
            Self::Advanced => {
                let panel = file.project_panel.get_or_insert_default();
                panel.sort_mode = None;
                panel.sort_order = None;
                file.theme.theme = Some(settings::ThemeSelection::Static(settings::ThemeName(
                    "Monapad Dark".into(),
                )));
            }
        });
        cx.refresh_windows();
    }
}

pub fn set_restore_mode(
    file: &mut settings::SettingsContent,
    mode: settings::RestoreOnStartupBehavior,
) {
    file.workspace.restore_on_startup = Some(mode);
    if matches!(
        mode,
        settings::RestoreOnStartupBehavior::LastSession
            | settings::RestoreOnStartupBehavior::LastWorkspace
    ) {
        file.session.get_or_insert_default().restore_unsaved_buffers = Some(true);
    }
}

fn wrap_enabled(cx: &App) -> bool {
    use settings::Settings;
    language::language_settings::AllLanguageSettings::get_global(cx)
        .defaults
        .soft_wrap
        != settings::SoftWrap::None
}

pub fn display_rows(cx: &App) -> Vec<gpui::AnyElement> {
    use crate::{shell::row, writing};
    use settings::Settings;
    let editor = editor::EditorSettings::get_global(cx);
    let display = cx.global::<editor::EditorDisplayOptions>();
    vec![
        row(
            "current-line",
            None,
            "shell.lineHighlight",
            crate::appearance::SetLineHighlightPreference,
            Some(editor.current_line_highlight != editor::CurrentLineHighlight::None),
            cx,
        ),
        row(
            "folds",
            None,
            "shell.folding",
            crate::appearance::SetFoldingPreference,
            Some(editor.gutter.folds),
            cx,
        ),
        row(
            "wrap",
            None,
            "menu.wrap",
            SetWrapPreference,
            Some(wrap_enabled(cx)),
            cx,
        ),
        row(
            "numbers",
            None,
            "menu.lineNumbers",
            SetLineNumberPreference,
            Some(editor.gutter.line_numbers),
            cx,
        ),
        row(
            "minimap",
            None,
            "menu.minimap",
            SetMinimapPreference,
            Some(!matches!(editor.minimap.show, editor::ShowMinimap::Never)),
            cx,
        ),
        row(
            "syntax",
            None,
            "shell.syntax",
            writing::ToggleSyntaxColors,
            Some(!display.hide_syntax_colors),
            cx,
        ),
        row(
            "file-icons",
            None,
            "shell.fileIcons",
            ToggleFileIcons,
            Some(workspace::item::ItemSettings::get_global(cx).file_icons),
            cx,
        ),
        row(
            "paths",
            None,
            "shell.paths",
            writing::ToggleTabPaths,
            Some(display.show_tab_paths),
            cx,
        ),
    ]
}

const DEFAULT_EDITOR_FONT_SIZE: f32 = 15.;

const DEFAULT_SETTINGS: &str = r#"{
  "window_title_format": "${fileName}${separator}Monapad",
  "theme": "Monapad Dark",
  "soft_wrap": "editor_width",
  "mouse_wheel_zoom": true,
  "gutter": { "line_numbers": false },
  "project_panel": { "dock": "left" },
  "buffer_font_family": "Iosevka",
  "ui_font_family": "Figtree",
  "minimap": { "show": "always" },
  "restore_on_startup": "last_session",
  "session": { "restore_unsaved_buffers": true },
  "remove_trailing_whitespace_on_save": false,
  "ensure_final_newline_on_save": false,
  "format_on_save": "off",
  "languages": { "Markdown": { "format_on_save": "off", "ensure_final_newline_on_save": false } },
  "telemetry": { "diagnostics": false, "metrics": false },
  "enable_language_server": false,
  "disable_ai": true
}
"#;

pub fn initialize(fs: Arc<dyn fs::Fs>, cx: &mut App) -> Result<()> {
    std::fs::create_dir_all(paths::config_dir())?;
    seed_settings(paths::keymap_file(), "[]\n")?;
    if !paths::settings_file().is_file() {
        let mut defaults: serde_json::Value = serde_json::from_str(DEFAULT_SETTINGS)?;
        if let Ok(bytes) = std::fs::read(crate::import::library().join("legacy-preferences.json"))
            && let Ok(values) = serde_json::from_slice::<crate::legacy_settings::Values>(&bytes)
        {
            crate::legacy_settings::apply(&values, &mut defaults);
            if let Some(lang) = values.get("lang") {
                seed_settings(&paths::config_dir().join("language"), lang)?;
            }
            let options = crate::legacy_settings::editor_options(&values);
            if options["alwaysShowTabPaths"] == true {
                seed_settings(&paths::config_dir().join("show-tab-paths"), "")?;
            }
            if options["syntaxHighlight"] == false {
                seed_settings(&paths::config_dir().join("hide-syntax-colors"), "")?;
            }
            if options["defaultNewTabType"] == "note" {
                seed_settings(&paths::config_dir().join("new-tab-is-note"), "note")?;
            }
            if options["kuromojiEnabled"] == true {
                seed_settings(
                    &paths::config_dir().join("japanese-word-segmentation"),
                    "enabled",
                )?;
            }
        }
        if let Ok(mode) =
            std::fs::read_to_string(crate::import::library().join("initial-restore-mode"))
        {
            defaults["restore_on_startup"] = mode.into();
        }
        seed_settings(
            paths::settings_file(),
            &serde_json::to_string_pretty(&defaults)?,
        )?;
    }
    // Old profiles can reference a theme that used to come from an installed extension.
    if std::fs::read_to_string(paths::settings_file())
        .ok()
        .and_then(|text| serde_json_lenient::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|settings| {
            settings["theme"]
                .as_str()
                .is_some_and(crate::legacy_settings::retired_theme)
        })
    {
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, |file, _| {
            if matches!(&file.theme.theme, Some(settings::ThemeSelection::Static(name)) if crate::legacy_settings::retired_theme(name.0.as_ref()))
            {
                let panel = file.project_panel.get_or_insert_default();
                panel.sort_mode = None;
                panel.sort_order = None;
                file.theme.theme = Some(settings::ThemeSelection::Static(settings::ThemeName(
                    "Monapad Dark".into(),
                )));
            }
        });
    }
    // Earlier releases persisted this display mode as an empty marker.
    let _ = std::fs::remove_file(paths::config_dir().join("vertical-tabs"));
    load_display_options(cx);
    cx.set_global(workspace::item::ItemAutosave(|item, cx| {
        let editor = item.downcast::<editor::Editor>()?;
        let buffer = editor.read(cx).buffer().read(cx).as_singleton()?;
        let buffer = buffer.read(cx);
        let file = buffer.file()?;
        if !crate::note_titles::is_note(&file.as_local()?.abs_path(cx)) {
            return None;
        }
        use workspace::item::ManagedAutosave;
        if file.disk_state() == language::DiskState::New
            && buffer.chars_at(0usize).all(char::is_whitespace)
        {
            return Some(ManagedAutosave::PendingEmpty);
        }
        Some(ManagedAutosave::Save(
            workspace::AutosaveSetting::AfterDelay {
                milliseconds: 750.into(),
            },
        ))
    }));
    settings::SettingsStore::update_global(cx, |store, cx| {
        // Supply shell defaults for existing profiles as well as first launches.
        // User settings (including those imported from Electron) take precedence.
        store.update_default_settings(cx, |defaults| {
            defaults
                .project
                .all_languages
                .languages
                .0
                .entry("Monapad".into())
                .or_default()
                .extend_comment_on_newline = Some(false);
            defaults.tabs.get_or_insert_default().file_icons = Some(true);
            defaults.editor.language_detection = Some(false);
            defaults.editor.scrollbar.get_or_insert_default().show =
                Some(settings::ShowScrollbar::Always);
            // Keep the theme's syntax ink on selections and search backgrounds.
            defaults.editor.minimum_contrast_for_highlights = Some(0.0.into());
            defaults.editor.gutter.get_or_insert_default().breakpoints = Some(false);
            let panel = defaults.project_panel.get_or_insert_default();
            defaults
                .theme
                .ui_font_features
                .get_or_insert_default()
                .0
                .insert("tnum".into(), 1);
            defaults.theme.buffer_font_size = Some(DEFAULT_EDITOR_FONT_SIZE.into());
            defaults.theme.buffer_font_fallbacks = Some(vec![
                settings::FontFamilyName("Migu 1M".into()),
                settings::FontFamilyName("Consolas".into()),
            ]);
            panel.starts_open = Some(false);
            panel.hide_root = Some(true);
            panel.file_icons = Some(false);
            panel.default_width = Some(settings::PixelSetting(
                crate::design::SIDE_WIDTH + crate::design::INSET,
            ));
            defaults.status_bar.get_or_insert_default().show = Some(false);
            defaults.editor.minimap.get_or_insert_default().thumb =
                Some(settings::MinimapThumb::Hover);
        });
        store.watch_settings_files(fs, cx, |_, _, _| {});
    });
    Ok(())
}

fn load_display_options(cx: &mut App) {
    let config = paths::config_dir();
    cx.set_global(editor::EditorDisplayOptions {
        top_padding: editor::DocumentTopPadding {
            normal: gpui::px(crate::design::EDITOR_TOP_PADDING),
            focused: gpui::px(crate::design::FOCUS_TOP_PADDING),
        },
        hide_syntax_colors: config.join("hide-syntax-colors").is_file(),
        show_tab_paths: config.join("show-tab-paths").is_file(),
    });
}

pub fn toggle_display_option(name: &str, window: &mut gpui::Window, cx: &mut App) {
    let path = paths::config_dir().join(name);
    let result = if path.is_file() {
        std::fs::remove_file(path).map_err(anyhow::Error::from)
    } else {
        seed_settings(&path, "")
    };
    match result {
        Ok(()) => {
            load_display_options(cx);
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

fn seed_settings(path: &std::path::Path, contents: &str) -> Result<()> {
    if path.is_file() {
        return Ok(());
    }
    let mut seed = tempfile::NamedTempFile::new_in(path.parent().expect("settings directory"))?;
    seed.write_all(contents.as_bytes())?;
    if let Err(error) = seed.persist_noclobber(path) {
        if error.error.kind() != ErrorKind::AlreadyExists {
            return Err(error.error.into());
        }
    }
    Ok(())
}
