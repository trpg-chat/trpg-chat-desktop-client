use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

#[derive(Default)]
pub struct UpdateCheck(AtomicBool);

pub fn enabled(app: &AppHandle) -> bool {
    app.config().plugins.0.contains_key("updater")
}

pub fn check(app: &AppHandle, manual: bool) {
    if !enabled(app) {
        return;
    }
    if app.state::<UpdateCheck>().0.swap(true, Ordering::Relaxed) {
        return;
    }

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = check_and_offer(&app, manual).await {
            eprintln!("Desktop update check or installation failed: {error}");
            if manual {
                show_error(&app, "无法检查或安装更新，请稍后重试。");
            }
        }
        app.state::<UpdateCheck>().0.store(false, Ordering::Relaxed);
    });
}

async fn check_and_offer(app: &AppHandle, manual: bool) -> tauri_plugin_updater::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        if manual {
            app.dialog()
                .message("你正在使用最新版本。")
                .title("检查更新")
                .show(|_| {});
        }
        return Ok(());
    };

    let dialog = app
        .dialog()
        .message(format!(
            "营火 {} 已发布。安装完成后应用将重新启动。",
            update.version
        ))
        .title("发现桌面端更新")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "下载并安装".into(),
            "稍后".into(),
        ));
    let accepted = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
        .await
        .unwrap_or(false);
    if accepted {
        if let Err(error) = update.download_and_install(|_, _| {}, || {}).await {
            show_error(app, "更新安装失败，请稍后通过「检查更新」重试。");
            eprintln!("Desktop update installation failed: {error}");
            return Ok(());
        }
        app.restart();
    }
    Ok(())
}

fn show_error(app: &AppHandle, message: &str) {
    app.dialog()
        .message(message)
        .title("桌面端更新")
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}
