use std::fs;
use percent_encoding::percent_decode;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindowBuilder};

use crate::destinations::{self, Destination};
use crate::protocols::{FileToSend, RemoteDest};
use crate::security;
use crate::AppState;

// ---- Window helpers ----

fn get_data_dir(handle: &AppHandle) -> PathBuf {
    handle
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

// ---- Info commands ----

#[tauri::command]
pub fn get_local_info(state: State<AppState>) -> serde_json::Value {
    let ip = get_local_ip_str();
    let port = *state.tcp_port.lock().unwrap();
    serde_json::json!({
        "name": state.device_name,
        "ip": ip,
        "port": port,
    })
}

#[tauri::command]
pub async fn change_port(
    state: State<'_, AppState>,
    handle: AppHandle,
    new_port: u16,
) -> Result<serde_json::Value, String> {
    if new_port < 1024 {
        return Err("端口号必须 >= 1024".into());
    }
    let mut port = state.tcp_port.lock().unwrap();
    *port = new_port;
    drop(port);

    let _ = handle.emit("port-changed", serde_json::json!({ "port": new_port }));
    Ok(serde_json::json!({ "success": true, "port": new_port }))
}

// ---- Device discovery ----

#[tauri::command]
pub async fn scan_lan_devices() -> Result<Vec<serde_json::Value>, String> {
    Ok(crate::discovery::scan_lan().await)
}

// ---- File selection ----

#[tauri::command]
pub async fn select_files(handle: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    use tauri_plugin_dialog::DialogExt;

    let result = handle
        .dialog()
        .file()
        .blocking_pick_files();

    match result {
        Some(paths) => {
            let files: Vec<serde_json::Value> = paths
                .iter()
                .filter_map(|p| {
                    let path = p.as_path()?;
                    let meta = fs::metadata(path).ok()?;
                    Some(serde_json::json!({
                        "path": path.to_string_lossy(),
                        "name": path.file_name()?.to_string_lossy(),
                        "size": meta.len(),
                    }))
                })
                .collect();
            Ok(files)
        }
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
pub async fn select_folder(handle: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    use tauri_plugin_dialog::DialogExt;

    let result = handle
        .dialog()
        .file()
        .blocking_pick_folder();

    match result {
        Some(path) => {
            let p = path.as_path().unwrap();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let (total_size, file_count) = security::calculate_folder_size(p);

            Ok(vec![serde_json::json!({
                "path": p.to_string_lossy(),
                "name": format!("{}/", name),
                "size": total_size,
                "isFolder": true,
                "fileCount": file_count,
            })])
        }
        None => Ok(Vec::new()),
    }
}

// ---- Destination management ----

#[tauri::command]
pub fn get_destinations(handle: AppHandle) -> Vec<Destination> {
    let data_dir = get_data_dir(&handle);
    let path = destinations::get_dest_file_path(&data_dir);
    destinations::load_destinations(&path)
}

#[tauri::command]
pub fn add_destination(handle: AppHandle, dest: Destination) -> Result<Vec<Destination>, String> {
    let data_dir = get_data_dir(&handle);
    let path = destinations::get_dest_file_path(&data_dir);
    let mut dests = destinations::load_destinations(&path);

    let mut new_dest = dest;
    new_dest.id = format!("{:x}", std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos());
    dests.push(new_dest);

    destinations::save_destinations(&path, &dests)?;
    Ok(dests)
}

#[tauri::command]
pub fn delete_destination(handle: AppHandle, id: String) -> Result<Vec<Destination>, String> {
    let data_dir = get_data_dir(&handle);
    let path = destinations::get_dest_file_path(&data_dir);
    let dests = destinations::load_destinations(&path);
    let dests: Vec<Destination> = dests.into_iter().filter(|d| d.id != id).collect();
    destinations::save_destinations(&path, &dests)?;
    Ok(dests)
}

#[tauri::command]
pub fn update_destination(
    handle: AppHandle,
    id: String,
    updates: Destination,
) -> Result<Vec<Destination>, String> {
    let data_dir = get_data_dir(&handle);
    let path = destinations::get_dest_file_path(&data_dir);
    let mut dests = destinations::load_destinations(&path);

    if let Some(d) = dests.iter_mut().find(|d| d.id == id) {
        d.name = updates.name;
        d.host = updates.host;
        d.port = updates.port;
        d.path = updates.path;
        d.user = updates.user;
        d.pass = updates.pass;
        d.key_path = updates.key_path;
        d.auth_type = updates.auth_type;
        d.anonymous = updates.anonymous;
        d.ftp_mode = updates.ftp_mode;
        d.tls = updates.tls;
        d.share = updates.share;
        d.domain = updates.domain;
    }

    destinations::save_destinations(&path, &dests)?;
    Ok(dests)
}

#[tauri::command]
pub fn set_default_destination(
    handle: AppHandle,
    id: String,
) -> Result<Vec<Destination>, String> {
    let data_dir = get_data_dir(&handle);
    let path = destinations::get_dest_file_path(&data_dir);
    let mut dests = destinations::load_destinations(&path);

    for d in &mut dests {
        d.is_default = false;
    }
    if !id.is_empty() {
        if let Some(d) = dests.iter_mut().find(|d| d.id == id) {
            d.is_default = true;
        }
    }

    destinations::save_destinations(&path, &dests)?;
    Ok(dests)
}

// ---- Send files ----

#[tauri::command]
pub async fn send_files(
    handle: AppHandle,
    state: State<'_, AppState>,
    target_ip: Option<String>,
    target_url: Option<String>,
    files: Vec<serde_json::Value>,
    smb_domain: Option<String>,
) -> Result<serde_json::Value, String> {
    // Reset cancel flag
    *state.send_cancelled.lock().unwrap() = false;

    // Expand folders into file list
    let mut file_paths: Vec<FileToSend> = Vec::new();

    for f in &files {
        let path_str = f["path"].as_str().unwrap_or("");
        let name_str = f["name"].as_str().unwrap_or("");
        let size = f["size"].as_u64().unwrap_or(0);
        let is_folder = f["isFolder"].as_bool().unwrap_or(false);

        if is_folder {
            // Walk directory
            let dir_path = PathBuf::from(path_str);
            let folder_name = name_str.trim_end_matches('/');
            expand_dir(&dir_path, folder_name, &mut file_paths);
        } else {
            file_paths.push(FileToSend {
                path: path_str.to_string(),
                name: name_str.to_string(),
                size,
                is_empty_dir: false,
            });
        }
    }

    tracing::info!("展开后文件数: {}", file_paths.len());

    // Determine protocol
    if let Some(url) = &target_url {
        let info = parse_target_url(url, smb_domain)?;

        match info.dest_type.as_str() {
            "local" => {
                crate::transfer::send_local_files(
                    &handle,
                    &info.host,
                    info.port,
                    &file_paths
                        .iter()
                        .map(|f| crate::transfer::FileInfo {
                            path: f.path.clone(),
                            name: f.name.clone(),
                            size: f.size,
                            is_folder: false,
                            is_empty_dir: f.is_empty_dir,
                        })
                        .collect::<Vec<_>>(),
                    &AtomicBool::new(false),
                )?;
            }
            "ftp" => {
                crate::protocols::ftp::upload(&handle, &file_paths, &info, &AtomicBool::new(false)).await?;
            }
            "sftp" => {
                crate::protocols::sftp::upload(&handle, &file_paths, &info, &AtomicBool::new(false)).await?;
            }
            "webdav" | "http" | "https" => {
                crate::protocols::webdav::upload(&handle, &file_paths, &info, &AtomicBool::new(false)).await?;
            }
            "smb" => {
                crate::protocols::smb::upload(&handle, &file_paths, &info, &AtomicBool::new(false)).await?;
            }
            _ => return Err(format!("不支持的协议: {}", info.dest_type)),
        }
    } else if let Some(ip) = &target_ip {
        let port = *state.tcp_port.lock().unwrap();
        crate::transfer::send_local_files(
            &handle,
            ip,
            port,
            &file_paths
                .iter()
                .map(|f| crate::transfer::FileInfo {
                    path: f.path.clone(),
                    name: f.name.clone(),
                    size: f.size,
                    is_folder: false,
                    is_empty_dir: f.is_empty_dir,
                })
                .collect::<Vec<_>>(),
            &AtomicBool::new(false),
        )?;
    } else {
        return Err("未指定目标".into());
    }

    let _ = handle.emit("send-status", serde_json::json!({
        "icon": "🎉", "text": "发送完成",
        "detail": format!("共 {} 个文件", file_paths.len()),
        "status": "success"
    }));
    let _ = handle.emit("send-complete", serde_json::json!({
        "totalFiles": file_paths.len(),
    }));

    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub fn cancel_send(state: State<AppState>) {
    *state.send_cancelled.lock().unwrap() = true;
}

// ---- Debug log ----

#[tauri::command]
pub fn write_debug_log(msg: String) -> Result<bool, String> {
    crate::logger::debug(&format!("[Renderer] {}", msg));
    Ok(true)
}

// ---- Drag-drop validation ----

#[tauri::command]
pub fn validate_drag_file(file_path: String) -> Option<serde_json::Value> {
    let p = PathBuf::from(&file_path);
    if p.exists() && p.is_file() {
        if let Ok(meta) = fs::metadata(&p) {
            return Some(serde_json::json!({
                "path": file_path,
                "name": p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                "size": meta.len(),
            }));
        }
    }
    None
}

#[tauri::command]
pub fn validate_drag_folder(folder_path: String, folder_name: String) -> Option<serde_json::Value> {
    let p = PathBuf::from(&folder_path);
    if p.exists() && p.is_dir() {
        let (total_size, file_count) = security::calculate_folder_size(&p);
        return Some(serde_json::json!({
            "path": folder_path,
            "name": folder_name,
            "totalSize": total_size,
            "fileCount": file_count,
        }));
    }
    None
}

// ---- Window management ----

#[tauri::command]
pub fn window_minimize(handle: AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.minimize();
    }
}

#[tauri::command]
pub fn window_maximize(handle: AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        if w.is_maximized().unwrap_or(false) {
            let _ = w.unmaximize();
        } else {
            let _ = w.maximize();
        }
    }
}

#[tauri::command]
pub fn window_close(handle: AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.close();
    }
}

#[tauri::command]
pub async fn open_dest_manager(handle: AppHandle) -> Result<(), String> {
    // Check if already open
    if handle.get_webview_window("destinations").is_some() {
        return Ok(());
    }

    let _dest_window = WebviewWindowBuilder::new(
        &handle,
        "destinations",
        tauri::WebviewUrl::App("destinations.html".into()),
    )
    .title("传输目标管理")
    .inner_size(750.0, 500.0)
    .decorations(false)
    .build()
    .map_err(|e| format!("创建目标管理窗口失败: {}", e))?;

    Ok(())
}

#[tauri::command]
pub fn dest_window_close(handle: AppHandle) {
    if let Some(w) = handle.get_webview_window("destinations") {
        let _ = w.close();
    }
}

#[tauri::command]
pub fn get_pending_items() -> serde_json::Value {
    let (paths, texts) = crate::macos_bridge::pop_pending_items();
    serde_json::json!({
        "paths": paths,
        "texts": texts,
    })
}

// ---- Helpers ----

fn get_local_ip_str() -> String {
    use std::net::UdpSocket;
    if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
        if s.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = s.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".into()
}

fn expand_dir(dir_path: &PathBuf, prefix: &str, result: &mut Vec<FileToSend>) {
    if let Ok(entries) = fs::read_dir(dir_path) {
        let mut has_files = false;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let rel_name = format!("{}/{}", prefix, name);

            if path.is_dir() {
                expand_dir(&path, &format!("{}/{}", prefix, name), result);
            } else if let Ok(meta) = path.metadata() {
                has_files = true;
                result.push(FileToSend {
                    path: path.to_string_lossy().to_string(),
                    name: rel_name,
                    size: meta.len(),
                    is_empty_dir: false,
                });
            }
        }
        // If directory is empty, add a placeholder
        if !has_files {
            result.push(FileToSend {
                path: dir_path.to_string_lossy().to_string(),
                name: format!("{}/.keep", prefix),
                size: 0,
                is_empty_dir: true,
            });
        }
    }
}

fn parse_target_url(url: &str, smb_domain: Option<String>) -> Result<RemoteDest, String> {
    // Try local IP:port format first
    let local_ip_re = regex_lite::Regex::new(r"^(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}):(\d+)$").unwrap();
    if let Some(caps) = local_ip_re.captures(url) {
        return Ok(RemoteDest {
            host: caps[1].to_string(),
            port: caps[2].parse().unwrap_or(34567),
            user: String::new(),
            pass: String::new(),
            path: "/".into(),
            dest_type: "local".into(),
            anonymous: false,
            ftp_mode: None,
            tls: None,
            share: None,
            domain: None,
            key_path: None,
            auth_type: None,
        });
    }

    // URL format
    let parsed = url::Url::parse(url).map_err(|e| format!("无法解析 URL: {}", e))?;

    let scheme = parsed.scheme().to_lowercase();
    let dest_type = match scheme.as_str() {
        "ftp" | "ftps" => "ftp",
        "sftp" => "sftp",
        "http" | "https" | "webdav" => "webdav",
        "smb" => "smb",
        "local" => "local",
        _ => return Err(format!("不支持的协议: {}", scheme)),
    };

    let host = parsed.host_str().unwrap_or("").to_string();
    let port = parsed.port().unwrap_or(match dest_type {
        "sftp" => 22,
        "ftp" => 21,
        "webdav" => 80,
        "smb" => 445,
        _ => 34567,
    });

    let user = percent_decode(parsed.username().as_bytes()).decode_utf8_lossy().to_string();
    let pass = percent_decode(parsed.password().unwrap_or("").as_bytes()).decode_utf8_lossy().to_string();
    let path = parsed.path().to_string();

    let mut share = String::new();
    let mut remaining_path = path.clone();
    if dest_type == "smb" {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if !parts.is_empty() {
            share = parts[0].to_string();
            remaining_path = if parts.len() > 1 {
                format!("/{}", parts[1..].join("/"))
            } else {
                "/".into()
            };
        }
    }

    Ok(RemoteDest {
        host,
        port: port,
        user,
        pass,
        path: remaining_path,
        dest_type: dest_type.to_string(),
        anonymous: false,
        ftp_mode: None,
        tls: if scheme == "ftps" { Some("explicit".into()) } else { None },
        share: Some(share),
        domain: smb_domain,
        key_path: None,
        auth_type: None,
    })
}
