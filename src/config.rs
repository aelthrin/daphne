// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::i18n::Language;
use crate::ui::theme::ThemeMode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// Her bir hedef ses çıkışı için kaydedilen kullanıcı ayarları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputTargetConfig {
    pub enabled: bool,
    /// Ses kazancı (1.0 = %100, 0.0 = %0, 2.0 = %200).
    pub volume: f32,
    pub muted: bool,
    /// Milisaniye cinsinden gecikme telafisi (0..=3000 ms).
    pub delay_ms: u32,
}

impl Default for OutputTargetConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            volume: 1.0,
            muted: false,
            delay_ms: 0,
        }
    }
}

/// Karıştırıcı sekmesindeki uygulama sıralama modu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MixerSortMode {
    #[default]
    Default,
    Alphabetical,
    MostUsed,
    RecentlyUsed,
}

/// Uygulama bazlı hafif yerel kullanım istatistiği (Sık / Son Kullanılanlar sıralaması için).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppUsageStats {
    pub use_count: u64,
    pub last_used_secs: u64,
}

/// Uygulama genel ayarları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Kaynak cihaz ID'si (`None` ise Windows varsayılan çıkış cihazı kullanılır).
    pub source_device_id: Option<String>,
    /// Hedef cihaz ID -> hedef ayarları.
    pub targets: HashMap<String, OutputTargetConfig>,
    /// Uygulama açıldığında yönlendirmeyi otomatik başlat.
    pub auto_start_routing: bool,
    /// Pencere kapatıldığında sistem tepsisine küçült.
    pub minimize_to_tray: bool,
    /// Windows açılışında Daphne'yi otomatik başlat.
    #[serde(default)]
    pub launch_with_windows: bool,
    /// MD3 Tema Modu (Açık / Koyu).
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Arayüz dili (Türkçe / English).
    #[serde(default)]
    pub language: Language,
    /// Karıştırıcı uygulama sıralama tercihi.
    #[serde(default)]
    pub mixer_sort_mode: MixerSortMode,
    /// Uygulama bazlı kullanım sıklığı ve son kullanım zamanı.
    #[serde(default)]
    pub mixer_app_stats: HashMap<String, AppUsageStats>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            source_device_id: None,
            targets: HashMap::new(),
            auto_start_routing: false,
            minimize_to_tray: true,
            launch_with_windows: false,
            theme_mode: ThemeMode::Dark,
            language: Language::Tr,
            mixer_sort_mode: MixerSortMode::Default,
            mixer_app_stats: HashMap::new(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA")
            .map(|dir| PathBuf::from(dir).join("Daphne").join("config.json"))
    }

    fn legacy_config_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|dir| {
            PathBuf::from(dir)
                .join("daphne")
                .join("Daphne")
                .join("config")
                .join("config.json")
        })
    }

    pub fn load() -> Self {
        let content = Self::config_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .or_else(|| Self::legacy_config_path().and_then(|p| fs::read_to_string(p).ok()));
        match content {
            Some(text) => serde_json::from_str(&text).unwrap_or_default(),
            None => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
