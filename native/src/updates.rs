use anyhow::{Context as _, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures::StreamExt;
use gpui::{Context, PromptLevel, TaskExt, Window};
use gpui_tokio::Tokio;
use semver::Version;
use serde::{Deserialize, Serialize};
use settings::{RegisterSetting, Settings};
use sha2::{Digest, Sha512};
use std::{
    fs,
    io::{ErrorKind, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use workspace::{Workspace, notifications::DetachAndPromptErr};

gpui::actions!(monapad, [CheckForUpdates]);

const RELEASES: &str = "https://github.com/sheetau/monapad/releases";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_INSTALLER: u64 = 512 * 1024 * 1024;
static CHECKED: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, RegisterSetting)]
struct AutoUpdate(bool);
impl Settings for AutoUpdate {
    fn from_settings(content: &settings::SettingsContent) -> Self {
        Self(content.auto_update.unwrap_or(true))
    }
}

#[derive(Deserialize)]
struct Manifest {
    version: Version,
    files: Vec<Asset>,
}

#[derive(Deserialize, Serialize)]
struct Asset {
    url: String,
    sha512: String,
    size: u64,
}

#[derive(Deserialize, Serialize)]
struct Update {
    from: String,
    version: Version,
    asset: Asset,
}

impl Update {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.from == VERSION && self.version > Version::parse(VERSION)?,
            "Update is no longer applicable"
        );
        ensure!(
            self.asset.url == format!("Monapad-Setup-{}.exe", self.version),
            "Unexpected installer name"
        );
        ensure!(
            (1..=MAX_INSTALLER).contains(&self.asset.size),
            "Invalid installer size"
        );
        ensure!(
            STANDARD.decode(&self.asset.sha512)?.len() == 64,
            "Invalid installer checksum"
        );
        Ok(())
    }
}

pub fn installed() -> bool {
    std::env::var_os("MONAPAD_PROFILE").is_none()
        && std::env::current_exe()
            .is_ok_and(|p| p.with_file_name("Uninstall Monapad.exe").is_file())
}

async fn available(client: &reqwest::Client) -> Result<Option<Update>> {
    let response = client
        .get(format!("{RELEASES}/latest/download/latest.yml"))
        .send()
        .await?
        .error_for_status()?;
    let mut data = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk?;
        ensure!(
            data.len() + chunk.len() <= 256 * 1024,
            "Release manifest exceeds its size limit"
        );
        data.extend_from_slice(&chunk);
    }
    let manifest: Manifest = serde_yaml::from_slice(&data)?;
    if manifest.version <= Version::parse(VERSION)? {
        return Ok(None);
    }
    let filename = format!("Monapad-Setup-{}.exe", manifest.version);
    let asset = manifest
        .files
        .into_iter()
        .find(|asset| asset.url == filename)
        .context("No matching Windows installer")?;
    let update = Update {
        from: VERSION.into(),
        version: manifest.version,
        asset,
    };
    update.validate()?;
    Ok(Some(update))
}

async fn download(client: reqwest::Client, update: Update, dir: PathBuf) -> Result<Update> {
    update.validate()?;
    fs::create_dir_all(&dir)?;
    let mut pending = tempfile::NamedTempFile::new_in(&dir)?;
    let response = client
        .get(format!("{RELEASES}/latest/download/{}", update.asset.url))
        .send()
        .await?
        .error_for_status()?;
    let mut chunks = response.bytes_stream();
    let mut hash = Sha512::new();
    let mut size = 0u64;
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk?;
        size += chunk.len() as u64;
        ensure!(
            size <= update.asset.size,
            "Installer exceeds the published size"
        );
        hash.update(&chunk);
        pending.write_all(&chunk)?;
    }
    ensure!(
        size == update.asset.size && STANDARD.encode(hash.finalize()) == update.asset.sha512,
        "Downloaded installer checksum mismatch"
    );
    pending.as_file().sync_all()?;
    pending.persist(dir.join(&update.asset.url))?;
    Ok(update)
}

fn schedule(dir: &Path, update: &Update) -> Result<()> {
    update.validate()?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, update)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join("pending.json"))?;
    Ok(())
}

pub fn launch_pending(dir: &Path) -> Result<bool> {
    launch_pending_with(dir, launch_installer)
}

fn launch_pending_with(dir: &Path, launch: impl FnOnce(&Path) -> Result<()>) -> Result<bool> {
    let pending = dir.join("pending.json");
    let claimed = dir.join("last-attempt.json");
    match fs::rename(&pending, &claimed) {
        Ok(()) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err.into()),
    }
    // Claim once before launch. A failed installer can be retried through Check for Updates.
    let update: Update = serde_json::from_reader(fs::File::open(claimed)?)?;
    if update.from != VERSION {
        return Ok(false);
    }
    update.validate()?;
    let path = dir.join(update.asset.url);
    use std::os::windows::fs::OpenOptionsExt;
    let mut file = fs::File::options().read(true).share_mode(1).open(&path)?;
    ensure!(
        file.metadata()?.len() == update.asset.size,
        "Staged installer size changed"
    );
    let mut hash = Sha512::new();
    std::io::copy(&mut file, &mut hash)?;
    ensure!(
        STANDARD.encode(hash.finalize()) == update.asset.sha512,
        "Staged installer checksum mismatch"
    );
    launch(&path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(bytes: &[u8]) -> Update {
        let mut version = Version::parse(VERSION).unwrap();
        version.major += 1;
        Update {
            asset: Asset {
                url: format!("Monapad-Setup-{version}.exe"),
                sha512: STANDARD.encode(Sha512::digest(bytes)),
                size: bytes.len() as u64,
            },
            version,
            from: VERSION.into(),
        }
    }

    #[test]
    fn launch_is_claimed_once_and_checked_against_the_published_digest() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"fixture, never executed";
        let update = update(bytes);
        let installer = dir.path().join(&update.asset.url);
        fs::write(&installer, bytes).unwrap();
        schedule(dir.path(), &update).unwrap();
        assert!(
            launch_pending_with(dir.path(), |path| {
                assert_eq!(path, installer);
                Ok(())
            })
            .unwrap()
        );
        assert!(!launch_pending_with(dir.path(), |_| panic!("second launch")).unwrap());
        schedule(dir.path(), &update).unwrap();
        fs::write(&installer, vec![0; bytes.len()]).unwrap();
        assert!(launch_pending_with(dir.path(), |_| panic!("damaged installer")).is_err());
        assert!(!launch_pending_with(dir.path(), |_| panic!("repeated failed update")).unwrap());
    }

    #[test]
    fn manifest_cannot_select_an_arbitrary_filename_or_downgrade() {
        let mut update = update(b"test");
        update.asset.url = "../installer.exe".into();
        assert!(update.validate().is_err());
        update.version = Version::parse(VERSION).unwrap();
        update.asset.url = format!("Monapad-Setup-{}.exe", update.version);
        assert!(update.validate().is_err());
    }
}

fn launch_installer(path: &Path) -> Result<()> {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            verb: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let args: Vec<u16> = format!("/S /WAITPID={}", std::process::id())
        .encode_utf16()
        .chain([0])
        .collect();
    // ShellExecute handles the installer manifest's requested Windows elevation.
    let result = unsafe {
        ShellExecuteW(
            0,
            std::ptr::null(),
            path.as_ptr(),
            args.as_ptr(),
            std::ptr::null(),
            1,
        )
    };
    ensure!(
        result > 32,
        "Windows could not start the installer (code {result})"
    );
    Ok(())
}

struct CheckInProgress;
impl Drop for CheckInProgress {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

pub fn install(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    workspace.register_action(|_, _: &CheckForUpdates, window, cx| check(true, window, cx));
    if installed() && AutoUpdate::get_global(cx).0 && !CHECKED.swap(true, Ordering::AcqRel) {
        check(false, window, cx);
    }
}

fn check(manual: bool, window: &mut Window, cx: &mut Context<Workspace>) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let busy = CheckInProgress;
    let task = cx.spawn_in(window, async move |_, cx| {
        let _busy = busy;
        let client = reqwest::Client::builder()
            .https_only(true)
            .user_agent(concat!("Monapad/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(180))
            .build()?;
        let request = client.clone();
        let update = Tokio::spawn_result(cx, async move { available(&request).await }).await?;
        let Some(update) = update else {
            if manual {
                cx.update(|window, cx| {
                    let _ = window.prompt(
                        PromptLevel::Info,
                        crate::locale::text("update.current"),
                        Some(VERSION),
                        &[crate::locale::text("common.ok")],
                        cx,
                    );
                })?;
            }
            return Ok(());
        };
        let title = ui::format_message(
            crate::locale::text("update.available"),
            &[("version", &update.version)],
        );
        if !installed() {
            let choice = cx
                .update(|window, cx| {
                    window.prompt(
                        PromptLevel::Info,
                        &title,
                        None,
                        &[
                            crate::locale::text("update.releases"),
                            crate::locale::text("merge.cancel"),
                        ],
                        cx,
                    )
                })?
                .await?;
            if choice == 0 {
                cx.update(|_, cx| cx.open_url(RELEASES))?;
            }
            return Ok(());
        }
        let dir = paths::data_dir().join("updates");
        let staging = dir.clone();
        let update =
            Tokio::spawn_result(cx, async move { download(client, update, staging).await }).await?;
        let choice = cx
            .update(|window, cx| {
                window.prompt(
                    PromptLevel::Info,
                    &title,
                    Some(crate::locale::text("update.ready")),
                    &[
                        crate::locale::text("update.installNow"),
                        crate::locale::text("update.nextLaunch"),
                        crate::locale::text("update.skip"),
                    ],
                    cx,
                )
            })?
            .await?;
        if choice > 1 {
            return Ok(());
        }
        schedule(&dir, &update)?;
        if choice == 0 {
            let (windows, mut app) = cx.update(|_, cx| {
                (
                    cx.windows()
                        .into_iter()
                        .filter_map(|w| w.downcast::<workspace::MultiWorkspace>())
                        .collect::<Vec<_>>(),
                    cx.to_async(),
                )
            })?;
            if workspace::prepare_windows_to_quit(&windows, &mut app).await && launch_pending(&dir)?
            {
                app.update(|cx| cx.quit());
            }
        }
        anyhow::Ok(())
    });
    if manual {
        task.detach_and_prompt_err(
            crate::locale::text("menu.update"),
            window,
            cx,
            |error, _, _| Some(error.to_string()),
        );
    } else {
        task.detach_and_log_err(cx);
    }
}
