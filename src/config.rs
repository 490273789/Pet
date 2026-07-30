use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PetPack {
    Handsome,
    Beautiful,
    Cats,
    Dogs,
}

impl PetPack {
    pub const ALL: [Self; 4] = [Self::Handsome, Self::Beautiful, Self::Cats, Self::Dogs];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Handsome => "帅哥组（5 个）",
            Self::Beautiful => "美女组（5 个）",
            Self::Cats => "猫咪组（3 只）",
            Self::Dogs => "狗狗组（3 只）",
        }
    }

    pub const fn count(self) -> usize {
        match self {
            Self::Handsome | Self::Beautiful => 5,
            Self::Cats | Self::Dogs => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "左上角",
            Self::TopRight => "右上角",
            Self::BottomLeft => "左下角",
            Self::BottomRight => "右下角",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityArea {
    pub monitor_id: String,
    pub corner: Corner,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettingsV1 {
    pub schema_version: u32,
    pub call_text: String,
    pub voice_enabled: bool,
    pub pet_pack: PetPack,
    pub activity_area: ActivityArea,
}

impl Default for AppSettingsV1 {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            call_text: "爸爸".to_owned(),
            voice_enabled: true,
            pet_pack: PetPack::Handsome,
            activity_area: ActivityArea {
                monitor_id: "primary".to_owned(),
                corner: Corner::BottomRight,
                width: 640,
                height: 260,
            },
        }
    }
}

impl AppSettingsV1 {
    pub fn validate_and_normalize(&mut self) -> Result<(), SettingsError> {
        if self.schema_version != SETTINGS_SCHEMA_VERSION {
            return Err(SettingsError::UnsupportedSchema(self.schema_version));
        }

        self.call_text = self.call_text.trim().to_owned();
        let length = self.call_text.chars().count();
        if !(1..=30).contains(&length) {
            return Err(SettingsError::InvalidCallText);
        }

        if !(360..=1200).contains(&self.activity_area.width) {
            return Err(SettingsError::InvalidWidth(self.activity_area.width));
        }
        if !(180..=600).contains(&self.activity_area.height) {
            return Err(SettingsError::InvalidHeight(self.activity_area.height));
        }
        if self.activity_area.monitor_id.trim().is_empty() {
            self.activity_area.monitor_id = "primary".to_owned();
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("不支持的配置版本：{0}")]
    UnsupportedSchema(u32),
    #[error("叫声内容必须为 1–30 个字符")]
    InvalidCallText,
    #[error("活动区域宽度必须在 360–1200 之间，当前为 {0}")]
    InvalidWidth(u32),
    #[error("活动区域高度必须在 180–600 之间，当前为 {0}")]
    InvalidHeight(u32),
    #[error("无法读写配置：{0}")]
    Io(#[from] io::Error),
    #[error("无法解析配置：{0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug)]
pub struct ConfigStore {
    path: PathBuf,
}

#[derive(Debug)]
pub struct LoadResult {
    pub settings: AppSettingsV1,
    pub warning: Option<String>,
}

impl ConfigStore {
    pub fn for_app() -> Self {
        let path = ProjectDirs::from("com", "cornerpet", "Corner Pet")
            .map(|dirs| dirs.config_dir().join("settings.json"))
            .unwrap_or_else(|| PathBuf::from("settings.json"));
        Self { path }
    }

    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> LoadResult {
        match self.load_inner() {
            Ok(settings) => LoadResult {
                settings,
                warning: None,
            },
            Err(error) => {
                let warning = if self.path.exists() {
                    match self.back_up_invalid() {
                        Ok(path) => format!(
                            "配置无效，已恢复默认值。原文件已备份到 {}（{error}）",
                            path.display()
                        ),
                        Err(backup_error) => {
                            format!("配置无效，已恢复默认值；备份失败：{backup_error}（{error}）")
                        }
                    }
                } else {
                    format!("使用默认配置：{error}")
                };
                LoadResult {
                    settings: AppSettingsV1::default(),
                    warning: Some(warning),
                }
            }
        }
    }

    fn load_inner(&self) -> Result<AppSettingsV1, SettingsError> {
        if !self.path.exists() {
            return Ok(AppSettingsV1::default());
        }
        let bytes = fs::read(&self.path)?;
        let mut settings: AppSettingsV1 = serde_json::from_slice(&bytes)?;
        settings.validate_and_normalize()?;
        Ok(settings)
    }

    pub fn save(&self, settings: &AppSettingsV1) -> Result<(), SettingsError> {
        let mut normalized = settings.clone();
        normalized.validate_and_normalize()?;
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;

        let data = serde_json::to_vec_pretty(&normalized)?;
        let temp_path = self.path.with_extension("json.tmp");
        let backup_path = self.path.with_extension("json.bak");
        fs::write(&temp_path, data)?;

        if self.path.exists() {
            let _ = fs::remove_file(&backup_path);
            fs::rename(&self.path, &backup_path)?;
        }

        match fs::rename(&temp_path, &self.path) {
            Ok(()) => {
                let _ = fs::remove_file(&backup_path);
                Ok(())
            }
            Err(error) => {
                if backup_path.exists() {
                    let _ = fs::rename(&backup_path, &self.path);
                }
                Err(SettingsError::Io(error))
            }
        }
    }

    fn back_up_invalid(&self) -> Result<PathBuf, io::Error> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let backup = self.path.with_extension(format!("invalid-{stamp}.json"));
        fs::rename(&self.path, &backup)?;
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_product_spec() {
        let settings = AppSettingsV1::default();
        assert_eq!(settings.call_text, "爸爸");
        assert!(settings.voice_enabled);
        assert_eq!(settings.pet_pack, PetPack::Handsome);
        assert_eq!(settings.activity_area.corner, Corner::BottomRight);
        assert_eq!(settings.activity_area.width, 640);
        assert_eq!(settings.activity_area.height, 260);
    }

    #[test]
    fn normalizes_call_text_and_rejects_invalid_area() {
        let mut settings = AppSettingsV1 {
            call_text: "  你好  ".to_owned(),
            ..AppSettingsV1::default()
        };
        settings.validate_and_normalize().unwrap();
        assert_eq!(settings.call_text, "你好");

        settings.activity_area.width = 200;
        assert!(matches!(
            settings.validate_and_normalize(),
            Err(SettingsError::InvalidWidth(200))
        ));
    }

    #[test]
    fn invalid_config_is_backed_up_and_defaults_are_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{not-json").unwrap();
        let store = ConfigStore::at(path.clone());
        let result = store.load();

        assert_eq!(result.settings, AppSettingsV1::default());
        assert!(result.warning.is_some());
        assert!(!path.exists());
        assert!(fs::read_dir(dir.path()).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("invalid")
        }));
    }

    #[test]
    fn unknown_schema_is_backed_up_and_defaults_are_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = AppSettingsV1 {
            schema_version: 99,
            ..AppSettingsV1::default()
        };
        fs::write(&path, serde_json::to_vec(&settings).unwrap()).unwrap();

        let result = ConfigStore::at(path.clone()).load();

        assert_eq!(result.settings, AppSettingsV1::default());
        assert!(result.warning.unwrap().contains("不支持的配置版本"));
        assert!(!path.exists());
    }

    #[test]
    fn save_round_trip_is_valid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let store = ConfigStore::at(path);
        let settings = AppSettingsV1 {
            pet_pack: PetPack::Cats,
            ..AppSettingsV1::default()
        };
        store.save(&settings).unwrap();
        assert_eq!(store.load().settings, settings);
    }
}
