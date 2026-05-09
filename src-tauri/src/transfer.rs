use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;
use tauri::Emitter;

/// Send files to a remote device over TCP (protocol v2).
/// Retries connection up to 3 times on failure.
pub fn send_local_files(
    handle: &tauri::AppHandle,
    target_ip: &str,
    target_port: u16,
    file_paths: &[FileInfo],
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    let addr = format!("{}:{}", target_ip, target_port);

    // Build handshake
    let mut handshake = Vec::new();
    handshake.extend_from_slice(&2u16.to_be_bytes()); // protocol version
    handshake.extend_from_slice(&(file_paths.len() as u32).to_be_bytes());

    for fp in file_paths {
        let name_bytes = fp.name.as_bytes();
        handshake.extend_from_slice(&(name_bytes.len() as u32).to_be_bytes());
        handshake.extend_from_slice(name_bytes);
        handshake.extend_from_slice(&fp.size.to_be_bytes());
    }

    // Connect with retry (max 3 attempts)
    let max_retries: u32 = 3;
    let mut socket = None;
    let mut last_err = String::new();

    for attempt in 1..=max_retries {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("用户取消发送".into());
        }

        let _ = handle.emit("send-status", serde_json::json!({
            "status": "connecting",
            "text": format!("连接中 ({}/{})...", attempt, max_retries),
            "detail": format!("正在连接 {}", addr),
            "attempt": attempt,
            "currentFile": 1,
            "totalFiles": file_paths.len(),
        }));

        match TcpStream::connect_timeout(
            &addr.parse().map_err(|e| format!("地址解析失败: {}", e))?,
            Duration::from_secs(15),
        ) {
            Ok(s) => {
                socket = Some(s);
                break;
            }
            Err(e) => {
                last_err = crate::protocols::translate_io_error(&e, target_ip);
                if attempt < max_retries {
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
    }

    let mut socket = socket.ok_or_else(|| {
        let _ = handle.emit("send-error", serde_json::json!({
            "message": last_err,
            "currentFile": 1,
            "totalFiles": file_paths.len(),
        }));
        last_err.clone()
    })?;

    socket.set_write_timeout(Some(Duration::from_secs(30))).map_err(|e| format!("设置写入超时失败: {}", e))?;
    socket.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e| format!("设置读取超时失败: {}", e))?;

    let _ = handle.emit("send-status", serde_json::json!({
        "status": "connected",
        "text": "已连接",
        "detail": format!("已连接到 {}", target_ip),
        "currentFile": 1,
        "totalFiles": file_paths.len(),
    }));

    // Send handshake
    socket.write_all(&handshake).map_err(|e| format!("发送握手失败: {}", e))?;

    // Receive resume offsets
    let resume_size = 8 * file_paths.len();
    let mut resume_buf = vec![0u8; resume_size];
    socket.read_exact(&mut resume_buf).map_err(|e| format!("接收续传信息失败: {}", e))?;

    let mut resume_offsets = Vec::new();
    for i in 0..file_paths.len() {
        let offset = u64::from_be_bytes([
            resume_buf[i*8], resume_buf[i*8+1], resume_buf[i*8+2], resume_buf[i*8+3],
            resume_buf[i*8+4], resume_buf[i*8+5], resume_buf[i*8+6], resume_buf[i*8+7],
        ]);
        resume_offsets.push(offset);
    }

    let total_size: u64 = file_paths.iter().map(|f| f.size).sum();
    let mut total_sent: u64 = 0;

    for (i, fp) in file_paths.iter().enumerate() {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("用户取消发送".into());
        }

        let _ = handle.emit("send-file-start", serde_json::json!({
            "fileName": fp.name,
            "currentFile": i + 1,
            "totalFiles": file_paths.len(),
        }));

        let resume_offset = resume_offsets.get(i).copied().unwrap_or(0);

        // Empty file or directory placeholder
        if fp.size == 0 || fp.is_empty_dir {
            total_sent += fp.size;
            let _ = handle.emit("send-progress", serde_json::json!({
                "fileName": fp.name,
                "fileProgress": 100,
                "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
                "sentBytes": total_sent,
                "totalBytes": total_size,
                "currentFile": i + 1,
                "totalFiles": file_paths.len(),
            }));
            continue;
        }

        // Already fully resumed
        if resume_offset >= fp.size {
            total_sent += fp.size;
            continue;
        }

        let file = File::open(&fp.path).map_err(|e| {
            let msg = format!("打开文件失败 {}: {}", fp.path, e);
            let _ = handle.emit("send-error", serde_json::json!({
                "message": msg, "currentFile": i + 1, "totalFiles": file_paths.len(),
            }));
            msg
        })?;
        let mut reader = BufReader::new(file);
        let mut buf = vec![0u8; 1024 * 1024]; // 1MB chunks
        let mut file_sent = resume_offset;

        // Skip to resume offset
        if resume_offset > 0 {
            let mut skipped = 0u64;
            while skipped < resume_offset {
                let to_read = (resume_offset - skipped).min(buf.len() as u64) as usize;
                let n = reader.read(&mut buf[..to_read]).map_err(|e| {
                    let msg = format!("读取文件失败: {}", e);
                    let _ = handle.emit("send-error", serde_json::json!({
                        "message": msg, "currentFile": i + 1, "totalFiles": file_paths.len(),
                    }));
                    msg
                })?;
                if n == 0 { break; }
                skipped += n as u64;
            }
        }

        loop {
            if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("用户取消发送".into());
            }

            let n = reader.read(&mut buf).map_err(|e| {
                let msg = format!("读取文件失败: {}", e);
                let _ = handle.emit("send-error", serde_json::json!({
                    "message": msg, "currentFile": i + 1, "totalFiles": file_paths.len(),
                }));
                msg
            })?;
            if n == 0 { break; }

            socket.write_all(&buf[..n]).map_err(|e| {
                let msg = format!("发送数据失败: {}", e);
                let _ = handle.emit("send-error", serde_json::json!({
                    "message": msg, "currentFile": i + 1, "totalFiles": file_paths.len(),
                }));
                msg
            })?;
            file_sent += n as u64;
            total_sent += n as u64;

            let file_progress = if fp.size > 0 {
                (file_sent as f64 / fp.size as f64 * 100.0) as u32
            } else {
                100
            };
            let total_progress = if total_size > 0 {
                (total_sent as f64 / total_size as f64 * 100.0) as u32
            } else {
                100
            };

            let _ = handle.emit("send-progress", serde_json::json!({
                "fileName": fp.name,
                "fileProgress": file_progress,
                "totalProgress": total_progress,
                "sentBytes": total_sent,
                "totalBytes": total_size,
                "currentFile": i + 1,
                "totalFiles": file_paths.len(),
            }));
        }

        let _ = handle.emit("send-progress", serde_json::json!({
            "fileName": fp.name,
            "fileProgress": 100,
            "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
            "sentBytes": total_sent,
            "totalBytes": total_size,
            "currentFile": i + 1,
            "totalFiles": file_paths.len(),
        }));
    }

    Ok(())
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FileInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_folder: bool,
    pub is_empty_dir: bool,
}
