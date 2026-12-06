#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat_gateway;
mod chat_window;
mod server;
mod updates;

use tauri::{
    menu::{MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder},
    AppHandle, LogicalPosition, Manager, Window,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

const CHAT: &str = "chat";

async fn open_chat(app: &AppHandle) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let gateway = chat_gateway::Gateway::start(app).await?;
    chat_window::open(app, gateway.local_url.clone())?;
    app.manage(gateway);
    updates::check(app, false);
    Ok(())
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
    let context = tauri::generate_context!();
    let mut builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    if context.config().plugins.0.contains_key("updater") {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let app = builder
        .manage(updates::UpdateCheck::default())
        .setup(|app| {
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
                        .items(&[&reload, &check_updates, &quit])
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
            let app = app.handle().clone();
            // Create both WebViews off the event loop for WebView2.
            tauri::async_runtime::spawn(async move {
                if let Err(error) = open_chat(&app).await {
                    eprintln!("Could not open chat: {error}");
                    let exit = app.clone();
                    app.dialog()
                        .message("无法启动本地聊天界面。请重新打开营火。")
                        .title("营火")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| exit.exit(1));
                }
            });
            Ok(())
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "check-updates" => updates::check(app, true),
            "reload-chat" => {
                if let Some(chat) = app.get_webview(chat_window::CONTENT) {
                    let _ = chat.reload();
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![open_menu])
        .build(context)?;

    app.run(|_, _| {});
    Ok(())
}

fn main() {
    run().expect("could not start TRPG Chat");
}
