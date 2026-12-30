// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use eframe::egui::{self, Color32, Rounding, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Kullanıcı tarafından seçilebilen MD3 tema modu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

/// Google Material Design 3 (MD3) renk token sistemi — Mor / Lila şeması.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct Md3Colors {
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,

    pub secondary: Color32,
    pub on_secondary: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,

    pub tertiary: Color32,
    pub on_tertiary: Color32,

    pub surface: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,

    pub on_surface: Color32,
    pub on_surface_variant: Color32,

    pub outline: Color32,
    pub outline_variant: Color32,

    pub error: Color32,
    pub on_error: Color32,
    pub error_container: Color32,
    pub on_error_container: Color32,
}

impl Md3Colors {
    /// MD3 Light Tema Token'ları (göz yormayan yumuşak kırık lila/gri tonlar).
    pub const LIGHT: Self = Self {
        primary: Color32::from_rgb(0x67, 0x4F, 0xA3),               // #674FA3
        on_primary: Color32::from_rgb(0xFF, 0xFF, 0xFF),            // #FFFFFF
        primary_container: Color32::from_rgb(0xEA, 0xDD, 0xFF),     // #EADDFF
        on_primary_container: Color32::from_rgb(0x21, 0x00, 0x5D),  // #21005D

        secondary: Color32::from_rgb(0x62, 0x5B, 0x71),             // #625B71
        on_secondary: Color32::from_rgb(0xFF, 0xFF, 0xFF),          // #FFFFFF
        secondary_container: Color32::from_rgb(0xE8, 0xDE, 0xF8),   // #E8DEF8
        on_secondary_container: Color32::from_rgb(0x1D, 0x19, 0x2B),// #1D192B

        tertiary: Color32::from_rgb(0x7D, 0x52, 0x60),              // #7D5260
        on_tertiary: Color32::from_rgb(0xFF, 0xFF, 0xFF),           // #FFFFFF

        surface: Color32::from_rgb(0xE8, 0xE4, 0xF0),               // #E8E4F0
        surface_container_low: Color32::from_rgb(0xF3, 0xF0, 0xF8), // #F3F0F8
        surface_container: Color32::from_rgb(0xF3, 0xF0, 0xF8),     // #F3F0F8
        surface_container_high: Color32::from_rgb(0xDF, 0xDA, 0xE9),// #DFDAE9

        on_surface: Color32::from_rgb(0x1E, 0x1B, 0x24),            // #1E1B24
        on_surface_variant: Color32::from_rgb(0x4E, 0x49, 0x58),    // #4E4958

        outline: Color32::from_rgb(0x79, 0x74, 0x7E),               // #79747E
        outline_variant: Color32::from_rgb(0xC5, 0xBE, 0xD4),       // #C5BED4

        error: Color32::from_rgb(0xB3, 0x26, 0x1E),                 // #B3261E
        on_error: Color32::from_rgb(0xFF, 0xFF, 0xFF),              // #FFFFFF
        error_container: Color32::from_rgb(0xF9, 0xDE, 0xDC),       // #F9DEDC
        on_error_container: Color32::from_rgb(0x41, 0x0E, 0x0B),    // #410E0B
    };

    /// MD3 Dark Tema Token'ları.
    pub const DARK: Self = Self {
        primary: Color32::from_rgb(0xD0, 0xBC, 0xFF),               // #D0BCFF
        on_primary: Color32::from_rgb(0x38, 0x1E, 0x72),            // #381E72
        primary_container: Color32::from_rgb(0x4F, 0x37, 0x8B),     // #4F378B
        on_primary_container: Color32::from_rgb(0xEA, 0xDD, 0xFF),  // #EADDFF

        secondary: Color32::from_rgb(0xCC, 0xC2, 0xDC),             // #CCC2DC
        on_secondary: Color32::from_rgb(0x33, 0x2D, 0x41),          // #332D41
        secondary_container: Color32::from_rgb(0x4A, 0x44, 0x58),   // #4A4458
        on_secondary_container: Color32::from_rgb(0xE8, 0xDE, 0xF8),// #E8DEF8

        tertiary: Color32::from_rgb(0xEF, 0xB8, 0xC8),              // #EFB8C8
        on_tertiary: Color32::from_rgb(0x49, 0x25, 0x32),           // #492532

        surface: Color32::from_rgb(0x14, 0x12, 0x18),               // #141218
        surface_container_low: Color32::from_rgb(0x1D, 0x1B, 0x20), // #1D1B20
        surface_container: Color32::from_rgb(0x21, 0x1F, 0x26),     // #211F26
        surface_container_high: Color32::from_rgb(0x2B, 0x29, 0x30),// #2B2930

        on_surface: Color32::from_rgb(0xE6, 0xE0, 0xE9),            // #E6E0E9
        on_surface_variant: Color32::from_rgb(0xCA, 0xC4, 0xD0),    // #CAC4D0

        outline: Color32::from_rgb(0x93, 0x8F, 0x99),               // #938F99
        outline_variant: Color32::from_rgb(0x49, 0x45, 0x4F),       // #49454F

        error: Color32::from_rgb(0xF2, 0xB8, 0xB5),                 // #F2B8B5
        on_error: Color32::from_rgb(0x60, 0x14, 0x10),              // #601410
        error_container: Color32::from_rgb(0x8C, 0x1D, 0x18),       // #8C1D18
        on_error_container: Color32::from_rgb(0xF9, 0xDE, 0xDC),    // #F9DEDC
    };

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::LIGHT,
            ThemeMode::Dark => Self::DARK,
        }
    }
}

/// MD3 Köşe Yuvarlatma (Shape System) sabitleri.
#[allow(dead_code)]
pub struct Md3Shape;
impl Md3Shape {
    pub const PILL: f32 = 9999.0;
    pub const CARD: f32 = 20.0;
    pub const MEDIUM: f32 = 12.0;
}

/// MD3 Tipografi Ölçeği (puntolar).
pub struct Md3Type;
impl Md3Type {
    pub const HEADLINE_SMALL: f32 = 22.0;
    pub const TITLE_MEDIUM: f32 = 15.5;
    pub const TITLE_SMALL: f32 = 13.5;
    pub const BODY_MEDIUM: f32 = 13.0;
    pub const BODY_SMALL: f32 = 12.0;
    pub const LABEL_LARGE: f32 = 13.0;
    pub const LABEL_MEDIUM: f32 = 11.5;
    pub const LABEL_SMALL: f32 = 10.5;
}

/// MD3 4px / 8px Grid Boşluk Sistemi.
#[allow(dead_code)]
pub struct Md3Space;
impl Md3Space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
}

/// MD3 State Layer opaklık sabitleri (%8 hover, %12 focus/pressed).
pub const STATE_HOVER_ALPHA: f32 = 0.08;
pub const STATE_PRESSED_ALPHA: f32 = 0.12;

/// Taban renk üzerine MD3 state layer rengini belirtilen opaklıkta harmanlar.
pub fn blend_state_layer(base: Color32, layer: Color32, alpha: f32) -> Color32 {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    Color32::from_rgb(
        (base.r() as f32 * inv + layer.r() as f32 * a).round() as u8,
        (base.g() as f32 * inv + layer.g() as f32 * a).round() as u8,
        (base.b() as f32 * inv + layer.b() as f32 * a).round() as u8,
    )
}

/// İki renk arasında doğrusal geçiş (VU metre vb. için).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}

/// Etkileşim durumuna göre (pressed %12, hover %8) MD3 yüzey rengini döndürür.
pub fn interactive_fill(base: Color32, state_color: Color32, hovered: bool, pressed: bool) -> Color32 {
    if pressed {
        blend_state_layer(base, state_color, STATE_PRESSED_ALPHA)
    } else if hovered {
        blend_state_layer(base, state_color, STATE_HOVER_ALPHA)
    } else {
        base
    }
}

/// egui'nin genel stilini ve görsellerini seçili MD3 temasına göre yapılandırır.
pub fn apply_md3_theme(ctx: &egui::Context, mode: ThemeMode) {
    let c = Md3Colors::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Light => egui::Visuals::light(),
        ThemeMode::Dark => egui::Visuals::dark(),
    };

    // Ağır gölgeleri kaldır — MD3 Tonal Elevation kullan
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;

    visuals.window_fill = c.surface;
    visuals.panel_fill = c.surface;
    visuals.faint_bg_color = c.surface_container_low;
    visuals.extreme_bg_color = c.surface_container_high;

    visuals.window_rounding = Rounding::same(Md3Shape::CARD);
    visuals.menu_rounding = Rounding::same(Md3Shape::MEDIUM);

    visuals.selection.bg_fill = c.primary_container;
    visuals.selection.stroke = Stroke::new(1.0_f32, c.primary);

    // Noninteractive (statik metin / ayırıcı)
    visuals.widgets.noninteractive.bg_fill = c.surface_container_low;
    visuals.widgets.noninteractive.weak_bg_fill = c.surface_container_low;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, c.on_surface);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, c.outline_variant);
    visuals.widgets.noninteractive.rounding = Rounding::same(Md3Shape::MEDIUM);

    // Inactive (ComboBox, Slider, Checkbox vb.)
    visuals.widgets.inactive.bg_fill = c.surface_container_high;
    visuals.widgets.inactive.weak_bg_fill = c.surface_container_high;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, c.on_surface);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, c.outline);
    visuals.widgets.inactive.rounding = Rounding::same(Md3Shape::MEDIUM);

    // Hovered (%8 state layer)
    visuals.widgets.hovered.bg_fill =
        blend_state_layer(c.surface_container_high, c.on_surface, STATE_HOVER_ALPHA);
    visuals.widgets.hovered.weak_bg_fill =
        blend_state_layer(c.surface_container_high, c.on_surface, STATE_HOVER_ALPHA);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, c.primary);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, c.primary);
    visuals.widgets.hovered.rounding = Rounding::same(Md3Shape::MEDIUM);
    visuals.widgets.hovered.expansion = 0.0;

    // Active / Pressed (%12 state layer)
    visuals.widgets.active.bg_fill =
        blend_state_layer(c.surface_container_high, c.primary, STATE_PRESSED_ALPHA);
    visuals.widgets.active.weak_bg_fill =
        blend_state_layer(c.surface_container_high, c.primary, STATE_PRESSED_ALPHA);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, c.primary);
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, c.primary);
    visuals.widgets.active.rounding = Rounding::same(Md3Shape::MEDIUM);
    visuals.widgets.active.expansion = 0.0;

    // Open (açık ComboBox)
    visuals.widgets.open.bg_fill = c.surface_container_high;
    visuals.widgets.open.weak_bg_fill = c.surface_container_high;
    visuals.widgets.open.fg_stroke = Stroke::new(1.2_f32, c.on_surface);
    visuals.widgets.open.bg_stroke = Stroke::new(1.5_f32, c.primary);
    visuals.widgets.open.rounding = Rounding::same(Md3Shape::MEDIUM);

    ctx.set_visuals(visuals);

    // 4px/8px grid'e uygun ferah egui spacing, çakışmasız sabit scrollbar kanalı ve hızlı tooltip
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(Md3Space::SM, Md3Space::SM);
    style.spacing.button_padding = Vec2::new(Md3Space::LG, Md3Space::SM);
    style.spacing.slider_width = 180.0;
    style.spacing.combo_height = 240.0;

    // Kaydırma çubuğu içerikle asla çakışmasın (yüzen yerine ayrılmış sabit kanal).
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.bar_inner_margin = 6.0;
    style.spacing.scroll.bar_outer_margin = 2.0;

    // Genel tooltip'ler için doğal (~550 ms) gecikme; aktif ses ikonu kendi hızlı tooltip'ini kullanır.
    style.interaction.tooltip_delay = 0.55;
    style.interaction.show_tooltips_only_when_still = true;

    ctx.set_style(style);
}
