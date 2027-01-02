// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};

/// Desteklenen uygulama dilleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    Tr,
    En,
}

/// Uygulamanın tüm arayüz ve sistem tepsisi metinleri.
#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub subtitle: &'static str,
    pub start: &'static str,
    pub stop: &'static str,
    pub refresh: &'static str,
    pub refresh_tooltip: &'static str,

    pub nav_routing: &'static str,
    pub nav_mixer: &'static str,
    pub nav_settings: &'static str,

    pub mixer_system_section: &'static str,
    pub mixer_master_volume: &'static str,
    pub mixer_output_device: &'static str,
    pub mixer_input_device: &'static str,
    pub mixer_default_option: &'static str,
    pub mixer_no_device: &'static str,
    pub mixer_title: &'static str,
    pub mixer_subtitle: &'static str,
    pub mixer_system_sounds: &'static str,
    pub mixer_empty: &'static str,
    pub mixer_expand_tooltip: &'static str,
    pub mixer_playing_tooltip: &'static str,
    pub mixer_sort_prefix: &'static str,
    pub mixer_sort_default: &'static str,
    pub mixer_sort_az: &'static str,
    pub mixer_sort_most_used: &'static str,
    pub mixer_sort_recently_used: &'static str,
    pub mixer_favorite_add_tooltip: &'static str,
    pub mixer_favorite_remove_tooltip: &'static str,
    pub mixer_hide_tooltip: &'static str,
    pub mixer_unhide_tooltip: &'static str,
    pub mixer_hidden_section_title: &'static str,

    pub source_device: &'static str,
    pub input_level: &'static str,
    pub default_windows_output: &'static str,
    pub selected_device_disconnected: &'static str,
    pub unknown: &'static str,

    pub target_outputs: &'static str,
    pub active_count_suffix: &'static str,
    pub mute_all: &'static str,
    pub unmute_all: &'static str,

    pub badge_source: &'static str,
    pub badge_active: &'static str,
    pub badge_error: &'static str,

    pub volume: &'static str,
    pub reset: &'static str,
    pub reset_volume_tooltip: &'static str,
    pub mute: &'static str,
    pub muted: &'static str,

    pub delay: &'static str,
    pub delay_tooltip: &'static str,
    pub reset_delay_tooltip: &'static str,
    pub range_prefix: &'static str,
    pub range_expand_hint: &'static str,
    pub range_max_hint: &'static str,

    pub settings_appearance: &'static str,
    pub settings_appearance_desc: &'static str,
    pub theme_dark: &'static str,
    pub theme_light: &'static str,

    pub settings_language: &'static str,
    pub settings_language_desc: &'static str,

    pub settings_system: &'static str,
    pub minimize_to_tray: &'static str,
    pub minimize_to_tray_desc: &'static str,
    pub auto_start_routing: &'static str,
    pub auto_start_routing_desc: &'static str,
    pub launch_with_windows: &'static str,
    pub launch_with_windows_desc: &'static str,
    pub global_hotkey: &'static str,
    pub global_hotkey_desc: &'static str,
    pub global_hotkey_preset_label: &'static str,
    pub global_hotkey_recommended_tag: &'static str,
    pub global_hotkey_custom_button: &'static str,
    pub global_hotkey_custom_prefix: &'static str,
    pub global_hotkey_recording_hint: &'static str,
    pub global_hotkey_custom_warning: &'static str,
    pub clean_memory: &'static str,
    pub clean_memory_tooltip: &'static str,
    pub settings_hidden_apps_title: &'static str,
    pub settings_hidden_apps_desc: &'static str,
    pub settings_show_all_hidden: &'static str,

    pub tray_tooltip: &'static str,
    pub tray_show: &'static str,
    pub tray_toggle: &'static str,
    pub tray_quit: &'static str,

    pub err_list_devices: &'static str,
    pub err_start_routing: &'static str,
}

pub const TR: Strings = Strings {
    subtitle: "Çoklu Çıkış Ses Yönlendirici",
    start: "Başlat",
    stop: "Durdur",
    refresh: "Yenile",
    refresh_tooltip: "Bağlı Windows ses cihazlarını yeniden tara",

    nav_routing: "Yönlendirme",
    nav_mixer: "Karıştırıcı",
    nav_settings: "Ayarlar",

    mixer_system_section: "Sistem",
    mixer_master_volume: "Genel Ses",
    mixer_output_device: "Çıkış cihazı",
    mixer_input_device: "Giriş cihazı",
    mixer_default_option: "Varsayılan",
    mixer_no_device: "Bağlı cihaz yok",
    mixer_title: "Uygulama Sesleri",
    mixer_subtitle: "Windows Ses Düzeyi Karıştırıcısı ile çift yönlü senkronize çalışır.",
    mixer_system_sounds: "Sistem Sesleri",
    mixer_empty: "Şu anda aktif ses oturumu bulunan bir uygulama yok.",
    mixer_expand_tooltip: "Uygulamanın çıkış ve giriş cihazını seç",
    mixer_playing_tooltip: "Aktif ses çalıyor",
    mixer_sort_prefix: "Sırala",
    mixer_sort_default: "Varsayılan",
    mixer_sort_az: "A-Z",
    mixer_sort_most_used: "Sık Kullanılanlar",
    mixer_sort_recently_used: "Son Kullanılanlar",
    mixer_favorite_add_tooltip: "Favorilere ekle",
    mixer_favorite_remove_tooltip: "Favorilerden çıkar",
    mixer_hide_tooltip: "Uygulamayı karıştırıcıdan gizle",
    mixer_unhide_tooltip: "Karıştırıcıda tekrar göster",
    mixer_hidden_section_title: "Gizlenen Uygulamalar",

    source_device: "Kaynak Cihaz",
    input_level: "Giriş",
    default_windows_output: "Varsayılan Windows Çıkışı",
    selected_device_disconnected: "Seçili cihaz bağlı değil",
    unknown: "Bilinmiyor",

    target_outputs: "Hedef Çıkışlar",
    active_count_suffix: "etkin",
    mute_all: "Tümünü Sustur",
    unmute_all: "Tüm Sesleri Aç",

    badge_source: "Kaynak",
    badge_active: "Aktif",
    badge_error: "Hata",

    volume: "Ses",
    reset: "Sıfırla",
    reset_volume_tooltip: "Ses seviyesini %100'e sıfırla",
    mute: "Sustur",
    muted: "Sessizde",

    delay: "Gecikme",
    delay_tooltip: "Kablolu ve kablosuz kulaklık arasındaki gecikme farkını eşitleyin. Aralığı genişletmek için sağ uçta 1 sn basılı tutun.",
    reset_delay_tooltip: "Gecikmeyi 0 ms ve aralığı 0–1000 ms yap",
    range_prefix: "Aralık",
    range_expand_hint: "genişletmek için sağ uçta 1 sn basılı tutun",
    range_max_hint: "maksimum",

    settings_appearance: "Görünüm",
    settings_appearance_desc: "Uygulama için açık veya koyu tema seçin.",
    theme_dark: "Koyu Tema",
    theme_light: "Açık Tema",

    settings_language: "Dil",
    settings_language_desc: "Uygulama arayüzü için tercih ettiğiniz dili seçin.",

    settings_system: "Sistem ve Başlangıç",
    minimize_to_tray: "Kapatınca tepsiye küçült",
    minimize_to_tray_desc: "Pencere kapatıldığında uygulama sistem tepsisinde düşük kaynak kullanımıyla çalışmaya devam eder.",
    auto_start_routing: "Açılışta otomatik yönlendir",
    auto_start_routing_desc: "Daphne açıldığında ses paylaşımını otomatik olarak başlatır.",
    launch_with_windows: "Windows ile başlat",
    launch_with_windows_desc: "Bilgisayar açıldığında Daphne otomatik olarak başlatılır.",
    global_hotkey: "Karıştırıcı Kısayolu",
    global_hotkey_desc: "Herhangi bir ekrandan Daphne Karıştırıcı sekmesini tek tuşla açıp tepsiye gizler.",
    global_hotkey_preset_label: "Kısayol tuşu",
    global_hotkey_recommended_tag: "Önerilen",
    global_hotkey_custom_button: "Özelleştir",
    global_hotkey_custom_prefix: "Özel",
    global_hotkey_recording_hint: "Tuşlara basın... (İptal: Esc 2 sn basılı tut)",
    global_hotkey_custom_warning: "Özel kısayollar Windows veya diğer uygulamaların kısayollarıyla çakışabilir.",
    clean_memory: "Belleği Temizle",
    clean_memory_tooltip: "Kullanılmayan belleği Windows'a geri bırakarak RAM kullanımını anında düşürür.",
    settings_hidden_apps_title: "Gizlenen Uygulamalar",
    settings_hidden_apps_desc: "Karıştırıcı sekmesinde gizlediğiniz uygulamaları buradan tekrar görünür yapabilirsiniz.",
    settings_show_all_hidden: "Tümünü Göster",

    tray_tooltip: "Daphne — Çoklu Çıkış Ses Yönlendirici",
    tray_show: "Pencereyi Göster",
    tray_toggle: "Yönlendirmeyi Başlat / Durdur",
    tray_quit: "Çıkış",

    err_list_devices: "Ses cihazları okunamadı",
    err_start_routing: "Yönlendirme başlatılamadı",
};

pub const EN: Strings = Strings {
    subtitle: "Multi-Output Audio Router",
    start: "Start",
    stop: "Stop",
    refresh: "Refresh",
    refresh_tooltip: "Rescan connected Windows audio devices",

    nav_routing: "Routing",
    nav_mixer: "Mixer",
    nav_settings: "Settings",

    mixer_system_section: "System",
    mixer_master_volume: "Master",
    mixer_output_device: "Output device",
    mixer_input_device: "Input device",
    mixer_default_option: "Default",
    mixer_no_device: "No device connected",
    mixer_title: "App Volumes",
    mixer_subtitle: "Synced bi-directionally with the Windows Volume Mixer.",
    mixer_system_sounds: "System Sounds",
    mixer_empty: "No applications currently have an active audio session.",
    mixer_expand_tooltip: "Choose output and input device for this app",
    mixer_playing_tooltip: "Playing audio",
    mixer_sort_prefix: "Sort",
    mixer_sort_default: "Default",
    mixer_sort_az: "A-Z",
    mixer_sort_most_used: "Most Used",
    mixer_sort_recently_used: "Recently Used",
    mixer_favorite_add_tooltip: "Add to favorites",
    mixer_favorite_remove_tooltip: "Remove from favorites",
    mixer_hide_tooltip: "Hide app from mixer",
    mixer_unhide_tooltip: "Show again in mixer",
    mixer_hidden_section_title: "Hidden Apps",

    source_device: "Source Device",
    input_level: "Input",
    default_windows_output: "Default Windows Output",
    selected_device_disconnected: "Selected device disconnected",
    unknown: "Unknown",

    target_outputs: "Output Devices",
    active_count_suffix: "active",
    mute_all: "Mute All",
    unmute_all: "Unmute All",

    badge_source: "Source",
    badge_active: "Active",
    badge_error: "Error",

    volume: "Volume",
    reset: "Reset",
    reset_volume_tooltip: "Reset volume to 100%",
    mute: "Mute",
    muted: "Muted",

    delay: "Delay",
    delay_tooltip: "Sync timing between wired and wireless headphones. Hold at the right edge for 1s to expand range.",
    reset_delay_tooltip: "Reset delay to 0 ms and range to 0–1000 ms",
    range_prefix: "Range",
    range_expand_hint: "hold at right edge for 1s to expand",
    range_max_hint: "max",

    settings_appearance: "Appearance",
    settings_appearance_desc: "Choose a light or dark theme for the app.",
    theme_dark: "Dark Theme",
    theme_light: "Light Theme",

    settings_language: "Language",
    settings_language_desc: "Choose your preferred display language.",

    settings_system: "System & Startup",
    minimize_to_tray: "Minimize to tray on close",
    minimize_to_tray_desc: "When the window is closed, Daphne keeps running in the system tray with low resource usage.",
    auto_start_routing: "Auto-start routing on launch",
    auto_start_routing_desc: "Automatically start audio routing when Daphne opens.",
    launch_with_windows: "Launch with Windows",
    launch_with_windows_desc: "Automatically start Daphne when you sign in to Windows.",
    global_hotkey: "Mixer Shortcut",
    global_hotkey_desc: "Quickly toggle the Daphne Mixer tab from anywhere and minimize back to tray.",
    global_hotkey_preset_label: "Shortcut key",
    global_hotkey_recommended_tag: "Recommended",
    global_hotkey_custom_button: "Customize",
    global_hotkey_custom_prefix: "Custom",
    global_hotkey_recording_hint: "Press keys... (Hold Esc 2s to cancel)",
    global_hotkey_custom_warning: "Custom shortcuts may conflict with Windows or other apps.",
    clean_memory: "Free Memory",
    clean_memory_tooltip: "Releases unused memory back to Windows to immediately reduce RAM usage.",
    settings_hidden_apps_title: "Hidden Apps",
    settings_hidden_apps_desc: "Restore applications you hid from the Mixer tab.",
    settings_show_all_hidden: "Show All",

    tray_tooltip: "Daphne — Multi-Output Audio Router",
    tray_show: "Show Window",
    tray_toggle: "Start / Stop Routing",
    tray_quit: "Quit",

    err_list_devices: "Failed to list audio devices",
    err_start_routing: "Failed to start audio routing",
};

pub fn strings(lang: Language) -> &'static Strings {
    match lang {
        Language::Tr => &TR,
        Language::En => &EN,
    }
}

pub fn format_active_header(lang: Language, sample_rate: u32, active_count: usize) -> String {
    match lang {
        Language::Tr => format!("Aktif • {sample_rate} Hz • {active_count} hedef"),
        Language::En => format!("Active • {sample_rate} Hz • {active_count} outputs"),
    }
}

pub fn format_hotkey_conflict(lang: Language, shortcut_label: &str) -> String {
    match lang {
        Language::Tr => format!(
            "{shortcut_label} başka bir uygulama tarafından kullanılıyor; kısayol kaydedilemedi."
        ),
        Language::En => format!(
            "{shortcut_label} is already in use by another application; shortcut could not be registered."
        ),
    }
}
