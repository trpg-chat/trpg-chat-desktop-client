#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat_window;
mod server;
mod updates;

use server::SettingsStore;
use std::sync::{Arc, RwLock};
use tauri::{
    menu::{MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder},
    webview::{NewWindowResponse, WebviewWindowBuilder},
    AppHandle, LogicalPosition, Manager, State, Url, WebviewUrl, WebviewWindow, Window,
    WindowEvent,
};

const SETTINGS: &str = "settings";
const CHAT: &str = "chat";

#[derive(Default)]
struct ChatOrigin(Arc<RwLock<Option<Url>>>);

#[tauri::command]
fn server_settings(window: WebviewWindow, app: AppHandle) -> Result<String, String> {
    if window.label() != SETTINGS {
        return Err("此操作仅在服务器设置窗口可用。".into());
    }
    Ok(SettingsStore::new(&app)?.load())
}

#[tauri::command]
async fn connect(
    window: WebviewWindow,
    app: AppHandle,
    origin: State<'_, ChatOrigin>,
    address: String,
    remember: bool,
) -> Result<(), String> {
    if window.label() != SETTINGS {
        return Err("此操作仅在服务器设置窗口可用。".into());
    }

    let url = server::server_url(&address)?;
    server::verify_available(&url).await?;
    if remember {
        SettingsStore::new(&app)?.save(&url)?;
    }
    let previous = origin.0.write().unwrap().replace(url.clone());
    if let Err(error) = chat_window::open(&app, &origin, url) {
        *origin.0.write().unwrap() = previous;
        eprintln!("Could not open chat window: {error}");
        return Err("无法打开聊天窗口。请重试。".into());
    }
    window.hide().map_err(|_| "无法隐藏设置窗口。".into())
}

#[tauri::command]
async fn open_menu(window: Window, id: String, x: f64, y: f64) -> Result<(), String> {
    let item = window
        .app_handle()
        .menu()
        .and_then(|menu| menu.get(id.as_str()))
        .ok_or("找不到菜单。")?;
    let menu = item.as_submenu().ok_or("找不到菜单。")?;
    if id == "edit" && window.label() == CHAT {
        if let Some(chat) = window.get_webview(chat_window::CONTENT) {
            chat.set_focus().map_err(|e| e.to_string())?;
        }
    }
    window
        .popup_menu_at(menu, LogicalPosition::new(x, y))
        .map_err(|e| e.to_string())
}

fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(ChatOrigin::default())
        .manage(updates::UpdateCheck::default())
        .setup(|app| {
            let settings_item =
                MenuItem::with_id(app, "server-settings", "服务器设置…", true, None::<&str>)?;
            let reload = MenuItem::with_id(
                app,
                "reload-chat",
                "重新加载聊天",
                true,
                Some("CmdOrCtrl+R"),
            )?;
            let check_updates = MenuItem::with_id(
                app,
                "check-updates",
                "检查更新…",
                updates::enabled(app.handle()),
                None::<&str>,
            )?;
            let quit = PredefinedMenuItem::quit(app, Some("退出营火"))?;
            let menu = MenuBuilder::new(app)
                .item(
                    &SubmenuBuilder::with_id(app, "campfire", "营火")
                        .items(&[&settings_item, &reload, &check_updates, &quit])
                        .build()?,
                )
                .item(
                    &SubmenuBuilder::with_id(app, "edit", "编辑")
                        .undo()
                        .redo()
                        .separator()
                        .cut()
                        .copy()
                        .paste()
                        .select_all()
                        .build()?,
                )
                .build()?;
            app.set_menu(menu)?;
            WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("index.html".into()))
                .title("营火 · 服务器设置")
                .decorations(false)
                .inner_size(520.0, 450.0)
                .min_inner_size(400.0, 420.0)
                .center()
                .on_navigation(server::is_local_page)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()?
                .hide_menu()?;
            updates::check(app.handle(), false);
            Ok(())
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "server-settings" => show_settings(app),
            "check-updates" => updates::check(app, true),
            "reload-chat" => {
                if let Some(chat) = app.get_webview(chat_window::CONTENT) {
                    let _ = chat.reload();
                }
            }
            _ => {}
        })
        .on_window_event(|window, event| match (window.label(), event) {
            (SETTINGS, WindowEvent::CloseRequested { api, .. })
                if window.get_window(CHAT).is_some() =>
            {
                api.prevent_close();
                let _ = window.hide();
            }
            (CHAT, WindowEvent::Destroyed) => show_settings(window.app_handle()),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            server_settings,
            connect,
            open_menu
        ])
        .build(tauri::generate_context!())?;

    app.run(|_, _| {});
    Ok(())
}

fn show_settings(app: &AppHandle) {
    if let Some(settings) = app.get_webview_window(SETTINGS) {
        let _ = settings.show();
        let _ = settings.unminimize();
        let _ = settings.set_focus();
    }
}

fn main() {
    run().expect("could not start TRPG Chat");
}
