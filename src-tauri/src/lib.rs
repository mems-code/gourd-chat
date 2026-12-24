mod auth;
mod commands;
mod config;
mod db;
mod error;
mod http;
mod relay;
mod secrets;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(e) = secrets::init_store() {
        eprintln!("初始化系统钥匙串失败：{e}");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .setup(|app| {
            let path = app.path().app_data_dir()?.join("gourdchat.db");
            let db = db::Db::open(&path)?;
            app.manage(AppState {
                client: http::build_client(),
                auth: Default::default(),
                db,
                pending_login: Default::default(),
                chats: Default::default(),
            });
            Ok(())
        })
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
            commands::relay_prepare,
            commands::models_list,
            commands::open_web,
            commands::open_external,
            commands::chat_send,
            commands::chat_cancel,
            commands::conv_list,
            commands::conv_create,
            commands::conv_rename,
            commands::conv_set_model,
            commands::conv_delete,
            commands::msg_list,
            commands::msg_delete,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
