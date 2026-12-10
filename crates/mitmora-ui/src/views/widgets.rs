//! Reusable modern UI primitives: animated toggle switches, pill badges, cards, underline
//! tabs and status dots.

use egui::{
    Color32, CornerRadius, Frame, Margin, Pos2, Response, RichText, Sense, Stroke, Ui, vec2,
};

use crate::theme::DesignTokens;

/// Renders a smooth iOS/macOS-style pill toggle switch instead of a boxy checkbox.
pub(crate) fn toggle_switch(ui: &mut Ui, on: &mut bool, tokens: &DesignTokens) -> Response {
    let desired = vec2(38.0, 21.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = rect.height() * 0.5;
        let off_bg = if tokens.dark {
            Color32::from_rgb(51, 65, 85)
        } else {
            Color32::from_rgb(203, 213, 225)
        };
        let track_color = lerp_color(off_bg, tokens.accent, how_on);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius as u8), track_color);

        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = Pos2::new(knob_x, rect.center().y);
        ui.painter()
            .circle_filled(center, radius - 2.5, Color32::WHITE);
    }
    response
}

/// Renders a soft rounded pill badge (used for HTTP methods, status codes and tags).
pub(crate) fn pill_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(fg).strong().size(11.5));
        });
}

/// Renders a clean elevated card container with soft border and generous padding.
pub(crate) fn section_card<R>(
    ui: &mut Ui,
    tokens: &DesignTokens,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(tokens.bg_surface)
        .stroke(Stroke::new(1.0_f32, tokens.border))
        .corner_radius(CornerRadius::same(tokens.radius_md as u8))
        .inner_margin(Margin::same(14))
        .show(ui, add_contents)
}

/// Renders a modern borderless underline tab button.
pub(crate) fn underline_tab(
    ui: &mut Ui,
    selected: bool,
    label: &str,
    tokens: &DesignTokens,
) -> Response {
    let text = if selected {
        RichText::new(label).color(tokens.accent).strong()
    } else {
        RichText::new(label).color(tokens.text_muted)
    };
    let resp = ui.add(
        egui::Button::new(text)
            .frame(false)
            .min_size(vec2(0.0, 28.0)),
    );
    if selected {
        let rect = resp.rect;
        let line_y = rect.bottom() - 1.0;
        ui.painter().line_segment(
            [
                Pos2::new(rect.left() + 2.0, line_y),
                Pos2::new(rect.right() - 2.0, line_y),
            ],
            Stroke::new(2.0_f32, tokens.accent),
        );
    }
    resp
}

/// Paints a subtle 8px status indicator dot.
pub(crate) fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

/// Renders a high-contrast primary action button with brand accent fill.
pub(crate) fn primary_button(ui: &mut Ui, label: &str, tokens: &DesignTokens) -> Response {
    let btn = egui::Button::new(RichText::new(label).color(Color32::WHITE).strong())
        .fill(tokens.accent)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .min_size(vec2(0.0, 30.0));
    ui.add(btn)
}

/// Renders a subtle secondary button with soft hover state.
pub(crate) fn subtle_button(
    ui: &mut Ui,
    label: &str,
    active: bool,
    tokens: &DesignTokens,
) -> Response {
    let (fill, fg) = if active {
        (tokens.bg_selected, tokens.accent)
    } else {
        (tokens.bg_elevated, tokens.text_primary)
    };
    let btn = egui::Button::new(RichText::new(label).color(fg))
        .fill(fill)
        .stroke(if active {
            Stroke::new(1.0_f32, tokens.accent.gamma_multiply(0.4))
        } else {
            Stroke::NONE
        })
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .min_size(vec2(0.0, 28.0));
    ui.add(btn)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}
