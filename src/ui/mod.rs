// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

pub mod components;
pub mod theme;

use crate::audio::devices::list_output_devices;
use crate::audio::engine::AudioEngine;
use crate::audio::{AudioDeviceInfo, TargetControl, TargetStatus};
use crate::config::{AppConfig, OutputTargetConfig};
use crate::i18n::{format_active_header, strings, Language, Strings};
use crate::single_instance::SingleInstanceGuard;
use crate::startup;
use crate::tray::{
    find_main_hwnd, trim_process_memory, TrayController, ACTION_QUIT, ACTION_SHOW,
    ACTION_TOGGLE_ROUTING,
};
use crate::ui::components::{
    md3_card_frame, md3_chip, md3_daphne_emblem, md3_filled_button, md3_nav_item,
    md3_outlined_button, md3_reset_button, md3_row_action_button, md3_switch, md3_tonal_button,
    md3_value_badge, md3_vu_meter,
};
use crate::ui::theme::{apply_md3_theme, Md3Colors, Md3Space, Md3Type, ThemeMode};
use eframe::egui::{
    self, Align, Frame, Layout, Margin, RichText, ScrollArea, Stroke, ViewportCommand,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Routing,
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

/// Ayarlar sekmesindeki aç/kapa satırları için sade yardımcı.
fn render_setting_toggle_row(
    ui: &mut egui::Ui,
    c: &Md3Colors,
    title: &str,
    description: &str,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .size(Md3Type::BODY_MEDIUM)
                    .color(c.on_surface),
            );
            ui.label(
                RichText::new(description)
                    .size(Md3Type::BODY_SMALL)
                    .color(c.on_surface_variant),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if md3_switch(ui, c, value, true) {
                changed = true;
            }
        });
    });
    changed
}

/// Ses seviyesi barı için üstel yumuşatma (hızlı yükseliş, yumuşak ve kademeli düşüş).
fn smooth_meter(current: f32, target: f32, dt: f32) -> f32 {
    let dt = dt.clamp(0.001, 0.1);
    let rate = if target > current { 18.0 } else { 4.2 };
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
    controls: HashMap<String, Arc<TargetControl>>,
    delay_ui: HashMap<String, DelayUiState>,
    display_source_peak: f32,
    display_target_peaks: HashMap<String, f32>,
    last_frame_at: Instant,
    tray: Option<TrayController>,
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
        apply_md3_theme(&cc.egui_ctx, config.theme_mode);

        // İlk karede tam arayüzün çizilmesi için başlangıçta görünür kabul et;
        // `--minimized` ise ilk kare biter bitmez küçültülüp sistem tepsisine gizlenecek.
        let is_visible = Arc::new(AtomicBool::new(true));
        let force_quit = Arc::new(AtomicBool::new(false));
        let tray = TrayController::new(
            cc.egui_ctx.clone(),
            Arc::clone(&is_visible),
            Arc::clone(&force_quit),
            config.language,
        );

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
            controls: HashMap::new(),
            delay_ui: HashMap::new(),
            display_source_peak: 0.0,
            display_target_peaks: HashMap::new(),
            last_frame_at: now,
            tray,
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
                        .or_insert_with(OutputTargetConfig::default);
                    self.controls.entry(dev.id.clone()).or_insert_with(|| {
                        TargetControl::new(cfg.volume, cfg.muted, cfg.delay_ms)
                    });
                }
                // Bağlantısı kesilmiş eski cihazların arayüz önbelleklerini temizle (bellek büyümesini önle).
                let devices = &self.devices;
                self.display_target_peaks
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
        any_nonzero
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
                    let pct = (self.display_source_peak * 100.0).round() as u32;
                    md3_chip(
                        ui,
                        c.surface_container_high,
                        c.on_surface_variant,
                        &format!("{} %{pct}", s.input_level),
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
                        .or_insert_with(OutputTargetConfig::default);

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
                        s.auto_start_routing,
                        s.auto_start_routing_desc,
                        &mut self.config.auto_start_routing,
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
                        }
                        self.config_dirty = true;
                    }
                });

                ui.add_space(Md3Space::MD);

                // --- Hakkında Kartı ---
                md3_card_frame(c.surface_container_low, Some(c.outline_variant)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Daphne v0.2.0")
                                    .size(Md3Type::TITLE_SMALL)
                                    .strong()
                                    .color(c.on_surface),
                            );
                            ui.label(
                                RichText::new(s.subtitle)
                                    .size(Md3Type::BODY_SMALL)
                                    .color(c.on_surface_variant),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if md3_tonal_button(ui, c, s.clean_memory, 116.0).clicked() {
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

        // Pencere gizliyse 0 FPS / düşük kaynak tüketimi.
        if !visible {
            return;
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

        // --- Alt MD3 Navigation Bar ---
        egui::TopBottomPanel::bottom("md3_nav_bar")
            .frame(
                Frame::none()
                    .fill(c.surface_container_high)
                    .stroke(Stroke::new(1.0_f32, c.outline_variant))
                    .inner_margin(Margin::symmetric(Md3Space::LG, Md3Space::SM)),
            )
            .show(ctx, |ui| {
                let half_w = (ui.available_width() - Md3Space::SM) * 0.5;
                ui.horizontal(|ui| {
                    if md3_nav_item(
                        ui,
                        &c,
                        s.nav_routing,
                        self.active_tab == NavTab::Routing,
                        half_w,
                    ) {
                        self.active_tab = NavTab::Routing;
                    }
                    if md3_nav_item(
                        ui,
                        &c,
                        s.nav_settings,
                        self.active_tab == NavTab::Settings,
                        half_w,
                    ) {
                        self.active_tab = NavTab::Settings;
                    }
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
                    NavTab::Settings => {
                        self.render_settings_tab(ui, &c, s);
                    }
                }
            });

        if self.config_dirty {
            self.config.save();
            self.config_dirty = false;
        }
    }
}
