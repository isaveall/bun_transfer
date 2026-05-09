use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOG_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init(log_dir: &PathBuf) {
    let _ = fs::create_dir_all(log_dir);
    let log_file = log_dir.join("debug.log");

    // Rotate if too large
    if let Ok(meta) = fs::metadata(&log_file) {
        if meta.len() > 10 * 1024 * 1024 {
            let backup = log_dir.join(format!("debug.log.{}.bak", std::time::UNIX_EPOCH.elapsed().unwrap().as_secs()));
            let _ = fs::rename(&log_file, &backup);
        }
    }

    if let Ok(mut guard) = LOG_FILE.lock() {
        *guard = Some(log_file);
    }
}

pub fn debug(msg: &str) {
    write_log("DEBUG", msg);
}

pub fn info(msg: &str) {
    write_log("INFO", msg);
}

pub fn warn(msg: &str) {
    write_log("WARN", msg);
}

pub fn error(msg: &str) {
    write_log("ERROR", msg);
}

fn write_log(level: &str, msg: &str) {
    let timestamp = chrono_now();
    let line = format!("[{}] [{}] {}\n", timestamp, level, msg);

    if let Ok(guard) = LOG_FILE.lock() {
        if let Some(ref path) = *guard {
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = file.write_all(line.as_bytes());
            }
        }
    }
}

fn chrono_now() -> String {
    use std::time::SystemTime;
    let ts = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap();
    let secs = ts.as_secs();
    // Simple ISO-like timestamp
    let days = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let mins = (time_secs % 3600) / 60;
    let secs = time_secs % 60;
    // Approximate date from UNIX epoch
    let (y, m, d) = civil_from_days(days as i64 + 719468);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", y, m, d, hours, mins, secs)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}
