fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&["server_settings", "connect", "open_menu"]),
    ))
    .expect("could not configure Tauri commands");
}
