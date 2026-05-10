use super::{FileToSend, RemoteDest};
use std::path::Path;
use tauri::Emitter;

pub async fn upload(
    handle: &tauri::AppHandle,
    files: &[FileToSend],
    dest: &RemoteDest,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    let protocol = if dest.port == 443 { "https" } else { "http" };
    let base_url = format!("{}://{}:{}{}", protocol, dest.host, dest.port, dest.path);

    let _ = handle.emit("send-status", serde_json::json!({
        "status": "connecting",
        "text": "正在连接...",
        "detail": format!("{}:{}", dest.host, dest.port),
        "currentFile": 1, "totalFiles": files.len(),
    }));

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {}", e))?;

    // Test connection with PROPFIND
    let test_req = client
        .request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), &base_url)
        .basic_auth(&dest.user, Some(&dest.pass))
        .send()
        .await;

    match test_req {
        Ok(resp) if resp.status().is_success() || resp.status() == 207 => {}
        Ok(resp) => {
            let status = resp.status();
            let detail = match status.as_u16() {
                401 => "身份验证失败 - 用户名或密码错误",
                403 => "访问被拒绝 - 权限不足",
                404 => "路径不存在 - 请检查远程路径",
                405 => "服务器不支持此操作 - 可能不是 WebDAV 服务",
                500 => "服务器内部错误",
                502 => "网关错误 - 服务器不可用",
                503 => "服务不可用",
                _ => "未知错误",
            };
            return Err(format!("WebDAV 连接失败 (HTTP {}): {}", status.as_u16(), detail));
        }
        Err(e) => {
            if e.is_connect() {
                return Err(format!("WebDAV 无法连接 - {}:{} 不可达", dest.host, dest.port));
            } else if e.is_timeout() {
                return Err(format!("WebDAV 连接超时 - {} 无响应", dest.host));
            }
            return Err(format!("WebDAV 请求失败: {}", e));
        }
    }

    let _ = handle.emit("send-status", serde_json::json!({
        "status": "connected",
        "text": "连接验证成功",
        "detail": format!("已连接到 {}", dest.host),
        "currentFile": 1, "totalFiles": files.len(),
    }));

    let total_size: u64 = files.iter().map(|f| f.size).sum();
    let mut total_sent: u64 = 0;

    for (i, fp) in files.iter().enumerate() {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("用户取消发送".into());
        }

        let _ = handle.emit("send-file-start", serde_json::json!({
            "fileName": fp.name,
            "currentFile": i + 1,
            "totalFiles": files.len(),
        }));

        // Ensure parent directories exist
        if let Some(parent) = Path::new(&fp.name).parent() {
            if let Some(p) = parent.to_str() {
                if !p.is_empty() && p != "." {
                    let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
                    let mut cur = String::new();
                    for part in parts {
                        cur.push('/');
                        cur.push_str(part);
                        let dir_url = format!("{}{}", base_url, cur);
                        let _ = client.request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), &dir_url)
                            .basic_auth(&dest.user, Some(&dest.pass))
                            .send()
                            .await;
                    }
                }
            }
        }

        let file_url = format!("{}/{}", base_url.trim_end_matches('/'), fp.name.trim_start_matches('/'));

        if fp.is_empty_dir {
            let _ = client.request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), &file_url)
                .basic_auth(&dest.user, Some(&dest.pass))
                .send()
                .await;
            total_sent += fp.size;
            let _ = handle.emit("send-progress", serde_json::json!({
                "fileName": fp.name, "fileProgress": 100,
                "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
                "sentBytes": total_sent, "totalBytes": total_size,
                "currentFile": i + 1, "totalFiles": files.len(),
            }));
            continue;
        }

        let data = tokio::fs::read(&fp.path)
            .await
            .map_err(|e| format!("读取文件失败 {}: {}", fp.path, e))?;

        let resp = client.put(&file_url)
            .basic_auth(&dest.user, Some(&dest.pass))
            .body(data)
            .send()
            .await
            .map_err(|e| format!("WebDAV 上传失败: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("WebDAV 上传失败: HTTP {}", resp.status()));
        }

        total_sent += fp.size;
        let _ = handle.emit("send-progress", serde_json::json!({
            "fileName": fp.name, "fileProgress": 100,
            "totalProgress": if total_size > 0 { (total_sent as f64 / total_size as f64 * 100.0) as u32 } else { 100 },
            "sentBytes": total_sent, "totalBytes": total_size,
            "currentFile": i + 1, "totalFiles": files.len(),
        }));
    }

    Ok(())
}
