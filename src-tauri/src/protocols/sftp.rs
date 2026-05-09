use super::{FileToSend, RemoteDest};
use std::io::Write;
use std::path::Path;
use tauri::Emitter;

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

    let handle_clone = handle.clone();
    let files_owned = files.to_vec();
    let dest_owned = dest.clone();
    let cancelled_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
        cancelled.load(std::sync::atomic::Ordering::SeqCst)
    ));

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SftpEvent>();

    let bg_task = tokio::task::spawn_blocking(move || {
        sftp_upload_sync(&files_owned, &dest_owned, &cancelled_flag, &tx)
    });

    while let Some(event) = rx.recv().await {
        match event {
            SftpEvent::Status(payload) => { let _ = handle.emit("send-status", payload); }
            SftpEvent::Error(payload) => { let _ = handle.emit("send-error", payload); }
            SftpEvent::FileStart(payload) => { let _ = handle.emit("send-file-start", payload); }
            SftpEvent::Progress(payload) => { let _ = handle.emit("send-progress", payload); }
        }
    }

    bg_task.await.map_err(|e| {
        let msg = format!("SFTP 任务失败: {}", e);
        let _ = handle_clone.emit("send-error", serde_json::json!({
            "message": msg, "currentFile": 1, "totalFiles": files.len(),
        }));
        msg
    })?
}

enum SftpEvent {
    Status(serde_json::Value),
    Error(serde_json::Value),
    FileStart(serde_json::Value),
    Progress(serde_json::Value),
}

fn send_err(
    e: impl std::fmt::Display,
    prefix: &str,
    current: usize,
    total: usize,
    tx: &tokio::sync::mpsc::UnboundedSender<SftpEvent>,
) -> String {
    let msg = format!("{}: {}", prefix, e);
    let _ = tx.send(SftpEvent::Error(serde_json::json!({
        "message": msg, "currentFile": current, "totalFiles": total,
    })));
    msg
}

fn emit_status(
    text: &str,
    detail: &str,
    tx: &tokio::sync::mpsc::UnboundedSender<SftpEvent>,
) {
    let _ = tx.send(SftpEvent::Status(serde_json::json!({
        "status": "connecting",
        "text": text,
        "detail": detail,
        "currentFile": 1, "totalFiles": 1,
    })));
}

fn sftp_upload_sync(
    files: &[FileToSend],
    dest: &RemoteDest,
    cancelled: &std::sync::atomic::AtomicBool,
    tx: &tokio::sync::mpsc::UnboundedSender<SftpEvent>,
) -> Result<(), String> {
    let dest_path = if dest.path.is_empty() { "/" } else { &dest.path };
    let addr = format!("{}:{}", dest.host, dest.port);

    emit_status("TCP 已连接, 正在进行认证...", &addr, tx);

    tracing::info!("[SFTP] connecting to {}", addr);

    let target = format!("{}@{}", dest.user, dest.host);
    let askpass_path = create_askpass_script(&dest.pass, &dest.host, tx)?;

    // Collect directories that need creating
    let dirs_to_create = collect_dirs(files, dest_path);

    if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
        cleanup(&askpass_path);
        return Err("用户取消发送".into());
    }

    // Step 1: Use ssh to create all directories (mkdir -p works in shell)
    if !dirs_to_create.is_empty() {
        let mkdir_cmd = dirs_to_create.iter()
            .map(|d| format!("mkdir -p '{}'", d.replace('\'', "'\\''")))
            .collect::<Vec<_>>()
            .join(" && ");

        emit_status("正在创建远程目录...", &addr, tx);
        tracing::info!("[SFTP] creating dirs via ssh: {} dirs", dirs_to_create.len());

        let mut ssh_cmd = std::process::Command::new("ssh");
        ssh_cmd.env("SSH_ASKPASS", &askpass_path);
        ssh_cmd.env("SSH_ASKPASS_REQUIRE", "force");
        ssh_cmd.env("DISPLAY", "");
        ssh_cmd.arg("-o").arg("StrictHostKeyChecking=no");
        ssh_cmd.arg("-o").arg("ConnectTimeout=15");
        if let Some(key) = &dest.key_path {
            if !key.is_empty() {
                ssh_cmd.arg("-i").arg(key);
            }
        }
        if dest.port != 22 {
            ssh_cmd.arg("-p").arg(dest.port.to_string());
        }
        ssh_cmd.arg(&target);
        ssh_cmd.arg(mkdir_cmd);

        let ssh_out = ssh_cmd.output()
            .map_err(|e| send_err(e, "SSH 目录创建命令启动失败", 1, files.len(), tx))?;

        if !ssh_out.status.success() {
            let stderr = String::from_utf8_lossy(&ssh_out.stderr);
            tracing::info!("[SFTP] ssh mkdir stderr: {}", stderr);
            // Non-fatal: some servers reject mkdir for existing dirs; continue anyway
            tracing::info!("[SFTP] ssh mkdir warnings, continuing with file upload");
        }
    }

    if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
        cleanup(&askpass_path);
        return Err("用户取消发送".into());
    }

    // Step 2: Build sftp batch commands (file uploads only — no mkdir)
    let batch_cmds = build_batch_commands(files, dest_path, tx)?;
    emit_status("正在通过 SFTP 传输文件...", &addr, tx);

    // Build sftp command
    let mut cmd = std::process::Command::new("sftp");
    cmd.env("SSH_ASKPASS", &askpass_path);
    cmd.env("SSH_ASKPASS_REQUIRE", "force");
    cmd.env("DISPLAY", "");
    cmd.arg("-o").arg("StrictHostKeyChecking=no");
    cmd.arg("-o").arg("ConnectTimeout=15");
    if let Some(key) = &dest.key_path {
        if !key.is_empty() {
            cmd.arg("-i").arg(key);
        }
    }
    if dest.port != 22 {
        cmd.arg("-P").arg(dest.port.to_string());
    }
    cmd.arg("-b").arg("-");
    cmd.arg(&target);
    cmd.stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    tracing::info!("[SFTP] spawning sftp command for {}", target);

    let mut child = cmd.spawn()
        .map_err(|e| send_err(e, "SFTP 命令启动失败 - 请确认系统已安装 OpenSSH", 1, files.len(), tx))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(batch_cmds.as_bytes())
            .map_err(|e| send_err(e, "SFTP 批处理命令写入失败", 1, files.len(), tx))?;
    }

    let output = child.wait_with_output()
        .map_err(|e| send_err(e, "SFTP 执行失败", 1, files.len(), tx))?;

    cleanup(&askpass_path);

    if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("用户取消发送".into());
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let full_output = format!("{}\n{}", stderr, stdout).trim().to_string();

        tracing::info!("[SFTP] sftp stderr: {}", stderr);
        tracing::info!("[SFTP] sftp stdout: {}", stdout);

        let msg = parse_sftp_error(&full_output, &dest.host, &dest.user);
        let _ = tx.send(SftpEvent::Error(serde_json::json!({
            "message": msg, "currentFile": 1, "totalFiles": files.len(),
        })));
        return Err(msg);
    }

    let _ = tx.send(SftpEvent::Status(serde_json::json!({
        "status": "success",
        "text": "发送完成",
        "detail": format!("已发送到 {}:{}", dest.host, dest.port),
        "currentFile": 1, "totalFiles": files.len(),
    })));

    tracing::info!("[SFTP] transfer completed successfully");
    Ok(())
}

/// Collect all unique remote directories that need to exist.
fn collect_dirs(files: &[FileToSend], dest_path: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    for fp in files {
        let remote = format!("{}/{}", dest_path.trim_end_matches('/'), fp.name.trim_start_matches('/'));
        let dir = if fp.is_empty_dir {
            remote.clone()
        } else {
            Path::new(&remote)
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("/")
                .to_string()
        };
        if !dir.is_empty() && dir != "/" && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Create a temporary SSH_ASKPASS script that prints the password.
fn create_askpass_script(
    password: &str,
    host: &str,
    tx: &tokio::sync::mpsc::UnboundedSender<SftpEvent>,
) -> Result<String, String> {
    let askpass_dir = std::env::temp_dir().join("file-transfer-sftp");
    std::fs::create_dir_all(&askpass_dir)
        .map_err(|e| send_err(e, "创建临时目录失败", 1, 1, tx))?;

    let askpass_path = askpass_dir.join("askpass.sh");

    let script = format!(
        "#!/bin/bash\necho '{}'",
        password.replace('\'', "'\\''")
    );

    std::fs::write(&askpass_path, &script)
        .map_err(|e| send_err(e, "创建 SSH_ASKPASS 脚本失败", 1, 1, tx))?;

    // Make executable
    let _ = std::process::Command::new("chmod")
        .arg("700")
        .arg(&askpass_path)
        .status();

    tracing::info!("[SFTP] created SSH_AASKPASS script for {}", host);
    Ok(askpass_path.to_string_lossy().to_string())
}

/// Build sftp batch commands: put for files only (directories are created via ssh).
fn build_batch_commands(
    files: &[FileToSend],
    dest_path: &str,
    _tx: &tokio::sync::mpsc::UnboundedSender<SftpEvent>,
) -> Result<String, String> {
    let mut cmds = String::new();

    for fp in files {
        if fp.is_empty_dir {
            continue;
        }
        let remote = format!("{}/{}", dest_path.trim_end_matches('/'), fp.name.trim_start_matches('/'));
        let local = &fp.path;

        if !Path::new(local).exists() {
            return Err(format!("文件不存在: {}", local));
        }

        cmds.push_str(&format!("put \"{}\" \"{}\"\n", local.replace('"', "\\\""), remote));
    }

    tracing::info!("[SFTP] batch commands:\n{}", cmds);
    Ok(cmds)
}

/// Parse sftp stderr for error messages.
fn parse_sftp_error(stderr: &str, host: &str, user: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("connection refused") || lower.contains("connect to host") {
        format!("SFTP 连接被拒绝 - {}:22 端口未开放或服务未启动", host)
    } else if lower.contains("timeout") || lower.contains("timed out") {
        format!("SFTP 连接超时 - {} 无响应", host)
    } else if lower.contains("permission denied") || lower.contains("password") || lower.contains("authenticat") {
        format!("SFTP 身份验证失败 - 用户名 {} 或密码错误", user)
    } else if lower.contains("no route") || lower.contains("unreachable") {
        format!("SFTP 网络不可达 - 无法访问 {}", host)
    } else if lower.contains("host key") || lower.contains("known_hosts") {
        format!("SFTP 主机密钥验证失败 - 请检查远程主机密钥")
    } else if lower.contains("no such file") || lower.contains("not found") || lower.contains("stat failed") {
        format!("SFTP 远程目录不存在 - 请检查远程路径是否正确")
    } else if lower.contains("permission denied") && lower.contains("put") {
        format!("SFTP 文件写入权限不足 - 请检查远程目录权限")
    } else if lower.contains("Couldn't open") {
        format!("SFTP 本地文件读取失败 - {}", stderr.trim())
    } else {
        // Extract meaningful line
        let meaningful = stderr.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with("Connecting"))
            .next_back()
            .unwrap_or("未知错误");
        format!("SFTP 传输失败: {}", meaningful.trim())
    }
}

fn cleanup(askpass_path: &str) {
    let _ = std::fs::remove_file(askpass_path);
}
