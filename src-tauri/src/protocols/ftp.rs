use super::{FileToSend, RemoteDest};
use std::net::ToSocketAddrs;
use std::path::Path;
use tauri::Emitter;

pub async fn upload(
    handle: &tauri::AppHandle,
    files: &[FileToSend],
    dest: &RemoteDest,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    let addr = format!("{}:{}", dest.host, dest.port);

    let _ = handle.emit("send-status", serde_json::json!({
        "status": "connecting",
        "text": "正在连接...",
        "detail": &addr,
        "currentFile": 1, "totalFiles": files.len(),
    }));

    let handle_clone = handle.clone();
    let files_owned = files.to_vec();
    let dest_owned = dest.clone();
    let cancelled_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
        cancelled.load(std::sync::atomic::Ordering::SeqCst)
    ));

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<FtpEvent>();

    let bg_task = tokio::task::spawn_blocking(move || {
        ftp_upload_sync(&files_owned, &dest_owned, &cancelled_flag, &tx)
    });

    while let Some(event) = rx.recv().await {
        match event {
            FtpEvent::Status(payload) => { let _ = handle.emit("send-status", payload); }
            FtpEvent::Error(payload) => { let _ = handle.emit("send-error", payload); }
            FtpEvent::FileStart(payload) => { let _ = handle.emit("send-file-start", payload); }
            FtpEvent::Progress(payload) => { let _ = handle.emit("send-progress", payload); }
        }
    }

    bg_task.await.map_err(|e| {
        let msg = format!("FTP 任务失败: {}", e);
        let _ = handle_clone.emit("send-error", serde_json::json!({
            "message": msg, "currentFile": 1, "totalFiles": files.len(),
        }));
        msg
    })?
}

enum FtpEvent {
    Status(serde_json::Value),
    Error(serde_json::Value),
    FileStart(serde_json::Value),
    Progress(serde_json::Value),
}

fn ftp_upload_sync(
    files: &[FileToSend],
    dest: &RemoteDest,
    cancelled: &std::sync::atomic::AtomicBool,
    tx: &tokio::sync::mpsc::UnboundedSender<FtpEvent>,
) -> Result<(), String> {
    let addr_str = format!("{}:{}", dest.host, dest.port);

    // Resolve hostname (supports both IP and hostname)
    let addr = addr_str
        .to_socket_addrs()
        .map_err(|e| {
            let msg = format!("FTP 地址解析失败 - 无法解析 {}: {}", dest.host, e);
            let _ = tx.send(FtpEvent::Error(serde_json::json!({
                "message": msg, "currentFile": 1, "totalFiles": files.len(),
            })));
            msg
        })?
        .next()
        .ok_or_else(|| {
            let msg = format!("FTP 地址解析失败 - {} 无可用地址", dest.host);
            let _ = tx.send(FtpEvent::Error(serde_json::json!({
                "message": msg, "currentFile": 1, "totalFiles": files.len(),
            })));
            msg
        })?;

    let user = if dest.anonymous { "anonymous" } else { &dest.user };
    let pass = if dest.anonymous { "anonymous@" } else { &dest.pass };

    let mut ftp = suppaftp::FtpStream::connect(addr)
        .map_err(|e| {
            let msg_lower = e.to_string().to_lowercase();
            let msg = if msg_lower.contains("refused") || msg_lower.contains("connection refused") {
                format!("FTP 连接被拒绝 - {}:{} 端口未开放", dest.host, dest.port)
            } else if msg_lower.contains("timeout") || msg_lower.contains("timed out") {
                format!("FTP 连接超时 - {} 无响应", dest.host)
            } else if msg_lower.contains("unreachable") || msg_lower.contains("no route") {
                format!("FTP 网络不可达 - 无法访问 {}", dest.host)
            } else if msg_lower.contains("not found") || msg_lower.contains("name") {
                format!("FTP 主机解析失败 - {} 无法找到", dest.host)
            } else {
                format!("FTP 连接失败: {}", e)
            };
            let _ = tx.send(FtpEvent::Error(serde_json::json!({
                "message": msg, "currentFile": 1, "totalFiles": files.len(),
            })));
            msg
        })?;

    let _ = tx.send(FtpEvent::Status(serde_json::json!({
        "status": "connecting",
        "text": "TCP 已连接, 正在登录...",
        "detail": format!("{}:{}", dest.host, dest.port),
        "currentFile": 1, "totalFiles": files.len(),
    })));

    ftp.login(user, pass)
        .map_err(|e| {
            let m = e.to_string();
            let msg = if m.contains("530") || m.contains("Login") || m.contains("incorrect") {
                "FTP 身份验证失败 - 用户名或密码错误".to_string()
            } else if m.contains("421") {
                "FTP 服务不可用 - 服务器已关闭连接".to_string()
            } else {
                format!("FTP 登录失败: {}", m)
            };
            let _ = tx.send(FtpEvent::Error(serde_json::json!({
                "message": msg, "currentFile": 1, "totalFiles": files.len(),
            })));
            msg
        })?;

    let _ = tx.send(FtpEvent::Status(serde_json::json!({
        "status": "connected",
        "text": "连接验证成功",
        "detail": format!("已连接到 {}", dest.host),
        "currentFile": 1, "totalFiles": files.len(),
    })));

    let total_size: u64 = files.iter().map(|f| f.size).sum();
    let mut total_sent: u64 = 0;

    for (i, fp) in files.iter().enumerate() {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            let msg = "用户取消发送".to_string();
            let _ = tx.send(FtpEvent::Error(serde_json::json!({
                "message": msg, "currentFile": i + 1, "totalFiles": files.len(),
            })));
            return Err(msg);
        }

        let _ = tx.send(FtpEvent::FileStart(serde_json::json!({
            "fileName": fp.name,
            "currentFile": i + 1,
            "totalFiles": files.len(),
        })));

        let remote_path = format!("{}/{}", dest.path.trim_end_matches('/'), fp.name.trim_start_matches('/'));

        if let Some(parent) = Path::new(&remote_path).parent() {
            if let Some(parent_str) = parent.to_str() {
                if parent_str != "/" && !parent_str.is_empty() {
                    let dirs: Vec<&str> = parent_str.split('/').filter(|p| !p.is_empty()).collect();
                    let mut cur = String::new();
                    for d in dirs {
                        cur.push('/');
                        cur.push_str(d);
                        let _ = ftp.mkdir(&cur);
                    }
                }
            }
        }

        if fp.is_empty_dir {
            let _ = ftp.mkdir(&remote_path);
            total_sent += fp.size;
            let _ = tx.send(FtpEvent::Progress(serde_json::json!({
                "fileName": fp.name, "fileProgress": 100,
                "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
                "sentBytes": total_sent, "totalBytes": total_size,
                "currentFile": i + 1, "totalFiles": files.len(),
            })));
            continue;
        }

        let local_data = std::fs::read(&fp.path)
            .map_err(|e| {
                let msg = format!("读取文件失败: {}", e);
                let _ = tx.send(FtpEvent::Error(serde_json::json!({
                    "message": msg, "currentFile": i + 1, "totalFiles": files.len(),
                })));
                msg
            })?;

        let mut reader = std::io::Cursor::new(&local_data);
        ftp.put_file(&remote_path, &mut reader)
            .map_err(|e| {
                let msg = format!("FTP 上传失败: {}", e);
                let _ = tx.send(FtpEvent::Error(serde_json::json!({
                    "message": msg, "currentFile": i + 1, "totalFiles": files.len(),
                })));
                msg
            })?;

        total_sent += fp.size;
        let _ = tx.send(FtpEvent::Progress(serde_json::json!({
            "fileName": fp.name, "fileProgress": 100,
            "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
            "sentBytes": total_sent, "totalBytes": total_size,
            "currentFile": i + 1, "totalFiles": files.len(),
        })));
    }

    let _ = ftp.quit();
    Ok(())
}
