// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::ui::theme::{
    interactive_fill, lerp_color, Md3Colors, Md3Shape, Md3Space, Md3Type,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Margin, Pos2, Rect, Response, RichText, Rounding, Sense,
    Stroke, Ui, Vec2,
};

/// MD3 Filled Button (Ana aksiyon — tam yuvarlak pill, %8 hover / %12 pressed state layer).
pub fn md3_filled_button(
    ui: &mut Ui,
    c: &Md3Colors,
    label: &str,
    bg: Color32,
    fg: Color32,
    min_width: f32,
) -> Response {
    md3_pill_button_internal(ui, label, bg, fg, None, min_width, 38.0, c.on_primary)
}

/// MD3 Filled Tonal Button (İkincil aksiyon — SecondaryContainer).
pub fn md3_tonal_button(ui: &mut Ui, c: &Md3Colors, label: &str, min_width: f32) -> Response {
    md3_pill_button_internal(
        ui,
        label,
        c.secondary_container,
        c.on_secondary_container,
        None,
        min_width,
        36.0,
        c.on_secondary_container,
    )
}

/// MD3 Outlined Button (İkincil / sıfırlama aksiyonları — tam yuvarlak pill + Outline kenarlık).
pub fn md3_outlined_button(
    ui: &mut Ui,
    c: &Md3Colors,
    label: &str,
    height: f32,
    min_width: f32,
) -> Response {
    md3_pill_button_internal(
        ui,
        label,
        Color32::TRANSPARENT,
        c.primary,
        Some(Stroke::new(1.0_f32, c.outline)),
        min_width,
        height,
        c.primary,
    )
}

#[allow(clippy::too_many_arguments)]
fn md3_pill_button_internal(
    ui: &mut Ui,
    label: &str,
    base_bg: Color32,
    fg: Color32,
    border: Option<Stroke>,
    min_width: f32,
    height: f32,
    state_layer_color: Color32,
) -> Response {
    let font_id = FontId::proportional(Md3Type::LABEL_LARGE);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let desired_w = (galley.size().x + Md3Space::LG * 2.0).max(min_width);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(desired_w, height), Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let fill = if base_bg == Color32::TRANSPARENT {
            if pressed {
                Color32::from_rgba_unmultiplied(
                    state_layer_color.r(),
                    state_layer_color.g(),
                    state_layer_color.b(),
                    31, // %12
                )
            } else if hovered {
                Color32::from_rgba_unmultiplied(
                    state_layer_color.r(),
                    state_layer_color.g(),
                    state_layer_color.b(),
                    20, // %8
                )
            } else {
                Color32::TRANSPARENT
            }
        } else {
            interactive_fill(base_bg, state_layer_color, hovered, pressed)
        };

        let rounding = Rounding::same(Md3Shape::PILL);
        ui.painter().rect_filled(rect, rounding, fill);
        if let Some(stroke) = border {
            ui.painter().rect_stroke(rect, rounding, stroke);
        }

        let text_pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }

    response
}

/// MD3 Switch bileşeni (Outline çerçeveli kapalı durum, Primary dolgulu açık durum + state layer).
pub fn md3_switch(ui: &mut Ui, c: &Md3Colors, on: &mut bool, enabled: bool) -> bool {
    let desired = Vec2::new(46.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(
        desired,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    let mut changed = false;
    if enabled && response.clicked() {
        *on = !*on;
        changed = true;
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = rect.height() * 0.5;
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();

        let (track_bg, track_stroke, thumb_color, thumb_r) = if !enabled {
            (
                c.surface_container_high,
                Stroke::new(1.5_f32, c.outline_variant),
                c.outline_variant,
                7.0_f32,
            )
        } else if *on {
            (
                interactive_fill(c.primary, c.on_primary, hovered, pressed),
                Stroke::NONE,
                c.on_primary,
                9.5_f32,
            )
        } else {
            (
                interactive_fill(c.surface_container_high, c.on_surface, hovered, pressed),
                Stroke::new(1.5_f32, c.outline),
                c.outline,
                7.0_f32,
            )
        };

        p.rect_filled(rect, Rounding::same(r), track_bg);
        if track_stroke != Stroke::NONE {
            p.rect_stroke(rect, Rounding::same(r), track_stroke);
        }

        let knob_x = if *on {
            rect.max.x - r
        } else {
            rect.min.x + r
        };
        let knob_center = Pos2::new(knob_x, rect.center().y);

        // Hover / Press state halo
        if hovered || pressed {
            let alpha = if pressed { 31 } else { 20 };
            let halo = Color32::from_rgba_unmultiplied(
                c.primary.r(),
                c.primary.g(),
                c.primary.b(),
                alpha,
            );
            p.circle_filled(knob_center, 15.0, halo);
        }

        p.circle_filled(knob_center, thumb_r, thumb_color);
    }

    changed
}

/// MD3 Tonal Card çerçevesi (gölgesiz, SurfaceContainer hiyerarşisi, 20px köşe radius).
pub fn md3_card_frame(bg: Color32, stroke_color: Option<Color32>) -> Frame {
    let mut frame = Frame::none()
        .fill(bg)
        .rounding(Rounding::same(Md3Shape::CARD))
        .inner_margin(Margin::same(Md3Space::LG));
    if let Some(sc) = stroke_color {
        frame = frame.stroke(Stroke::new(1.0_f32, sc));
    }
    frame
}

/// MD3 Durum Rozeti (Pill Chip).
pub fn md3_chip(ui: &mut Ui, bg: Color32, fg: Color32, text: &str) {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(Md3Shape::PILL))
        .inner_margin(Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(Md3Type::LABEL_MEDIUM).color(fg));
        });
}

/// Sabit genişlikli MD3 Durum Rozeti (sayısal % değişimlerinde yanındaki elemanların titremesini önler).
pub fn md3_fixed_width_chip(ui: &mut Ui, bg: Color32, fg: Color32, text: &str, width: f32) {
    let desired = Vec2::new(width, 24.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(Md3Shape::PILL), bg);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(Md3Type::LABEL_MEDIUM),
            fg,
        );
    }
}

/// MD3 VU Metre (SurfaceContainerHigh zemin üzerinde Primary -> Tertiary ton geçişi).
pub fn md3_vu_meter(ui: &mut Ui, c: &Md3Colors, level: f32) {
    let desired = Vec2::new(ui.available_width(), 6.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, Rounding::same(Md3Shape::PILL), c.surface_container_high);

    let clamped = level.clamp(0.0, 1.0);
    if clamped > 0.002 {
        let segments = 18usize;
        let active_w = rect.width() * clamped;
        let seg_w = rect.width() / segments as f32;

        for i in 0..segments {
            let x0 = rect.min.x + i as f32 * seg_w;
            if x0 >= rect.min.x + active_w {
                break;
            }
            let x1 = (x0 + seg_w - 1.5).min(rect.min.x + active_w);
            if x1 <= x0 {
                continue;
            }
            let t = i as f32 / (segments - 1) as f32;
            let col = lerp_color(c.primary, c.tertiary, t);
            let seg = Rect::from_min_max(Pos2::new(x0, rect.min.y), Pos2::new(x1, rect.max.y));
            p.rect_filled(seg, Rounding::same(3.0), col);
        }
    }
}

/// MD3 Navigation Bar öğesi (aktif öğede dolgulu SecondaryContainer hap, pasif öğede belirgin çerçeveli hap buton).
pub fn md3_nav_item(ui: &mut Ui, c: &Md3Colors, label: &str, selected: bool, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();

        let pill_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y),
            Vec2::new((width - 12.0).min(176.0), 36.0),
        );
        let rounding = Rounding::same(Md3Shape::PILL);

        if selected {
            let pill_fill =
                interactive_fill(c.secondary_container, c.on_secondary_container, hovered, pressed);
            p.rect_filled(pill_rect, rounding, pill_fill);
            p.text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(Md3Type::LABEL_LARGE),
                c.on_secondary_container,
            );
        } else {
            let pill_fill =
                interactive_fill(c.surface_container_low, c.on_surface, hovered, pressed);
            let border_color = if hovered || pressed {
                c.outline
            } else {
                c.outline_variant
            };
            p.rect_filled(pill_rect, rounding, pill_fill);
            p.rect_stroke(pill_rect, rounding, Stroke::new(1.0_f32, border_color));

            let text_color = if hovered || pressed {
                c.on_surface
            } else {
                c.on_surface_variant
            };
            p.text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(Md3Type::LABEL_LARGE),
                text_color,
            );
        }
    }
    response.clicked()
}

/// Ses ve gecikme satırlarındaki tüm değer kutuları ve butonlar için ortak standart yükseklik.
pub const ROW_CONTROL_HEIGHT: f32 = 28.0;

/// MD3 değer göstergesi (boost vurgusu, 1 sn dolum animasyonu ve çift tık algılama destekli).
pub fn md3_value_badge(
    ui: &mut Ui,
    c: &Md3Colors,
    text: &str,
    min_width: f32,
    highlighted: bool,
    fill_progress: Option<f32>,
) -> Response {
    let font_id = FontId::proportional(Md3Type::LABEL_MEDIUM);
    let desired = Vec2::new(min_width, ROW_CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let rounding = Rounding::same(Md3Shape::MEDIUM);

        let (base_bg, border_col, text_col) = if highlighted {
            (c.primary_container, c.primary, c.on_primary_container)
        } else {
            (c.surface_container_high, c.outline_variant, c.on_surface)
        };

        p.rect_filled(rect, rounding, base_bg);

        if let Some(progress) = fill_progress {
            let clamped = progress.clamp(0.0, 1.0);
            if clamped > 0.005 {
                let fill_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.min.x + rect.width() * clamped, rect.max.y),
                );
                p.rect_filled(fill_rect, rounding, c.primary_container);

                let bar_rect = Rect::from_min_max(
                    Pos2::new(rect.min.x, rect.max.y - 2.5),
                    Pos2::new(rect.min.x + rect.width() * clamped, rect.max.y),
                );
                p.rect_filled(bar_rect, Rounding::same(2.0), c.primary);
            }
            p.rect_stroke(rect, rounding, Stroke::new(1.2_f32, c.primary));
        } else {
            p.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border_col));
        }

        let fg = if fill_progress.is_some() {
            c.on_primary_container
        } else {
            text_col
        };
        p.text(rect.center(), Align2::CENTER_CENTER, text, font_id, fg);
    }

    response
}

/// Satır içi kompakt nötr Sıfırla butonu (değer kutusu ve Sustur ile birebir aynı yükseklik ve tipografi).
pub fn md3_reset_button(ui: &mut Ui, c: &Md3Colors, label: &str, enabled: bool) -> Response {
    let font_id = FontId::proportional(Md3Type::LABEL_MEDIUM);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, c.on_surface_variant);
    let pad_x = 12.0_f32;
    let desired_w = (galley.size().x + pad_x * 2.0).max(58.0);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(desired_w, ROW_CONTROL_HEIGHT),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let rounding = Rounding::same(Md3Shape::PILL);
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();

        let (fill, border_col, fg) = if !enabled {
            let dim_fg = Color32::from_rgba_unmultiplied(
                c.on_surface_variant.r(),
                c.on_surface_variant.g(),
                c.on_surface_variant.b(),
                96,
            );
            let dim_border = Color32::from_rgba_unmultiplied(
                c.outline_variant.r(),
                c.outline_variant.g(),
                c.outline_variant.b(),
                110,
            );
            (Color32::TRANSPARENT, dim_border, dim_fg)
        } else {
            let bg = interactive_fill(c.surface_container_high, c.on_surface, hovered, pressed);
            let stroke = if hovered || pressed {
                c.outline
            } else {
                c.outline_variant
            };
            let text_c = if hovered || pressed {
                c.on_surface
            } else {
                c.on_surface_variant
            };
            (bg, stroke, text_c)
        };

        p.rect_filled(rect, rounding, fill);
        p.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border_col));

        let text_pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        p.galley(text_pos, galley, fg);
    }

    response
}

/// Satır içi kompakt aksiyon butonu (Sustur / Sessizde — değer kutusu ve Sıfırla ile birebir aynı yükseklik).
pub fn md3_row_action_button(
    ui: &mut Ui,
    label: &str,
    bg: Color32,
    fg: Color32,
    min_width: f32,
) -> Response {
    let font_id = FontId::proportional(Md3Type::LABEL_MEDIUM);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let pad_x = 12.0_f32;
    let desired_w = (galley.size().x + pad_x * 2.0).max(min_width);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(desired_w, ROW_CONTROL_HEIGHT), Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let fill = interactive_fill(bg, fg, hovered, pressed);
        let rounding = Rounding::same(Md3Shape::PILL);
        ui.painter().rect_filled(rect, rounding, fill);

        let text_pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }

    response
}

/// MD3 token'larıyla çizilen Daphne başlık amblemi.
pub fn md3_daphne_emblem(ui: &mut Ui, c: &Md3Colors, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(Md3Shape::MEDIUM), c.primary_container);

    let center = rect.center();
    let bars = [
        (-7.5_f32, 11.0_f32, c.on_primary_container),
        (0.0_f32, 18.0_f32, c.primary),
        (7.5_f32, 13.0_f32, c.tertiary),
    ];
    for (dx, h, col) in bars {
        let r = Rect::from_center_size(Pos2::new(center.x + dx, center.y), Vec2::new(3.8, h));
        p.rect_filled(r, Rounding::same(Md3Shape::PILL), col);
    }
}

/// Satır içi 28x28 dairesel ikon butonu için ortak zemin ve etkileşim yardımcısı.
fn icon_button_shell(ui: &mut Ui, c: &Md3Colors) -> (Rect, Response, Color32) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(ROW_CONTROL_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let fill = if pressed {
        Color32::from_rgba_unmultiplied(c.on_surface.r(), c.on_surface.g(), c.on_surface.b(), 31)
    } else if hovered {
        Color32::from_rgba_unmultiplied(c.on_surface.r(), c.on_surface.g(), c.on_surface.b(), 20)
    } else {
        Color32::TRANSPARENT
    };
    if ui.is_rect_visible(rect) && fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(ROW_CONTROL_HEIGHT * 0.5), fill);
    }
    (rect, response, fill)
}

/// Vektörel 5 köşeli yıldız ikonu (Favori: dolu Primary, Normal: çerçeveli).
pub fn md3_favorite_icon_button(ui: &mut Ui, c: &Md3Colors, is_favorite: bool) -> Response {
    let (rect, response, _) = icon_button_shell(ui, c);

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let center = rect.center();
        let outer_r = 7.4_f32;
        let inner_r = 3.2_f32;

        let mut pts = Vec::with_capacity(10);
        for i in 0..10 {
            let angle = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { outer_r } else { inner_r };
            pts.push(Pos2::new(
                center.x + angle.cos() * r,
                center.y + angle.sin() * r,
            ));
        }

        if is_favorite {
            let fill_col = c.primary;
            for k in 0..5 {
                let outer = pts[k * 2];
                let inner_next = pts[k * 2 + 1];
                let inner_prev = pts[(k * 2 + 9) % 10];
                p.add(egui::Shape::convex_polygon(
                    vec![center, inner_prev, outer, inner_next],
                    fill_col,
                    Stroke::NONE,
                ));
            }
        } else {
            let stroke_col = if response.hovered() || response.is_pointer_button_down_on() {
                c.on_surface
            } else {
                c.on_surface_variant
            };
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.35_f32, stroke_col)));
        }
    }

    response
}

/// Göz şeklinin üst ve alt yay noktalarını üretir (Light & Dark temada keskin vektörel çizim).
fn eye_arc_points(center: Pos2, rx: f32, ry: f32) -> (Vec<Pos2>, Vec<Pos2>) {
    const STEPS: usize = 12;
    let mut upper = Vec::with_capacity(STEPS + 1);
    let mut lower = Vec::with_capacity(STEPS + 1);
    for i in 0..=STEPS {
        let u = (i as f32 / STEPS as f32) * 2.0 - 1.0; // -1.0 .. 1.0
        let x = center.x + u * rx;
        let dy = (1.0 - u * u) * ry;
        upper.push(Pos2::new(x, center.y - dy));
        lower.push(Pos2::new(x, center.y + dy));
    }
    (upper, lower)
}

/// Vektörel "göz üstünde tek çapraz çizgi" (eye-off) gizleme ikonu butonu.
pub fn md3_eye_off_icon_button(ui: &mut Ui, c: &Md3Colors) -> Response {
    let (rect, response, hover_fill) = icon_button_shell(ui, c);

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let center = rect.center();
        let fg = if response.hovered() || response.is_pointer_button_down_on() {
            c.on_surface
        } else {
            c.on_surface_variant
        };
        let stroke = Stroke::new(1.35_f32, fg);

        let (upper, lower) = eye_arc_points(center, 7.6, 4.5);
        p.add(egui::Shape::line(upper, stroke));
        p.add(egui::Shape::line(lower, stroke));
        p.circle_stroke(center, 2.2, Stroke::new(1.25_f32, fg));

        // Çapraz çizgiyi göz konturundan net ayırmak için zemin tonuyla ince alt boşluk + tek çapraz çizgi
        let slash_from = Pos2::new(center.x - 6.6, center.y - 6.0);
        let slash_to = Pos2::new(center.x + 6.6, center.y + 6.0);
        let bg_halo = if hover_fill != Color32::TRANSPARENT {
            c.surface_container_high
        } else {
            c.surface_container_low
        };
        p.line_segment([slash_from, slash_to], Stroke::new(3.0_f32, bg_halo));
        p.line_segment([slash_from, slash_to], Stroke::new(1.55_f32, fg));
    }

    response
}

/// Vektörel "göz" (eye) geri gösterme ikonu butonu.
pub fn md3_eye_icon_button(ui: &mut Ui, c: &Md3Colors) -> Response {
    let (rect, response, _) = icon_button_shell(ui, c);

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let center = rect.center();
        let fg = if response.hovered() || response.is_pointer_button_down_on() {
            c.primary
        } else {
            c.on_surface_variant
        };
        let stroke = Stroke::new(1.35_f32, fg);

        let (upper, lower) = eye_arc_points(center, 7.6, 4.5);
        p.add(egui::Shape::line(upper, stroke));
        p.add(egui::Shape::line(lower, stroke));
        p.circle_filled(center, 2.3, fg);
    }

    response
}
