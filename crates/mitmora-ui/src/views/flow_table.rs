//! Virtual-scrolled flow table (`egui_extras::TableBuilder::body().rows()`), column sorting,
//! column visibility toggles and flow context menu (FR-VIEW-001, FR-VIEW-002, NFR-PERF-004).

use egui::{RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use mitmora_runtime::ExportFormat;

use crate::extensions::{FlowColumnId, UiActionId};
use crate::model::{AppViewModel, SortDirection, format_clock, format_duration, format_size};
use crate::theme::DesignTokens;

/// Renders the virtual-scrolled flow table. Only visible rows are laid out per frame.
pub(crate) fn show_flow_table(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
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
            builder = builder.column(Column::remainder().at_least(120.0).clip(true));
        } else {
            builder = builder.column(
                Column::initial(col.default_width())
                    .at_least(32.0)
                    .clip(true),
            );
        }
    }

    let sort_col = vm.sort_column;
    let sort_dir = vm.sort_direction;
    let selected_id = vm.selected_flow;
    let row_count = vm.visible.len();

    builder
        .header(24.0, |mut header| {
            for &col in &active_columns {
                header.col(|ui| {
                    let mut title = vm.i18n.t(col.label_key());
                    if col == sort_col {
                        title.push_str(match sort_dir {
                            SortDirection::Asc => " ▲",
                            SortDirection::Desc => " ▼",
                        });
                    }
                    let btn = ui.add(egui::Button::new(RichText::new(title).strong()).frame(false));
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
            body.rows(24.0, row_count, |mut row_ui| {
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
                            ui.label(RichText::new(row.index.to_string()).color(tokens.text_muted));
                        }
                        FlowColumnId::Mark => {
                            if row.intercepted {
                                ui.colored_label(tokens.warning_fg, "●");
                            } else if !row.mark.is_empty() {
                                ui.label(&row.mark);
                            }
                        }
                        FlowColumnId::Method => {
                            ui.label(RichText::new(&row.method).strong());
                        }
                        FlowColumnId::Host => {
                            ui.label(&row.host);
                        }
                        FlowColumnId::Path => {
                            ui.label(&row.path);
                        }
                        FlowColumnId::Status => {
                            let label = if row.intercepted {
                                "HELD".to_owned()
                            } else if row.has_error {
                                "ERR".to_owned()
                            } else {
                                row.status
                                    .map_or_else(|| "...".to_owned(), |s| s.to_string())
                            };
                            let color = if row.intercepted {
                                tokens.warning_fg
                            } else if row.has_error {
                                tokens.status_5xx
                            } else {
                                tokens.status_color(row.status)
                            };
                            ui.label(RichText::new(label).color(color).strong());
                        }
                        FlowColumnId::ContentType => {
                            ui.label(RichText::new(&row.content_type).color(tokens.text_muted));
                        }
                        FlowColumnId::Size => {
                            ui.label(format_size(row.size));
                        }
                        FlowColumnId::Duration => {
                            ui.label(format_duration(row.duration_ms));
                        }
                        FlowColumnId::Time => {
                            ui.label(
                                RichText::new(format_clock(row.timestamp_created))
                                    .color(tokens.text_muted),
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
