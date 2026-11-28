use std::sync::Arc;

use client::{Client, UserStore};
use fs::{Fs, RealFs};
use gpui::{App, AppContext, WindowOptions};
use language::LanguageRegistry;
use session::{AppSession, Session};
use workspace::{AppState, WorkspaceStore};

pub fn initialize(session: Session, notes: &std::path::Path, cx: &mut App) -> Arc<AppState> {
    release_channel::init(env!("CARGO_PKG_VERSION").parse().unwrap(), cx);
    gpui_tokio::init(cx);
    settings::init(cx);
    menu::init();
    zed_actions::init();
    let fs = RealFs::new(None, cx.background_executor().clone());
    <dyn Fs>::set_global(fs.clone(), cx);
    git::GitHostingProviderRegistry::set_global(
        Arc::new(git::GitHostingProviderRegistry::new()),
        cx,
    );
    let mut trusted = workspace::WorkspaceDb::global(cx)
        .fetch_trusted_worktrees()
        .unwrap_or_default();
    trusted.entry(None).or_default().insert(notes.to_path_buf());
    project::trusted_worktrees::init(trusted, cx);
    crate::preferences::initialize(fs.clone(), cx).expect("Monapad settings");
    crate::themes::load_fonts(cx).expect("bundled Monapad fonts");
    let client = Client::production(cx);
    Client::set_global(client.clone(), cx);
    client::init(&client, cx);
    project::Project::init(&client, cx);
    feature_flags::FeatureFlagStore::init(cx);
    let languages = Arc::new(LanguageRegistry::new(cx.background_executor().clone()));
    crate::syntax::initialize(&languages, cx);
    let state = Arc::new(AppState {
        user_store: cx.new(|cx| UserStore::new(client.clone(), cx)),
        workspace_store: cx.new(|cx| WorkspaceStore::new(client.clone(), cx)),
        client,
        fs,
        languages,
        build_window_options: |_, _| WindowOptions {
            window_min_size: Some(gpui::size(gpui::px(400.), gpui::px(210.))),
            app_id: Some("com.sheetau.monapad".into()),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Monapad".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        node_runtime: node_runtime::NodeRuntime::unavailable(),
        session: cx.new(|cx| AppSession::new(session, cx)),
    });
    AppState::set_global(state.clone(), cx);
    theme_settings::init(theme::LoadThemes::JustBase, cx);
    {
        use theme::ActiveTheme;
        state.languages.set_theme(cx.theme().clone());
        let languages = state.languages.clone();
        cx.observe_global::<theme::GlobalTheme>(move |cx| languages.set_theme(cx.theme().clone()))
            .detach();
    }
    crate::disk_state::initialize(cx);
    crate::formatting::init(cx);
    editor::init(cx);
    workspace::init(state.clone(), cx);
    cx.set_global(workspace::item::PrepareCloseBuffers(crate::restore::prepare_close_buffers));
    ui_prompt::init(cx);
    command_palette::init(cx);
    keymap_editor::init(cx);
    cx.set_global(keymap_editor::PublishedCommands {
        list: crate::palette::keymap_commands,
        choose: crate::choice_picker::show,
    });
    cx.set_global(command_palette::MenuCommands(crate::palette::commands));
    file_finder::init(cx);
    tab_switcher::init(cx);
    go_to_line::init(cx);
    outline::init(cx);
    encoding_selector::init(cx);
    language_selector::init(cx);
    line_ending_selector::init(cx);
    theme_selector::init(cx);
    project_panel::init(cx);
    search::init(cx);
    markdown_preview::init(cx);
    crate::tab_drag::install(cx);
    crate::notebook::install(cx);
    crate::recent::initialize(cx);
    crate::recovery::install(cx);
    crate::keymap::initialize(state.fs.clone(), cx);
    crate::japanese::initialize();
    crate::locale::initialize();
    ui::set_translator(crate::locale::lookup);
    crate::locale::apply_ui_fonts(cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    state
}
