//! App instances share a single writer and one bounded open-request queue per profile.
use anyhow::{Context, Result, bail, ensure};
use futures::{StreamExt, channel::mpsc};
use gpui::App;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use workspace::MultiWorkspace;

const MAX_REQUEST: u64 = 256 * 1024;
const IO_TIMEOUT: Duration = Duration::from_millis(750);

#[derive(Deserialize, Serialize)]
struct Endpoint {
    port: u16,
    token: uuid::Uuid,
}

#[derive(Deserialize, Serialize)]
struct Request {
    token: uuid::Uuid,
    paths: Vec<PathBuf>,
}

pub struct Instance {
    _lock: File,
    requests: mpsc::Receiver<Vec<PathBuf>>,
}

/// The lock lives for the lifetime of the GUI. A failed forward must never start another GUI.
pub fn acquire(profile: &Path, paths: &[PathBuf]) -> Result<Option<Instance>> {
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(profile.join("instance.lock"))?;
    let discovery = profile.join("instance.json");
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            forward(&discovery, paths)?;
            return Ok(None);
        }
        Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
    }

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = Endpoint {
        port: listener.local_addr()?.port(),
        token: uuid::Uuid::new_v4(),
    };
    let mut temp = tempfile::NamedTempFile::new_in(profile)?;
    serde_json::to_writer(&mut temp, &endpoint)?;
    temp.persist(&discovery)?;
    let (mut sender, requests) = mpsc::channel(16);
    thread::Builder::new()
        .name("file-open".into())
        .spawn(move || {
            for connection in listener.incoming() {
                let Ok(mut stream) = connection else { break };
                let accepted = read_request(&mut stream, endpoint.token)
                    .is_ok_and(|request| sender.try_send(request.paths).is_ok());
                let _ = stream.write_all(&[u8::from(accepted)]);
            }
        })?;
    Ok(Some(Instance {
        _lock: lock,
        requests,
    }))
}

fn read_request(stream: &mut TcpStream, token: uuid::Uuid) -> Result<Request> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut bytes = Vec::new();
    stream.take(MAX_REQUEST + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_REQUEST, "Open request too large");
    let request: Request = serde_json::from_slice(&bytes)?;
    ensure!(
        request.token == token
            && request.paths.len() <= 256
            && request.paths.iter().all(|p| p.is_absolute()),
        "Invalid open request"
    );
    Ok(request)
}

fn forward(discovery: &Path, paths: &[PathBuf]) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(endpoint) = fs::read(discovery)
            .ok()
            .and_then(|b| serde_json::from_slice::<Endpoint>(&b).ok())
        {
            let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
            if let Ok(mut stream) = TcpStream::connect_timeout(&addr, IO_TIMEOUT) {
                stream.set_read_timeout(Some(IO_TIMEOUT))?;
                stream.set_write_timeout(Some(IO_TIMEOUT))?;
                serde_json::to_writer(
                    &mut stream,
                    &Request {
                        token: endpoint.token,
                        paths: paths.to_vec(),
                    },
                )?;
                stream.shutdown(Shutdown::Write)?;
                let mut reply = [0];
                stream.read_exact(&mut reply)?;
                ensure!(reply == [1], "The open-request queue is full");
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            bail!("Monapad is already starting or closing this profile");
        }
        thread::sleep(Duration::from_millis(40));
    }
}

struct ProfileLock {
    _file: File,
}
impl gpui::Global for ProfileLock {}

impl Instance {
    pub fn listen(self, startup: gpui::Task<Result<()>>, cx: &mut App) {
        let Self {
            _lock,
            mut requests,
        } = self;
        cx.set_global(ProfileLock { _file: _lock });
        cx.spawn(async move |cx| {
            if let Err(error) = startup.await {
                let _ = fs::write(
                    paths::data_dir().join("startup-error.log"),
                    format!("{error:#}"),
                );
                cx.update(|cx| {
                    if let Some(handle) = cx.windows().first() {
                        let _ = handle.clone().update(cx, |_, window, cx| {
                            let _ = window.prompt(
                                gpui::PromptLevel::Warning,
                                crate::locale::text("file.openPartial"),
                                Some(&error.to_string()),
                                &[crate::locale::text("common.ok")],
                                cx,
                            );
                        });
                    } else {
                        cx.quit();
                    }
                });
            }
            while let Some(paths) = requests.next().await {
                // Startup may still be restoring a workspace. A forwarded launch can only reuse a window.
                loop {
                    let window = cx.update(|cx| {
                        cx.active_window()
                            .and_then(|w| w.downcast::<MultiWorkspace>())
                            .or_else(|| {
                                cx.windows()
                                    .into_iter()
                                    .find_map(|w| w.downcast::<MultiWorkspace>())
                            })
                    });
                    if let Some(window) = window {
                        let _ = window.update(cx, |root, window, cx| {
                            window.activate_window();
                            root.workspace().update(cx, |ws, cx| {
                                if !paths.is_empty() {
                                    ws.open_paths(paths, Default::default(), None, window, cx)
                                        .detach();
                                }
                            });
                        });
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                }
            }
        })
        .detach();
    }
}

pub fn file_arguments(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut positional = false;
    for arg in args {
        if !positional && arg == "--" {
            positional = true;
            continue;
        }
        ensure!(
            positional || !arg.to_string_lossy().starts_with('-'),
            "Unknown Monapad option"
        );
        files.push(std::path::absolute(&arg).context("Invalid startup path")?);
    }
    ensure!(files.len() <= 256, "Too many startup paths");
    Ok(files)
}
