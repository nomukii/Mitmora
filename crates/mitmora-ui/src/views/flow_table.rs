//! Virtual-scrolled flow table with method/status pill badges and a polished empty-state
//! onboarding card when no flows have been captured yet (FR-VIEW-001, FR-VIEW-002).

use egui::{CornerRadius, Frame, Margin, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use egui_phosphor::regular as icons;
use mitmora_runtime::{ExportFormat, SystemService};

use crate::extensions::{FlowColumnId, UiActionId};
use crate::model::{AppViewModel, SortDirection, format_clock, format_duration, format_size};
use crate::theme::DesignTokens;
use crate::views::system;
use crate::views::widgets::{
    centered_column, copy_field_row, pill_badge, row_divider, section_card,
};

/// Minimum width the Path column keeps before lower-priority columns are hidden.
const PATH_MIN_WIDTH: f32 = 160.0;

/// Columns hidden first (left to right) when the table is too narrow to show them all.
const DROP_PRIORITY: [FlowColumnId; 6] = [
    FlowColumnId::Time,
    FlowColumnId::ContentType,
    FlowColumnId::Index,
    FlowColumnId::Size,
    FlowColumnId::Duration,
    FlowColumnId::Mark,
];

/// Width needed to lay out `columns` at their default widths (Host may shrink to 120).
fn required_width(columns: &[FlowColumnId], spacing: f32) -> f32 {
    columns
        .iter()
        .map(|col| match col {
            FlowColumnId::Path => PATH_MIN_WIDTH,
            FlowColumnId::Host => 120.0,
            other => other.default_width(),
        })
        .sum::<f32>()
        + spacing * columns.len() as f32
}

/// Drops low-priority columns until the remaining ones fit `available` without the table
/// spilling underneath the inspector panel.
pub(crate) fn fit_columns(
    visible: &[FlowColumnId],
    available: f32,
    spacing: f32,
) -> Vec<FlowColumnId> {
    let mut columns = visible.to_vec();
    for drop in DROP_PRIORITY {
        if required_width(&columns, spacing) <= available {
            break;
        }
        if columns.len() > 1 {
            columns.retain(|col| *col != drop);
        }
    }
    columns
}

/// Host column width: its default, shrunk (down to 120) when space is tight.
fn host_column_width(columns: &[FlowColumnId], available: f32, spacing: f32) -> f32 {
    let slack = available - required_width(columns, spacing);
    (120.0 + slack.max(0.0)).min(FlowColumnId::Host.default_width())
}

/// Renders either the onboarding empty state or the virtual-scrolled flow table.
pub(crate) fn show_flow_table(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    if vm.rows.is_empty() {
        show_empty_state(ui, vm, tokens);
        return;
    }
    if vm.visible.is_empty() {
        ui.add_space((ui.available_height() * 0.35).max(24.0));
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(icons::FUNNEL_SIMPLE)
                    .color(tokens.text_muted)
                    .size(22.0),
            );
            ui.add_space(6.0);
            ui.label(RichText::new(vm.i18n.t("flows-no-match")).color(tokens.text_muted));
        });
        return;
    }

    let visible: Vec<FlowColumnId> = FlowColumnId::ALL
        .iter()
        .copied()
        .filter(|col| vm.visible_columns.contains(col))
        .collect();
    let spacing = ui.spacing().item_spacing.x;
    let available = ui.available_width();
    let active_columns = fit_columns(&visible, available, spacing);
    let host_width = host_column_width(&active_columns, available, spacing);

    let mut sort_clicked: Option<FlowColumnId> = None;
    let mut newly_selected: Option<mitmora_model::FlowId> = None;
    let mut context_action: Option<(mitmora_model::FlowId, UiActionId)> = None;

    let mut builder = TableBuilder::new(ui)
        .id_salt(("flow_table", active_columns.len()))
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .sense(Sense::click());

    for &col in &active_columns {
        builder = builder.column(match col {
            FlowColumnId::Path => Column::remainder().at_least(PATH_MIN_WIDTH).clip(true),
            FlowColumnId::Host => Column::initial(host_width).at_least(80.0).clip(true),
            other => Column::initial(other.default_width())
                .at_least(36.0)
                .clip(true),
        });
    }

    let sort_col = vm.sort_column;
    let sort_dir = vm.sort_direction;
    let selected_id = vm.selected_flow;
    let row_count = vm.visible.len();
    let held_label = vm.i18n.t("badge-held");
    let error_label = vm.i18n.t("badge-error");

    builder
        .header(28.0, |mut header| {
            for &col in &active_columns {
                header.col(|ui| {
                    let mut title = vm.i18n.t(col.label_key());
                    if col == sort_col {
                        title.push(' ');
                        title.push_str(match sort_dir {
                            SortDirection::Asc => icons::CARET_UP,
                            SortDirection::Desc => icons::CARET_DOWN,
                        });
                    }
                    let btn = ui.add(
                        egui::Button::new(
                            RichText::new(title)
                                .color(if col == sort_col {
                                    tokens.text_primary
                                } else {
                                    tokens.text_muted
                                })
                                .strong()
                                .size(12.0),
                        )
                        .frame(false)
                        .truncate(),
                    );
                    if btn.clicked() {
                        sort_clicked = Some(col);
                    }
                    btn.context_menu(|ui| {
                        for &c in FlowColumnId::ALL {
                            let mut on = vm.visible_columns.contains(&c);
                            if ui.checkbox(&mut on, vm.i18n.t(c.label_key())).changed() {
                                if on {
                                    vm.visible_columns.insert(c);
                                } else if vm.visible_columns.len() > 1 {
                                    vm.visible_columns.remove(&c);
                                }
                            }
                        }
                    });
                });
            }
        })
        .body(|body| {
            body.rows(28.0, row_count, |mut row_ui| {
                let visible_idx = row_ui.index();
                let Some(&row_idx) = vm.visible.get(visible_idx) else {
                    return;
                };
                let Some(row) = vm.rows.get(row_idx) else {
                    return;
                };
                let id = row.id;
                row_ui.set_selected(selected_id == Some(id));

                for &col in &active_columns {
                    row_ui.col(|ui| match col {
                        FlowColumnId::Index => {
                            ui.label(
                                RichText::new(row.index.to_string())
                                    .color(tokens.text_muted)
                                    .monospace()
                                    .size(12.0),
                            );
                        }
                        FlowColumnId::Mark => {
                            if row.intercepted {
                                ui.label(
                                    RichText::new(icons::PAUSE_CIRCLE).color(tokens.warning_fg),
                                );
                            } else if !row.mark.is_empty() {
                                ui.label(&row.mark);
                            }
                        }
                        FlowColumnId::Method => {
                            let (fg, bg) = tokens.method_pill_colors(&row.method);
                            pill_badge(ui, &row.method, fg, bg);
                        }
                        FlowColumnId::Host => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&row.host)
                                        .color(tokens.text_primary)
                                        .size(13.0),
                                )
                                .truncate(),
                            );
                        }
                        FlowColumnId::Path => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&row.path).color(tokens.text_muted).size(13.0),
                                )
                                .truncate(),
                            );
                        }
                        FlowColumnId::Status => {
                            let (label, fg) = if row.intercepted {
                                (held_label.clone(), tokens.warning_fg)
                            } else if row.has_error {
                                (error_label.clone(), tokens.status_5xx)
                            } else {
                                (
                                    row.status
                                        .map_or_else(|| "···".to_owned(), |s| s.to_string()),
                                    tokens.status_color(row.status),
                                )
                            };
                            pill_badge(ui, &label, fg, tokens.soft_tint(fg));
                        }
                        FlowColumnId::ContentType => {
                            ui.label(
                                RichText::new(&row.content_type)
                                    .color(tokens.text_muted)
                                    .size(12.0),
                            );
                        }
                        FlowColumnId::Size => {
                            ui.label(
                                RichText::new(format_size(row.size))
                                    .color(tokens.text_muted)
                                    .monospace()
                                    .size(12.0),
                            );
                        }
                        FlowColumnId::Duration => {
                            ui.label(
                                RichText::new(format_duration(row.duration_ms))
                                    .color(tokens.text_muted)
                                    .monospace()
                                    .size(12.0),
                            );
                        }
                        FlowColumnId::Time => {
                            ui.label(
                                RichText::new(format_clock(row.timestamp_created))
                                    .color(tokens.text_muted)
                                    .monospace()
                                    .size(12.0),
                            );
                        }
                    });
                }

                let resp = row_ui.response();
                if resp.clicked() {
                    newly_selected = Some(id);
                }
                resp.context_menu(|ui| {
                    if ui.button(vm.i18n.t("detail-replay")).clicked() {
                        context_action = Some((id, UiActionId::ReplayFlow));
                        ui.close();
                    }
                    if ui.button(vm.i18n.t("detail-duplicate")).clicked() {
                        context_action = Some((id, UiActionId::DuplicateFlow));
                        ui.close();
                    }
                    if ui.button(vm.i18n.t("detail-revert")).clicked() {
                        context_action = Some((id, UiActionId::RevertFlow));
                        ui.close();
                    }
                    if ui.button(vm.i18n.t("detail-compare")).clicked() {
                        context_action = Some((id, UiActionId::PinForDiff));
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button(vm.i18n.t("detail-copy-as"), |ui| {
                        for &fmt in ExportFormat::ALL {
                            if ui.button(fmt.id()).clicked() {
                                context_action = Some((id, UiActionId::CopyAs(fmt)));
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui.button(vm.i18n.t("detail-delete")).clicked() {
                        context_action = Some((id, UiActionId::DeleteFlow));
                        ui.close();
                    }
                });
            });
        });

    if let Some(col) = sort_clicked {
        vm.toggle_sort(col);
    }
    if let Some(id) = newly_selected {
        vm.select_flow(Some(id));
    }
    if let Some((id, action)) = context_action {
        vm.select_flow(Some(id));
        vm.dispatch_action(action);
        if let Some(exported) = &vm.last_exported {
            ui.ctx().copy_text(exported.clone());
        }
    }
}

/// Onboarding empty state: shows only what a real user needs to get traffic flowing —
/// the proxy address and the certificate installation page, both one click to copy.
fn show_empty_state(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let proxy_addr = vm.primary_proxy_addr();
    let cert_url = vm.runtime().onboarding_url();
    let copy_label = format!("{} {}", icons::COPY, vm.i18n.t("copy-btn"));

    let top = ((ui.available_height() - 320.0) * 0.4).max(24.0);
    ui.add_space(top);
    centered_column(ui, 460.0, 24.0, |ui| {
        ui.vertical_centered(|ui| {
            Frame::new()
                .fill(tokens.soft_tint(tokens.accent))
                .corner_radius(CornerRadius::same(tokens.radius_lg as u8 + 4))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(icons::BROADCAST)
                            .color(tokens.accent)
                            .size(26.0),
                    );
                });
            ui.add_space(14.0);
            ui.label(
                RichText::new(vm.i18n.t("empty-title"))
                    .size(17.0)
                    .strong()
                    .color(tokens.text_primary),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(vm.i18n.t("empty-subtitle"))
                    .color(tokens.text_muted)
                    .size(13.0),
            );
        });
        ui.add_space(20.0);
        let cert_action = section_card(ui, tokens, |ui| {
            if copy_field_row(
                ui,
                &vm.i18n.t("empty-proxy-addr"),
                &proxy_addr,
                &copy_label,
                tokens,
            ) {
                ui.ctx().copy_text(proxy_addr.clone());
                vm.status_toast = Some(vm.i18n.t("mcp-copied"));
            }
            row_divider(ui, tokens);
            if copy_field_row(
                ui,
                &vm.i18n.t("empty-cert-url"),
                &cert_url,
                &copy_label,
                tokens,
            ) {
                ui.ctx().copy_text(cert_url.clone());
                vm.status_toast = Some(vm.i18n.t("mcp-copied"));
            }
            row_divider(ui, tokens);
            system::cert_trust_row(ui, vm, tokens)
        });
        if let Some(action) = cert_action {
            system::apply_action(&ui.ctx().clone(), vm, action);
        }
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(vm.i18n.t("empty-cert-hint"))
                    .color(tokens.text_muted)
                    .size(12.0),
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_table_keeps_every_column() {
        let all = FlowColumnId::ALL.to_vec();
        assert_eq!(fit_columns(&all, 2000.0, 8.0), all);
    }

    #[test]
    fn narrow_table_drops_low_priority_columns_first() {
        let all = FlowColumnId::ALL.to_vec();
        let fitted = fit_columns(&all, 720.0, 8.0);
        assert!(!fitted.contains(&FlowColumnId::Time));
        assert!(fitted.contains(&FlowColumnId::Path));
        assert!(fitted.contains(&FlowColumnId::Method));
        assert!(fitted.contains(&FlowColumnId::Status));
        assert!(required_width(&fitted, 8.0) <= 720.0);
    }

    #[test]
    fn very_narrow_table_still_keeps_core_columns() {
        let all = FlowColumnId::ALL.to_vec();
        let fitted = fit_columns(&all, 200.0, 8.0);
        for core in [
            FlowColumnId::Method,
            FlowColumnId::Host,
            FlowColumnId::Path,
            FlowColumnId::Status,
        ] {
            assert!(fitted.contains(&core));
        }
    }

    #[test]
    fn host_column_shrinks_only_when_space_is_tight() {
        let cols = [FlowColumnId::Host, FlowColumnId::Path];
        assert_eq!(host_column_width(&cols, 2000.0, 8.0), 170.0);
        assert_eq!(host_column_width(&cols, 280.0, 8.0), 120.0);
    }
}
