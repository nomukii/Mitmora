//! Secondary panels: TLS failure one-click ignore banner (FR-TLS-006), MCP control window
//! (FR-MCP-001/005), Settings page (FR-UI-001) and status bar.

use egui::{RichText, ScrollArea, TextEdit, Ui};
use mitmora_runtime::{OptionGroup, OptionValue, SystemService};

use crate::model::AppViewModel;
use crate::theme::DesignTokens;

/// Shows unignored client TLS handshake failures with a one-click ignore button (FR-TLS-006).
pub(crate) fn show_tls_failure_banner(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let active: Vec<_> = vm
        .tls_failures
        .iter()
        .filter(|item| !item.ignored)
        .cloned()
        .collect();
    if active.is_empty() {
        return;
    }

    egui::Frame::new()
        .fill(tokens.error_bg)
        .corner_radius(tokens.radius_sm as u8)
        .inner_margin(8.0)
        .show(ui, |ui| {
            for record in active.iter().take(3) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        tokens.error_fg,
                        format!(
                            "{}: {}:{} ({})",
                            vm.i18n.t("tls-fail-banner"),
                            record.host,
                            record.port,
                            record.error
                        ),
                    );
                    if ui.button(vm.i18n.t("tls-fail-ignore")).clicked() {
                        vm.ignore_tls_failure(&record.host, record.port);
                    }
                    if ui.button(vm.i18n.t("tls-fail-dismiss")).clicked() {
                        vm.dismiss_tls_failure(&record.host, record.port);
                    }
                });
            }
        });
}

/// Modal/floating window for controlling the embedded MCP server and copying client config.
pub(crate) fn show_mcp_window(ctx: &egui::Context, vm: &mut AppViewModel, tokens: &DesignTokens) {
    if !vm.show_mcp {
        return;
    }
    let mut open = vm.show_mcp;
    egui::Window::new(vm.i18n.t("mcp-title"))
        .open(&mut open)
        .resizable(true)
        .default_width(480.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let state = if vm.mcp_status.running {
                    RichText::new(vm.i18n.t("mcp-running"))
                        .color(tokens.status_2xx)
                        .strong()
                } else {
                    RichText::new(vm.i18n.t("mcp-stopped")).color(tokens.text_muted)
                };
                ui.label(state);
                let btn = if vm.mcp_status.running {
                    "Stop"
                } else {
                    "Start"
                };
                if ui.button(btn).clicked() {
                    vm.toggle_mcp();
                }
            });

            ui.separator();

            ui.add_enabled_ui(!vm.mcp_status.running, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Port (127.0.0.1):");
                    ui.add(TextEdit::singleline(&mut vm.mcp_port_input).desired_width(80.0));
                });
                ui.checkbox(&mut vm.mcp_read_only_input, vm.i18n.t("mcp-read-only"));
                ui.checkbox(
                    &mut vm.mcp_require_token_input,
                    vm.i18n.t("mcp-require-token"),
                );
            });

            if !vm.mcp_require_token_input {
                ui.colored_label(tokens.warning_fg, vm.i18n.t("mcp-no-token-warn"));
            }

            if let Some(err) = &vm.mcp_status.last_error {
                ui.colored_label(tokens.error_fg, err);
            }

            if vm.mcp_status.running {
                ui.separator();
                ui.monospace(&vm.mcp_status.endpoint_url);
                if ui.button(vm.i18n.t("mcp-copy-config")).clicked() {
                    ctx.copy_text(vm.mcp_status.client_config_json.clone());
                    vm.status_toast = Some(vm.i18n.t("mcp-copied"));
                }
                let mut preview = vm.mcp_status.client_config_json.clone();
                ui.add(
                    TextEdit::multiline(&mut preview)
                        .code_editor()
                        .desired_rows(7)
                        .desired_width(f32::INFINITY)
                        .interactive(false),
                );
            }
        });
    vm.show_mcp = open;
}

/// Settings window with grouped options, live search, active modes and loaded plugins (FR-UI-001).
pub(crate) fn show_settings_window(
    ctx: &egui::Context,
    vm: &mut AppViewModel,
    tokens: &DesignTokens,
) {
    if !vm.show_settings {
        return;
    }
    let mut open = vm.show_settings;
    let mut pending_bool: Option<(String, bool)> = None;

    egui::Window::new(vm.i18n.t("settings-title"))
        .open(&mut open)
        .resizable(true)
        .default_width(560.0)
        .default_height(460.0)
        .show(ctx, |ui| {
            ui.add(
                TextEdit::singleline(&mut vm.settings_search)
                    .hint_text(vm.i18n.t("settings-search"))
                    .desired_width(f32::INFINITY),
            );
            ui.separator();

            let query = vm.settings_search.trim().to_ascii_lowercase();
            ScrollArea::vertical().show(ui, |ui| {
                // Onboarding certificate link (FR-TLS-010).
                ui.horizontal(|ui| {
                    ui.label(RichText::new(vm.i18n.t("cert-onboarding")).strong());
                    ui.monospace(vm.runtime().onboarding_url());
                });
                ui.separator();

                // Running proxy modes.
                ui.label(RichText::new(vm.i18n.t("settings-modes")).strong());
                for mode in &vm.modes {
                    let addr = mode
                        .listen_addr
                        .map_or_else(|| "-".to_owned(), |a| a.to_string());
                    ui.monospace(format!("{}  {:?}  ({addr})", mode.spec, mode.state));
                }
                ui.separator();

                // Grouped runtime options.
                let groups = [
                    (OptionGroup::Proxy, "settings-group-proxy"),
                    (OptionGroup::Tls, "settings-group-tls"),
                    (OptionGroup::Protocol, "settings-group-protocol"),
                    (OptionGroup::Interception, "settings-group-interception"),
                    (OptionGroup::Hosts, "settings-group-hosts"),
                ];
                for (group, title_key) in groups {
                    let matching: Vec<_> = vm
                        .options
                        .iter()
                        .filter(|opt| {
                            opt.group == group
                                && (query.is_empty()
                                    || opt.name.to_ascii_lowercase().contains(&query)
                                    || opt.description.to_ascii_lowercase().contains(&query))
                        })
                        .collect();
                    if matching.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(vm.i18n.t(title_key)).strong());
                    for opt in matching {
                        ui.horizontal_wrapped(|ui| {
                            ui.monospace(&opt.name);
                            match &opt.value {
                                OptionValue::Bool(val) => {
                                    let mut checked = *val;
                                    if ui.checkbox(&mut checked, "").changed() {
                                        pending_bool = Some((opt.name.clone(), checked));
                                    }
                                }
                                other => {
                                    ui.label(
                                        RichText::new(other.display_text()).color(tokens.accent),
                                    );
                                }
                            }
                            ui.label(
                                RichText::new(&opt.description)
                                    .small()
                                    .color(tokens.text_muted),
                            );
                        });
                    }
                    ui.add_space(6.0);
                }

                ui.separator();
                ui.label(RichText::new(vm.i18n.t("settings-plugins")).strong());
                for plugin in &vm.plugins {
                    ui.monospace(format!(
                        "{} v{} ({:?})",
                        plugin.id, plugin.version, plugin.status
                    ));
                }
            });
        });

    if let Some((name, val)) = pending_bool {
        vm.set_option_from_ui(&name, vec![val.to_string()]);
    }
    vm.show_settings = open;
}

/// Renders the bottom status bar.
pub(crate) fn show_status_bar(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) {
    ui.horizontal(|ui| {
        ui.label(format!(
            "{}: {} / {}",
            vm.i18n.t("status-flows"),
            vm.visible.len(),
            vm.rows.len()
        ));
        let held = vm.intercepted_count();
        if held > 0 {
            ui.separator();
            ui.colored_label(
                tokens.warning_fg,
                format!("{}: {held}", vm.i18n.t("status-intercepted")),
            );
        }
        ui.separator();
        if let Some(first_mode) = vm.modes.first() {
            let addr = first_mode.listen_addr.map_or_else(
                || first_mode.spec.clone(),
                |a| format!("{} ({a})", first_mode.spec),
            );
            ui.label(RichText::new(addr).color(tokens.text_muted));
        }
        ui.separator();
        let mcp_text = if vm.mcp_status.running {
            format!(
                "{} ({})",
                vm.i18n.t("status-mcp-on"),
                vm.mcp_status.endpoint_url
            )
        } else {
            vm.i18n.t("status-mcp-off")
        };
        ui.label(RichText::new(mcp_text).color(if vm.mcp_status.running {
            tokens.status_2xx
        } else {
            tokens.text_muted
        }));

        for widget in &vm.extensions.status_widgets {
            ui.separator();
            ui.label(RichText::new(&widget.title).color(tokens.text_muted));
        }

        if let Some(toast) = &vm.status_toast {
            ui.separator();
            ui.colored_label(tokens.accent, toast);
        }
    });
}
