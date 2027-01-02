// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod hotkey;
mod i18n;
mod single_instance;
mod startup;
mod tray;
mod ui;

use eframe::egui::{IconData, Vec2, ViewportBuilder};

fn main() -> eframe::Result<()> {
    // Tek örnek (Single Instance) kontrolü: GUI ve ses motorundan önce çalışır.
    let Some(instance_guard) = single_instance::SingleInstanceGuard::acquire() else {
        std::process::exit(0);
    };

    let start_minimized = std::env::args().any(|arg| arg == "--minimized" || arg == "--tray");

    let icon_rgba = tray::generate_daphne_icon_rgba(64);
    let mut viewport = ViewportBuilder::default()
        .with_title(tray::WINDOW_TITLE)
        .with_inner_size(Vec2::new(520.0, 600.0))
        .with_min_inner_size(Vec2::new(430.0, 440.0))
        .with_icon(IconData {
            rgba: icon_rgba,
            width: 64,
            height: 64,
        });
    if start_minimized {
        viewport = viewport.with_visible(false).with_active(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let mut guard_slot = Some(instance_guard);
    eframe::run_native(
        "Daphne",
        options,
        Box::new(move |cc| {
            let guard = guard_slot
                .take()
                .expect("SingleInstanceGuard yalnızca bir kez alınabilir");
            Ok(Box::new(ui::DaphneApp::new(cc, guard, start_minimized)))
        }),
    )
}
