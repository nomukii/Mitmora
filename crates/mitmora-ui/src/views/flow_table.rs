//! Virtual-scrolled flow table with method/status pill badges and a polished empty-state
//! onboarding card when no flows have been captured yet (FR-VIEW-001, FR-VIEW-002).

use egui::{CornerRadius, Frame, Margin, RichText, Sense, Stroke, Ui};
use egui_extras::{Column, TableBuilder};
use egui_phosphor::regular as icons;
use mitmora_runtime::{ExportFormat, SystemService};

use crate::extensions::{FlowColumnId, UiActionId};
use crate::model::{AppViewModel, SortDirection, format_clock, format_duration, format_size};
use crate::theme::DesignTokens;
use crate::views::widgets::{pill_badge, section_card, subtle_button};

/// Renders either the onboarding empty state or the virtual-scrolled flow table.
pub(crate) fn show_flow_table(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    if vm.rows.is_empty() {
        show_empty_state(ui, vm, tokens);
        return;
    }

    let active_columns: Vec<FlowColumnId> = FlowColumnId::ALL
        .iter()
        .copied()
        .filter(|col| vm.visible_columns.contains(col))
        .collect();

    let mut sort_clicked: Option<FlowColumnId> = None;
    let mut newly_selected: Option<mitmora_model::FlowId> = None;
    let mut context_action: Option<(mitmora_model::FlowId, UiActionId)> = None;

    let mut builder = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .sense(Sense::click());

    for &col in &active_columns {
        if col == FlowColumnId::Path {
            builder = builder.column(Column::remainder().at_least(140.0).clip(true));
        } else {
            builder = builder.column(
                Column::initial(col.default_width())
                    .at_least(36.0)
                    .clip(true),
            );
        }
    }

    let sort_col = vm.sort_column;
    let sort_dir = vm.sort_direction;
    let selected_id = vm.selected_flow;
    let row_count = vm.visible.len();

    builder
        .header(28.0, |mut header| {
            for &col in &active_columns {
                header.col(|ui| {
                    let mut title = vm.i18n.t(col.label_key());
                    if col == sort_col {
                        title.push_str(match sort_dir {
                            SortDirection::Asc => " ↑",
                            SortDirection::Desc => " ↓",
                        });
                    }
                    let btn = ui.add(
                        egui::Button::new(
                            RichText::new(title)
                                .color(if col == sort_col {
                                    tokens.accent
                                } else {
                                    tokens.text_muted
                                })
                                .strong()
                                .size(12.0),
                        )
                        .frame(false),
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
                                ui.colored_label(tokens.warning_fg, "●");
                            } else if !row.mark.is_empty() {
                                ui.label(&row.mark);
                            }
                        }
                        FlowColumnId::Method => {
                            let (fg, bg) = tokens.method_pill_colors(&row.method);
                            pill_badge(ui, &row.method, fg, bg);
                        }
                        FlowColumnId::Host => {
                            ui.label(RichText::new(&row.host).strong().size(13.0));
                        }
                        FlowColumnId::Path => {
                            ui.label(RichText::new(&row.path).color(tokens.text_primary));
                        }
                        FlowColumnId::Status => {
                            let (label, fg) = if row.intercepted {
                                ("HELD".to_owned(), tokens.warning_fg)
                            } else if row.has_error {
                                ("ERR".to_owned(), tokens.status_5xx)
                            } else {
                                (
                                    row.status
                                        .map_or_else(|| "...".to_owned(), |s| s.to_string()),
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

fn show_empty_state(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let proxy_addr = vm.primary_proxy_addr();
    let cert_url = vm.runtime().onboarding_url();
    let sample_cmd = format!("curl.exe -x http://{proxy_addr} http://example.com/");

    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.18).max(28.0));

        ui.allocate_ui(
            egui::vec2(440.0_f32.min(ui.available_width() - 32.0), 0.0),
            |ui| {
                section_card(ui, tokens, |ui| {
                    ui.vertical_centered(|ui| {
                        Frame::new()
                            .fill(tokens.soft_tint(tokens.accent))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(icons::BROADCAST)
                                        .color(tokens.accent)
                                        .size(28.0),
                                );
                            });
                        ui.add_space(10.0);
                        ui.label(RichText::new(vm.i18n.t("empty-title")).size(17.0).strong());
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(vm.i18n.t("empty-subtitle"))
                                .color(tokens.text_muted)
                                .size(13.0),
                        );
                    });

                    ui.add_space(14.0);

                    Frame::new()
                        .fill(tokens.bg_elevated)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            egui::Grid::new("empty_info_grid")
                                .num_columns(2)
                                .spacing([14.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(vm.i18n.t("empty-proxy-addr"))
                                            .color(tokens.text_muted),
                                    );
                                    ui.label(
                                        RichText::new(format!("http://{proxy_addr}"))
                                            .color(tokens.accent)
                                            .monospace()
                                            .strong(),
                                    );
                                    ui.end_row();

                                    ui.label(
                                        RichText::new(vm.i18n.t("empty-cert-url"))
                                            .color(tokens.text_muted),
                                    );
                                    ui.label(
                                        RichText::new(&cert_url)
                                            .color(tokens.accent)
                                            .monospace()
                                            .strong(),
                                    );
                                    ui.end_row();
                                });
                        });

                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        if subtle_button(
                            ui,
                            &format!("{} {}", icons::COPY, vm.i18n.t("empty-copy-curl")),
                            true,
                            tokens,
                        )
                        .clicked()
                        {
                            ui.ctx().copy_text(sample_cmd);
                            vm.status_toast = Some(vm.i18n.t("mcp-copied"));
                        }
                    });
                });
            },
        );
    });
    let _ = Stroke::NONE;
}
