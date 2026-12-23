mod auth;
mod commands;
mod config;
mod error;
mod http;
mod secrets;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(e) = secrets::init_store() {
        eprintln!("初始化系统钥匙串失败：{e}");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(AppState { client: http::build_client(), auth: Default::default(), pending_login: Default::default() })
        .invoke_handler(tauri::generate_handler![
            commands::server_get,
            commands::server_set,
            commands::server_status,
            commands::auth_browser_login,
            commands::auth_browser_cancel,
            commands::auth_browser_reopen,
            commands::auth_restore,
            commands::auth_logout,
            commands::user_self,
            commands::open_web,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
