use std::{
    net::IpAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};
use editor::Editor;
use gpui::{
    App, ClipboardItem, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, Window,
};
use qrcode::{Color as Module, QrCode};
use tiny_http::{Header, Method, Response, Server};
use ui::{Button, prelude::*};
use workspace::{ModalView, Workspace};

gpui::actions!(monapad, [ShareNote]);
const MAX_BYTES: usize = 2 * 1024 * 1024;
const UNOPENED: Duration = Duration::from_secs(300);
const OPENED: Duration = Duration::from_secs(120);

struct Link {
    url: String,
    code: Arc<QrCode>,
    active: Arc<AtomicBool>,
    expires: Option<Arc<Mutex<Instant>>>,
}

impl Link {
    fn for_editor(editor: &gpui::Entity<Editor>, cx: &App) -> Result<Self> {
        let path = crate::tab_strip::file_path(editor, cx);
        let title = crate::tab_strip::tab_title(editor, path.as_deref(), cx);
        Self::from_note(editor.read(cx).text(cx), &title)
    }

    fn from_note(text: String, title: &str) -> Result<Self> {
        let trimmed = text.trim();
        if trimmed.len() <= 1500
            && !trimmed.contains(char::is_whitespace)
            && let Ok(url) = reqwest::Url::parse(trimmed)
            && matches!(url.scheme(), "http" | "https")
            && url.has_host()
        {
            let url = url.to_string();
            return Ok(Self {
                code: Arc::new(QrCode::new(url.as_bytes())?),
                url,
                active: Arc::new(AtomicBool::new(true)),
                expires: None,
            });
        }
        Self::create(text, title, local_ip_address::local_ip()?)
    }

    fn remaining(&self) -> Option<Duration> {
        self.expires.as_ref().map(|deadline| {
            deadline
                .lock()
                .unwrap()
                .saturating_duration_since(Instant::now())
        })
    }

    fn create(text: String, title: &str, ip: IpAddr) -> Result<Self> {
        ensure!(text.len() <= MAX_BYTES, crate::locale::text("share.limit"));
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let policy = format!(
            "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"
        );
        let data = serde_json::to_string(&serde_json::json!({
            "title": title, "text": text,
            "copy": crate::locale::text("shell.copy"),
            "copied": crate::locale::text("deviceShare.copied"),
        }))?
        .replace('<', "\\u003c");
        let page = include_str!("../assets/share-receiver.html")
            .replace("__NONCE__", &nonce)
            .replace("__LANG__", crate::locale::language_id())
            .replacen("__DATA__", &data, 1);
        let server = Server::http((ip, 0)).map_err(|error| anyhow::anyhow!("{error}"))?;
        let addr = server
            .server_addr()
            .to_ip()
            .context(crate::locale::text("deviceShare.createError"))?;
        let path = format!("/n/{}", uuid::Uuid::new_v4().simple());
        let url = format!("http://{addr}{path}");
        let code = Arc::new(QrCode::new(url.as_bytes())?);
        let active = Arc::new(AtomicBool::new(true));
        let running = active.clone();
        let deadline = Arc::new(Mutex::new(Instant::now() + UNOPENED));
        let server_deadline = deadline.clone();
        thread::Builder::new()
            .name("note-share".into())
            .spawn(move || {
                let mut expires = *server_deadline.lock().unwrap();
                let mut first_read = true;
                while running.load(Ordering::Acquire) && Instant::now() < expires {
                    let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(100)) else {
                        continue;
                    };
                    if !running.load(Ordering::Acquire) || Instant::now() >= expires {
                        break;
                    }
                    if request.method() != &Method::Get || request.url() != path {
                        let _ = request.respond(Response::empty(404));
                        continue;
                    }
                    if first_read {
                        expires = Instant::now() + OPENED;
                        *server_deadline.lock().unwrap() = expires;
                        first_read = false;
                    }
                    let mut response = Response::from_string(&page);
                    for (key, value) in [
                        ("Content-Type", "text/html; charset=utf-8"),
                        ("Content-Security-Policy", policy.as_str()),
                        ("Referrer-Policy", "no-referrer"),
                        ("Cache-Control", "no-store"),
                        ("X-Content-Type-Options", "nosniff"),
                    ] {
                        response.add_header(Header::from_bytes(key, value).unwrap());
                    }
                    let _ = request.respond(response);
                }
                running.store(false, Ordering::Release);
            })?;
        Ok(Self {
            url,
            code,
            active,
            expires: Some(deadline),
        })
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

pub fn install(ws: &mut Workspace) {
    ws.register_action(|ws, _: &ShareNote, window, cx| {
        let Some(editor) = ws.active_item_as::<Editor>(cx) else {
            return;
        };
        let result = Link::for_editor(&editor, cx);
        match result {
            Ok(link) => ws.toggle_modal(window, cx, |_, cx| {
                let dialog = ShareDialog {
                    link,
                    editor: editor.downgrade(),
                    copied: false,
                    focus: cx.focus_handle(),
                };
                if dialog.link.expires.is_some() {
                    ShareDialog::watch_expiration(cx);
                }
                dialog
            }),
            Err(error) => {
                let _ = window.prompt(
                    gpui::PromptLevel::Warning,
                    crate::locale::text("share.failed"),
                    Some(&error.to_string()),
                    &[crate::locale::text("common.ok")],
                    cx,
                );
            }
        }
    });
}

struct ShareDialog {
    link: Link,
    editor: gpui::WeakEntity<Editor>,
    copied: bool,
    focus: FocusHandle,
}
impl ShareDialog {
    fn watch_expiration(cx: &mut Context<Self>) {
        cx.spawn(async move |dialog, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let running = dialog.update(cx, |dialog, cx| {
                    cx.notify();
                    dialog.link.remaining().is_some_and(|time| !time.is_zero())
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn renew(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        match Link::for_editor(&editor, cx) {
            Ok(link) => {
                self.link = link;
                self.copied = false;
                Self::watch_expiration(cx);
                cx.notify();
            }
            Err(error) => {
                let _ = window.prompt(
                    gpui::PromptLevel::Warning,
                    &crate::locale::label("deviceShare.createError"),
                    Some(&error.to_string()),
                    &[crate::locale::text("common.ok")],
                    cx,
                );
            }
        }
    }
}

impl Focusable for ShareDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl EventEmitter<DismissEvent> for ShareDialog {}
impl ModalView for ShareDialog {
    fn centered(&self) -> bool {
        true
    }

    fn fade_out_background(&self) -> bool {
        true
    }
}
impl Render for ShareDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let qr = self.link.code.clone();
        let modules = qr.width();
        let viewport = window.viewport_size();
        let compact = viewport.height < px(420.);
        let height = viewport.height - px(16.);
        let ink = cx.theme().colors().editor_foreground;
        let paper = cx.theme().colors().panel_background;
        let width = (viewport.width - px(16.)).min(px(440.));
        let available = if compact {
            (width * 0.32).min(height - px(24.))
        } else {
            (height - px(164.)).min(width - px(32.)).min(px(280.))
        };
        let dpi = window.scale_factor();
        let scale = ((f32::from(available) * dpi / (modules + 8) as f32)
            .floor()
            .max(1.))
            / dpi;
        let side = px((modules + 8) as f32 * scale);
        let image = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                window.paint_quad(gpui::fill(bounds, paper));
                for y in 0..modules {
                    for x in 0..modules {
                        if qr[(x, y)] == Module::Dark {
                            let origin = bounds.origin
                                + gpui::point(
                                    px((x + 4) as f32 * scale),
                                    px((y + 4) as f32 * scale),
                                );
                            window.paint_quad(gpui::fill(
                                gpui::Bounds::new(origin, gpui::size(px(scale), px(scale))),
                                ink,
                            ));
                        }
                    }
                }
            },
        )
        .size(side)
        .flex_none();
        let url = self.link.url.clone();
        let remaining = self.link.remaining();
        let title = crate::locale::label("deviceShare.title");
        let heading = || {
            Label::new(title.clone())
                .size(LabelSize::Custom(rems_from_px(15_f32)))
                .weight(gpui::FontWeight::SEMIBOLD)
        };
        let details = v_flex()
            .min_w_0()
            .w_full()
            .gap_2()
            .items_center()
            .when(compact, |column| column.child(heading()))
            .child(
                div().max_w_full().overflow_hidden().child(
                    Label::new(self.link.url.clone())
                        .size(crate::design::label_size())
                        .color(Color::Accent)
                        .truncate(),
                ),
            )
            .child(
                Label::new(crate::locale::label(if remaining.is_some() {
                    "deviceShare.description"
                } else {
                    "deviceShare.directLinkDescription"
                }))
                .size(crate::design::label_size())
                .color(Color::Muted),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_1()
                    .child(
                        Button::new(
                            "copy-link",
                            crate::locale::label(if self.copied {
                                "deviceShare.copied"
                            } else {
                                "deviceShare.copyLink"
                            }),
                        )
                        .style(ui::ButtonStyle::Filled)
                        .on_click(cx.listener(move |dialog, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                            dialog.copied = true;
                            cx.notify();
                        })),
                    )
                    .when_some(remaining, |buttons, remaining| {
                        let seconds = remaining.as_secs();
                        let title = if remaining.is_zero() {
                            crate::locale::label("deviceShare.regenerate").to_string()
                        } else {
                            format!(
                                "{} ({}:{:02})",
                                crate::locale::label("deviceShare.regenerate"),
                                seconds / 60,
                                seconds % 60
                            )
                        };
                        buttons.child(
                            Button::new("renew-share", title)
                                .style(ui::ButtonStyle::Outlined)
                                .width(px(128.))
                                .disabled(!remaining.is_zero())
                                .on_click(
                                    cx.listener(|dialog, _, window, cx| dialog.renew(window, cx)),
                                ),
                        )
                    })
                    .child(
                        Button::new("close-share", crate::locale::label("deviceShare.close"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    ),
            );
        let panel = if compact { h_flex() } else { v_flex() };
        panel
            .id("share-dialog")
            .key_context("MonapadShare")
            .relative()
            .w(width)
            .max_h(height)
            .overflow_y_scroll()
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .elevation_2(cx)
            .p_3()
            .gap_2()
            .items_center()
            .when(!compact, |panel| panel.child(heading()))
            .child(image)
            .child(details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpStream,
    };
    #[test]
    fn a_note_containing_only_a_web_url_shares_it_directly() {
        let link = Link::from_note("  https://example.org/notes  ".into(), "URL").unwrap();
        assert_eq!(link.url, "https://example.org/notes");
        assert!(link.remaining().is_none());
    }
    #[test]
    fn link_serves_only_its_token_and_revokes_on_drop() {
        let link = Link::create(
            "日本語 <b> & https://example.org/".into(),
            "Note",
            "127.0.0.1".parse().unwrap(),
        )
        .unwrap();
        let (addr, token) = link
            .url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let request = |path: &str| {
            let mut stream = TcpStream::connect(addr).unwrap();
            write!(stream, "GET /{path} HTTP/1.0\r\nHost: {addr}\r\n\r\n").unwrap();
            let mut result = String::new();
            stream.read_to_string(&mut result).unwrap();
            result
        };
        assert!(request("other").contains("404"));
        let response = request(token);
        assert!(response.contains("text/html; charset=utf-8"));
        assert!(response.contains("Content-Security-Policy:"));
        assert!(response.contains(r"日本語 \u003cb> & https://example.org/"));
        assert!(!response.contains("__DATA__"));
        let active = link.active.clone();
        drop(link);
        assert!(!active.load(Ordering::Acquire));
    }
}
