use crate::{chat_gateway, server, ChatOrigin, CHAT};
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder, WebviewWindowBuilder},
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, Rect, Url, WebviewUrl,
    WebviewWindow,
};

pub const CONTENT: &str = "chat-content";
const DEFAULT_TITLE: &str = "营火 · TRPG Chat";
const CAPTION_EVENT: &str = "chat-caption";
// Logical pixels, shared with the height of .titlebar in titlebar.css.
const TITLEBAR_HEIGHT: f64 = 40.0;

fn content_bounds(size: LogicalSize<f64>) -> Rect {
    Rect {
        position: LogicalPosition::new(0.0, TITLEBAR_HEIGHT).into(),
        size: LogicalSize::new(size.width, (size.height - TITLEBAR_HEIGHT).max(1.0)).into(),
    }
}

fn chat_title(document_title: &str) -> String {
    // A webview may supply the site's address while a document is loading.
    let Some(context) = document_title.strip_suffix(" · TRPG Chat") else {
        return DEFAULT_TITLE.into();
    };
    let context: String = context
        .trim()
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(160)
        .collect();
    if context.is_empty() {
        DEFAULT_TITLE.into()
    } else {
        format!("{context} · TRPG Chat")
    }
}

pub fn open(app: &AppHandle, origin: &ChatOrigin, url: Url) -> tauri::Result<()> {
    if let Some(chat) = app.get_webview(CONTENT) {
        chat.navigate(url)?;
        let window = chat.window();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = chat.set_focus();
        return Ok(());
    }

    let shell = WebviewWindowBuilder::new(app, CHAT, WebviewUrl::App("chat.html".into()))
        .title(DEFAULT_TITLE)
        .decorations(false)
        .inner_size(1240.0, 800.0 + TITLEBAR_HEIGHT)
        .min_inner_size(390.0, 420.0 + TITLEBAR_HEIGHT)
        .visible(false)
        .on_page_load(|shell, page| {
            if page.event() == PageLoadEvent::Finished {
                if let Ok(title) = shell.title() {
                    let _ = shell.emit_to(EventTarget::webview(CHAT), CAPTION_EVENT, title);
                }
            }
        })
        .on_navigation(server::is_local_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;

    let opened = attach_content(&shell, origin, url);
    if opened.is_err() {
        let _ = shell.destroy();
    }
    opened
}

fn attach_content(shell: &WebviewWindow, origin: &ChatOrigin, url: Url) -> tauri::Result<()> {
    shell.hide_menu()?;
    let allowed = origin.0.clone();
    let builder = WebviewBuilder::new(CONTENT, WebviewUrl::External(url))
        .on_document_title_changed(|content, title| {
            let title = chat_title(&title);
            let _ = content.window().set_title(&title);
            let _ = content.emit_to(EventTarget::webview(CHAT), CAPTION_EVENT, title);
        })
        .on_navigation(move |target| {
            if allowed
                .read()
                .unwrap()
                .as_ref()
                .is_some_and(|current| server::same_origin(current, target))
            {
                return chat_gateway::is_chat_page(target.path())
                    || chat_gateway::is_file_download(target.path(), target.query());
            }
            open_external(target);
            false
        })
        .on_new_window(|target, _| {
            open_external(&target);
            NewWindowResponse::Deny
        });
    let window = shell.as_ref().window();
    let bounds = content_bounds(window.inner_size()?.to_logical(window.scale_factor()?));
    let chat = window.add_child(builder, bounds.position, bounds.size)?;

    // GTK packs both webviews vertically. Pin the first row and let chat expand.
    #[cfg(target_os = "linux")]
    shell.with_webview(|view| {
        use gtk::prelude::*;
        let bar = view.inner();
        if let Some(rows) = bar.parent().and_then(|w| w.downcast::<gtk::Box>().ok()) {
            rows.set_child_packing(&bar, false, true, 0, gtk::PackType::Start);
            bar.set_vexpand(false);
            bar.set_height_request(TITLEBAR_HEIGHT as i32);
        }
    })?;

    #[cfg(not(target_os = "linux"))]
    {
        use tauri::WindowEvent;
        let content = chat.clone();
        shell.on_window_event(move |event| {
            let size = match event {
                WindowEvent::Resized(size) => window.scale_factor().map(|dpi| size.to_logical(dpi)),
                WindowEvent::ScaleFactorChanged {
                    scale_factor,
                    new_inner_size,
                    ..
                } => Ok(new_inner_size.to_logical(*scale_factor)),
                _ => return,
            };
            if let Ok(size) = size {
                let _ = content.set_bounds(content_bounds(size));
            }
        });
    }
    shell.show()?;
    let _ = chat.set_focus();
    Ok(())
}

fn open_external(target: &Url) {
    if matches!(target.scheme(), "https" | "http")
        && target.username().is_empty()
        && target.password().is_none()
    {
        let _ = open::that_detached(target.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_follow_chat_context_and_fall_back_during_navigation() {
        let room = "旧灯塔 · 雾港调查团 · TRPG Chat";
        assert_eq!(chat_title(room), room);
        assert_eq!(chat_title("https://chat.example.test/"), DEFAULT_TITLE);
        assert_eq!(chat_title(" · TRPG Chat"), DEFAULT_TITLE);
        assert_eq!(chat_title("旧\n灯塔 · TRPG Chat"), "旧灯塔 · TRPG Chat");
        assert_eq!(
            chat_title("旧\u{202e}灯\u{2066}塔\u{200f} · TRPG Chat"),
            "旧灯塔 · TRPG Chat"
        );
        assert_eq!(
            chat_title(&format!("{} · TRPG Chat", "灯".repeat(300))),
            format!("{} · TRPG Chat", "灯".repeat(160))
        );
    }
}
