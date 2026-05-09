use std::path::Path;

pub fn validate_file_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 255 {
        return false;
    }
    let illegal = ['<', '>', ':', '"', '|', '?', '*', '\x00'];
    if name.chars().any(|c| illegal.contains(&c) || (c as u32) < 32) {
        return false;
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4",
                    "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3",
                    "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    if reserved.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        return false;
    }
    true
}

pub fn validate_file_size(size: u64) -> bool {
    size <= 10 * 1024 * 1024 * 1024 // 10GB
}

pub fn validate_ip(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().is_ok()
}

pub fn validate_port(port: u16) -> bool {
    port >= 1024
}

pub fn generate_device_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    format!("{:x}", ts)
}

pub fn sanitize_path(input: &str) -> String {
    input
        .replace(&['<', '>', ':', '"', '|', '?', '*'][..], "")
        .replace('\x00', "")
        .trim()
        .to_string()
}

/// Calculate total size and file count of a directory
pub fn calculate_folder_size(dir_path: &Path) -> (u64, u64) {
    let mut total_size = 0u64;
    let mut file_count = 0u64;
    walk_dir(dir_path, &mut total_size, &mut file_count);
    (total_size, file_count)
}

fn walk_dir(dir: &Path, total_size: &mut u64, file_count: &mut u64) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_dir(&path, total_size, file_count);
            } else if let Ok(meta) = path.metadata() {
                *total_size += meta.len();
                *file_count += 1;
            }
        }
    }
}
