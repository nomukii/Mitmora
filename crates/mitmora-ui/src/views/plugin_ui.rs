//! Renderer for plugin declarative UI trees (ADR-0010 §3, §6).
//!
//! Plugins never draw with `egui`; they describe their interface as a [`UiNode`] tree and
//! the host renders it here with the active theme tokens. Trees are untrusted input: nesting
//! deeper than [`MAX_DEPTH`] and tables longer than [`MAX_TABLE_ROWS`] are cut off, long
//! cells are truncated and every node stays inside the width it is given.

use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use mitmora_runtime::{TextTone, UiNode};

use crate::theme::DesignTokens;
use crate::views::widgets::{pill_badge, split_row, subtle_button};

/// Deepest nesting of `column` / `row` nodes rendered; deeper children are skipped.
pub(crate) const MAX_DEPTH: usize = 16;
/// Most table rows rendered; the rest are summarized as an ellipsis row.
pub(crate) const MAX_TABLE_ROWS: usize = 500;

/// Renders `node` with the theme `tokens`. `on_action` receives the callback id of every
/// clicked [`UiNode::Button`].
pub fn render_ui_node(
    ui: &mut Ui,
    node: &UiNode,
    tokens: &DesignTokens,
    mut on_action: impl FnMut(&str),
) {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        render(ui, node, tokens, &mut on_action, 0);
    });
}

fn render(
    ui: &mut Ui,
    node: &UiNode,
    tokens: &DesignTokens,
    on_action: &mut dyn FnMut(&str),
    depth: usize,
) {
    match node {
        UiNode::Text { text, tone } => {
            ui.add(egui::Label::new(toned_text(text, *tone, tokens)).wrap());
        }
        UiNode::Code { content, .. } => code_block(ui, content, tokens),
        UiNode::KeyValue { rows } => key_values(ui, rows, tokens),
        UiNode::Table { columns, rows } => table(ui, columns, rows, tokens),
        UiNode::Badge { label, tone } => {
            let fg = tone_color(*tone, tokens);
            pill_badge(ui, label, fg, tokens.soft_tint(fg));
        }
        UiNode::Button { label, action } => {
            if subtle_button(ui, label, false, tokens).clicked() {
                on_action(action);
            }
        }
        UiNode::Divider => divider(ui, tokens),
        UiNode::Column { children } if depth < MAX_DEPTH => {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = tokens.spacing_sm;
                for child in children {
                    render(ui, child, tokens, on_action, depth + 1);
                }
            });
        }
        UiNode::Row { children } if depth < MAX_DEPTH => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = tokens.spacing_sm;
                for child in children {
                    render(ui, child, tokens, on_action, depth + 1);
                }
            });
        }
        // Too deep, or a node kind added to the schema after this renderer.
        _ => {}
    }
}

/// Foreground colour of a semantic tone.
fn tone_color(tone: TextTone, tokens: &DesignTokens) -> egui::Color32 {
    match tone {
        TextTone::Normal | TextTone::Strong => tokens.text_primary,
        TextTone::Muted => tokens.text_muted,
        TextTone::Accent => tokens.accent,
        TextTone::Success => tokens.status_2xx,
        TextTone::Warning => tokens.status_4xx,
        TextTone::Error => tokens.status_5xx,
    }
}

fn toned_text(text: &str, tone: TextTone, tokens: &DesignTokens) -> RichText {
    let rich = RichText::new(text)
        .size(tokens.font_body)
        .color(tone_color(tone, tokens));
    if tone == TextTone::Strong {
        rich.strong()
    } else {
        rich
    }
}

fn code_block(ui: &mut Ui, content: &str, tokens: &DesignTokens) {
    Frame::new()
        .fill(tokens.bg_elevated)
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(content)
                        .monospace()
                        .size(tokens.font_mono)
                        .color(tokens.text_primary),
                )
                .wrap(),
            );
        });
}

fn key_values(ui: &mut Ui, rows: &[(String, String)], tokens: &DesignTokens) {
    let key_width = (ui.available_width() * 0.35).clamp(60.0, 180.0);
    for (key, value) in rows.iter().take(MAX_TABLE_ROWS) {
        split_row(
            ui,
            key_width,
            12.0,
            18.0,
            Layout::top_down(Align::Min),
            |ui| {
                ui.add(
                    egui::Label::new(RichText::new(key).size(12.5).color(tokens.text_muted))
                        .truncate(),
                );
            },
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(value)
                            .monospace()
                            .size(tokens.font_mono)
                            .color(tokens.text_primary),
                    )
                    .wrap(),
                );
            },
        );
        ui.add_space(2.0);
    }
}

fn table(ui: &mut Ui, columns: &[String], rows: &[Vec<String>], tokens: &DesignTokens) {
    if columns.is_empty() {
        return;
    }
    let cell_width = ui.available_width() / columns.len() as f32;
    let layout = TableLayout {
        count: columns.len(),
        cell_width,
    };
    table_row(ui, columns, layout, tokens, true);
    divider(ui, tokens);
    for row in rows.iter().take(MAX_TABLE_ROWS) {
        table_row(ui, row, layout, tokens, false);
    }
    if rows.len() > MAX_TABLE_ROWS {
        ui.label(RichText::new("…").color(tokens.text_muted));
    }
}

/// Column count and the equal width every cell gets.
#[derive(Clone, Copy)]
struct TableLayout {
    count: usize,
    cell_width: f32,
}

/// One table row: equal-width cells that truncate, so wide tables never overflow. Missing
/// cells render empty and surplus cells are dropped.
fn table_row(
    ui: &mut Ui,
    cells: &[String],
    layout: TableLayout,
    tokens: &DesignTokens,
    head: bool,
) {
    let cell_width = layout.cell_width;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for idx in 0..layout.count {
            let text = cells.get(idx).map_or("", String::as_str);
            ui.allocate_ui_with_layout(
                vec2(cell_width, 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(cell_width);
                    let mut rich = RichText::new(text).size(12.5);
                    rich = if head {
                        rich.strong().color(tokens.text_muted)
                    } else {
                        rich.color(tokens.text_primary)
                    };
                    ui.add(egui::Label::new(rich).truncate());
                },
            );
        }
    });
}

fn divider(ui: &mut Ui, tokens: &DesignTokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, tokens.border),
    );
}
