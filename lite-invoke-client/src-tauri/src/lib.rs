mod cloud;
mod commands;
mod credential;
mod crypto;
mod curl_builder;
mod db;
mod grpc;
mod http_client;
mod import_postman;
mod models;
mod sse;
mod state;
mod util;

use state::Cancels;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let database = db::init(&handle).expect("初始化本地数据库失败");
            app.manage(database);
            let master_key = crypto::load_or_create(&handle).expect("初始化主密钥失败");
            app.manage(master_key);
            app.manage(Cancels::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_tree,
            commands::create_collection,
            commands::rename_collection,
            commands::save_collection_headers,
            commands::delete_collection,
            commands::create_folder,
            commands::rename_folder,
            commands::delete_folder,
            commands::create_request,
            commands::duplicate_request,
            commands::rename_request,
            commands::get_request,
            commands::save_request,
            commands::delete_request,
            commands::move_request,
            commands::move_folder,
            commands::reorder,
            commands::settings_get,
            commands::settings_set,
            commands::quit_app,
            commands::send_http_request,
            commands::cancel_http_request,
            commands::save_text_file,
            commands::get_history,
            commands::build_curl_command,
            commands::sse_start,
            commands::import_postman,
            commands::preview_injection,
            commands::get_credential_info,
            commands::grpc_list_services,
            commands::grpc_invoke,
            cloud::cloud_login,
            cloud::cloud_session_get,
            cloud::cloud_logout,
            cloud::cloud_device_start,
            cloud::cloud_device_poll,
            cloud::sync_push,
            cloud::sync_list,
            cloud::sync_apply,
            cloud::sync_fetch,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
