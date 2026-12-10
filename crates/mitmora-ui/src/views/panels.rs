//! Activity bar navigation, dedicated MCP Server page, dedicated two-column Settings page
//! (with modern toggle switches and zero overlapping text), TLS failure banner and status bar.

use egui::{CornerRadius, Frame, Margin, Pos2, RichText, ScrollArea, Stroke, TextEdit, Ui, vec2};
use egui_phosphor::regular as icons;
use mitmora_runtime::{ModeState, OptionGroup, OptionMeta, OptionValue, SystemService};

use crate::extensions::UiActionId;
use crate::icon::paint_brand_mark;
use crate::model::{ActivePage, AppViewModel, SettingsCategory};
use crate::theme::{DesignTokens, ThemePreference};
use crate::views::widgets::{
    pill_badge, primary_button, section_card, status_dot, subtle_button, toggle_switch,
};

/// Left 58px icon activity bar for switching top-level pages, theme and language.
pub(crate) fn show_activity_bar(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    ui.vertical_centered(|ui| {
        ui.add_space(10.0);
        paint_brand_mark(ui, 32.0, tokens.accent);
        ui.add_space(16.0);

        nav_icon_button(
            ui,
            icons::ARROWS_LEFT_RIGHT,
            &vm.i18n.t("nav-flows"),
            vm.active_page == ActivePage::Flows,
            false,
            tokens,
            || vm.set_active_page(ActivePage::Flows),
        );
        ui.add_space(6.0);
        nav_icon_button(
            ui,
            icons::PLUGS_CONNECTED,
            &vm.i18n.t("nav-mcp"),
            vm.active_page == ActivePage::Mcp,
            vm.mcp_status.running,
            tokens,
            || vm.set_active_page(ActivePage::Mcp),
        );
        ui.add_space(6.0);
        nav_icon_button(
            ui,
            icons::GEAR,
            &vm.i18n.t("nav-settings"),
            vm.active_page == ActivePage::Settings,
            false,
            tokens,
            || vm.set_active_page(ActivePage::Settings),
        );

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(10.0);
            let lang_tip = format!(
                "{} ({})",
                vm.i18n.t("toolbar-lang"),
                vm.i18n.locale().display_name()
            );
            nav_icon_button(
                ui,
                icons::TRANSLATE,
                &lang_tip,
                false,
                false,
                tokens,
                || {
                    vm.dispatch_action(UiActionId::ToggleLocale);
                },
            );
            ui.add_space(6.0);
            let (theme_icon, theme_key) = match vm.theme_pref {
                ThemePreference::Dark => (icons::MOON, "toolbar-theme-dark"),
                ThemePreference::Light => (icons::SUN, "toolbar-theme-light"),
                ThemePreference::System => (icons::DESKTOP, "toolbar-theme-system"),
            };
            let tip = vm.i18n.t(theme_key);
            nav_icon_button(ui, theme_icon, &tip, false, false, tokens, || {
                vm.dispatch_action(UiActionId::CycleTheme);
            });
        });
    });
}

fn nav_icon_button(
    ui: &mut Ui,
    icon: &str,
    tooltip: &str,
    active: bool,
    green_badge: bool,
    tokens: &DesignTokens,
    on_click: impl FnOnce(),
) {
    let fill = if active {
        tokens.bg_selected
    } else {
        egui::Color32::TRANSPARENT
    };
    let fg = if active {
        tokens.accent
    } else {
        tokens.text_muted
    };
    let resp = ui
        .add(
            egui::Button::new(RichText::new(icon).color(fg).size(20.0))
                .fill(fill)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(10))
                .min_size(vec2(40.0, 40.0)),
        )
        .on_hover_text(tooltip);

    if active {
        let r = resp.rect;
        ui.painter().line_segment(
            [
                Pos2::new(r.left() - 6.0, r.top() + 8.0),
                Pos2::new(r.left() - 6.0, r.bottom() - 8.0),
            ],
            Stroke::new(3.0_f32, tokens.accent),
        );
    }
    if green_badge {
        let r = resp.rect;
        ui.painter().circle_filled(
            Pos2::new(r.right() - 7.0, r.top() + 7.0),
            4.0,
            tokens.status_2xx,
        );
    }
    if resp.clicked() {
        on_click();
    }
}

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

    ui.add_space(6.0);
    Frame::new()
        .fill(tokens.error_bg)
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .inner_margin(Margin::same(8))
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
                    if subtle_button(ui, &vm.i18n.t("tls-fail-ignore"), true, tokens).clicked() {
                        vm.ignore_tls_failure(&record.host, record.port);
                    }
                    if subtle_button(ui, &vm.i18n.t("tls-fail-dismiss"), false, tokens).clicked() {
                        vm.dismiss_tls_failure(&record.host, record.port);
                    }
                });
            }
        });
}

/// Full-page MCP Server view (replaces the old floating window).
pub(crate) fn show_mcp_page(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let max_w = 740.0_f32.min(ui.available_width() - 32.0).max(320.0);
            let side = ((ui.available_width() - max_w) * 0.5).max(16.0);
            ui.add_space(side);
            ui.allocate_ui(vec2(max_w, 0.0), |ui| {
                ui.label(RichText::new(vm.i18n.t("mcp-title")).size(20.0).strong());
                ui.add_space(2.0);
                ui.label(RichText::new(vm.i18n.t("mcp-subtitle")).color(tokens.text_muted));
                ui.add_space(14.0);

                // Status hero card.
                section_card(ui, tokens, |ui| {
                    ui.horizontal(|ui| {
                        let running = vm.mcp_status.running;
                        status_dot(
                            ui,
                            if running {
                                tokens.status_2xx
                            } else {
                                tokens.text_muted
                            },
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(if running {
                                    vm.i18n.t("mcp-running")
                                } else {
                                    vm.i18n.t("mcp-stopped")
                                })
                                .strong()
                                .size(14.5),
                            );
                            if running {
                                ui.label(
                                    RichText::new(&vm.mcp_status.endpoint_url)
                                        .color(tokens.accent)
                                        .monospace(),
                                );
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if running {
                                vm.i18n.t("mcp-stop")
                            } else {
                                vm.i18n.t("mcp-start")
                            };
                            let clicked = if running {
                                subtle_button(ui, &label, false, tokens).clicked()
                            } else {
                                primary_button(ui, &label, tokens).clicked()
                            };
                            if clicked {
                                vm.toggle_mcp();
                            }
                        });
                    });
                    if let Some(err) = &vm.mcp_status.last_error {
                        ui.add_space(8.0);
                        ui.colored_label(tokens.error_fg, err);
                    }
                });

                ui.add_space(12.0);

                // Configuration card.
                section_card(ui, tokens, |ui| {
                    ui.add_enabled_ui(!vm.mcp_status.running, |ui| {
                        // Port row.
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(vm.i18n.t("mcp-port")).strong());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut vm.mcp_port_input)
                                            .desired_width(90.0),
                                    );
                                },
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        // Read-only toggle row.
                        setting_toggle_row(
                            ui,
                            &vm.i18n.t("mcp-read-only"),
                            None,
                            &vm.i18n.t("mcp-read-only-desc"),
                            &mut vm.mcp_read_only_input,
                            tokens,
                        );
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        // Token toggle row.
                        setting_toggle_row(
                            ui,
                            &vm.i18n.t("mcp-require-token"),
                            None,
                            &vm.i18n.t("mcp-require-token-desc"),
                            &mut vm.mcp_require_token_input,
                            tokens,
                        );
                    });

                    if !vm.mcp_require_token_input {
                        ui.add_space(10.0);
                        Frame::new()
                            .fill(tokens.warning_bg)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(vm.i18n.t("mcp-no-token-warn"))
                                        .color(tokens.warning_fg)
                                        .size(12.5),
                                );
                            });
                    }
                });

                if vm.mcp_status.running {
                    ui.add_space(12.0);
                    section_card(ui, tokens, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(vm.i18n.t("mcp-config-title")).strong());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if subtle_button(
                                        ui,
                                        &format!(
                                            "{} {}",
                                            icons::COPY,
                                            vm.i18n.t("mcp-copy-config")
                                        ),
                                        true,
                                        tokens,
                                    )
                                    .clicked()
                                    {
                                        ui.ctx()
                                            .copy_text(vm.mcp_status.client_config_json.clone());
                                        vm.status_toast = Some(vm.i18n.t("mcp-copied"));
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);
                        let mut preview = vm.mcp_status.client_config_json.clone();
                        ui.add(
                            TextEdit::multiline(&mut preview)
                                .code_editor()
                                .desired_rows(8)
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
                }
            });
        });
        ui.add_space(24.0);
    });
}

/// Full-page two-column Settings view (replaces the old floating window and fixes text overlap).
pub(crate) fn show_settings_page(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let mut pending_bool: Option<(String, bool)> = None;

    ui.horizontal(|ui| {
        // Left settings category sidebar.
        ui.allocate_ui_with_layout(
            vec2(180.0, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                Frame::new()
                    .fill(tokens.bg_surface)
                    .stroke(Stroke::new(1.0_f32, tokens.border))
                    .corner_radius(CornerRadius::same(tokens.radius_md as u8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(vm.i18n.t("settings-title"))
                                .size(16.0)
                                .strong(),
                        );
                        ui.add_space(8.0);
                        ui.add(
                            TextEdit::singleline(&mut vm.settings_search)
                                .hint_text(format!(
                                    "{} {}",
                                    icons::MAGNIFYING_GLASS,
                                    vm.i18n.t("settings-search")
                                ))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(10.0);

                        let cats = [
                            (
                                SettingsCategory::All,
                                icons::SQUARES_FOUR,
                                "settings-cat-all",
                            ),
                            (
                                SettingsCategory::Proxy,
                                icons::GLOBE,
                                "settings-group-proxy",
                            ),
                            (
                                SettingsCategory::Tls,
                                icons::SHIELD_CHECK,
                                "settings-group-tls",
                            ),
                            (
                                SettingsCategory::Protocol,
                                icons::CPU,
                                "settings-group-protocol",
                            ),
                            (
                                SettingsCategory::Interception,
                                icons::HAND_PALM,
                                "settings-group-interception",
                            ),
                            (
                                SettingsCategory::Hosts,
                                icons::FUNNEL,
                                "settings-group-hosts",
                            ),
                            (
                                SettingsCategory::Plugins,
                                icons::PUZZLE_PIECE,
                                "settings-plugins",
                            ),
                        ];
                        for (cat, icon, key) in cats {
                            let selected = vm.settings_category == cat;
                            let btn = egui::Button::new(
                                RichText::new(format!("{icon}  {}", vm.i18n.t(key))).color(
                                    if selected {
                                        tokens.accent
                                    } else {
                                        tokens.text_primary
                                    },
                                ),
                            )
                            .fill(if selected {
                                tokens.bg_selected
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(vec2(ui.available_width(), 30.0));
                            if ui.add(btn).clicked() {
                                vm.settings_category = cat;
                            }
                        }
                    });
            },
        );

        ui.add_space(10.0);

        // Right scrollable settings content.
        ScrollArea::vertical().show(ui, |ui| {
            let content_w = ui.available_width().clamp(320.0, 760.0);
            ui.set_max_width(content_w);

            let query = vm.settings_search.trim().to_ascii_lowercase();
            let cat = vm.settings_category;

            // Certificate onboarding + active modes overview card.
            if query.is_empty()
                && matches!(
                    cat,
                    SettingsCategory::All | SettingsCategory::Tls | SettingsCategory::Proxy
                )
            {
                section_card(ui, tokens, |ui| {
                    let cert_url = vm.runtime().onboarding_url();
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(vm.i18n.t("cert-onboarding")).strong());
                            ui.label(RichText::new(&cert_url).color(tokens.accent).monospace());
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if subtle_button(
                                ui,
                                &format!("{} {}", icons::COPY, vm.i18n.t("copy-btn")),
                                false,
                                tokens,
                            )
                            .clicked()
                            {
                                ui.ctx().copy_text(cert_url);
                                vm.status_toast = Some(vm.i18n.t("mcp-copied"));
                            }
                        });
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);

                    ui.label(RichText::new(vm.i18n.t("settings-modes")).strong());
                    ui.add_space(4.0);
                    for mode in &vm.modes {
                        ui.horizontal(|ui| {
                            let (dot, state_text) = match &mode.state {
                                ModeState::Running => (tokens.status_2xx, "Running"),
                                ModeState::Stopped => (tokens.text_muted, "Stopped"),
                                ModeState::Failed { .. } => (tokens.status_5xx, "Failed"),
                            };
                            status_dot(ui, dot);
                            ui.label(RichText::new(&mode.spec).monospace().strong());
                            pill_badge(ui, state_text, dot, tokens.soft_tint(dot));
                            if let Some(addr) = mode.listen_addr {
                                ui.label(
                                    RichText::new(addr.to_string())
                                        .color(tokens.text_muted)
                                        .monospace(),
                                );
                            }
                        });
                    }
                });
                ui.add_space(12.0);
            }

            // Grouped options cards (strict two-column row layout prevents any text overlap).
            let groups = [
                (
                    OptionGroup::Proxy,
                    SettingsCategory::Proxy,
                    "settings-group-proxy",
                ),
                (
                    OptionGroup::Tls,
                    SettingsCategory::Tls,
                    "settings-group-tls",
                ),
                (
                    OptionGroup::Protocol,
                    SettingsCategory::Protocol,
                    "settings-group-protocol",
                ),
                (
                    OptionGroup::Interception,
                    SettingsCategory::Interception,
                    "settings-group-interception",
                ),
                (
                    OptionGroup::Hosts,
                    SettingsCategory::Hosts,
                    "settings-group-hosts",
                ),
            ];
            for (group, group_cat, title_key) in groups {
                if cat != SettingsCategory::All && cat != group_cat {
                    continue;
                }
                let matching: Vec<OptionMeta> = vm
                    .options
                    .iter()
                    .filter(|opt| {
                        opt.group == group
                            && (query.is_empty()
                                || opt.name.to_ascii_lowercase().contains(&query)
                                || vm
                                    .option_title(&opt.name)
                                    .to_ascii_lowercase()
                                    .contains(&query)
                                || vm
                                    .option_description(&opt.name, &opt.description)
                                    .to_ascii_lowercase()
                                    .contains(&query))
                    })
                    .cloned()
                    .collect();
                if matching.is_empty() {
                    continue;
                }

                section_card(ui, tokens, |ui| {
                    ui.label(RichText::new(vm.i18n.t(title_key)).size(15.0).strong());
                    ui.add_space(10.0);

                    for (idx, opt) in matching.iter().enumerate() {
                        if idx > 0 {
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(6.0);
                        }
                        let title = vm.option_title(&opt.name);
                        let desc = vm.option_description(&opt.name, &opt.description);
                        match &opt.value {
                            OptionValue::Bool(val) => {
                                let mut checked = *val;
                                if setting_toggle_row(
                                    ui,
                                    &title,
                                    Some(&opt.name),
                                    &desc,
                                    &mut checked,
                                    tokens,
                                ) {
                                    pending_bool = Some((opt.name.clone(), checked));
                                }
                            }
                            other => {
                                let display = match other {
                                    OptionValue::OptionalString(None) => {
                                        vm.i18n.t("settings-unset")
                                    }
                                    OptionValue::StringList(list) if list.is_empty() => {
                                        vm.i18n.t("settings-empty-list")
                                    }
                                    _ => {
                                        let txt = other.display_text();
                                        if txt.is_empty() {
                                            vm.i18n.t("settings-unset")
                                        } else {
                                            txt
                                        }
                                    }
                                };
                                setting_value_row(
                                    ui,
                                    &title,
                                    &opt.name,
                                    &desc,
                                    &display,
                                    matches!(
                                        other,
                                        OptionValue::OptionalString(None)
                                            | OptionValue::StringList(_)
                                    ) && other.display_text().is_empty(),
                                    tokens,
                                );
                            }
                        }
                    }
                });
                ui.add_space(12.0);
            }

            // Loaded plugins card.
            if matches!(cat, SettingsCategory::All | SettingsCategory::Plugins) {
                section_card(ui, tokens, |ui| {
                    ui.label(
                        RichText::new(vm.i18n.t("settings-plugins"))
                            .size(15.0)
                            .strong(),
                    );
                    ui.add_space(8.0);
                    for (idx, plugin) in vm.plugins.iter().enumerate() {
                        if idx > 0 {
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);
                        }
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&plugin.name).strong());
                                    ui.label(
                                        RichText::new(format!("{} v{}", plugin.id, plugin.version))
                                            .color(tokens.text_muted)
                                            .monospace()
                                            .size(11.5),
                                    );
                                });
                                if !plugin.description.is_empty() {
                                    ui.label(
                                        RichText::new(&plugin.description)
                                            .color(tokens.text_muted)
                                            .size(12.0),
                                    );
                                }
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    pill_badge(
                                        ui,
                                        "Loaded",
                                        tokens.status_2xx,
                                        tokens.soft_tint(tokens.status_2xx),
                                    );
                                },
                            );
                        });
                    }
                });
            }
            ui.add_space(20.0);
        });
    });

    if let Some((name, val)) = pending_bool {
        vm.set_option_from_ui(&name, vec![val.to_string()]);
    }
}

/// Strictly laid-out two-column setting row with a smooth toggle switch on the right.
fn setting_toggle_row(
    ui: &mut Ui,
    title: &str,
    key_tag: Option<&str>,
    desc: &str,
    value: &mut bool,
    tokens: &DesignTokens,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 64.0).max(160.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong());
                    if let Some(tag) = key_tag {
                        ui.label(
                            RichText::new(tag)
                                .color(tokens.text_muted)
                                .monospace()
                                .size(11.5),
                        );
                    }
                });
                ui.label(RichText::new(desc).color(tokens.text_muted).size(12.0));
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, value, tokens).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Strictly laid-out two-column setting row with a value badge on the right (never overlaps).
fn setting_value_row(
    ui: &mut Ui,
    title: &str,
    key_tag: &str,
    desc: &str,
    value_text: &str,
    muted: bool,
    tokens: &DesignTokens,
) {
    let total_w = ui.available_width();
    let left_w = (total_w - 200.0).max(180.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong());
                    ui.label(
                        RichText::new(key_tag)
                            .color(tokens.text_muted)
                            .monospace()
                            .size(11.5),
                    );
                });
                ui.label(RichText::new(desc).color(tokens.text_muted).size(12.0));
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            Frame::new()
                .fill(tokens.bg_elevated)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(value_text)
                            .color(if muted {
                                tokens.text_muted
                            } else {
                                tokens.accent
                            })
                            .monospace()
                            .size(12.0),
                    );
                });
        });
    });
}

/// Renders the refined bottom status bar.
pub(crate) fn show_status_bar(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let addr = vm.primary_proxy_addr();
        status_dot(ui, tokens.status_2xx);
        ui.label(
            RichText::new(format!("Proxy {addr}"))
                .color(tokens.text_muted)
                .monospace()
                .size(11.5),
        );

        ui.separator();
        ui.label(
            RichText::new(format!(
                "{}: {} / {}",
                vm.i18n.t("status-flows"),
                vm.visible.len(),
                vm.rows.len()
            ))
            .color(tokens.text_muted)
            .size(11.5),
        );

        let held = vm.intercepted_count();
        if held > 0 {
            ui.separator();
            ui.label(
                RichText::new(format!("{}: {held}", vm.i18n.t("status-intercepted")))
                    .color(tokens.warning_fg)
                    .strong()
                    .size(11.5),
            );
        }

        if let Some(toast) = &vm.status_toast {
            ui.separator();
            ui.label(RichText::new(toast).color(tokens.accent).size(11.5));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mcp_color = if vm.mcp_status.running {
                tokens.status_2xx
            } else {
                tokens.text_muted
            };
            let mcp_text = if vm.mcp_status.running {
                format!(
                    "{} ({})",
                    vm.i18n.t("status-mcp-on"),
                    vm.mcp_status.endpoint_url
                )
            } else {
                vm.i18n.t("status-mcp-off")
            };
            ui.label(RichText::new(mcp_text).color(mcp_color).size(11.5));
            status_dot(ui, mcp_color);
        });
    });
}
