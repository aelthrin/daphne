// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

pub mod components;
pub mod theme;

use crate::audio::devices::list_output_devices;
use crate::audio::engine::AudioEngine;
use crate::audio::mixer::{MixerService, MixerSessionInfo};
use crate::audio::{AudioDeviceInfo, TargetControl, TargetStatus};
use crate::config::{
    AppConfig, AppUsageStats, HotkeyBinding, MixerSortMode, HOTKEY_MOD_ALT,
    HOTKEY_MOD_CONTROL, HOTKEY_MOD_SHIFT, HOTKEY_MOD_WIN,
};
use crate::hotkey::GlobalHotkeyManager;
use crate::i18n::{
    format_active_header, format_hotkey_conflict, strings, Language, Strings,
};
use crate::single_instance::SingleInstanceGuard;
use crate::startup;
use crate::tray::{
    find_main_hwnd, is_window_foreground_and_visible, trim_process_memory,
    win32_show_and_focus_window, TrayController, ACTION_QUIT, ACTION_SHOW, ACTION_TOGGLE_ROUTING,
};
use crate::ui::components::{
    md3_card_frame, md3_chip, md3_daphne_emblem, md3_eye_icon_button, md3_eye_off_icon_button,
    md3_favorite_icon_button, md3_filled_button, md3_fixed_width_chip, md3_nav_item,
    md3_outlined_button, md3_reset_button, md3_row_action_button, md3_switch, md3_tonal_button,
    md3_value_badge, md3_vu_meter,
};
use crate::ui::theme::{apply_md3_theme, Md3Colors, Md3Space, Md3Type, ThemeMode};
use eframe::egui::{
    self, Align, Frame, Layout, Margin, RichText, ScrollArea, Stroke, ViewportCommand,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HOTKEY_ACTION_NONE: u8 = 0;
const HOTKEY_ACTION_SHOW_MIXER: u8 = 1;
const HOTKEY_ACTION_HIDE: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Routing,
    Mixer,
    Settings,
}

/// Her hedef çıkış için bağımsız dinamik gecikme skalası durumu.
#[derive(Debug, Clone)]
struct DelayUiState {
    /// Mevcut slider üst sınırı: 1000, 2000 veya 3000 ms.
    max_delay_ms: u32,
    /// Kullanıcı slider'ı sağ sınıra yaslayıp basılı tutmaya başladığı an.
    edge_hold_since: Option<Instant>,
}

impl DelayUiState {
    fn from_saved_delay(delay_ms: u32) -> Self {
        let max_delay_ms = if delay_ms > 2000 {
            3000
        } else if delay_ms > 1000 {
            2000
        } else {
            1000
        };
        Self {
            max_delay_ms,
            edge_hold_since: None,
        }
    }
}

/// Sınırda basılı tutarak aralığı genişletme süresi: 1000 ms (1 saniye).
const EDGE_HOLD_DURATION_SECS: f32 = 1.0;

/// Kısayol kayıt modunu Esc ile iptal etmek için gereken kesintisiz basılı tutma süresi: 2000 ms.
const ESC_HOLD_CANCEL_SECS: f32 = 2.0;

/// Geniş / tam ekran pencerelerde içeriğin dağılmasını önleyen dengeli maksimum genişlik.
const MAX_CONTENT_WIDTH: f32 = 780.0;

/// İçeriği geniş pencerelerde `MAX_CONTENT_WIDTH` ile merkeze hizalar; dar pencerede tam genişlik kullanır.
fn with_centered_max_width(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let avail = ui.available_width();
    let content_w = avail.min(MAX_CONTENT_WIDTH);
    let side_pad = ((avail - content_w) * 0.5).max(0.0);
    Frame::none()
        .inner_margin(Margin::symmetric(side_pad, 0.0))
        .show(ui, |ui| {
            ui.set_max_width(content_w);
            add_contents(ui);
        });
}

/// Belirtilen gecikmeden (sn) sonra hedef konuma sabitlenmiş temaya uyumlu MD3 tooltip gösterir.
#[allow(clippy::too_many_arguments)]
fn show_delayed_anchored_tooltip(
    ctx: &egui::Context,
    c: &Md3Colors,
    id: egui::Id,
    hovered: bool,
    delay_secs: f32,
    anchor_pos: egui::Pos2,
    pivot: egui::Align2,
    text: &str,
) {
    let timer_id = id.with("hover_since");
    if !hovered {
        ctx.data_mut(|d| d.remove::<Instant>(timer_id));
        return;
    }
    let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(timer_id, Instant::now));
    let elapsed = since.elapsed().as_secs_f32();
    if elapsed < delay_secs {
        let rem_ms = ((delay_secs - elapsed) * 1000.0).ceil().max(16.0) as u64;
        ctx.request_repaint_after(Duration::from_millis(rem_ms));
        return;
    }

    egui::Area::new(id.with("area"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(anchor_pos)
        .pivot(pivot)
        .constrain(true)
        .show(ctx, |ui| {
            Frame::none()
                .fill(c.surface_container_high)
                .stroke(Stroke::new(1.0_f32, c.outline_variant))
                .rounding(egui::Rounding::same(8.0))
                .inner_margin(Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(text)
                            .size(Md3Type::LABEL_MEDIUM)
                            .color(c.on_surface),
                    );
                });
        });
}

/// Uygulama kartının sağ tarafındaki geniş tıklama alanı + sabit boyutlu vektörel chevron (v / ^).
/// Dönen `Rect`, sağdaki chevron dairesinin tam konumudur (tooltip'i kontrollere çakışmadan sabitlemek için).
fn draw_wide_chevron_area(
    ui: &mut egui::Ui,
    c: &Md3Colors,
    expanded: bool,
    extra_hovered: bool,
) -> (egui::Response, egui::Rect) {
    let avail_w = ui.available_width().max(32.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::new(avail_w, 26.0), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    // İkonun görsel boyutu sabit (26x26), ancak tüm boş sağ alan tıklanabilir.
    let pill_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.max.x - 13.0, rect.center().y),
        egui::Vec2::splat(26.0),
    );

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = response.hovered() || extra_hovered;
        let pressed = response.is_pointer_button_down_on();

        let fill = if pressed {
            egui::Color32::from_rgba_unmultiplied(
                c.on_surface.r(),
                c.on_surface.g(),
                c.on_surface.b(),
                31,
            )
        } else if hovered || expanded {
            c.surface_container_high
        } else {
            egui::Color32::TRANSPARENT
        };
        p.rect_filled(pill_rect, egui::Rounding::same(13.0), fill);

        let stroke = Stroke::new(
            1.5_f32,
            if hovered || expanded {
                c.on_surface
            } else {
                c.on_surface_variant
            },
        );
        let cx = pill_rect.center().x;
        let cy = pill_rect.center().y;
        let (y_top, y_bot) = if expanded {
            (cy + 2.0, cy - 2.5)
        } else {
            (cy - 2.0, cy + 2.5)
        };
        p.line_segment(
            [egui::Pos2::new(cx - 4.5, y_top), egui::Pos2::new(cx, y_bot)],
            stroke,
        );
        p.line_segment(
            [egui::Pos2::new(cx, y_bot), egui::Pos2::new(cx + 4.5, y_top)],
            stroke,
        );
    }
    (response, pill_rect)
}

/// Aktif ses çıkışı üreten uygulamaların adının yanında görünen canlı 3 çubuklu MD3 ses dalgası ikonu.
/// Yalnızca bu ikon ~140 ms hızlı tooltip kullanır.
fn draw_playing_wave_icon(ui: &mut egui::Ui, c: &Md3Colors, app_key: &str, tooltip: &str) {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::new(16.0, 16.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let center = rect.center();
        let t = ui.ctx().input(|i| i.time) as f32;

        // 3 çubuğa hafif faz farkıyla yumuşak ekolayzer hareketi (4.5 px .. 13.5 px)
        let bars = [
            (-4.2_f32, 0.0_f32, 7.2_f32),
            (0.0_f32, 2.1_f32, 8.8_f32),
            (4.2_f32, 4.2_f32, 6.4_f32),
        ];
        for (dx, phase, speed) in bars {
            let wave = ((t * speed + phase).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let h = 4.5 + wave * 9.0;
            let r = egui::Rect::from_center_size(
                egui::Pos2::new(center.x + dx, center.y),
                egui::Vec2::new(2.2, h),
            );
            p.rect_filled(r, egui::Rounding::same(1.1), c.primary);
        }
    }
    show_delayed_anchored_tooltip(
        ui.ctx(),
        c,
        ui.make_persistent_id(format!("playing_tip_{app_key}")),
        resp.hovered(),
        0.14,
        egui::Pos2::new(rect.center().x, rect.min.y - 6.0),
        egui::Align2::CENTER_BOTTOM,
        tooltip,
    );
}

/// Şu anki Unix zaman damgasını saniye cinsinden döndürür.
fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// İkonu okunamayan uygulamalar veya Sistem Sesleri için sade MD3 rozet ikonu çizer.
fn draw_mixer_fallback_icon(ui: &mut egui::Ui, c: &Md3Colors, is_system: bool, title: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
    let p = ui.painter();
    let (bg, fg) = if is_system {
        (c.primary_container, c.on_primary_container)
    } else {
        (c.secondary_container, c.on_secondary_container)
    };
    p.rect_filled(rect, egui::Rounding::same(6.0), bg);

    if is_system {
        let center = rect.center();
        for (dx, h) in [(-4.0_f32, 6.0_f32), (0.0, 11.0), (4.0, 8.0)] {
            let r = egui::Rect::from_center_size(
                egui::Pos2::new(center.x + dx, center.y),
                egui::Vec2::new(2.2, h),
            );
            p.rect_filled(r, egui::Rounding::same(1.1), fg);
        }
    } else {
        let initial: String = title
            .chars()
            .next()
            .map(|ch| ch.to_uppercase().collect())
            .unwrap_or_else(|| "A".to_string());
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            initial,
            egui::FontId::proportional(12.0),
            fg,
        );
    }
}

/// Ayarlar sekmesindeki aç/kapa satırları için çakışmasız (sağ genişlik rezerveli + wrap) yardımcı.
fn render_setting_toggle_row(
    ui: &mut egui::Ui,
    c: &Md3Colors,
    title: &str,
    description: &str,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let right_w = 46.0_f32;
    let gap = 16.0_f32;
    let left_w = (total_w - right_w - gap).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::Vec2::new(left_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(Md3Type::BODY_MEDIUM)
                            .color(c.on_surface),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(description)
                            .size(Md3Type::BODY_SMALL)
                            .color(c.on_surface_variant),
                    )
                    .wrap(),
                );
            },
        );
        ui.add_space(gap);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if md3_switch(ui, c, value, true) {
                changed = true;
            }
        });
    });
    changed
}

/// Karıştırıcı oturumlarını tüm sıralama modlarında tutarlı hiyerarşiyle sıralar:
/// 1. Sistem Sesleri (en üstte sabit)
/// 2. Favori uygulamalar (kendi içinde aktif sıralama moduna göre)
/// 3. Diğer görünür uygulamalar (aktif sıralama moduna göre)
fn sort_mixer_sessions(
    sessions: &mut [MixerSessionInfo],
    sort_mode: MixerSortMode,
    stats: &HashMap<String, AppUsageStats>,
    favorites: &HashSet<String>,
) {
    sessions.sort_by(|a, b| {
        let fa = !a.is_system_sounds && favorites.contains(&a.key);
        let fb = !b.is_system_sounds && favorites.contains(&b.key);
        b.is_system_sounds
            .cmp(&a.is_system_sounds)
            .then_with(|| fb.cmp(&fa))
            .then_with(|| {
                let sa = stats.get(&a.key);
                let sb = stats.get(&b.key);
                let la = sa.map(|x| x.last_used_secs).unwrap_or(0);
                let lb = sb.map(|x| x.last_used_secs).unwrap_or(0);
                let ca = sa.map(|x| x.use_count).unwrap_or(0);
                let cb = sb.map(|x| x.use_count).unwrap_or(0);
                let name_cmp = || {
                    a.display_name
                        .to_lowercase()
                        .cmp(&b.display_name.to_lowercase())
                };
                match sort_mode {
                    MixerSortMode::Default => b
                        .is_playing
                        .cmp(&a.is_playing)
                        .then_with(|| lb.cmp(&la))
                        .then_with(|| cb.cmp(&ca))
                        .then_with(name_cmp),
                    MixerSortMode::Alphabetical => name_cmp(),
                    MixerSortMode::MostUsed => cb
                        .cmp(&ca)
                        .then_with(|| lb.cmp(&la))
                        .then_with(name_cmp),
                    MixerSortMode::RecentlyUsed => lb
                        .cmp(&la)
                        .then_with(|| cb.cmp(&ca))
                        .then_with(name_cmp),
                }
            })
    });
}

/// Win32 + egui değiştirici tuş durumlarını `RegisterHotKey` bitmask'ine çevirir (Win tuşu dahil).
fn capture_current_modifiers(egui_mods: egui::Modifiers) -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    let mut mask = 0u32;
    unsafe {
        if egui_mods.ctrl || (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
            mask |= HOTKEY_MOD_CONTROL;
        }
        if egui_mods.alt || (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
            mask |= HOTKEY_MOD_ALT;
        }
        if egui_mods.shift || (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
            mask |= HOTKEY_MOD_SHIFT;
        }
        if (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0
        {
            mask |= HOTKEY_MOD_WIN;
        }
    }
    mask
}

/// `egui::Key` değerini Win32 Virtual-Key koduna dönüştürür (sadece geçerli ana tuşlar).
fn egui_key_to_vk(key: egui::Key) -> Option<u32> {
    use egui::Key;
    let vk = match key {
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4A,
        Key::K => 0x4B,
        Key::L => 0x4C,
        Key::M => 0x4D,
        Key::N => 0x4E,
        Key::O => 0x4F,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5A,
        Key::Num0 => 0x30,
        Key::Num1 => 0x31,
        Key::Num2 => 0x32,
        Key::Num3 => 0x33,
        Key::Num4 => 0x34,
        Key::Num5 => 0x35,
        Key::Num6 => 0x36,
        Key::Num7 => 0x37,
        Key::Num8 => 0x38,
        Key::Num9 => 0x39,
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7A,
        Key::F12 => 0x7B,
        Key::F13 => 0x7C,
        Key::F14 => 0x7D,
        Key::F15 => 0x7E,
        Key::F16 => 0x7F,
        Key::F17 => 0x80,
        Key::F18 => 0x81,
        Key::F19 => 0x82,
        Key::F20 => 0x83,
        Key::Space => 0x20,
        Key::Tab => 0x09,
        Key::Enter => 0x0D,
        Key::Backspace => 0x08,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::Semicolon => 0xBA,
        Key::Equals | Key::Plus => 0xBB,
        Key::Comma => 0xBC,
        Key::Minus => 0xBD,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Backtick => 0xC0,
        Key::OpenBracket => 0xDB,
        Key::Backslash => 0xDC,
        Key::CloseBracket => 0xDD,
        Key::Quote => 0xDE,
        _ => return None,
    };
    Some(vk)
}

fn format_hotkey_option_label(binding: HotkeyBinding, s: &Strings) -> String {
    if binding == HotkeyBinding::ctrl_shift_d() {
        format!(
            "{} ({})",
            binding.display_label(),
            s.global_hotkey_recommended_tag
        )
    } else if binding.is_preset() {
        binding.display_label()
    } else {
        format!(
            "{} ({})",
            s.global_hotkey_custom_prefix,
            binding.display_label()
        )
    }
}

/// Kısayol özelleştirme / kayıt iptal butonu (28px yükseklik, kesilmez genişlik, Esc 2sn soldan sağa dolum animasyonlu).
fn draw_hotkey_custom_button(
    ui: &mut egui::Ui,
    c: &Md3Colors,
    label: &str,
    recording: bool,
    esc_progress: f32,
    min_width: f32,
) -> egui::Response {
    let font_id = egui::FontId::proportional(Md3Type::LABEL_LARGE);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), c.primary);
    let desired_w = (galley.size().x + 28.0).max(min_width);
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::new(desired_w, 28.0), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let rounding = egui::Rounding::same(crate::ui::theme::Md3Shape::PILL);
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();

        if recording {
            let base_bg = crate::ui::theme::interactive_fill(
                c.primary_container,
                c.on_primary_container,
                hovered,
                pressed,
            );
            p.rect_filled(rect, rounding, base_bg);

            let prog = esc_progress.clamp(0.0, 1.0);
            if prog > 0.005 {
                let clip = egui::Rect::from_min_max(
                    rect.min,
                    egui::Pos2::new(rect.min.x + rect.width() * prog, rect.max.y),
                );
                p.with_clip_rect(clip).rect_filled(rect, rounding, c.primary);
            }

            p.rect_stroke(rect, rounding, Stroke::new(1.2_f32, c.primary));
            let fg = if prog >= 0.55 {
                c.on_primary
            } else {
                c.on_primary_container
            };
            p.text(rect.center(), egui::Align2::CENTER_CENTER, label, font_id, fg);
        } else {
            let fill = if pressed {
                egui::Color32::from_rgba_unmultiplied(c.primary.r(), c.primary.g(), c.primary.b(), 31)
            } else if hovered {
                egui::Color32::from_rgba_unmultiplied(c.primary.r(), c.primary.g(), c.primary.b(), 20)
            } else {
                egui::Color32::TRANSPARENT
            };
            p.rect_filled(rect, rounding, fill);
            p.rect_stroke(rect, rounding, Stroke::new(1.0_f32, c.outline));
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                font_id,
                c.primary,
            );
        }
    }

    response
}

/// Ses seviyesi barı için frame-rate bağımsız üstel yumuşatma
/// (ani sıçramaları hafifçe sönümler, inişleri akıcı ve göz yormayan hızda yavaşlatır).
fn smooth_meter(current: f32, target: f32, dt: f32) -> f32 {
    let dt = dt.clamp(0.001, 0.1);
    let rate = if target > current { 7.5 } else { 1.9 };
    let alpha = 1.0 - (-dt * rate).exp();
    let next = current + (target - current) * alpha;
    if next < 0.002 && target < 0.002 {
        0.0
    } else {
        next
    }
}

pub struct DaphneApp {
    config: AppConfig,
    devices: Vec<AudioDeviceInfo>,
    engine: AudioEngine,
    mixer: MixerService,
    mixer_ui_active: Arc<AtomicBool>,
    mixer_icons: HashMap<String, egui::TextureHandle>,
    expanded_mixer_apps: HashSet<String>,
    prev_playing_apps: HashSet<String>,
    mixer_order_cache: Vec<String>,
    mixer_sort_lock_until: Option<Instant>,
    mixer_force_resort: bool,
    hidden_mixer_section_expanded: bool,
    editing_mixer_vol_key: Option<String>,
    editing_mixer_vol_buf: String,
    editing_mixer_vol_needs_focus: bool,
    controls: HashMap<String, Arc<TargetControl>>,
    delay_ui: HashMap<String, DelayUiState>,
    display_source_peak: f32,
    display_target_peaks: HashMap<String, f32>,
    throttled_source_pct: u32,
    throttled_target_pcts: HashMap<String, u32>,
    last_vu_pct_update: Instant,
    last_frame_at: Instant,
    tray: Option<TrayController>,
    hotkey: GlobalHotkeyManager,
    recording_hotkey: bool,
    esc_hold_since: Option<Instant>,
    pending_hotkey_action: Arc<AtomicU8>,
    hwnd_raw: Arc<AtomicIsize>,
    _instance_guard: Option<SingleInstanceGuard>,
    is_visible: Arc<AtomicBool>,
    force_quit: Arc<AtomicBool>,
    ui_error: Option<String>,
    config_dirty: bool,
    hwnd_captured: bool,
    pending_startup_hide: bool,
    all_muted: bool,
    startup_trim_done: bool,
    started_at: Instant,
    active_tab: NavTab,
    applied_theme: Option<ThemeMode>,
    applied_language: Language,
}

impl DaphneApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut instance_guard: SingleInstanceGuard,
        start_minimized: bool,
    ) -> Self {
        let mut config = AppConfig::load();
        config.launch_with_windows = startup::is_startup_enabled();
        // Eski başlangıç kayıtlarını otomatik olarak `--minimized` argümanıyla güncelle.
        if config.launch_with_windows {
            let _ = startup::set_startup_enabled(true);
        }
        // Kurulumda "Windows ile başlat" seçiliyse ilk açılışta otomatik yönlendirmeyi tek seferlik bağla.
        if config.sync_startup_auto_route(config.launch_with_windows) {
            config.save();
        }
        apply_md3_theme(&cc.egui_ctx, config.theme_mode);

        // İlk karede tam arayüzün çizilmesi için başlangıçta görünür kabul et;
        // `--minimized` ise ilk kare biter bitmez küçültülüp sistem tepsisine gizlenecek.
        let is_visible = Arc::new(AtomicBool::new(true));
        let force_quit = Arc::new(AtomicBool::new(false));
        let mixer_ui_active = Arc::new(AtomicBool::new(false));
        let pending_hotkey_action = Arc::new(AtomicU8::new(HOTKEY_ACTION_NONE));
        let hwnd_raw = Arc::new(AtomicIsize::new(0));
        let mixer = MixerService::new(cc.egui_ctx.clone(), Arc::clone(&mixer_ui_active));
        let tray = TrayController::new(
            cc.egui_ctx.clone(),
            Arc::clone(&is_visible),
            Arc::clone(&force_quit),
            config.language,
        );

        let hotkey = {
            let hwnd_ref = Arc::clone(&hwnd_raw);
            let visible_ref = Arc::clone(&is_visible);
            let action_ref = Arc::clone(&pending_hotkey_action);
            let ctx_ref = cc.egui_ctx.clone();
            GlobalHotkeyManager::new(
                config.global_hotkey_enabled,
                config.global_hotkey_binding,
                move || {
                let cached = hwnd_ref.load(Ordering::Relaxed);
                let hwnd = if cached != 0 {
                    cached
                } else {
                    find_main_hwnd()
                };
                if visible_ref.load(Ordering::Relaxed) && is_window_foreground_and_visible(hwnd) {
                    action_ref.store(HOTKEY_ACTION_HIDE, Ordering::SeqCst);
                    ctx_ref.request_repaint();
                } else {
                    visible_ref.store(true, Ordering::SeqCst);
                    action_ref.store(HOTKEY_ACTION_SHOW_MIXER, Ordering::SeqCst);
                    win32_show_and_focus_window(hwnd);
                    ctx_ref.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx_ref.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx_ref.send_viewport_cmd(ViewportCommand::Focus);
                    ctx_ref.request_repaint();
                }
            })
        };

        // İkinci örnek sinyali geldiğinde tepsideki "Pencereyi Göster" akışını tetikle.
        if let Some(t) = &tray {
            let show_cb = t.make_show_callback(cc.egui_ctx.clone());
            instance_guard.start_show_listener(show_cb);
        } else {
            let visible_clone = Arc::clone(&is_visible);
            let ctx_clone = cc.egui_ctx.clone();
            instance_guard.start_show_listener(move || {
                visible_clone.store(true, Ordering::SeqCst);
                crate::tray::win32_show_and_focus_window(0);
                ctx_clone.request_repaint();
            });
        }

        let initial_theme = config.theme_mode;
        let initial_lang = config.language;
        let now = Instant::now();
        let mut app = Self {
            config,
            devices: Vec::new(),
            engine: AudioEngine::new(),
            mixer,
            mixer_ui_active,
            mixer_icons: HashMap::new(),
            expanded_mixer_apps: HashSet::new(),
            prev_playing_apps: HashSet::new(),
            mixer_order_cache: Vec::new(),
            mixer_sort_lock_until: None,
            mixer_force_resort: false,
            hidden_mixer_section_expanded: false,
            editing_mixer_vol_key: None,
            editing_mixer_vol_buf: String::new(),
            editing_mixer_vol_needs_focus: false,
            controls: HashMap::new(),
            delay_ui: HashMap::new(),
            display_source_peak: 0.0,
            display_target_peaks: HashMap::new(),
            throttled_source_pct: 0,
            throttled_target_pcts: HashMap::new(),
            last_vu_pct_update: now,
            last_frame_at: now,
            tray,
            hotkey,
            recording_hotkey: false,
            esc_hold_since: None,
            pending_hotkey_action,
            hwnd_raw,
            _instance_guard: Some(instance_guard),
            is_visible,
            force_quit,
            ui_error: None,
            config_dirty: false,
            hwnd_captured: false,
            pending_startup_hide: start_minimized,
            all_muted: false,
            startup_trim_done: false,
            started_at: now,
            active_tab: NavTab::Routing,
            applied_theme: Some(initial_theme),
            applied_language: initial_lang,
        };

        app.refresh_devices();

        if app.config.auto_start_routing {
            app.start_routing();
        }

        if start_minimized {
            trim_process_memory();
        }

        app
    }

    fn refresh_devices(&mut self) {
        let s = strings(self.config.language);
        match list_output_devices() {
            Ok(list) => {
                self.devices = list;
                self.ui_error = None;
                for dev in &self.devices {
                    let cfg = self
                        .config
                        .targets
                        .entry(dev.id.clone())
                        .or_default();
                    self.controls.entry(dev.id.clone()).or_insert_with(|| {
                        TargetControl::new(cfg.volume, cfg.muted, cfg.delay_ms)
                    });
                }
                // Bağlantısı kesilmiş eski cihazların arayüz önbelleklerini temizle (bellek büyümesini önle).
                let devices = &self.devices;
                self.display_target_peaks
                    .retain(|id, _| devices.iter().any(|d| &d.id == id));
                self.throttled_target_pcts
                    .retain(|id, _| devices.iter().any(|d| &d.id == id));
                self.delay_ui
                    .retain(|id, _| devices.iter().any(|d| &d.id == id));
                if !self.engine.is_running() {
                    self.controls
                        .retain(|id, _| devices.iter().any(|d| &d.id == id));
                }
            }
            Err(err) => {
                self.ui_error = Some(format!("{}: {err}", s.err_list_devices));
            }
        }
    }

    fn resolved_source_id(&self) -> Option<String> {
        if let Some(id) = &self.config.source_device_id {
            if self.devices.iter().any(|d| &d.id == id) {
                return Some(id.clone());
            }
        }
        self.devices
            .iter()
            .find(|d| d.is_default)
            .or_else(|| self.devices.first())
            .map(|d| d.id.clone())
    }

    fn enabled_target_count(&self, active_source_id: Option<&str>) -> usize {
        self.devices
            .iter()
            .filter(|d| {
                active_source_id != Some(d.id.as_str())
                    && self
                        .config
                        .targets
                        .get(&d.id)
                        .map(|c| c.enabled)
                        .unwrap_or(false)
            })
            .count()
    }

    fn start_routing(&mut self) {
        let s = strings(self.config.language);
        self.ui_error = None;
        let source_id = self.config.source_device_id.clone();

        let mut initial_targets = Vec::new();
        for dev in &self.devices {
            if let Some(cfg) = self.config.targets.get(&dev.id) {
                if cfg.enabled {
                    let ctrl = self.controls.entry(dev.id.clone()).or_insert_with(|| {
                        TargetControl::new(cfg.volume, cfg.muted, cfg.delay_ms)
                    });
                    ctrl.set_volume(cfg.volume);
                    ctrl.set_muted(cfg.muted || self.all_muted);
                    ctrl.set_delay_ms(cfg.delay_ms);
                    initial_targets.push((dev.id.clone(), Arc::clone(ctrl)));
                }
            }
        }

        if let Err(err) = self.engine.start(source_id, initial_targets) {
            self.ui_error = Some(format!("{}: {err}", s.err_start_routing));
        }
    }

    fn stop_routing(&mut self) {
        self.engine.stop();
    }

    fn toggle_routing(&mut self) {
        if self.engine.is_running() {
            self.stop_routing();
        } else {
            self.start_routing();
        }
    }

    fn toggle_mute_all(&mut self) {
        self.all_muted = !self.all_muted;
        for (id, ctrl) in &self.controls {
            let individual_mute = self
                .config
                .targets
                .get(id)
                .map(|c| c.muted)
                .unwrap_or(false);
            ctrl.set_muted(self.all_muted || individual_mute);
        }
    }

    /// Ses motorunu durdurur, ayarları kaydeder, tepsi ikonunu kaldırır ve uygulamayı sonlandırır.
    fn perform_clean_exit(&mut self, ctx: &egui::Context) {
        self.force_quit.store(true, Ordering::SeqCst);
        if let Some(tray) = &self.tray {
            tray.set_force_quit();
        }
        self.stop_routing();
        self.hotkey.stop();
        self.config.save();
        // Sistem tepsisi ikonunu ve tek örnek handle'larını anında temizle.
        self.tray = None;
        self._instance_guard = None;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context) -> bool {
        let Some(action) = self.tray.as_ref().map(|t| t.take_action()) else {
            return false;
        };
        match action {
            ACTION_SHOW => {
                self.is_visible.store(true, Ordering::SeqCst);
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                false
            }
            ACTION_TOGGLE_ROUTING => {
                self.toggle_routing();
                false
            }
            ACTION_QUIT => {
                self.perform_clean_exit(ctx);
                true
            }
            _ => false,
        }
    }

    fn handle_hotkey_action(&mut self, ctx: &egui::Context) {
        let action = self
            .pending_hotkey_action
            .swap(HOTKEY_ACTION_NONE, Ordering::SeqCst);
        match action {
            HOTKEY_ACTION_SHOW_MIXER => {
                self.is_visible.store(true, Ordering::SeqCst);
                self.active_tab = NavTab::Mixer;
                self.mixer.refresh();
                self.mixer.wake();
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            HOTKEY_ACTION_HIDE => {
                if let Some(tray) = &self.tray {
                    tray.hide_window();
                } else {
                    self.is_visible.store(false, Ordering::SeqCst);
                    let hwnd = self.hwnd_raw.load(Ordering::Relaxed);
                    crate::tray::win32_minimize_window(hwnd);
                }
            }
            _ => {}
        }
    }

    fn update_smoothed_meters(&mut self, dt: f32) -> bool {
        let raw_src = self.engine.source_peak();
        self.display_source_peak = smooth_meter(self.display_source_peak, raw_src, dt);
        let mut any_nonzero = self.display_source_peak > 0.002;

        for (id, ctrl) in &self.controls {
            let raw = ctrl.peak();
            let entry = self.display_target_peaks.entry(id.clone()).or_insert(0.0);
            *entry = smooth_meter(*entry, raw, dt);
            if *entry > 0.002 {
                any_nonzero = true;
            }
        }

        // Sayısal yüzde metnini ~250 ms aralıkla güncelle (VU çubuğu akıcı kalır, sayı göz yormaz).
        if self.last_vu_pct_update.elapsed() >= Duration::from_millis(250) {
            self.last_vu_pct_update = Instant::now();
            self.throttled_source_pct = (self.display_source_peak * 100.0).round().clamp(0.0, 100.0) as u32;
            for (id, &peak) in &self.display_target_peaks {
                let pct = (peak * 100.0).round().clamp(0.0, 100.0) as u32;
                self.throttled_target_pcts.insert(id.clone(), pct);
            }
        }

        any_nonzero
    }

    fn cancel_hotkey_recording(&mut self) {
        self.esc_hold_since = None;
        if self.recording_hotkey {
            self.recording_hotkey = false;
            self.hotkey.set_enabled(self.config.global_hotkey_enabled);
        }
    }

    fn esc_cancel_progress(&self) -> f32 {
        if !self.recording_hotkey {
            return 0.0;
        }
        self.esc_hold_since
            .map(|since| (since.elapsed().as_secs_f32() / ESC_HOLD_CANCEL_SECS).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    }

    fn poll_hotkey_recording(&mut self, ctx: &egui::Context) {
        if !self.recording_hotkey {
            self.esc_hold_since = None;
            return;
        }

        // Esc 2 saniye (2000 ms) kesintisiz basılı tutulduğunda kayıt modunu iptal et;
        // bırakılırsa ilerlemeyi sıfırla. Yalnızca Esc basılıyken animasyon repaint'i iste.
        let esc_down = ctx.input(|i| i.key_down(egui::Key::Escape));
        if esc_down {
            let since = *self.esc_hold_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_secs_f32() >= ESC_HOLD_CANCEL_SECS {
                self.cancel_hotkey_recording();
                return;
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            self.esc_hold_since = None;
        }

        let mut captured: Option<HotkeyBinding> = None;

        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    if *key == egui::Key::Escape {
                        continue;
                    }
                    if let Some(vk) = egui_key_to_vk(*key) {
                        let mods = capture_current_modifiers(*modifiers);
                        let candidate = HotkeyBinding::new(mods, vk);
                        if candidate.is_valid() {
                            captured = Some(candidate);
                            break;
                        }
                    }
                }
            }
        });

        if let Some(binding) = captured {
            self.config.global_hotkey_binding = binding;
            self.config_dirty = true;
            self.recording_hotkey = false;
            self.esc_hold_since = None;
            self.hotkey.set_binding(binding);
            self.hotkey.set_enabled(self.config.global_hotkey_enabled);
        }
    }

    fn render_routing_tab(
        &mut self,
        ui: &mut egui::Ui,
        c: &Md3Colors,
        s: &Strings,
        is_running: bool,
        active_source_id: Option<&str>,
        active_count: usize,
    ) {
        // --- Kaynak Cihaz Kartı ---
        md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(s.source_device)
                        .size(Md3Type::TITLE_SMALL)
                        .strong()
                        .color(c.on_surface),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pct = self.throttled_source_pct;
                    md3_fixed_width_chip(
                        ui,
                        c.surface_container_high,
                        c.on_surface_variant,
                        &format!("{} %{:>3}", s.input_level, pct),
                        126.0,
                    );
                });
            });

            ui.add_space(Md3Space::SM);

            let selected_label = match &self.config.source_device_id {
                None => {
                    let def_name = self
                        .devices
                        .iter()
                        .find(|d| d.is_default)
                        .map(|d| d.name.as_str())
                        .unwrap_or(s.unknown);
                    format!("{} ({def_name})", s.default_windows_output)
                }
                Some(id) => self
                    .devices
                    .iter()
                    .find(|d| &d.id == id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| s.selected_device_disconnected.to_string()),
            };

            let prev_source = self.config.source_device_id.clone();
            egui::ComboBox::from_id_salt("source_device_combo")
                .width(ui.available_width())
                .selected_text(selected_label)
                .show_ui(ui, |ui| {
                    let def_label = self
                        .devices
                        .iter()
                        .find(|d| d.is_default)
                        .map(|d| format!("{} ({})", s.default_windows_output, d.name))
                        .unwrap_or_else(|| s.default_windows_output.to_string());

                    ui.selectable_value(&mut self.config.source_device_id, None, def_label);

                    for dev in &self.devices {
                        ui.selectable_value(
                            &mut self.config.source_device_id,
                            Some(dev.id.clone()),
                            &dev.name,
                        );
                    }
                });

            if self.config.source_device_id != prev_source {
                self.config_dirty = true;
                if is_running {
                    self.start_routing();
                }
            }

            ui.add_space(Md3Space::MD);
            md3_vu_meter(ui, c, self.display_source_peak);
        });

        ui.add_space(Md3Space::LG);

        // --- Hedef Çıkışlar Başlık + Tümünü Sustur ---
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} ({active_count} {})",
                    s.target_outputs, s.active_count_suffix
                ))
                .size(Md3Type::TITLE_SMALL)
                .strong()
                .color(c.on_surface),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let clicked = if self.all_muted {
                    md3_filled_button(
                        ui,
                        c,
                        s.unmute_all,
                        c.error_container,
                        c.on_error_container,
                        108.0,
                    )
                    .clicked()
                } else {
                    md3_outlined_button(ui, c, s.mute_all, 30.0, 104.0).clicked()
                };
                if clicked {
                    self.toggle_mute_all();
                }
            });
        });

        ui.add_space(Md3Space::SM);

        // --- Hedef Cihazlar Listesi ---
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let devices_snapshot = self.devices.clone();
                for dev in devices_snapshot {
                    let is_source = active_source_id == Some(dev.id.as_str());
                    let target_cfg = self
                        .config
                        .targets
                        .entry(dev.id.clone())
                        .or_default();

                    let ctrl = self.controls.entry(dev.id.clone()).or_insert_with(|| {
                        TargetControl::new(
                            target_cfg.volume,
                            target_cfg.muted || self.all_muted,
                            target_cfg.delay_ms,
                        )
                    });
                    let ctrl = Arc::clone(ctrl);

                    let enabled_now = target_cfg.enabled && !is_source;
                    let card_bg = if enabled_now {
                        c.surface_container
                    } else {
                        c.surface_container_low
                    };
                    let border = if enabled_now && is_running {
                        Some(c.primary)
                    } else {
                        Some(c.outline_variant)
                    };

                    md3_card_frame(card_bg, border).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let mut toggle_val = enabled_now;
                            if md3_switch(ui, c, &mut toggle_val, !is_source) {
                                target_cfg.enabled = toggle_val;
                                self.config_dirty = true;
                                if is_running {
                                    if toggle_val {
                                        ctrl.set_volume(target_cfg.volume);
                                        ctrl.set_muted(target_cfg.muted || self.all_muted);
                                        ctrl.set_delay_ms(target_cfg.delay_ms);
                                        self.engine
                                            .enable_target(dev.id.clone(), Arc::clone(&ctrl));
                                    } else {
                                        self.engine.disable_target(&dev.id);
                                    }
                                }
                            }

                            ui.add_space(Md3Space::XS);
                            ui.label(
                                RichText::new(&dev.name)
                                    .size(Md3Type::TITLE_SMALL)
                                    .strong()
                                    .color(if is_source {
                                        c.on_surface_variant
                                    } else {
                                        c.on_surface
                                    }),
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if is_source {
                                    md3_chip(
                                        ui,
                                        c.surface_container_high,
                                        c.on_surface_variant,
                                        s.badge_source,
                                    );
                                } else {
                                    match ctrl.status() {
                                        TargetStatus::Running => {
                                            md3_chip(
                                                ui,
                                                c.primary_container,
                                                c.on_primary_container,
                                                s.badge_active,
                                            );
                                        }
                                        TargetStatus::Error(e) => {
                                            md3_chip(
                                                ui,
                                                c.error_container,
                                                c.on_error_container,
                                                s.badge_error,
                                            );
                                            ui.label(
                                                RichText::new("!")
                                                    .size(Md3Type::LABEL_SMALL)
                                                    .color(c.error),
                                            )
                                            .on_hover_text(e);
                                        }
                                        TargetStatus::Idle => {}
                                    }
                                }
                            });
                        });

                        if enabled_now {
                            let smoothed_target = self
                                .display_target_peaks
                                .get(&dev.id)
                                .copied()
                                .unwrap_or(0.0);

                            ui.add_space(Md3Space::MD);
                            md3_vu_meter(ui, c, smoothed_target);
                            ui.add_space(Md3Space::MD);

                            // --- Ses Satırı: Ses -> Slider -> 100% -> Sıfırla -> Sustur ---
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [50.0, 28.0],
                                    egui::Label::new(
                                        RichText::new(s.volume)
                                            .size(Md3Type::BODY_SMALL)
                                            .color(c.on_surface_variant),
                                    ),
                                );

                                let mut vol_pct = (target_cfg.volume * 100.0).round() as i32;
                                let slider = egui::Slider::new(&mut vol_pct, 0..=200)
                                    .show_value(false)
                                    .clamping(egui::SliderClamping::Always);
                                if ui.add(slider).changed() {
                                    target_cfg.volume = vol_pct as f32 / 100.0;
                                    ctrl.set_volume(target_cfg.volume);
                                    self.config_dirty = true;
                                }

                                // Güncel ses yüzdesi göstergesi (yalnızca >100% boost iken vurgulu)
                                md3_value_badge(
                                    ui,
                                    c,
                                    &format!("{vol_pct}%"),
                                    54.0,
                                    vol_pct > 100,
                                    None,
                                );

                                // Sıfırla butonu (ses %100 ise pasif/soluk)
                                let can_reset_vol = vol_pct != 100;
                                let reset_resp =
                                    md3_reset_button(ui, c, s.reset, can_reset_vol);
                                if can_reset_vol
                                    && reset_resp.on_hover_text(s.reset_volume_tooltip).clicked()
                                {
                                    target_cfg.volume = 1.0;
                                    ctrl.set_volume(1.0);
                                    self.config_dirty = true;
                                }

                                // Sustur / Sessizde butonu (diğerleriyle birebir aynı yükseklik)
                                let eff_muted = target_cfg.muted || self.all_muted;
                                let (mute_label, mute_bg, mute_fg) = if eff_muted {
                                    (s.muted, c.error_container, c.on_error_container)
                                } else {
                                    (s.mute, c.secondary_container, c.on_secondary_container)
                                };
                                if md3_row_action_button(ui, mute_label, mute_bg, mute_fg, 66.0)
                                    .clicked()
                                {
                                    target_cfg.muted = !target_cfg.muted;
                                    ctrl.set_muted(target_cfg.muted || self.all_muted);
                                    self.config_dirty = true;
                                }
                            });

                            ui.add_space(Md3Space::XS);

                            // --- Gecikme Satırı: Gecikme -> Slider -> 0 ms -> Sıfırla ---
                            let delay_state = self
                                .delay_ui
                                .entry(dev.id.clone())
                                .or_insert_with(|| {
                                    DelayUiState::from_saved_delay(target_cfg.delay_ms)
                                });

                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [50.0, 28.0],
                                    egui::Label::new(
                                        RichText::new(s.delay)
                                            .size(Md3Type::BODY_SMALL)
                                            .color(c.on_surface_variant),
                                    ),
                                )
                                .on_hover_text(s.delay_tooltip);

                                let mut delay = target_cfg.delay_ms.min(delay_state.max_delay_ms);
                                let slider_resp = ui.add(
                                    egui::Slider::new(&mut delay, 0..=delay_state.max_delay_ms)
                                        .show_value(false)
                                        .clamping(egui::SliderClamping::Always),
                                );
                                if slider_resp.changed() {
                                    target_cfg.delay_ms = delay;
                                    ctrl.set_delay_ms(delay);
                                    self.config_dirty = true;
                                }

                                // 1000 ms (1 sn) sağ sınırda basılı tutma ile aralık genişletme
                                let mut hold_progress: Option<f32> = None;
                                if slider_resp.dragged()
                                    && delay == delay_state.max_delay_ms
                                    && delay_state.max_delay_ms < 3000
                                {
                                    let since = *delay_state
                                        .edge_hold_since
                                        .get_or_insert_with(Instant::now);
                                    let elapsed = since.elapsed().as_secs_f32();
                                    if elapsed >= EDGE_HOLD_DURATION_SECS {
                                        delay_state.max_delay_ms =
                                            if delay_state.max_delay_ms == 1000 {
                                                2000
                                            } else {
                                                3000
                                            };
                                        delay_state.edge_hold_since = None;
                                    } else {
                                        hold_progress = Some(
                                            (elapsed / EDGE_HOLD_DURATION_SECS).clamp(0.0, 1.0),
                                        );
                                        ui.ctx().request_repaint_after(Duration::from_millis(16));
                                    }
                                } else {
                                    delay_state.edge_hold_since = None;
                                }

                                // Salt okunur gecikme göstergesi
                                md3_value_badge(
                                    ui,
                                    c,
                                    &format!("{delay} ms"),
                                    64.0,
                                    false,
                                    hold_progress,
                                );

                                // Tek Sıfırla butonu: hem 0 ms yapar hem aralığı 0-1000 ms'e döndürür
                                let can_reset_delay =
                                    target_cfg.delay_ms > 0 || delay_state.max_delay_ms > 1000;
                                let delay_reset_resp =
                                    md3_reset_button(ui, c, s.reset, can_reset_delay);
                                if can_reset_delay
                                    && delay_reset_resp
                                        .on_hover_text(s.reset_delay_tooltip)
                                        .clicked()
                                {
                                    target_cfg.delay_ms = 0;
                                    ctrl.set_delay_ms(0);
                                    delay_state.max_delay_ms = 1000;
                                    delay_state.edge_hold_since = None;
                                    self.config_dirty = true;
                                }
                            });

                            // Göze batmayan skala bilgisi
                            ui.horizontal(|ui| {
                                ui.add_space(58.0);
                                let scale_hint = if delay_state.max_delay_ms < 3000 {
                                    format!(
                                        "{}: 0–{} ms ({})",
                                        s.range_prefix,
                                        delay_state.max_delay_ms,
                                        s.range_expand_hint
                                    )
                                } else {
                                    format!("{}: 0–3000 ms ({})", s.range_prefix, s.range_max_hint)
                                };
                                ui.label(
                                    RichText::new(scale_hint)
                                        .size(Md3Type::LABEL_SMALL)
                                        .color(c.on_surface_variant),
                                );
                            });
                        }
                    });

                    ui.add_space(Md3Space::SM);
                }
            });
    }

    fn record_app_usage(&mut self, key: &str) {
        let entry = self
            .config
            .mixer_app_stats
            .entry(key.to_string())
            .or_default();
        entry.use_count = entry.use_count.saturating_add(1);
        entry.last_used_secs = now_unix_secs();
        self.config_dirty = true;
    }

    /// Karıştırıcı `%` rozeti: çift tıklanınca aynı boyutta (54x28) satır içi sayısal giriş kutusuna dönüşür.
    /// `Enter` veya odak kaybıyla `0..=100` arası değeri döndürür; `Esc` ile iptal eder.
    fn render_editable_mixer_pct_badge(
        &mut self,
        ui: &mut egui::Ui,
        c: &Md3Colors,
        target_key: &str,
        current_pct: i32,
    ) -> Option<i32> {
        let is_editing = self.editing_mixer_vol_key.as_deref() == Some(target_key);
        if is_editing {
            self.mixer_sort_lock_until = Some(Instant::now() + Duration::from_millis(1200));

            let edit_id = ui.make_persistent_id(format!("mixer_vol_edit_{target_key}"));
            let text_edit = egui::TextEdit::singleline(&mut self.editing_mixer_vol_buf)
                .id(edit_id)
                .horizontal_align(Align::Center)
                .vertical_align(Align::Center)
                .char_limit(3)
                .desired_width(54.0)
                .font(egui::FontId::proportional(Md3Type::LABEL_MEDIUM));
            let resp = ui.add_sized([54.0, 28.0], text_edit);

            // Yalnızca ASCII rakam girişini kabul et.
            self.editing_mixer_vol_buf.retain(|ch| ch.is_ascii_digit());

            let just_focused = self.editing_mixer_vol_needs_focus;
            if just_focused {
                resp.request_focus();
                if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), resp.id) {
                    let len = self.editing_mixer_vol_buf.chars().count();
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(len),
                    )));
                    state.store(ui.ctx(), resp.id);
                }
                self.editing_mixer_vol_needs_focus = false;
            }

            let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));

            if esc_pressed {
                self.editing_mixer_vol_key = None;
                self.editing_mixer_vol_buf.clear();
                return None;
            }
            if enter_pressed || (!just_focused && resp.lost_focus()) {
                let parsed = self
                    .editing_mixer_vol_buf
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .map(|v| v.clamp(0, 100));
                self.editing_mixer_vol_key = None;
                self.editing_mixer_vol_buf.clear();
                return parsed;
            }
            return None;
        }

        let badge_resp = md3_value_badge(ui, c, &format!("{current_pct}%"), 54.0, false, None);
        if badge_resp.double_clicked() {
            self.editing_mixer_vol_key = Some(target_key.to_string());
            self.editing_mixer_vol_buf = current_pct.to_string();
            self.editing_mixer_vol_needs_focus = true;
            self.mixer_sort_lock_until = Some(Instant::now() + Duration::from_millis(1200));
        }
        None
    }

    fn render_mixer_tab(&mut self, ui: &mut egui::Ui, c: &Md3Colors, s: &Strings) {
        let sys = self.mixer.system_state();
        let all_sessions = self.mixer.sessions();

        // Gizli uygulamaların görünen adı güncellendiyse saklı adı senkronize et.
        for sess in &all_sessions {
            if !sess.is_system_sounds {
                if let Some(stored_name) = self.config.mixer_hidden_apps.get_mut(&sess.key) {
                    if *stored_name != sess.display_name {
                        *stored_name = sess.display_name.clone();
                        self.config_dirty = true;
                    }
                }
            }
        }

        // Gizlenen uygulamaları ana Karıştırıcı listesinden filtrele (Sistem Sesleri hariç).
        let mut sessions: Vec<_> = all_sessions
            .into_iter()
            .filter(|sess| {
                sess.is_system_sounds || !self.config.mixer_hidden_apps.contains_key(&sess.key)
            })
            .collect();

        // Kapanan veya gizlenen uygulamaların eski doku ve açılır kart durumlarını temizle.
        self.mixer_icons
            .retain(|k, _| sessions.iter().any(|sess| &sess.key == k));
        self.expanded_mixer_apps
            .retain(|k| sessions.iter().any(|sess| &sess.key == k));

        // Yeni ses çalmaya başlayan görünür uygulamaları Sık/Son Kullanılanlar istatistiğine işle.
        let mut now_playing: HashSet<String> = HashSet::new();
        for sess in &sessions {
            if !sess.is_system_sounds && sess.is_playing {
                now_playing.insert(sess.key.clone());
                if !self.prev_playing_apps.contains(&sess.key) {
                    self.record_app_usage(&sess.key);
                }
            }
        }
        let any_playing = sessions.iter().any(|s| s.is_playing);
        self.prev_playing_apps = now_playing;

        // Yalnızca Karıştırıcı görünür ve aktif ses çalan görünür uygulama varken ~22 FPS dalga animasyonu çiz.
        if any_playing {
            ui.ctx().request_repaint_after(Duration::from_millis(45));
        }

        // Seçili sıralama moduna göre sırala:
        // 1. Sistem Sesleri (en üstte sabit)
        // 2. Favori uygulamalar (kendi içinde aktif sıralama moduna göre)
        // 3. Diğer görünür uygulamalar (aktif sıralama moduna göre)
        sort_mixer_sessions(
            &mut sessions,
            self.config.mixer_sort_mode,
            &self.config.mixer_app_stats,
            &self.config.mixer_favorite_apps,
        );

        // UX koruması: Kullanıcı slider sürüklerken veya bir kartın cihaz menüsü açıkken
        // listenin aniden yer değiştirmesini önle (sıralama kilidi / histerezis).
        let now = Instant::now();
        let lock_active = if let Some(until) = self.mixer_sort_lock_until {
            if now < until {
                let rem = until.saturating_duration_since(now);
                ui.ctx().request_repaint_after(rem);
                true
            } else {
                self.mixer_sort_lock_until = None;
                false
            }
        } else {
            false
        };
        let sort_locked = !self.mixer_force_resort
            && (lock_active
                || !self.expanded_mixer_apps.is_empty()
                || self.editing_mixer_vol_key.is_some());
        self.mixer_force_resort = false;

        if sort_locked && !self.mixer_order_cache.is_empty() {
            let pos_map: HashMap<&str, usize> = self
                .mixer_order_cache
                .iter()
                .enumerate()
                .map(|(idx, k)| (k.as_str(), idx))
                .collect();
            sessions.sort_by(|a, b| {
                b.is_system_sounds.cmp(&a.is_system_sounds).then_with(|| {
                    let pa = pos_map.get(a.key.as_str()).copied().unwrap_or(usize::MAX);
                    let pb = pos_map.get(b.key.as_str()).copied().unwrap_or(usize::MAX);
                    pa.cmp(&pb)
                })
            });
        }
        self.mixer_order_cache = sessions.iter().map(|s| s.key.clone()).collect();

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // --- 1. Üst Bölüm: Sistem (Genel Ses + Varsayılan Çıkış & Giriş Cihazı) ---
                ui.label(
                    RichText::new(s.mixer_system_section)
                        .size(Md3Type::TITLE_SMALL)
                        .strong()
                        .color(c.on_surface),
                );
                ui.add_space(Md3Space::XS);

                md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());

                    // Genel Ses Düzeyi (Master Volume)
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [78.0, 28.0],
                            egui::Label::new(
                                RichText::new(s.mixer_master_volume)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.on_surface_variant),
                            ),
                        );

                        let mut master_pct = (sys.master_volume * 100.0).round() as i32;
                        let slider = egui::Slider::new(&mut master_pct, 0..=100)
                            .show_value(false)
                            .clamping(egui::SliderClamping::Always);
                        if ui.add(slider).changed() {
                            self.mixer.set_master_volume(master_pct as f32 / 100.0);
                        }

                        if let Some(new_pct) =
                            self.render_editable_mixer_pct_badge(ui, c, "__master__", master_pct)
                        {
                            self.mixer.set_master_volume(new_pct as f32 / 100.0);
                        }

                        let (mute_label, mute_bg, mute_fg) = if sys.master_muted {
                            (s.muted, c.error_container, c.on_error_container)
                        } else {
                            (s.mute, c.secondary_container, c.on_secondary_container)
                        };
                        if md3_row_action_button(ui, mute_label, mute_bg, mute_fg, 68.0).clicked() {
                            self.mixer.set_master_mute(!sys.master_muted);
                        }
                    });

                    ui.add_space(Md3Space::SM);

                    // Genel Çıkış Cihazı
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [78.0, 26.0],
                            egui::Label::new(
                                RichText::new(s.mixer_output_device)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.on_surface_variant),
                            ),
                        );

                        let selected_out = sys
                            .default_output_id
                            .as_deref()
                            .and_then(|id| sys.output_devices.iter().find(|d| d.id == id))
                            .map(|d| d.name.as_str())
                            .unwrap_or(s.mixer_no_device);

                        let mut chosen_out = sys.default_output_id.clone();
                        egui::ComboBox::from_id_salt("mixer_sys_output_combo")
                            .width(ui.available_width())
                            .selected_text(selected_out)
                            .show_ui(ui, |ui| {
                                for dev in &sys.output_devices {
                                    ui.selectable_value(
                                        &mut chosen_out,
                                        Some(dev.id.clone()),
                                        &dev.name,
                                    );
                                }
                            });
                        if chosen_out != sys.default_output_id {
                            if let Some(id) = chosen_out {
                                self.mixer.set_default_output(id);
                            }
                        }
                    });

                    ui.add_space(Md3Space::XS);

                    // Genel Giriş Cihazı (Mikrofon)
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [78.0, 26.0],
                            egui::Label::new(
                                RichText::new(s.mixer_input_device)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.on_surface_variant),
                            ),
                        );

                        let selected_in = sys
                            .default_input_id
                            .as_deref()
                            .and_then(|id| sys.input_devices.iter().find(|d| d.id == id))
                            .map(|d| d.name.as_str())
                            .unwrap_or(s.mixer_no_device);

                        let mut chosen_in = sys.default_input_id.clone();
                        egui::ComboBox::from_id_salt("mixer_sys_input_combo")
                            .width(ui.available_width())
                            .selected_text(selected_in)
                            .show_ui(ui, |ui| {
                                for dev in &sys.input_devices {
                                    ui.selectable_value(
                                        &mut chosen_in,
                                        Some(dev.id.clone()),
                                        &dev.name,
                                    );
                                }
                            });
                        if chosen_in != sys.default_input_id {
                            if let Some(id) = chosen_in {
                                self.mixer.set_default_input(id);
                            }
                        }
                    });
                });

                ui.add_space(Md3Space::LG);

                // --- 2. Alt Bölüm: Uygulama Sesleri + Sağda Sıralama Menüsü (çakışmasız rezerve genişlik) ---
                {
                    let total_w = ui.available_width();
                    let sort_w = 206.0_f32.min((total_w * 0.45).max(152.0));
                    let gap = 14.0_f32;
                    let left_w = (total_w - sort_w - gap).max(120.0);

                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::Vec2::new(left_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_max_width(left_w);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.mixer_title)
                                            .size(Md3Type::TITLE_SMALL)
                                            .strong()
                                            .color(c.on_surface),
                                    )
                                    .wrap(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.mixer_subtitle)
                                            .size(Md3Type::BODY_SMALL)
                                            .color(c.on_surface_variant),
                                    )
                                    .wrap(),
                                );
                            },
                        );

                        ui.add_space(gap);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let sort_label = match self.config.mixer_sort_mode {
                                MixerSortMode::Default => s.mixer_sort_default,
                                MixerSortMode::Alphabetical => s.mixer_sort_az,
                                MixerSortMode::MostUsed => s.mixer_sort_most_used,
                                MixerSortMode::RecentlyUsed => s.mixer_sort_recently_used,
                            };
                            let sort_button_text =
                                format!("{}: {}", s.mixer_sort_prefix, sort_label);
                            let prev_sort = self.config.mixer_sort_mode;
                            egui::ComboBox::from_id_salt("mixer_sort_combo")
                                .width(sort_w)
                                .selected_text(sort_button_text)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.config.mixer_sort_mode,
                                        MixerSortMode::Default,
                                        s.mixer_sort_default,
                                    );
                                    ui.selectable_value(
                                        &mut self.config.mixer_sort_mode,
                                        MixerSortMode::Alphabetical,
                                        s.mixer_sort_az,
                                    );
                                    ui.selectable_value(
                                        &mut self.config.mixer_sort_mode,
                                        MixerSortMode::MostUsed,
                                        s.mixer_sort_most_used,
                                    );
                                    ui.selectable_value(
                                        &mut self.config.mixer_sort_mode,
                                        MixerSortMode::RecentlyUsed,
                                        s.mixer_sort_recently_used,
                                    );
                                });
                            if self.config.mixer_sort_mode != prev_sort {
                                self.config_dirty = true;
                                self.mixer_sort_lock_until = None;
                                self.mixer_force_resort = true;
                            }
                        });
                    });
                }
                ui.add_space(Md3Space::SM);

                if sessions.is_empty() {
                    md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(
                        ui,
                        |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(s.mixer_empty)
                                    .size(Md3Type::BODY_MEDIUM)
                                    .color(c.on_surface_variant),
                            );
                        },
                    );
                }

                let mut pending_favorite_toggle: Option<String> = None;
                let mut pending_hide_app: Option<(String, String)> = None;

                for sess in sessions {
                    let title = if sess.is_system_sounds {
                        s.mixer_system_sounds.to_string()
                    } else {
                        sess.display_name.clone()
                    };

                    let texture_id = if let Some(icon) = &sess.icon {
                        let tex = self.mixer_icons.entry(sess.key.clone()).or_insert_with(|| {
                            let img = egui::ColorImage::from_rgba_unmultiplied(
                                [icon.width, icon.height],
                                &icon.rgba,
                            );
                            ui.ctx().load_texture(
                                format!("mixer-icon-{}", sess.key),
                                img,
                                egui::TextureOptions::LINEAR,
                            )
                        });
                        Some(tex.id())
                    } else {
                        None
                    };

                    let can_expand = !sess.is_system_sounds && sys.per_app_routing_supported;
                    let is_expanded = can_expand && self.expanded_mixer_apps.contains(&sess.key);

                    md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(
                        ui,
                        |ui| {
                            ui.set_min_width(ui.available_width());
                            let mut toggle_expand = false;
                            let mut chevron_hovered = false;
                            let mut chevron_pill_rect: Option<egui::Rect> = None;

                            // Üst satır (Dropdown yalnızca bu üst/sol başlık alanından tetiklenir):
                            // İkon + Uygulama Adı + Aktif ses dalgası ikonu + Genişletilmiş chevron tıklama alanı
                            let mut header_hovered = false;
                            ui.horizontal(|ui| {
                                let header_start_x = ui.cursor().min.x;
                                let header_top_y = ui.cursor().min.y;

                                if let Some(tid) = texture_id {
                                    ui.image(egui::load::SizedTexture::new(
                                        tid,
                                        egui::Vec2::splat(24.0),
                                    ));
                                } else {
                                    draw_mixer_fallback_icon(ui, c, sess.is_system_sounds, &title);
                                }
                                ui.add_space(Md3Space::XS);
                                let title_resp = ui.label(
                                    RichText::new(&title)
                                        .size(Md3Type::TITLE_SMALL)
                                        .strong()
                                        .color(c.on_surface),
                                );
                                let header_left_end_x = title_resp.rect.max.x;

                                // Sol başlık (ikon + uygulama adı) da dropdown'ı açıp kapatabilir.
                                if can_expand {
                                    let left_click_rect = egui::Rect::from_min_max(
                                        egui::Pos2::new(header_start_x, header_top_y),
                                        egui::Pos2::new(header_left_end_x, header_top_y + 26.0),
                                    );
                                    let left_resp = ui
                                        .interact(
                                            left_click_rect,
                                            ui.make_persistent_id(format!(
                                                "mixer_hdr_click_{}",
                                                sess.key
                                            )),
                                            egui::Sense::click(),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    header_hovered = left_resp.hovered();
                                    if left_resp.clicked() {
                                        toggle_expand = true;
                                    }
                                }

                                // Aktif ses çıkışı üreten uygulamada adın hemen sağında minimal ses dalgası ikonu (~140 ms tooltip)
                                if sess.is_playing {
                                    ui.add_space(Md3Space::XS);
                                    draw_playing_wave_icon(
                                        ui,
                                        c,
                                        &sess.key,
                                        s.mixer_playing_tooltip,
                                    );
                                }

                                if can_expand {
                                    let (chev_resp, pill_rect) =
                                        draw_wide_chevron_area(ui, c, is_expanded, header_hovered);
                                    chevron_hovered = chev_resp.hovered() || header_hovered;
                                    chevron_pill_rect = Some(pill_rect);
                                    if chev_resp.clicked() {
                                        toggle_expand = true;
                                    }
                                }
                            });

                            ui.add_space(Md3Space::SM);

                            // Ses satırı (28px eşit yükseklik; sağ blok sağa yaslı, slider kalan alanı doldurur).
                            // Bu satırdaki hiçbir kontrol dropdown'ı tetiklemez.
                            ui.horizontal(|ui| {
                                let row_w = ui.available_width();
                                let item_gap = ui.spacing().item_spacing.x;
                                let right_block_w = if sess.is_system_sounds {
                                    54.0 + item_gap + 68.0
                                } else {
                                    54.0 + item_gap + 68.0 + item_gap + 28.0 + item_gap + 28.0
                                };
                                let slider_w = (row_w - right_block_w - item_gap).max(88.0);

                                let mut vol_pct = (sess.volume * 100.0).round() as i32;
                                ui.scope(|ui| {
                                    ui.spacing_mut().slider_width = slider_w;
                                    let slider = egui::Slider::new(&mut vol_pct, 0..=100)
                                        .show_value(false)
                                        .clamping(egui::SliderClamping::Always);
                                    let slider_resp = ui.add(slider);
                                    if slider_resp.dragged() || slider_resp.has_focus() {
                                        self.mixer_sort_lock_until =
                                            Some(Instant::now() + Duration::from_millis(1200));
                                    }
                                    if slider_resp.changed() {
                                        self.mixer_sort_lock_until =
                                            Some(Instant::now() + Duration::from_millis(1200));
                                        self.mixer.set_volume(&sess.key, vol_pct as f32 / 100.0);
                                        if !sess.is_system_sounds {
                                            self.record_app_usage(&sess.key);
                                        }
                                    }
                                });

                                if let Some(new_pct) =
                                    self.render_editable_mixer_pct_badge(ui, c, &sess.key, vol_pct)
                                {
                                    self.mixer_sort_lock_until =
                                        Some(Instant::now() + Duration::from_millis(1200));
                                    self.mixer.set_volume(&sess.key, new_pct as f32 / 100.0);
                                    if !sess.is_system_sounds {
                                        self.record_app_usage(&sess.key);
                                    }
                                }

                                let (mute_label, mute_bg, mute_fg) = if sess.muted {
                                    (s.muted, c.error_container, c.on_error_container)
                                } else {
                                    (s.mute, c.secondary_container, c.on_secondary_container)
                                };
                                if md3_row_action_button(ui, mute_label, mute_bg, mute_fg, 68.0)
                                    .clicked()
                                {
                                    self.mixer_sort_lock_until =
                                        Some(Instant::now() + Duration::from_millis(1200));
                                    self.mixer.set_mute(&sess.key, !sess.muted);
                                    if !sess.is_system_sounds {
                                        self.record_app_usage(&sess.key);
                                    }
                                }

                                // Normal uygulama kartlarında Favori (yıldız) ve Gizle (eye-off) ikonları (sağa hizalı, 28px)
                                if !sess.is_system_sounds {
                                    let is_fav = self.config.mixer_favorite_apps.contains(&sess.key);
                                    let fav_resp = md3_favorite_icon_button(ui, c, is_fav);
                                    show_delayed_anchored_tooltip(
                                        ui.ctx(),
                                        c,
                                        ui.make_persistent_id(format!("fav_tip_{}", sess.key)),
                                        fav_resp.hovered(),
                                        0.55,
                                        egui::Pos2::new(
                                            fav_resp.rect.center().x,
                                            fav_resp.rect.min.y - 6.0,
                                        ),
                                        egui::Align2::CENTER_BOTTOM,
                                        if is_fav {
                                            s.mixer_favorite_remove_tooltip
                                        } else {
                                            s.mixer_favorite_add_tooltip
                                        },
                                    );
                                    if fav_resp.clicked() {
                                        pending_favorite_toggle = Some(sess.key.clone());
                                    }

                                    let hide_resp = md3_eye_off_icon_button(ui, c);
                                    show_delayed_anchored_tooltip(
                                        ui.ctx(),
                                        c,
                                        ui.make_persistent_id(format!("hide_tip_{}", sess.key)),
                                        hide_resp.hovered(),
                                        0.55,
                                        egui::Pos2::new(
                                            hide_resp.rect.center().x,
                                            hide_resp.rect.min.y - 6.0,
                                        ),
                                        egui::Align2::CENTER_BOTTOM,
                                        s.mixer_hide_tooltip,
                                    );
                                    if hide_resp.clicked() {
                                        pending_hide_app =
                                            Some((sess.key.clone(), sess.display_name.clone()));
                                    }
                                }
                            });

                            // Genişlet/daralt tooltip'i: kontrollere binmez,
                            // sağdaki v ikonunun hemen üstüne ~580 ms doğal gecikmeyle hizalanır.
                            if let Some(pill_rect) = chevron_pill_rect {
                                show_delayed_anchored_tooltip(
                                    ui.ctx(),
                                    c,
                                    ui.make_persistent_id(format!("chevron_tip_{}", sess.key)),
                                    chevron_hovered && !toggle_expand,
                                    0.58,
                                    egui::Pos2::new(pill_rect.max.x, pill_rect.min.y - 6.0),
                                    egui::Align2::RIGHT_BOTTOM,
                                    s.mixer_expand_tooltip,
                                );
                            }

                            if toggle_expand {
                                if is_expanded {
                                    self.expanded_mixer_apps.remove(&sess.key);
                                } else {
                                    self.expanded_mixer_apps.insert(sess.key.clone());
                                }
                            }

                            // Genişletilmiş bölüm: Uygulama bazlı Çıkış & Giriş cihazı seçimi
                            if is_expanded {
                                ui.add_space(Md3Space::SM);
                                ui.separator();
                                ui.add_space(Md3Space::SM);

                                // Uygulama Çıkış Cihazı
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [78.0, 26.0],
                                        egui::Label::new(
                                            RichText::new(s.mixer_output_device)
                                                .size(Md3Type::BODY_SMALL)
                                                .color(c.on_surface_variant),
                                        ),
                                    );

                                    let sel_out = match &sess.output_device_id {
                                        None => s.mixer_default_option,
                                        Some(id) => sys
                                            .output_devices
                                            .iter()
                                            .find(|d| &d.id == id)
                                            .map(|d| d.name.as_str())
                                            .unwrap_or(s.mixer_default_option),
                                    };
                                    let mut chosen_out = sess.output_device_id.clone();
                                    egui::ComboBox::from_id_salt(format!("app_out_{}", sess.key))
                                        .width(ui.available_width())
                                        .selected_text(sel_out)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut chosen_out,
                                                None,
                                                s.mixer_default_option,
                                            );
                                            for dev in &sys.output_devices {
                                                ui.selectable_value(
                                                    &mut chosen_out,
                                                    Some(dev.id.clone()),
                                                    &dev.name,
                                                );
                                            }
                                        });
                                    if chosen_out != sess.output_device_id {
                                        self.mixer.set_app_output_device(&sess.key, chosen_out);
                                        self.record_app_usage(&sess.key);
                                    }
                                });

                                ui.add_space(Md3Space::XS);

                                // Uygulama Giriş Cihazı
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [78.0, 26.0],
                                        egui::Label::new(
                                            RichText::new(s.mixer_input_device)
                                                .size(Md3Type::BODY_SMALL)
                                                .color(c.on_surface_variant),
                                        ),
                                    );

                                    let sel_in = match &sess.input_device_id {
                                        None => s.mixer_default_option,
                                        Some(id) => sys
                                            .input_devices
                                            .iter()
                                            .find(|d| &d.id == id)
                                            .map(|d| d.name.as_str())
                                            .unwrap_or(s.mixer_default_option),
                                    };
                                    let mut chosen_in = sess.input_device_id.clone();
                                    egui::ComboBox::from_id_salt(format!("app_in_{}", sess.key))
                                        .width(ui.available_width())
                                        .selected_text(sel_in)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut chosen_in,
                                                None,
                                                s.mixer_default_option,
                                            );
                                            for dev in &sys.input_devices {
                                                ui.selectable_value(
                                                    &mut chosen_in,
                                                    Some(dev.id.clone()),
                                                    &dev.name,
                                                );
                                            }
                                        });
                                    if chosen_in != sess.input_device_id {
                                        self.mixer.set_app_input_device(&sess.key, chosen_in);
                                        self.record_app_usage(&sess.key);
                                    }
                                });
                            }
                        },
                    );

                    ui.add_space(Md3Space::SM);
                }

                if let Some(key) = pending_favorite_toggle {
                    self.config.toggle_favorite_app(&key);
                    self.config_dirty = true;
                }
                if let Some((key, name)) = pending_hide_app {
                    self.config.hide_app(&key, &name);
                    self.expanded_mixer_apps.remove(&key);
                    self.config_dirty = true;
                }

                // --- 3. Alt Bölüm: Gizlenen Uygulamalar (varsayılan kapalı, yalnızca gizli uygulama varsa görünür) ---
                if self.config.mixer_hidden_apps.is_empty() {
                    self.hidden_mixer_section_expanded = false;
                } else {
                    ui.add_space(Md3Space::SM);
                    let hidden_count = self.config.mixer_hidden_apps.len();
                    let mut unhide_key: Option<String> = None;

                    md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(
                        ui,
                        |ui| {
                            ui.set_min_width(ui.available_width());
                            let mut toggle_hidden = false;

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({hidden_count})",
                                        s.mixer_hidden_section_title
                                    ))
                                    .size(Md3Type::TITLE_SMALL)
                                    .strong()
                                    .color(c.on_surface_variant),
                                );
                                let (chev_resp, _) = draw_wide_chevron_area(
                                    ui,
                                    c,
                                    self.hidden_mixer_section_expanded,
                                    false,
                                );
                                if chev_resp.clicked() {
                                    toggle_hidden = true;
                                }
                            });

                            if toggle_hidden {
                                self.hidden_mixer_section_expanded =
                                    !self.hidden_mixer_section_expanded;
                            }

                            if self.hidden_mixer_section_expanded {
                                ui.add_space(Md3Space::SM);
                                ui.separator();
                                ui.add_space(Md3Space::SM);

                                let mut hidden_list: Vec<(String, String)> = self
                                    .config
                                    .mixer_hidden_apps
                                    .iter()
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect();
                                hidden_list.sort_by_key(|a| a.1.to_lowercase());

                                for (idx, (key, name)) in hidden_list.into_iter().enumerate() {
                                    if idx > 0 {
                                        ui.add_space(Md3Space::XS);
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&name)
                                                .size(Md3Type::BODY_MEDIUM)
                                                .color(c.on_surface),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let show_resp = md3_eye_icon_button(ui, c);
                                                show_delayed_anchored_tooltip(
                                                    ui.ctx(),
                                                    c,
                                                    ui.make_persistent_id(format!(
                                                        "unhide_mixer_tip_{key}"
                                                    )),
                                                    show_resp.hovered(),
                                                    0.55,
                                                    egui::Pos2::new(
                                                        show_resp.rect.center().x,
                                                        show_resp.rect.min.y - 6.0,
                                                    ),
                                                    egui::Align2::CENTER_BOTTOM,
                                                    s.mixer_unhide_tooltip,
                                                );
                                                if show_resp.clicked() {
                                                    unhide_key = Some(key);
                                                }
                                            },
                                        );
                                    });
                                }
                            }
                        },
                    );

                    if let Some(key) = unhide_key {
                        if self.config.unhide_app(&key) {
                            self.config_dirty = true;
                            self.mixer_force_resort = true;
                            if self.config.mixer_hidden_apps.is_empty() {
                                self.hidden_mixer_section_expanded = false;
                            }
                        }
                    }
                }
            });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, c: &Md3Colors, s: &Strings) {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // --- Görünüm Kartı ---
                md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(s.settings_appearance)
                            .size(Md3Type::TITLE_MEDIUM)
                            .strong()
                            .color(c.on_surface),
                    );
                    ui.add_space(Md3Space::XS);
                    ui.label(
                        RichText::new(s.settings_appearance_desc)
                            .size(Md3Type::BODY_SMALL)
                            .color(c.on_surface_variant),
                    );
                    ui.add_space(Md3Space::MD);

                    ui.horizontal(|ui| {
                        let dark_selected = self.config.theme_mode == ThemeMode::Dark;
                        let dark_clicked = if dark_selected {
                            md3_filled_button(ui, c, s.theme_dark, c.primary, c.on_primary, 112.0)
                                .clicked()
                        } else {
                            md3_outlined_button(ui, c, s.theme_dark, 38.0, 112.0).clicked()
                        };
                        if dark_clicked {
                            self.config.theme_mode = ThemeMode::Dark;
                            self.config_dirty = true;
                        }

                        ui.add_space(Md3Space::SM);

                        let light_selected = self.config.theme_mode == ThemeMode::Light;
                        let light_clicked = if light_selected {
                            md3_filled_button(ui, c, s.theme_light, c.primary, c.on_primary, 112.0)
                                .clicked()
                        } else {
                            md3_outlined_button(ui, c, s.theme_light, 38.0, 112.0).clicked()
                        };
                        if light_clicked {
                            self.config.theme_mode = ThemeMode::Light;
                            self.config_dirty = true;
                        }
                    });
                });

                ui.add_space(Md3Space::MD);

                // --- Dil / Language Kartı ---
                md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(s.settings_language)
                            .size(Md3Type::TITLE_MEDIUM)
                            .strong()
                            .color(c.on_surface),
                    );
                    ui.add_space(Md3Space::XS);
                    ui.label(
                        RichText::new(s.settings_language_desc)
                            .size(Md3Type::BODY_SMALL)
                            .color(c.on_surface_variant),
                    );
                    ui.add_space(Md3Space::MD);

                    ui.horizontal(|ui| {
                        let tr_selected = self.config.language == Language::Tr;
                        let tr_clicked = if tr_selected {
                            md3_filled_button(ui, c, "Türkçe", c.primary, c.on_primary, 112.0)
                                .clicked()
                        } else {
                            md3_outlined_button(ui, c, "Türkçe", 38.0, 112.0).clicked()
                        };
                        if tr_clicked {
                            self.config.language = Language::Tr;
                            self.config_dirty = true;
                        }

                        ui.add_space(Md3Space::SM);

                        let en_selected = self.config.language == Language::En;
                        let en_clicked = if en_selected {
                            md3_filled_button(ui, c, "English", c.primary, c.on_primary, 112.0)
                                .clicked()
                        } else {
                            md3_outlined_button(ui, c, "English", 38.0, 112.0).clicked()
                        };
                        if en_clicked {
                            self.config.language = Language::En;
                            self.config_dirty = true;
                        }
                    });
                });

                ui.add_space(Md3Space::MD);

                // --- Sistem ve Başlangıç Kartı ---
                md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(s.settings_system)
                            .size(Md3Type::TITLE_MEDIUM)
                            .strong()
                            .color(c.on_surface),
                    );
                    ui.add_space(Md3Space::MD);

                    if render_setting_toggle_row(
                        ui,
                        c,
                        s.minimize_to_tray,
                        s.minimize_to_tray_desc,
                        &mut self.config.minimize_to_tray,
                    ) {
                        self.config_dirty = true;
                    }

                    ui.add_space(Md3Space::MD);

                    if render_setting_toggle_row(
                        ui,
                        c,
                        s.launch_with_windows,
                        s.launch_with_windows_desc,
                        &mut self.config.launch_with_windows,
                    ) {
                        let ok = startup::set_startup_enabled(self.config.launch_with_windows);
                        if !ok {
                            self.config.launch_with_windows = startup::is_startup_enabled();
                        } else {
                            self.config
                                .sync_startup_auto_route(self.config.launch_with_windows);
                        }
                        self.config_dirty = true;
                    }

                    ui.add_space(Md3Space::MD);

                    if render_setting_toggle_row(
                        ui,
                        c,
                        s.auto_start_routing,
                        s.auto_start_routing_desc,
                        &mut self.config.auto_start_routing,
                    ) {
                        if !self.config.auto_start_routing {
                            self.config.startup_auto_route_linked = true;
                        }
                        self.config_dirty = true;
                    }

                    ui.add_space(Md3Space::MD);

                    if render_setting_toggle_row(
                        ui,
                        c,
                        s.global_hotkey,
                        s.global_hotkey_desc,
                        &mut self.config.global_hotkey_enabled,
                    ) {
                        self.recording_hotkey = false;
                        self.esc_hold_since = None;
                        self.hotkey.set_enabled(self.config.global_hotkey_enabled);
                        self.config_dirty = true;
                    }

                    ui.add_space(Md3Space::SM);

                    // Kısayol seçici dropdown + "Özelleştir" kayıt butonu (sabit 32px yükseklik; tam ekranda dikey genişlemez)
                    ui.add_enabled_ui(self.config.global_hotkey_enabled, |ui| {
                        let total_w = ui.available_width();
                        let custom_btn_w = 108.0_f32;
                        let combo_w = 236.0_f32.min((total_w * 0.48).max(176.0));
                        let gap = 14.0_f32;
                        let right_w = combo_w + 8.0 + custom_btn_w;
                        let left_w = (total_w - right_w - gap).max(90.0);
                        let esc_progress = self.esc_cancel_progress();

                        ui.allocate_ui_with_layout(
                            egui::Vec2::new(total_w, 32.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.allocate_ui_with_layout(
                                    egui::Vec2::new(left_w, 32.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.set_max_width(left_w);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(s.global_hotkey_preset_label)
                                                    .size(Md3Type::BODY_MEDIUM)
                                                    .color(c.on_surface),
                                            )
                                            .wrap(),
                                        );
                                    },
                                );

                                ui.add_space(gap);

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let custom_clicked = draw_hotkey_custom_button(
                                        ui,
                                        c,
                                        s.global_hotkey_custom_button,
                                        self.recording_hotkey,
                                        esc_progress,
                                        custom_btn_w,
                                    )
                                    .clicked();
                                    if custom_clicked {
                                        if self.recording_hotkey {
                                            self.cancel_hotkey_recording();
                                        } else {
                                            self.recording_hotkey = true;
                                            self.esc_hold_since = None;
                                            // Kayıt sırasında mevcut kısayolu geçici duraklat ki pencere gizlenmesin.
                                            self.hotkey.set_enabled(false);
                                        }
                                    }

                                    ui.add_space(8.0);

                                    let current_binding = self.config.global_hotkey_binding;
                                    let selected_text =
                                        format_hotkey_option_label(current_binding, s);

                                    let mut chosen = current_binding;
                                    ui.scope(|ui| {
                                        ui.spacing_mut().interact_size.y = 28.0;
                                        egui::ComboBox::from_id_salt("global_hotkey_preset_combo")
                                            .width(combo_w)
                                            .selected_text(selected_text)
                                            .show_ui(ui, |ui| {
                                                for preset in HotkeyBinding::presets() {
                                                    ui.selectable_value(
                                                        &mut chosen,
                                                        preset,
                                                        format_hotkey_option_label(preset, s),
                                                    );
                                                }
                                            });
                                    });

                                    if chosen != current_binding {
                                        self.recording_hotkey = false;
                                        self.esc_hold_since = None;
                                        self.config.global_hotkey_binding = chosen;
                                        self.config_dirty = true;
                                        self.hotkey.set_binding(chosen);
                                        self.hotkey.set_enabled(self.config.global_hotkey_enabled);
                                    }
                                });
                            },
                        );
                    });

                    if self.recording_hotkey {
                        ui.add_space(Md3Space::SM);
                        Frame::none()
                            .fill(c.primary_container)
                            .stroke(Stroke::new(1.0_f32, c.primary))
                            .rounding(egui::Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.global_hotkey_recording_hint)
                                            .size(Md3Type::BODY_MEDIUM)
                                            .strong()
                                            .color(c.on_primary_container),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.add_space(Md3Space::XS);
                        ui.add(
                            egui::Label::new(
                                RichText::new(s.global_hotkey_custom_warning)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.on_surface_variant),
                            )
                            .wrap(),
                        );
                    } else if self.config.global_hotkey_enabled && self.hotkey.has_conflict() {
                        ui.add_space(Md3Space::XS);
                        let conflict_msg = format_hotkey_conflict(
                            self.config.language,
                            &self.config.global_hotkey_binding.display_label(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(conflict_msg)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.error),
                            )
                            .wrap(),
                        );
                    }
                });

                ui.add_space(Md3Space::MD);

                // --- Gizlenen Uygulamalar Kartı (yalnızca en az 1 gizli uygulama varsa görünür) ---
                if !self.config.mixer_hidden_apps.is_empty() {
                    let mut unhide_key: Option<String> = None;
                    let mut unhide_all = false;

                    md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(
                        ui,
                        |ui| {
                            ui.set_min_width(ui.available_width());
                            let total_w = ui.available_width();
                            let right_w = 128.0_f32;
                            let gap = 16.0_f32;
                            let left_w = (total_w - right_w - gap).max(120.0);
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    egui::Vec2::new(left_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.set_max_width(left_w);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(s.settings_hidden_apps_title)
                                                    .size(Md3Type::TITLE_MEDIUM)
                                                    .strong()
                                                    .color(c.on_surface),
                                            )
                                            .wrap(),
                                        );
                                        ui.add_space(Md3Space::XS);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(s.settings_hidden_apps_desc)
                                                    .size(Md3Type::BODY_SMALL)
                                                    .color(c.on_surface_variant),
                                            )
                                            .wrap(),
                                        );
                                    },
                                );
                                ui.add_space(gap);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if md3_outlined_button(
                                        ui,
                                        c,
                                        s.settings_show_all_hidden,
                                        32.0,
                                        112.0,
                                    )
                                    .clicked()
                                    {
                                        unhide_all = true;
                                    }
                                });
                            });

                            ui.add_space(Md3Space::MD);
                            ui.separator();
                            ui.add_space(Md3Space::SM);

                            let mut hidden_list: Vec<(String, String)> = self
                                .config
                                .mixer_hidden_apps
                                .iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                            hidden_list.sort_by_key(|a| a.1.to_lowercase());

                            for (idx, (key, name)) in hidden_list.into_iter().enumerate() {
                                if idx > 0 {
                                    ui.add_space(Md3Space::XS);
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&name)
                                            .size(Md3Type::BODY_MEDIUM)
                                            .color(c.on_surface),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let show_resp = md3_eye_icon_button(ui, c);
                                        show_delayed_anchored_tooltip(
                                            ui.ctx(),
                                            c,
                                            ui.make_persistent_id(format!(
                                                "unhide_settings_tip_{key}"
                                            )),
                                            show_resp.hovered(),
                                            0.55,
                                            egui::Pos2::new(
                                                show_resp.rect.center().x,
                                                show_resp.rect.min.y - 6.0,
                                            ),
                                            egui::Align2::CENTER_BOTTOM,
                                            s.mixer_unhide_tooltip,
                                        );
                                        if show_resp.clicked() {
                                            unhide_key = Some(key);
                                        }
                                    });
                                });
                            }
                        },
                    );

                    if unhide_all {
                        if self.config.unhide_all_apps() {
                            self.config_dirty = true;
                            self.hidden_mixer_section_expanded = false;
                            self.mixer_force_resort = true;
                        }
                    } else if let Some(key) = unhide_key {
                        if self.config.unhide_app(&key) {
                            self.config_dirty = true;
                            self.mixer_force_resort = true;
                            if self.config.mixer_hidden_apps.is_empty() {
                                self.hidden_mixer_section_expanded = false;
                            }
                        }
                    }

                    ui.add_space(Md3Space::MD);
                }

                // --- Hakkında Kartı ---
                md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let total_w = ui.available_width();
                    let right_w = 132.0_f32;
                    let gap = 16.0_f32;
                    let left_w = (total_w - right_w - gap).max(120.0);
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::Vec2::new(left_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_max_width(left_w);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(concat!("Daphne v", env!("CARGO_PKG_VERSION")))
                                            .size(Md3Type::TITLE_SMALL)
                                            .strong()
                                            .color(c.on_surface),
                                    )
                                    .wrap(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.subtitle)
                                            .size(Md3Type::BODY_SMALL)
                                            .color(c.on_surface_variant),
                                    )
                                    .wrap(),
                                );
                            },
                        );
                        ui.add_space(gap);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let clean_resp = md3_tonal_button(ui, c, s.clean_memory, 116.0);
                            show_delayed_anchored_tooltip(
                                ui.ctx(),
                                c,
                                ui.make_persistent_id("clean_memory_tip"),
                                clean_resp.hovered(),
                                0.55,
                                egui::Pos2::new(
                                    clean_resp.rect.max.x,
                                    clean_resp.rect.min.y - 6.0,
                                ),
                                egui::Align2::RIGHT_BOTTOM,
                                s.clean_memory_tooltip,
                            );
                            if clean_resp.clicked() {
                                trim_process_memory();
                            }
                        });
                    });
                });
            });
    }
}

impl Drop for DaphneApp {
    fn drop(&mut self) {
        self.stop_routing();
        self.hotkey.stop();
        self.config.save();
        self.tray = None;
        self._instance_guard = None;
    }
}

impl eframe::App for DaphneApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame_at).as_secs_f32();
        self.last_frame_at = now;

        // Tema değiştiyse MD3 görsellerini anında uygula.
        if self.applied_theme != Some(self.config.theme_mode) {
            apply_md3_theme(ctx, self.config.theme_mode);
            self.applied_theme = Some(self.config.theme_mode);
        }

        // Dil değiştiyse sistem tepsisi menüsünü canlı güncelle.
        if self.applied_language != self.config.language {
            if let Some(tray) = &self.tray {
                tray.set_language(self.config.language);
            }
            self.applied_language = self.config.language;
        }

        // İlk karede ana pencerenin Win32 HWND'sini yakala.
        if !self.hwnd_captured {
            let hwnd = find_main_hwnd();
            if hwnd != 0 {
                self.hwnd_raw.store(hwnd, Ordering::Relaxed);
                if let Some(tray) = &self.tray {
                    tray.set_hwnd(hwnd);
                    if self.pending_startup_hide {
                        self.pending_startup_hide = false;
                        // 1. kare sonunda eframe post_rendering() çalışırken pencereyi anında simge durumuna al
                        // ve 120ms sonra görev çubuğundan gizleyip 0% CPU + ~2.5 MB RAM uykusuna geçir.
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        tray.hide_after_startup(hwnd);
                    }
                }
                self.hwnd_captured = true;
            }
        }

        // Açılıştan ~1.5 sn sonra başlangıç GPU/OpenGL belleğini bir kez kırp.
        if !self.startup_trim_done && self.started_at.elapsed() >= Duration::from_millis(1500) {
            trim_process_memory();
            self.startup_trim_done = true;
        }

        // Tepsi aksiyonlarını her zaman görünürlük kontrolünden ÖNCE işle (gizliyken Çıkış çalışsın).
        if self.handle_tray_actions(ctx) {
            return;
        }
        self.handle_hotkey_action(ctx);

        // Kapatma isteği: force_quit true ise tepsiye küçültmeyi kesinlikle atla ve temiz çık.
        let force_quit = self.force_quit.load(Ordering::SeqCst)
            || self
                .tray
                .as_ref()
                .map(|t| t.is_force_quit())
                .unwrap_or(false);

        if force_quit {
            self.perform_clean_exit(ctx);
            return;
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            if self.config.minimize_to_tray && self.tray.is_some() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                // Zaten gizliysek yalnızca CancelClose ile EventResult::Wait döndür (tekrar hide_window çağırma).
                if self.is_visible.load(Ordering::Relaxed) {
                    if let Some(tray) = &self.tray {
                        tray.hide_window();
                    }
                }
                return;
            } else {
                self.perform_clean_exit(ctx);
                return;
            }
        }

        let visible = self.is_visible.load(Ordering::Relaxed);
        let is_running = self.engine.is_running();

        // Karıştırıcı COM bildirimleri ve aktif ses ölçümü yalnızca pencere görünür VE Karıştırıcı sekmesi açıkken çalışsın.
        let now_mixer_active = visible && self.active_tab == NavTab::Mixer;
        let prev_mixer_active = self.mixer_ui_active.swap(now_mixer_active, Ordering::Relaxed);
        if now_mixer_active && !prev_mixer_active {
            self.mixer.wake();
        }

        // Pencere gizliyse 0 FPS / düşük kaynak tüketimi.
        if !visible {
            self.cancel_hotkey_recording();
            self.editing_mixer_vol_key = None;
            self.editing_mixer_vol_buf.clear();
            return;
        }

        if self.active_tab != NavTab::Mixer && self.editing_mixer_vol_key.is_some() {
            self.editing_mixer_vol_key = None;
            self.editing_mixer_vol_buf.clear();
        }

        // Ayarlar sekmesinden çıkıldıysa aktif kısayol kaydını iptal et ve eski kısayolu geri yükle.
        if self.active_tab != NavTab::Settings {
            self.cancel_hotkey_recording();
        } else if self.recording_hotkey {
            self.poll_hotkey_recording(ctx);
        }

        // Yumuşatılmış VU metre değerlerini güncelle; ses akarken 30 FPS, sessizken 5 FPS, durunca 0 FPS.
        let meters_animating = self.update_smoothed_meters(dt);
        if self.active_tab == NavTab::Routing {
            if meters_animating {
                ctx.request_repaint_after(Duration::from_millis(33));
            } else if is_running {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }

        let c = Md3Colors::for_mode(self.config.theme_mode);
        let s = strings(self.config.language);
        let active_source_id = self
            .engine
            .active_source_id()
            .or_else(|| self.resolved_source_id());
        let active_count = self.enabled_target_count(active_source_id.as_deref());

        // --- Alt MD3 Navigation Bar (3 Sekme: Yönlendirme | Karıştırıcı | Ayarlar) ---
        egui::TopBottomPanel::bottom("md3_nav_bar")
            .frame(
                Frame::none()
                    .fill(c.surface_container_high)
                    .stroke(Stroke::new(1.0_f32, c.outline_variant))
                    .inner_margin(Margin::symmetric(Md3Space::LG, Md3Space::SM)),
            )
            .show(ctx, |ui| {
                with_centered_max_width(ui, |ui| {
                    let tab_w = (ui.available_width() - Md3Space::SM * 2.0) / 3.0;
                    ui.horizontal(|ui| {
                        if md3_nav_item(
                            ui,
                            &c,
                            s.nav_routing,
                            self.active_tab == NavTab::Routing,
                            tab_w,
                        ) {
                            self.active_tab = NavTab::Routing;
                        }
                        if md3_nav_item(
                            ui,
                            &c,
                            s.nav_mixer,
                            self.active_tab == NavTab::Mixer,
                            tab_w,
                        ) {
                            self.active_tab = NavTab::Mixer;
                            self.mixer.refresh();
                        }
                        if md3_nav_item(
                            ui,
                            &c,
                            s.nav_settings,
                            self.active_tab == NavTab::Settings,
                            tab_w,
                        ) {
                            self.active_tab = NavTab::Settings;
                        }
                    });
                });
            });

        // --- Ana Yüzey ---
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(c.surface)
                    .inner_margin(Margin::same(Md3Space::LG)),
            )
            .show(ctx, |ui| {
                with_centered_max_width(ui, |ui| {
                    // --- Top App Bar ---
                    ui.horizontal(|ui| {
                        md3_daphne_emblem(ui, &c, 40.0);
                        ui.add_space(Md3Space::SM);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Daphne")
                                    .size(Md3Type::HEADLINE_SMALL)
                                    .strong()
                                    .color(c.on_surface),
                            );
                            let sub = if is_running {
                                format_active_header(
                                    self.config.language,
                                    self.engine.source_sample_rate(),
                                    active_count,
                                )
                            } else {
                                s.subtitle.to_string()
                            };
                            ui.label(
                                RichText::new(sub)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(if is_running {
                                        c.primary
                                    } else {
                                        c.on_surface_variant
                                    }),
                            );
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (btn_text, btn_bg, btn_fg) = if is_running {
                                (s.stop, c.error_container, c.on_error_container)
                            } else {
                                (s.start, c.primary, c.on_primary)
                            };
                            if md3_filled_button(ui, &c, btn_text, btn_bg, btn_fg, 96.0).clicked() {
                                self.toggle_routing();
                            }

                            if md3_tonal_button(ui, &c, s.refresh, 76.0)
                                .on_hover_text(s.refresh_tooltip)
                                .clicked()
                            {
                                self.refresh_devices();
                                self.mixer.refresh();
                            }
                        });
                    });

                    // Hata bildirimi
                    let err_msg = self.ui_error.clone().or_else(|| self.engine.last_error());
                    if let Some(err) = err_msg {
                        ui.add_space(Md3Space::MD);
                        md3_card_frame(c.error_container, None).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(err)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.on_error_container),
                            );
                        });
                    }

                    ui.add_space(Md3Space::LG);

                    match self.active_tab {
                        NavTab::Routing => {
                            self.render_routing_tab(
                                ui,
                                &c,
                                s,
                                is_running,
                                active_source_id.as_deref(),
                                active_count,
                            );
                        }
                        NavTab::Mixer => {
                            self.render_mixer_tab(ui, &c, s);
                        }
                        NavTab::Settings => {
                            self.render_settings_tab(ui, &c, s);
                        }
                    }
                });
            });

        if self.config_dirty {
            self.config.save();
            self.config_dirty = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_session(key: &str, name: &str, is_system: bool, is_playing: bool) -> MixerSessionInfo {
        MixerSessionInfo {
            key: key.to_string(),
            display_name: name.to_string(),
            is_system_sounds: is_system,
            volume: 1.0,
            muted: false,
            is_playing,
            output_device_id: None,
            input_device_id: None,
            icon: None,
        }
    }

    #[test]
    fn sort_hierarchy_keeps_system_then_favorites_then_others_across_all_modes() {
        let mut stats = HashMap::new();
        stats.insert(
            "exe:alpha.exe".to_string(),
            AppUsageStats {
                use_count: 100,
                last_used_secs: 500,
            },
        );
        stats.insert(
            "exe:zeta.exe".to_string(),
            AppUsageStats {
                use_count: 1,
                last_used_secs: 10,
            },
        );
        stats.insert(
            "exe:beta.exe".to_string(),
            AppUsageStats {
                use_count: 5,
                last_used_secs: 50,
            },
        );

        let mut favorites = HashSet::new();
        favorites.insert("exe:zeta.exe".to_string());
        favorites.insert("exe:beta.exe".to_string());

        for mode in [
            MixerSortMode::Default,
            MixerSortMode::Alphabetical,
            MixerSortMode::MostUsed,
            MixerSortMode::RecentlyUsed,
        ] {
            let mut list = vec![
                make_session("exe:alpha.exe", "Alpha", false, true),
                make_session("exe:zeta.exe", "Zeta", false, false),
                make_session("__system_sounds__", "System Sounds", true, false),
                make_session("exe:beta.exe", "Beta", false, false),
            ];

            sort_mixer_sessions(&mut list, mode, &stats, &favorites);

            assert_eq!(list[0].key, "__system_sounds__", "mode={mode:?}");
            assert!(favorites.contains(&list[1].key), "mode={mode:?}");
            assert!(favorites.contains(&list[2].key), "mode={mode:?}");
            assert_eq!(list[3].key, "exe:alpha.exe", "mode={mode:?}");
        }
    }
}
