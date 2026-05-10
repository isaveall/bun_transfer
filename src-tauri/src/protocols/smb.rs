use super::{FileToSend, RemoteDest};
use std::process::Command;
use tauri::Emitter;

/// SMB upload using macOS `mount_smbfs` + file copy, or `smbclient` on Linux.
/// Rust SMB crate ecosystem is limited; fall back to system tools for reliability.
pub async fn upload(
    handle: &tauri::AppHandle,
    files: &[FileToSend],
    dest: &RemoteDest,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    let _ = handle.emit("send-status", serde_json::json!({
        "status": "connecting",
        "text": "正在连接...",
        "detail": format!("{}:{}", dest.host, dest.port),
        "currentFile": 1, "totalFiles": files.len(),
    }));

    let share = dest.share.as_deref().unwrap_or("Shared");
    let _domain = dest.domain.as_deref().unwrap_or("WORKGROUP");
    let user = if dest.user.is_empty() { "guest" } else { &dest.user };

    // Build SMB URL: smb://[domain;][user[:pass]@]host/share/path
    let smb_url = format!(
        "smb://{}:{}@{}:{}/{}{}",
        user, dest.pass, dest.host, dest.port, share,
        dest.path
    );

    // On macOS, use mount_smbfs
    let mount_point = format!("/tmp/file-transfer-smb-{}", std::process::id());
    let _ = std::fs::create_dir_all(&mount_point);

    let mount_result = Command::new("mount_smbfs")
        .arg(&smb_url)
        .arg(&mount_point)
        .output();

    match mount_result {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg_lower = stderr.to_lowercase();
            if msg_lower.contains("authentication") || msg_lower.contains("login") || msg_lower.contains("password") || msg_lower.contains("permission denied") {
                return Err("SMB 身份验证失败 - 用户名或密码错误".to_string());
            } else if msg_lower.contains("no route") || msg_lower.contains("unreachable") || msg_lower.contains("host is down") {
                return Err(format!("SMB 主机不可达 - {} 不在线或网络不通", dest.host));
            } else if msg_lower.contains("not found") || msg_lower.contains("no such") {
                return Err(format!("SMB 共享未找到 - 请检查共享名称: {}", share));
            } else if msg_lower.contains("timed out") || msg_lower.contains("time out") {
                return Err(format!("SMB 连接超时 - {} 无响应", dest.host));
            } else if msg_lower.contains("refused") {
                return Err(format!("SMB 连接被拒绝 - {}:{} 端口未开放", dest.host, dest.port));
            }
            return Err(format!("SMB 挂载失败: {}", stderr.trim()));
        }
        Err(e) => {
            return Err(format!("SMB 挂载命令执行失败: {}", e));
        }
    }

    let _ = handle.emit("send-status", serde_json::json!({
        "status": "connected",
        "text": "连接验证成功",
        "detail": format!("已连接到 {}\\{}", dest.host, share),
        "currentFile": 1, "totalFiles": files.len(),
    }));

    let total_size: u64 = files.iter().map(|f| f.size).sum();
    let mut total_sent: u64 = 0;

    for (i, fp) in files.iter().enumerate() {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            // Unmount before returning
            let _ = Command::new("umount").arg(&mount_point).output();
            return Err("用户取消发送".into());
        }

        let _ = handle.emit("send-file-start", serde_json::json!({
            "fileName": fp.name,
            "currentFile": i + 1,
            "totalFiles": files.len(),
        }));

        let dest_path = std::path::Path::new(&mount_point).join(fp.name.trim_start_matches('/'));

        // Ensure parent directory exists
        if let Some(parent) = dest_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        if fp.is_empty_dir {
            let _ = std::fs::create_dir_all(&dest_path);
            total_sent += fp.size;
            let _ = handle.emit("send-progress", serde_json::json!({
                "fileName": fp.name, "fileProgress": 100,
                "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
                "sentBytes": total_sent, "totalBytes": total_size,
                "currentFile": i + 1, "totalFiles": files.len(),
            }));
            continue;
        }

        std::fs::copy(&fp.path, &dest_path)
            .map_err(|e| format!("SMB 文件拷贝失败: {}", e))?;

        total_sent += fp.size;
        let _ = handle.emit("send-progress", serde_json::json!({
            "fileName": fp.name, "fileProgress": 100,
            "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
            "sentBytes": total_sent, "totalBytes": total_size,
            "currentFile": i + 1, "totalFiles": files.len(),
        }));
    }

    let _ = Command::new("umount").arg(&mount_point).output();
    let _ = std::fs::remove_dir(&mount_point);

    Ok(())
}
