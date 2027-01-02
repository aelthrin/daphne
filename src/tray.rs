// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::i18n::{strings, Language};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, IsIconic, IsWindowVisible, PostMessageW, SetForegroundWindow,
    ShowWindow, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, WM_CLOSE,
};

pub const WINDOW_TITLE: &str = "Daphne";

pub const ACTION_NONE: u8 = 0;
pub const ACTION_SHOW: u8 = 1;
pub const ACTION_TOGGLE_ROUTING: u8 = 2;
pub const ACTION_QUIT: u8 = 3;

/// İşletim sisteminden kullanılmayan çalışma kümesi (working set) belleğini geri salmasını ister.
pub fn trim_process_memory() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Ana pencerenin Win32 HWND tutamacını başlık üzerinden bulur.
pub fn find_main_hwnd() -> isize {
    let wide: Vec<u16> = WINDOW_TITLE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        FindWindowW(None, PCWSTR(wide.as_ptr()))
            .map(|h| h.0 as isize)
            .unwrap_or(0)
    }
}

/// Pencereyi Win32 API ile önce simge durumuna küçültür (odak/WM_PAINT akışının
/// ControlFlow::Wait'e oturması için), ardından görev çubuğundan gizleyip belleği sıkıştırır.
pub fn win32_minimize_window(hwnd_raw: isize) {
    if hwnd_raw != 0 {
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut _);
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        }
    }
}

pub fn win32_hide_window(hwnd_raw: isize) {
    if hwnd_raw != 0 {
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut _);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        trim_process_memory();
    }
}

/// Gizlenmiş veya simge durumuna küçültülmüş pencereyi Win32 API ile kesin olarak geri getirir.
pub fn win32_show_and_focus_window(hwnd_raw: isize) {
    let raw = if hwnd_raw != 0 {
        hwnd_raw
    } else {
        find_main_hwnd()
    };
    if raw != 0 {
        unsafe {
            let hwnd = HWND(raw as *mut _);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Pencerenin şu anda görünür, simge durumunda değil ve ön planda (odakta) olup olmadığını döndürür.
pub fn is_window_foreground_and_visible(hwnd_raw: isize) -> bool {
    let raw = if hwnd_raw != 0 {
        hwnd_raw
    } else {
        find_main_hwnd()
    };
    if raw == 0 {
        return false;
    }
    unsafe {
        let hwnd = HWND(raw as *mut _);
        IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
            && GetForegroundWindow() == hwnd
    }
}

/// Tepsi aksiyonunu (Göster / Başlat-Durdur / Çıkış) olay tabanlı olarak tetikler.
fn dispatch_tray_action(
    triggered: u8,
    hwnd_raw: &AtomicIsize,
    is_visible: &AtomicBool,
    force_quit: &AtomicBool,
    pending_action: &AtomicU8,
    egui_ctx: &eframe::egui::Context,
) {
    let cached_hwnd = hwnd_raw.load(Ordering::Relaxed);
    let hwnd = if cached_hwnd != 0 {
        cached_hwnd
    } else {
        find_main_hwnd()
    };

    match triggered {
        ACTION_SHOW => {
            is_visible.store(true, Ordering::SeqCst);
            pending_action.store(ACTION_SHOW, Ordering::SeqCst);
            win32_show_and_focus_window(hwnd);
            egui_ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
            egui_ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Visible(true));
            egui_ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
            egui_ctx.request_repaint();
        }
        ACTION_QUIT => {
            force_quit.store(true, Ordering::SeqCst);
            pending_action.store(ACTION_QUIT, Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    let h = HWND(hwnd as *mut _);
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            egui_ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            egui_ctx.request_repaint();
        }
        ACTION_TOGGLE_ROUTING => {
            pending_action.store(ACTION_TOGGLE_ROUTING, Ordering::SeqCst);
            if !is_visible.load(Ordering::Relaxed) && hwnd != 0 {
                // Gizliyken toggle isteğini işlemek için 1 kez uyandır, sonra tekrar derin uykuya geçecek.
                egui_ctx.request_repaint();
            } else {
                egui_ctx.request_repaint();
            }
        }
        _ => {}
    }
}

/// Sistem tepsisi ikonu ve menüsünü yöneten tutamaç.
pub struct TrayController {
    tray_icon: TrayIcon,
    show_item: MenuItem,
    toggle_item: MenuItem,
    quit_item: MenuItem,
    pending_action: Arc<AtomicU8>,
    hwnd_raw: Arc<AtomicIsize>,
    is_visible: Arc<AtomicBool>,
    force_quit: Arc<AtomicBool>,
    stop_watcher: Arc<AtomicBool>,
}

impl TrayController {
    pub fn new(
        egui_ctx: eframe::egui::Context,
        is_visible: Arc<AtomicBool>,
        force_quit: Arc<AtomicBool>,
        lang: Language,
    ) -> Option<Self> {
        let s = strings(lang);
        let menu = Menu::new();
        let show_item = MenuItem::new(s.tray_show, true, None);
        let toggle_item = MenuItem::new(s.tray_toggle, true, None);
        let quit_item = MenuItem::new(s.tray_quit, true, None);

        let show_id = show_item.id().clone();
        let toggle_id = toggle_item.id().clone();
        let quit_id = quit_item.id().clone();

        let _ = menu.append(&show_item);
        let _ = menu.append(&toggle_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);

        let rgba = generate_daphne_icon_rgba(32);
        let icon = Icon::from_rgba(rgba, 32, 32).ok()?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(s.tray_tooltip)
            .with_icon(icon)
            .build()
            .ok()?;

        let pending_action = Arc::new(AtomicU8::new(ACTION_NONE));
        let hwnd_raw = Arc::new(AtomicIsize::new(0));
        let stop_watcher = Arc::new(AtomicBool::new(false));

        // 1. Olay tabanlı (blocking recv) menü dinleyici — bekleme sırasında %0 CPU.
        {
            let pending = Arc::clone(&pending_action);
            let hwnd = Arc::clone(&hwnd_raw);
            let visible = Arc::clone(&is_visible);
            let fq = Arc::clone(&force_quit);
            let stop = Arc::clone(&stop_watcher);
            let ctx = egui_ctx.clone();

            thread::Builder::new()
                .name("daphne-tray-menu".into())
                .spawn(move || {
                    let menu_rx = MenuEvent::receiver();
                    while let Ok(event) = menu_rx.recv() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let triggered = if event.id == show_id {
                            ACTION_SHOW
                        } else if event.id == toggle_id {
                            ACTION_TOGGLE_ROUTING
                        } else if event.id == quit_id {
                            ACTION_QUIT
                        } else {
                            ACTION_NONE
                        };
                        if triggered != ACTION_NONE {
                            dispatch_tray_action(triggered, &hwnd, &visible, &fq, &pending, &ctx);
                        }
                    }
                })
                .ok();
        }

        // 2. Olay tabanlı (blocking recv) tepsi ikonu sol tıklama dinleyici — bekleme sırasında %0 CPU.
        {
            let pending = Arc::clone(&pending_action);
            let hwnd = Arc::clone(&hwnd_raw);
            let visible = Arc::clone(&is_visible);
            let fq = Arc::clone(&force_quit);
            let stop = Arc::clone(&stop_watcher);
            let ctx = egui_ctx.clone();

            thread::Builder::new()
                .name("daphne-tray-icon".into())
                .spawn(move || {
                    let tray_rx = TrayIconEvent::receiver();
                    while let Ok(event) = tray_rx.recv() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            dispatch_tray_action(ACTION_SHOW, &hwnd, &visible, &fq, &pending, &ctx);
                        }
                    }
                })
                .ok();
        }

        Some(Self {
            tray_icon,
            show_item,
            toggle_item,
            quit_item,
            pending_action,
            hwnd_raw,
            is_visible,
            force_quit,
            stop_watcher,
        })
    }

    /// Sistem tepsisindeki "Pencereyi Göster" ile birebir aynı uyandırma akışını
    /// dış kaynaklardan (ör. Single Instance sinyali) tetiklemek için geri çağırım üretir.
    pub fn make_show_callback(&self, egui_ctx: eframe::egui::Context) -> impl Fn() + Send + 'static {
        let hwnd = Arc::clone(&self.hwnd_raw);
        let visible = Arc::clone(&self.is_visible);
        let fq = Arc::clone(&self.force_quit);
        let pending = Arc::clone(&self.pending_action);
        move || {
            dispatch_tray_action(ACTION_SHOW, &hwnd, &visible, &fq, &pending, &egui_ctx);
        }
    }

    /// Dil değiştiğinde sistem tepsisi menü metinlerini ve ipucunu canlı günceller.
    pub fn set_language(&self, lang: Language) {
        let s = strings(lang);
        self.show_item.set_text(s.tray_show);
        self.toggle_item.set_text(s.tray_toggle);
        self.quit_item.set_text(s.tray_quit);
        let _ = self.tray_icon.set_tooltip(Some(s.tray_tooltip));
    }

    pub fn set_hwnd(&self, raw: isize) {
        if raw != 0 {
            self.hwnd_raw.store(raw, Ordering::Relaxed);
        }
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd_raw.load(Ordering::Relaxed)
    }

    /// Pencereyi önce SW_MINIMIZE ile odak dışı bırakıp eframe'in ControlFlow::Wait'e
    /// yerleşmesini sağlar, hemen ardından SW_HIDE ile görev çubuğundan gizleyip belleği sıkıştırır.
    pub fn hide_window(&self) {
        self.is_visible.store(false, Ordering::SeqCst);
        let raw = self.hwnd();
        let target = if raw != 0 { raw } else { find_main_hwnd() };
        self.set_hwnd(target);
        win32_minimize_window(target);

        let visible = Arc::clone(&self.is_visible);
        let fq = Arc::clone(&self.force_quit);
        let hwnd_target = target;
        thread::Builder::new()
            .name("daphne-hide-sleep".into())
            .spawn(move || {
                // SW_MINIMIZE sonrası WM_KILLFOCUS / son repaint tamamlanıp winit
                // ControlFlow::Wait'e geçtikten sonra pencereyi görev çubuğundan gizle.
                thread::sleep(Duration::from_millis(120));
                if visible.load(Ordering::Relaxed) || fq.load(Ordering::Relaxed) || hwnd_target == 0 {
                    return;
                }
                win32_hide_window(hwnd_target);
            })
            .ok();
    }

    /// `--minimized` ile başlangıçta eframe'in 1. kare sonunda zorla `set_visible(true)`
    /// çağırmasının hemen ardından pencereyi görev çubuğundan gizler ve belleği sıkıştırır.
    pub fn hide_after_startup(&self, hwnd_target: isize) {
        self.set_hwnd(hwnd_target);

        let visible = Arc::clone(&self.is_visible);
        let fq = Arc::clone(&self.force_quit);
        thread::Builder::new()
            .name("daphne-startup-hide".into())
            .spawn(move || {
                // 1. kare tam çizilip post_rendering() + Minimized(true) tamamlanınca gizle.
                thread::sleep(Duration::from_millis(120));
                if fq.load(Ordering::Relaxed) || hwnd_target == 0 {
                    return;
                }
                visible.store(false, Ordering::SeqCst);
                win32_minimize_window(hwnd_target);
                thread::sleep(Duration::from_millis(80));
                if visible.load(Ordering::Relaxed) || fq.load(Ordering::Relaxed) {
                    return;
                }
                win32_hide_window(hwnd_target);
            })
            .ok();
    }

    pub fn is_force_quit(&self) -> bool {
        self.force_quit.load(Ordering::SeqCst)
    }

    pub fn set_force_quit(&self) {
        self.force_quit.store(true, Ordering::SeqCst);
    }

    pub fn take_action(&self) -> u8 {
        self.pending_action.swap(ACTION_NONE, Ordering::SeqCst)
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.stop_watcher.store(true, Ordering::SeqCst);
    }
}

/// Siyah zemin üzerinde mor-pembe gradyen geçişli Daphne logosu üretir (RGBA).
pub fn generate_daphne_icon_rgba(size: u32) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let center = (s - 1.0) * 0.5;
    let half = s * 0.46;
    let corner_r = half * 0.45;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32;
            let fy = y as f32;
            let dx = (fx - center).abs();
            let dy = (fy - center).abs();

            let qx = (dx - (half - corner_r)).max(0.0);
            let qy = (dy - (half - corner_r)).max(0.0);
            let sdf = (qx * qx + qy * qy).sqrt() - corner_r;

            let idx = ((y * size + x) * 4) as usize;
            if sdf <= 1.0 {
                let alpha = (1.0 - sdf.max(0.0)).clamp(0.0, 1.0);
                let t = ((fx + fy) / (2.0 * s)).clamp(0.0, 1.0);

                let mut r = 10.0 + 18.0 * t;
                let mut g = 8.0 + 3.0 * t;
                let mut b = 16.0 + 26.0 * t;

                let gr = 168.0 + (244.0 - 168.0) * t;
                let gg = 85.0 + (63.0 - 85.0) * t;
                let gb = 247.0 + (146.0 - 247.0) * t;

                if sdf > -s * 0.055 {
                    r = gr;
                    g = gg;
                    b = gb;
                } else {
                    let nx = (fx - center) / half;
                    let ny = (fy - center) / half;

                    let arc_dist = ((nx * nx + (ny + 0.05) * (ny + 0.05)).sqrt() - 0.56).abs();
                    let in_arc = ny < 0.05 && arc_dist < 0.095;

                    let bar1 = (nx + 0.34).abs() < 0.095 && (ny - 0.22).abs() < 0.25;
                    let bar2 = nx.abs() < 0.095 && (ny - 0.14).abs() < 0.38;
                    let bar3 = (nx - 0.34).abs() < 0.095 && (ny - 0.22).abs() < 0.28;

                    if in_arc || bar1 || bar2 || bar3 {
                        r = gr;
                        g = gg;
                        b = gb;
                    }
                }

                data[idx] = r.clamp(0.0, 255.0) as u8;
                data[idx + 1] = g.clamp(0.0, 255.0) as u8;
                data[idx + 2] = b.clamp(0.0, 255.0) as u8;
                data[idx + 3] = (alpha * 255.0) as u8;
            }
        }
    }

    data
}
