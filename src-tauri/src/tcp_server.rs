use std::fs;
use std::path::PathBuf;
use tauri::Emitter;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};

use crate::security;

const SAVE_DIR: &str = "Downloads/FileTransfer";

pub async fn start(handle: tauri::AppHandle, initial_port: u16) {
    let home = dirs_home();
    let save_dir = PathBuf::from(&home).join(SAVE_DIR);
    let _ = fs::create_dir_all(&save_dir);

    let mut port = initial_port;
    loop {
        match TcpListener::bind(format!("0.0.0.0:{}", port)).await {
            Ok(listener) => {
                tracing::info!("TCP 接收服务器已启动，监听端口 {}", port);
                accept_loop(listener, handle.clone(), save_dir.clone()).await;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                tracing::warn!("端口 {} 被占用，尝试端口 {}", port, port + 1);
                port += 1;
                if port == 0 {
                    tracing::error!("端口号溢出，无法找到可用端口");
                    break;
                }
            }
            Err(e) => {
                tracing::error!("TCP 服务器启动失败: {}", e);
                break;
            }
        }
    }
}

async fn accept_loop(listener: TcpListener, handle: tauri::AppHandle, save_dir: PathBuf) {
    loop {
        match listener.accept().await {
            Ok((socket, addr)) => {
                tracing::info!("新 TCP 连接: {}", addr);
                let h = handle.clone();
                let dir = save_dir.clone();
                tokio::spawn(async move {
                    handle_receive_connection(socket, h, dir).await;
                });
            }
            Err(e) => {
                tracing::error!("接受连接失败: {}", e);
            }
        }
    }
}

async fn handle_receive_connection(mut socket: TcpStream, handle: tauri::AppHandle, save_dir: PathBuf) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 65536];

    // Read handshake
    loop {
        match socket.try_read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() >= 6 {
                    break;
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                continue;
            }
            Err(_) => return,
        }
    }

    if buf.len() < 6 {
        return;
    }

    let proto = u16::from_be_bytes([buf[0], buf[1]]);
    if proto != 2 {
        tracing::warn!("不支持的协议版本: {}", proto);
        return;
    }

    let file_count = u32::from_be_bytes([buf[2], buf[3], buf[4], buf[5]]) as usize;
    let mut offset = 6usize;
    let mut files: Vec<(String, u64)> = Vec::new();

    for _ in 0..file_count {
        if buf.len() < offset + 4 { return; }
        let name_len = u32::from_be_bytes([buf[offset], buf[offset+1], buf[offset+2], buf[offset+3]]) as usize;
        offset += 4;
        if buf.len() < offset + name_len { return; }
        let name = String::from_utf8_lossy(&buf[offset..offset + name_len]).to_string();
        offset += name_len;
        if buf.len() < offset + 8 { return; }
        let size = u64::from_be_bytes([
            buf[offset], buf[offset+1], buf[offset+2], buf[offset+3],
            buf[offset+4], buf[offset+5], buf[offset+6], buf[offset+7],
        ]);
        offset += 8;

        if !security::validate_file_name(&name) || !security::validate_file_size(size) {
            return;
        }

        files.push((name, size));
    }

    // Calculate resume offsets
    let mut resume_info = vec![0u8; 8 * file_count];
    for (i, (name, size)) in files.iter().enumerate() {
        let file_path = save_dir.join(name);
        let existing = if file_path.exists() {
            fs::metadata(&file_path).map(|m| m.len().min(*size)).unwrap_or(0)
        } else {
            0
        };
        let bytes = existing.to_be_bytes();
        resume_info[i*8..(i+1)*8].copy_from_slice(&bytes);
    }

    let _ = socket.write_all(&resume_info).await;

    // Receive file data (remaining buffer + stream)
    let mut data_buf = if offset < buf.len() {
        buf[offset..].to_vec()
    } else {
        Vec::new()
    };

    // Read all remaining data
    let mut tmp = [0u8; 65536];
    loop {
        match socket.try_read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => data_buf.extend_from_slice(&tmp[..n]),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if data_buf.is_empty() {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                continue;
            }
            Err(_) => break,
        }
    }

    // Write files from buffer
    let mut pos = 0usize;
    for (i, (name, size)) in files.iter().enumerate() {
        let file_path = save_dir.join(name);

        // Handle empty directory placeholder
        if name.ends_with("/.keep") {
            let dir = file_path.parent().unwrap();
            let _ = fs::create_dir_all(dir);
            continue;
        }

        if let Some(parent) = file_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let remaining = *size as usize;
        if pos + remaining > data_buf.len() {
            break;
        }

        let _ = fs::write(&file_path, &data_buf[pos..pos + remaining]);

        let progress = if *size > 0 { 100 } else { 100 };
        let _ = handle.emit("receive-progress", serde_json::json!({
            "fileName": name,
            "receivedBytes": remaining,
            "totalBytes": size,
            "progress": progress,
            "currentFile": i + 1,
            "totalFiles": file_count,
        }));

        pos += remaining;
    }

    let _ = handle.emit("receive-complete", serde_json::json!({
        "totalFiles": file_count,
    }));
}

fn dirs_home() -> String {
    std::env::var("HOME").unwrap_or_else(|_| ".".into())
}
