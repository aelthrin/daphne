// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::i18n::Language;
use crate::ui::theme::ThemeMode;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

/// Win32 RegisterHotKey değiştirici bayrakları (platform sabitleriyle birebir uyumlu).
pub const HOTKEY_MOD_ALT: u32 = 0x0001;
pub const HOTKEY_MOD_CONTROL: u32 = 0x0002;
pub const HOTKEY_MOD_SHIFT: u32 = 0x0004;
pub const HOTKEY_MOD_WIN: u32 = 0x0008;

/// Özelleştirilebilir global kısayol tanımı (Win32 `modifiers` + `vk`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub modifiers: u32,
    pub vk: u32,
}

impl HotkeyBinding {
    pub const fn new(modifiers: u32, vk: u32) -> Self {
        Self { modifiers, vk }
    }

    pub const fn ctrl_shift_d() -> Self {
        Self::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT, 0x44) // 'D'
    }

    pub const fn ctrl_alt_v() -> Self {
        Self::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT, 0x56) // 'V'
    }

    pub const fn ctrl_alt_x() -> Self {
        Self::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT, 0x58) // 'X'
    }

    /// Sıralı 3 hazır kısayol seçeneği (ilki varsayılan & önerilen: Ctrl + Shift + D).
    pub const fn presets() -> [Self; 3] {
        [Self::ctrl_shift_d(), Self::ctrl_alt_v(), Self::ctrl_alt_x()]
    }

    pub fn is_preset(&self) -> bool {
        Self::presets().iter().any(|p| p == self)
    }

    /// En az 1 değiştirici (Ctrl / Alt / Shift / Win) + 1 geçerli ana tuş gerektirir.
    pub fn is_valid(&self) -> bool {
        (self.modifiers & (HOTKEY_MOD_ALT | HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT | HOTKEY_MOD_WIN))
            != 0
            && self.vk != 0
    }

    /// Kısayolu okunaklı biçimde döndürür (ör. `Ctrl + Win + Z`).
    pub fn display_label(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if (self.modifiers & HOTKEY_MOD_CONTROL) != 0 {
            parts.push("Ctrl".to_string());
        }
        if (self.modifiers & HOTKEY_MOD_WIN) != 0 {
            parts.push("Win".to_string());
        }
        if (self.modifiers & HOTKEY_MOD_ALT) != 0 {
            parts.push("Alt".to_string());
        }
        if (self.modifiers & HOTKEY_MOD_SHIFT) != 0 {
            parts.push("Shift".to_string());
        }
        parts.push(vk_to_display_name(self.vk));
        parts.join(" + ")
    }
}

impl Default for HotkeyBinding {
    fn default() -> Self {
        Self::ctrl_shift_d()
    }
}

fn vk_to_display_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x08 => "Backspace".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        other => format!("VK_{other:02X}"),
    }
}

fn default_true() -> bool {
    true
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
    /// "Windows ile başlat" ilk kez açıldığında "Açılışta otomatik yönlendir" ile tek seferlik bağlandı mı?
    #[serde(default)]
    pub startup_auto_route_linked: bool,
    /// Global Karıştırıcı kısayolu etkin mi?
    #[serde(default = "default_true")]
    pub global_hotkey_enabled: bool,
    /// Global Karıştırıcı kısayol kombinasyonu (varsayılan: Ctrl + Shift + D).
    #[serde(default)]
    pub global_hotkey_binding: HotkeyBinding,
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
    /// Karıştırıcıda favori (en üste sabitli) uygulama anahtarları.
    #[serde(default)]
    pub mixer_favorite_apps: HashSet<String>,
    /// Karıştırıcıda gizlenen uygulamalar (`key -> görünen ad`).
    #[serde(default)]
    pub mixer_hidden_apps: HashMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            source_device_id: None,
            targets: HashMap::new(),
            auto_start_routing: false,
            minimize_to_tray: true,
            launch_with_windows: false,
            startup_auto_route_linked: false,
            global_hotkey_enabled: true,
            global_hotkey_binding: HotkeyBinding::default(),
            theme_mode: ThemeMode::Dark,
            language: Language::Tr,
            mixer_sort_mode: MixerSortMode::Default,
            mixer_app_stats: HashMap::new(),
            mixer_favorite_apps: HashSet::new(),
            mixer_hidden_apps: HashMap::new(),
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

    /// Uygulamayı favorilere ekler veya favorilerden çıkarır.
    pub fn toggle_favorite_app(&mut self, key: &str) {
        if !self.mixer_favorite_apps.remove(key) {
            self.mixer_favorite_apps.insert(key.to_string());
        }
    }

    /// Uygulamayı karıştırıcıdan gizler; favorilerdeyse otomatik çıkarır.
    pub fn hide_app(&mut self, key: &str, display_name: &str) {
        self.mixer_favorite_apps.remove(key);
        self.mixer_hidden_apps
            .insert(key.to_string(), display_name.to_string());
    }

    /// Gizli uygulamayı tekrar görünür yapar.
    pub fn unhide_app(&mut self, key: &str) -> bool {
        self.mixer_hidden_apps.remove(key).is_some()
    }

    /// Tüm gizli uygulamaları tekrar görünür yapar.
    pub fn unhide_all_apps(&mut self) -> bool {
        if self.mixer_hidden_apps.is_empty() {
            return false;
        }
        self.mixer_hidden_apps.clear();
        true
    }

    /// "Windows ile başlat" etkinse ve daha önce bağlanmadıysa tek seferlik olarak
    /// "Açılışta otomatik yönlendir" ayarını açar. Değişiklik yaptıysa `true` döner.
    pub fn sync_startup_auto_route(&mut self, startup_enabled: bool) -> bool {
        if startup_enabled && !self.startup_auto_route_linked {
            self.auto_start_routing = true;
            self.startup_auto_route_linked = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_config_deserializes_with_empty_favorites_and_hidden() {
        let legacy_json = r#"{
            "source_device_id": null,
            "targets": {},
            "auto_start_routing": false,
            "minimize_to_tray": true
        }"#;
        let cfg: AppConfig = serde_json::from_str(legacy_json).expect("legacy config should parse");
        assert!(cfg.mixer_favorite_apps.is_empty());
        assert!(cfg.mixer_hidden_apps.is_empty());
        assert!(cfg.global_hotkey_enabled);
        assert_eq!(cfg.global_hotkey_binding, HotkeyBinding::ctrl_shift_d());
        assert!(!cfg.startup_auto_route_linked);
    }

    #[test]
    fn hotkey_binding_presets_labels_and_roundtrip() {
        let presets = HotkeyBinding::presets();
        assert_eq!(presets.len(), 3);
        assert_eq!(presets[0].display_label(), "Ctrl + Shift + D");
        assert_eq!(presets[1].display_label(), "Ctrl + Alt + V");
        assert_eq!(presets[2].display_label(), "Ctrl + Alt + X");
        assert!(presets.iter().all(|p| p.is_preset() && p.is_valid()));

        let custom = HotkeyBinding::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT, 0x4B); // 'K'
        assert!(!custom.is_preset());
        assert!(custom.is_valid());
        assert_eq!(custom.display_label(), "Ctrl + Shift + K");

        let invalid_single = HotkeyBinding::new(0, 0x5A);
        assert!(!invalid_single.is_valid());

        let cfg = AppConfig {
            global_hotkey_binding: custom,
            ..Default::default()
        };
        let json = serde_json::to_string(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.global_hotkey_binding, custom);
    }

    #[test]
    fn hide_app_removes_from_favorites_and_unhide_restores() {
        let mut cfg = AppConfig::default();
        let key = "exe:c:\\apps\\music.exe";

        cfg.toggle_favorite_app(key);
        assert!(cfg.mixer_favorite_apps.contains(key));

        cfg.hide_app(key, "Music");
        assert!(!cfg.mixer_favorite_apps.contains(key));
        assert_eq!(cfg.mixer_hidden_apps.get(key).map(String::as_str), Some("Music"));

        assert!(cfg.unhide_app(key));
        assert!(cfg.mixer_hidden_apps.is_empty());
    }

    #[test]
    fn unhide_all_apps_clears_hidden_map() {
        let mut cfg = AppConfig::default();
        cfg.hide_app("exe:a.exe", "App A");
        cfg.hide_app("exe:b.exe", "App B");
        assert_eq!(cfg.mixer_hidden_apps.len(), 2);

        assert!(cfg.unhide_all_apps());
        assert!(cfg.mixer_hidden_apps.is_empty());
        assert!(!cfg.unhide_all_apps());
    }

    #[test]
    fn startup_auto_route_links_once_and_respects_manual_disable() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.auto_start_routing);
        assert!(!cfg.startup_auto_route_linked);

        // Kurulumda "Windows ile başlat" seçiliyse ilk açılışta otomatik yönlendirme aktifleşir.
        assert!(cfg.sync_startup_auto_route(true));
        assert!(cfg.auto_start_routing);
        assert!(cfg.startup_auto_route_linked);

        // Kullanıcı sonradan manuel kapattığında sonraki açılışlarda tekrar zorla açılmaz.
        cfg.auto_start_routing = false;
        assert!(!cfg.sync_startup_auto_route(true));
        assert!(!cfg.auto_start_routing);
        assert!(cfg.startup_auto_route_linked);
    }
}
