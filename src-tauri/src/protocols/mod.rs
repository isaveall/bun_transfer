pub mod ftp;
pub mod sftp;
pub mod webdav;
pub mod smb;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDest {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
    pub path: String,
    pub dest_type: String,
    pub anonymous: bool,
    pub ftp_mode: Option<String>,
    pub tls: Option<String>,
    pub share: Option<String>,
    pub domain: Option<String>,
    pub key_path: Option<String>,
    pub auth_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FileToSend {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_empty_dir: bool,
}

/// Translate std::io::Error to a user-friendly Chinese message.
pub fn translate_io_error(e: &std::io::Error, host: &str) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::ConnectionRefused => {
            format!("连接被拒绝 - {} 端口未开放或服务未启动", host)
        }
        ErrorKind::TimedOut => {
            format!("连接超时 - {} 无响应", host)
        }
        ErrorKind::NetworkUnreachable => {
            format!("网络不可达 - 无法访问 {}", host)
        }
        ErrorKind::HostUnreachable => {
            format!("主机不可达 - {} 不在线或防火墙阻止", host)
        }
        ErrorKind::AddrNotAvailable => {
            format!("地址不可用 - 请检查 {} 是否正确", host)
        }
        ErrorKind::NotFound => {
            format!("主机未找到 - {} 无法解析", host)
        }
        ErrorKind::PermissionDenied => "权限不足".into(),
        _ => format!("网络错误: {}", e),
    }
}
