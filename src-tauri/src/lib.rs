mod commands;
mod tcp_server;
mod discovery;
mod transfer;
mod protocols;
mod destinations;
mod security;
mod logger;
mod macos_bridge;

use std::sync::Mutex;

pub struct AppState {
    pub tcp_port: Mutex<u16>,
    pub device_name: String,
    pub device_id: String,
    pub send_cancelled: Mutex<bool>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let device_name = hostname();
    let device_id = security::generate_device_id();
    let tcp_port = 34567u16;

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            tcp_port: Mutex::new(tcp_port),
            device_name: device_name.clone(),
            device_id: device_id.clone(),
            send_cancelled: Mutex::new(false),
        })
        .setup(move |app| {
            let handle = app.handle().clone();

            // 启动 TCP 接收服务器
            tauri::async_runtime::spawn(tcp_server::start(handle.clone(), tcp_port));

            // 启动设备发现
            tauri::async_runtime::spawn(discovery::start(handle.clone()));

            // macOS 右键菜单服务注册
            macos_bridge::init(&handle);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_local_info,
            commands::change_port,
            commands::scan_lan_devices,
            commands::select_files,
            commands::select_folder,
            commands::get_destinations,
            commands::add_destination,
            commands::delete_destination,
            commands::update_destination,
            commands::set_default_destination,
            commands::send_files,
            commands::cancel_send,
            commands::write_debug_log,
            commands::validate_drag_file,
            commands::validate_drag_folder,
            commands::window_minimize,
            commands::window_maximize,
            commands::window_close,
            commands::open_dest_manager,
            commands::dest_window_close,
            commands::get_pending_items,
        ])
        .build(tauri::generate_context!())
        .expect("构建应用失败")
        .run(|app_handle, event| {
            macos_bridge::handle_run_event(app_handle, &event);
        });
}

fn hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .or_else(|_| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .ok_or(std::env::VarError::NotPresent)
        })
        .unwrap_or_else(|_| "unknown".into())
}
