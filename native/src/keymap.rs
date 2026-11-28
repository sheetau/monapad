use futures::StreamExt;
use gpui::App;
use settings::{KeymapFile, KeymapFileLoadResult};
use std::sync::Arc;

pub fn initialize(fs: Arc<dyn fs::Fs>, cx: &mut App) {
    bind_defaults(cx);
    let mut changes = settings::watch_config_dir(
        cx.background_executor(),
        fs,
        paths::config_dir().to_path_buf(),
        [paths::keymap_file().clone()].into_iter().collect(),
    );
    cx.spawn(async move |cx| {
        while let Some(contents) = changes.next().await {
            cx.update(|cx| {
                let mut bindings = match KeymapFile::load(&contents, cx) {
                    KeymapFileLoadResult::Success { key_bindings } => key_bindings,
                    KeymapFileLoadResult::SomeFailedToLoad { error_message, .. } => {
                        record_error(&format!("{error_message:?}"));
                        return;
                    }
                    KeymapFileLoadResult::JsonParseFailure { error } => {
                        record_error(&error.to_string());
                        return;
                    }
                };
                cx.clear_key_bindings();
                bind_defaults(cx);
                for binding in &mut bindings {
                    binding.set_meta(settings::KeybindSource::User.meta());
                }
                cx.bind_keys(bindings);
                keymap_editor::KeymapEventChannel::trigger_keymap_changed(cx);
                let _ = std::fs::remove_file(paths::data_dir().join("keymap-error.log"));
            });
        }
    })
    .detach();
}

fn record_error(message: &str) {
    let _ = std::fs::write(paths::data_dir().join("keymap-error.log"), message);
}

fn bind_defaults(cx: &mut App) {
    let keys =
        settings::KeymapFile::load_asset_allow_partial_failure(settings::DEFAULT_KEYMAP_PATH, cx)
            .expect("bundled Windows keymap");
    cx.bind_keys(keys);
    cx.bind_keys([
        gpui::KeyBinding::new("escape", menu::Cancel, Some("MonapadShare")),
        gpui::KeyBinding::new("ctrl-shift-e", crate::shell::ShowNotes, Some("Workspace")),
        gpui::KeyBinding::new("alt-left", crate::shell::HistoryBack, Some("Workspace")),
        gpui::KeyBinding::new("alt-right", crate::shell::HistoryForward, Some("Workspace")),
        gpui::KeyBinding::new("alt-left", crate::shell::HistoryBack, Some("Pane")),
        gpui::KeyBinding::new("alt-right", crate::shell::HistoryForward, Some("Pane")),
        gpui::KeyBinding::new(
            "ctrl-k ctrl-s",
            crate::writing::OpenKeymap,
            Some("Workspace"),
        ),
        gpui::KeyBinding::new(
            "ctrl-alt-,",
            crate::writing::OpenPreferences,
            Some("Workspace"),
        ),
        gpui::KeyBinding::new("ctrl-b", crate::shell::ToggleSidebar, Some("Workspace")),
        gpui::KeyBinding::new(
            "ctrl-t",
            crate::writing::NewDefaultDocument,
            Some("Workspace"),
        ),
        gpui::KeyBinding::new(
            "ctrl-\\",
            workspace::pane::SplitRight::default(),
            Some("Pane"),
        ),
        gpui::KeyBinding::new(
            "ctrl-k ctrl-\\",
            workspace::pane::SplitUp::default(),
            Some("Pane"),
        ),
    ]);
    cx.bind_keys([
        gpui::KeyBinding::new(
            "ctrl-k v",
            zed_actions::preview::markdown::OpenPreviewToTheSide,
            Some("Editor && MarkdownPreviewSource"),
        ),
        gpui::KeyBinding::new(
            "ctrl-shift-v",
            zed_actions::preview::markdown::OpenPreview,
            Some("Editor && MarkdownPreviewSource"),
        ),
    ]);
    crate::writing::bind(cx);
    cx.bind_keys(
        [
            "ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4", "ctrl-5", "ctrl-6", "ctrl-7", "ctrl-8",
            "ctrl-9",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, key)| {
            gpui::KeyBinding::new(key, workspace::ActivateItem(index), Some("Pane"))
        }),
    );
}
