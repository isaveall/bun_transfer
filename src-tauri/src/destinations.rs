use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Destination {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub dest_type: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub pass: String,
    #[serde(default, alias = "keyPath")]
    pub key_path: Option<String>,
    #[serde(default, alias = "authType")]
    pub auth_type: Option<String>,
    #[serde(default, alias = "isDefault")]
    pub is_default: bool,
    #[serde(default)]
    pub anonymous: bool,
    #[serde(default, alias = "ftpMode")]
    pub ftp_mode: Option<String>,
    #[serde(default)]
    pub tls: Option<String>,
    #[serde(default)]
    pub share: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
}

pub fn get_dest_file_path(app_data_dir: &PathBuf) -> PathBuf {
    app_data_dir.join("destinations.json")
}

pub fn load_destinations(path: &PathBuf) -> Vec<Destination> {
    match fs::read_to_string(path) {
        Ok(content) => {
            serde_json::from_str::<Vec<Destination>>(&content)
                .unwrap_or_default()
                .into_iter()
                .filter(|d| {
                    let valid_types = ["local", "ftp", "sftp", "webdav", "smb"];
                    !d.dest_type.is_empty()
                        && !d.name.is_empty()
                        && valid_types.contains(&d.dest_type.as_str())
                })
                .collect()
        }
        Err(_) => Vec::new(),
    }
}

pub fn save_destinations(path: &PathBuf, destinations: &[Destination]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(destinations).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}
