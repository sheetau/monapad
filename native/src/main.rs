#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod appearance;
mod chrome;
mod design;
mod disk;
mod disk_toolbar;
mod disk_state;
mod tab_ghost;
mod folding;
mod choice_picker;
mod formatting;
mod import;
mod instance;
mod japanese;
mod keymap;
mod languages;
mod legacy_settings;
mod locale;
mod merge;
mod note_actions;
mod note_titles;
mod notebook;
mod preferences;
mod recent;
mod recovery;
mod restore;
mod session_layout;
mod share;
mod shell;
mod pane_zoom;
mod palette;
mod status;
mod syntax;
mod tab_cursor;
mod tab_drag;
mod tab_strip;
mod tab_transition;
mod themes;
mod updates;
mod windows;
mod writing;

use anyhow::{Context, Result};
use std::{env, fs, path::PathBuf};

fn main() -> Result<()> {
    if env::args_os()
        .skip(1)
        .eq([std::ffi::OsString::from("--printenv")])
    {
        util::shell_env::print_env();
        return Ok(());
    }
    let arguments = instance::file_arguments(env::args_os().skip(1))?;
    let (profile, legacy_root) = match env::var_os("MONAPAD_PROFILE") {
        Some(profile) => (PathBuf::from(profile), None),
        None => {
            let root = PathBuf::from(env::var_os("APPDATA").context("Missing APPDATA")?)
                .join("monapad");
            (root.join("native"), Some(root))
        }
    };
    fs::create_dir_all(&profile)?;
    let Some(instance) = instance::acquire(&profile, &arguments)? else {
        return Ok(());
    };
    paths::set_custom_data_dir(profile.to_str().context("Invalid Monapad profile path")?);
    if arguments.is_empty() && updates::installed() {
        match updates::launch_pending(&profile.join("updates")) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                let _ = fs::write(profile.join("update-error.log"), format!("{error:#}"));
            }
        }
    }
    let panic_log = profile.join("crash.log");
    std::panic::set_hook(Box::new(move |info| {
        let _ = fs::write(
            &panic_log,
            format!("{info}\n{}", std::backtrace::Backtrace::force_capture()),
        );
    }));
    let legacy = env::var_os("MONAPAD_LEGACY_PROFILE")
        .map(PathBuf::from)
        .or(legacy_root);
    import::prepare(&profile, legacy.as_deref())?;
    let notes = import::notes();
    let application = gpui_platform::application().with_assets(assets::Assets);
    let database = db::AppDatabase::new();
    let session = application
        .background_executor()
        .spawn(session::Session::new(
            uuid::Uuid::new_v4().to_string(),
            db::kvp::KeyValueStore::from_app_db(&database),
        ));
    application.run(move |cx| {
        cx.set_global(gpui::WindowLimit(12));
        cx.set_global(database);
        let session = cx.foreground_executor().block_on(session);
        let state = app::initialize(session, &notes, cx);
        note_titles::initialize(cx);
        themes::load(legacy, cx).expect("bundled Monapad themes");
        notebook::start(notes, arguments, state, instance, cx);
    });
    Ok(())
}
