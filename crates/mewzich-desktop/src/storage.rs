use crate::theme::Theme;
use directories::{ProjectDirs, UserDirs};
use mewzich_core::{ApiKey, Quality, Track};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    #[default]
    Ask,
    Tray,
    Exit,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Download {
    pub track: Track,
    pub path: PathBuf,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: Theme,
    pub quality: Quality,
    pub favorites: Vec<Track>,
    pub downloads: Vec<Download>,
    pub reduce_motion: bool,
    pub enabled_plugins: Vec<String>,
    pub decoders: crate::decoders::DecoderSettings,
    pub close_behavior: CloseBehavior,
}
pub struct Storage {
    config: PathBuf,
    pub downloads: PathBuf,
}
impl Storage {
    pub fn new() -> Result<Self, String> {
        let project = ProjectDirs::from("com", "mewzich", "MewZich").ok_or("无法找到应用目录")?;
        let music = UserDirs::new()
            .and_then(|u| {
                u.audio_dir()
                    .or_else(|| u.download_dir())
                    .map(|p| p.to_owned())
            })
            .ok_or("无法找到音乐或下载目录")?;
        fs::create_dir_all(project.config_dir()).map_err(|_| "无法创建配置目录")?;
        Ok(Self {
            config: project.config_dir().join("preferences.json"),
            downloads: music.join("MewZich"),
        })
    }
    pub fn load(&self) -> Result<Preferences, String> {
        match fs::read(&self.config) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|_| "配置文件无法读取，原文件已保留".into())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Preferences::default()),
            Err(_) => Err("无法读取应用配置".into()),
        }
    }
    pub fn save(&self, prefs: &Preferences) -> Result<(), String> {
        let parent = self.config.parent().ok_or("无效的配置目录")?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|_| "无法创建配置临时文件")?;
        serde_json::to_writer_pretty(file.as_file_mut(), prefs).map_err(|_| "无法序列化配置")?;
        file.flush().map_err(|_| "无法写入配置")?;
        file.persist(&self.config).map_err(|_| "无法保存配置")?;
        Ok(())
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn vault() -> Result<keyring::Entry, String> {
    keyring::Entry::new("com.mewzich.desktop", "chksz-api-key")
        .map_err(|_| "无法连接系统凭据库".into())
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn load_key() -> Result<Option<ApiKey>, String> {
    match vault()?.get_password() {
        Ok(value) => ApiKey::parse(&value).map(Some).map_err(|e| e.to_string()),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("无法读取系统凭据库，请重新导入 Key".into()),
    }
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn save_key(key: &ApiKey) -> Result<(), String> {
    vault()?
        .set_password(key.expose_for_authentication())
        .map_err(|_| "系统凭据库保存失败；Key 仅在本次会话使用".into())
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn delete_key() -> Result<(), String> {
    match vault()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("无法删除系统凭据，请在系统凭据管理器中处理".into()),
    }
}
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn load_key() -> Result<Option<ApiKey>, String> {
    Ok(None)
}
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn save_key(_: &ApiKey) -> Result<(), String> {
    Err("当前平台暂未接入系统凭据库".into())
}
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn delete_key() -> Result<(), String> {
    Ok(())
}
