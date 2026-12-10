//! Settings → Plugins: the install / development-load card, the installed plugin list
//! (see [`crate::views::plugin_list`]) and the custom repository card (FR-PLUG-010,
//! FR-PLUG-013, FR-PLUG-014).

use std::time::Duration;

use egui::{Margin, RichText, TextEdit, Ui};
use egui_phosphor::regular as icons;
use mitmora_runtime::Permissions;

use crate::i18n::I18n;
use crate::model::{AppViewModel, InstallPathKind, PendingInstall, PluginTask, format_size};
use crate::theme::DesignTokens;
use crate::views::plugin_list::{permission_lines, show_installed_card};
use crate::views::widgets::{
    banner, card_header, pill_badge, primary_button, row_divider, section_card, split_row,
    subtle_button, title_block, two_col_row,
};

/// Renders every plugin card, top to bottom.
pub(crate) fn show_plugin_cards(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    if vm.plugin_page.is_busy() {
        // Background task results arrive without a bus event; keep polling while busy.
        ui.ctx().request_repaint_after(Duration::from_millis(120));
    } else if !vm.plugin_page.expanded.is_empty() {
        // Expanded plugin logs are live.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
    show_notice(ui, vm, tokens);
    show_install_card(ui, vm, tokens);
    ui.add_space(tokens.spacing_md);
    show_installed_card(ui, vm, tokens);
    ui.add_space(tokens.spacing_md);
    show_repository_card(ui, vm, tokens);
    ui.add_space(tokens.spacing_md);
}

fn show_notice(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) {
    let Some(notice) = &vm.plugin_page.notice else {
        return;
    };
    let (icon, fg, fill) = if notice.is_error {
        (icons::WARNING_CIRCLE, tokens.error_fg, tokens.error_bg)
    } else {
        (
            icons::CHECK_CIRCLE,
            tokens.status_2xx,
            tokens.soft_tint(tokens.status_2xx),
        )
    };
    banner(ui, fill, tokens, |ui| {
        ui.add(egui::Label::new(RichText::new(format!("{icon} {}", notice.text)).color(fg)).wrap());
        if let Some(detail) = &notice.detail {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(detail)
                        .monospace()
                        .size(12.0)
                        .color(tokens.text_muted),
                )
                .wrap(),
            );
        }
    });
    ui.add_space(tokens.spacing_md);
}

/// What the user asked the install card to do this frame.
enum InstallAction {
    Submit { dev_mode: bool },
    Confirm,
    Cancel,
    Reload,
}

fn show_install_card(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let mut action = None;
    let busy = vm.plugin_page.is_busy();
    section_card(ui, tokens, |ui| {
        card_header(
            ui,
            &vm.i18n.t("plugin-install-title"),
            Some(&vm.i18n.t("plugin-install-desc")),
            tokens,
        );
        let edit = ui.add(
            TextEdit::singleline(&mut vm.plugin_page.install_path)
                .margin(Margin::symmetric(8, 5))
                .hint_text(vm.i18n.t("plugin-install-path"))
                .desired_width(f32::INFINITY),
        );
        if edit.changed() {
            vm.plugin_page.pending_install = None;
        }
        ui.add_space(tokens.spacing_sm);
        let kind = InstallPathKind::detect(&vm.plugin_page.install_path);
        let i18n = &vm.i18n;
        let (left_width, gap) = ((ui.available_width() - 166.0).max(120.0), 16.0);
        let (submit, reload) = split_row(
            ui,
            left_width,
            gap,
            28.0,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!busy && kind != InstallPathKind::Empty, |ui| {
                        install_buttons(ui, kind, i18n, tokens)
                    })
                    .inner
                })
                .inner
            },
            |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let label = format!(
                        "{} {}",
                        icons::ARROWS_CLOCKWISE,
                        i18n.t("plugin-reload-all")
                    );
                    subtle_button(ui, &label, false, tokens).clicked()
                })
                .inner
            },
        );
        action = submit.or(reload.then_some(InstallAction::Reload));
        if let Some(task) = vm.plugin_page.busy_task() {
            ui.add_space(tokens.spacing_sm);
            busy_line(ui, task, &vm.i18n, tokens);
        }
        if let Some(pending) = &vm.plugin_page.pending_install {
            ui.add_space(tokens.spacing_md);
            if let Some(next) = preview_panel(ui, pending, &vm.i18n, busy, tokens) {
                action = Some(next);
            }
        }
    });
    match action {
        Some(InstallAction::Submit { dev_mode }) => vm.submit_install_path(dev_mode),
        Some(InstallAction::Confirm) => vm.confirm_pending_install(),
        Some(InstallAction::Cancel) => vm.plugin_page.pending_install = None,
        Some(InstallAction::Reload) => vm.start_plugin_task(PluginTask::Reload),
        None => {}
    }
}

fn install_buttons(
    ui: &mut Ui,
    kind: InstallPathKind,
    i18n: &I18n,
    tokens: &DesignTokens,
) -> Option<InstallAction> {
    if kind == InstallPathKind::Archive {
        let label = format!("{} {}", icons::SHIELD_CHECK, i18n.t("plugin-preview"));
        return primary_button(ui, &label, tokens)
            .clicked()
            .then_some(InstallAction::Submit { dev_mode: false });
    }
    let install = format!(
        "{} {}",
        icons::DOWNLOAD_SIMPLE,
        i18n.t("plugin-install-dir")
    );
    let mut action = None;
    if primary_button(ui, &install, tokens).clicked() {
        action = Some(InstallAction::Submit { dev_mode: false });
    }
    let dev = format!("{} {}", icons::CODE, i18n.t("plugin-load-dev"));
    if subtle_button(ui, &dev, false, tokens).clicked() {
        action = Some(InstallAction::Submit { dev_mode: true });
    }
    action
}

fn busy_line(ui: &mut Ui, task: &PluginTask, i18n: &I18n, tokens: &DesignTokens) {
    let key = if *task == PluginTask::CheckUpdates {
        "plugin-checking"
    } else {
        "plugin-busy"
    };
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.0).color(tokens.accent));
        ui.label(RichText::new(i18n.t(key)).color(tokens.text_muted));
    });
}

/// Permission and scope review shown before installing a package (FR-PLUG-010).
fn preview_panel(
    ui: &mut Ui,
    pending: &PendingInstall,
    i18n: &I18n,
    busy: bool,
    tokens: &DesignTokens,
) -> Option<InstallAction> {
    let preview = &pending.preview;
    let desc = &preview.descriptor;
    let mut action = None;
    banner(ui, tokens.bg_elevated, tokens, |ui| {
        ui.label(
            RichText::new(i18n.t("plugin-preview-title"))
                .size(12.0)
                .color(tokens.text_muted),
        );
        ui.add_space(4.0);
        let tag = format!("{} · v{}", desc.id(), desc.version());
        title_block(
            ui,
            desc.name(),
            Some(&tag),
            desc.description().unwrap_or_default(),
            tokens,
        );
        ui.add_space(tokens.spacing_sm);
        permission_list(ui, &preview.permissions, i18n, tokens);
        ui.add_space(tokens.spacing_sm);
        let none = i18n.t("plugin-none");
        let filters = if preview.match_filters.is_empty() {
            none.clone()
        } else {
            preview.match_filters.join("\n")
        };
        let deps: Vec<String> = preview
            .dependencies
            .iter()
            .map(|dep| {
                let optional = if dep.optional {
                    format!(" ({})", i18n.t("plugin-dependency-optional"))
                } else {
                    String::new()
                };
                format!("{} {}{optional}", dep.id, dep.version)
            })
            .collect();
        let deps = if deps.is_empty() {
            none
        } else {
            deps.join("\n")
        };
        let size = format!(
            "{} · {}",
            preview.file_count,
            format_size(preview.total_bytes)
        );
        detail_pair(ui, &i18n.t("plugin-match-filters"), &filters, tokens);
        detail_pair(ui, &i18n.t("plugin-dependencies"), &deps, tokens);
        detail_pair(ui, &i18n.t("plugin-package-content"), &size, tokens);
        ui.add_space(tokens.spacing_md);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let confirm = format!("{} {}", icons::CHECK, i18n.t("plugin-confirm-install"));
                if primary_button(ui, &confirm, tokens).clicked() {
                    action = Some(InstallAction::Confirm);
                }
            });
            if subtle_button(ui, &i18n.t("plugin-cancel"), false, tokens).clicked() {
                action = Some(InstallAction::Cancel);
            }
        });
    });
    action
}

/// Bulleted permission list; shared by the install preview and plugin details.
pub(crate) fn permission_list(
    ui: &mut Ui,
    permissions: &Permissions,
    i18n: &I18n,
    tokens: &DesignTokens,
) {
    ui.label(RichText::new(i18n.t("plugin-permissions")).strong());
    ui.add_space(2.0);
    for (icon, text) in permission_lines(permissions, i18n) {
        ui.add(
            egui::Label::new(
                RichText::new(format!("{icon}  {text}"))
                    .size(12.5)
                    .color(tokens.text_primary),
            )
            .wrap(),
        );
    }
}

/// Muted label on the left, wrapped monospace value on the right.
pub(crate) fn detail_pair(ui: &mut Ui, label: &str, value: &str, tokens: &DesignTokens) {
    let width = (ui.available_width() * 0.3).clamp(72.0, 140.0);
    split_row(
        ui,
        width,
        12.0,
        20.0,
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.label(RichText::new(label).size(12.5).color(tokens.text_muted));
        },
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .monospace()
                        .size(12.0)
                        .color(tokens.text_primary),
                )
                .wrap(),
            );
        },
    );
    ui.add_space(2.0);
}

/// What the user asked the repository card to do this frame.
enum RepositoryAction {
    Add,
    Remove(usize),
    Check,
    CopyDownload(String),
}

fn show_repository_card(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let mut action = None;
    let busy = vm.plugin_page.is_busy();
    section_card(ui, tokens, |ui| {
        card_header(
            ui,
            &vm.i18n.t("plugin-repo-title"),
            Some(&vm.i18n.t("plugin-repo-desc")),
            tokens,
        );
        if let Some(url) = &vm.plugin_page.official_repository {
            ui.horizontal(|ui| {
                let badge = vm.i18n.t("plugin-repo-official");
                pill_badge(ui, &badge, tokens.accent, tokens.soft_tint(tokens.accent));
                ui.add(egui::Label::new(RichText::new(url).monospace().size(12.5)).truncate());
            });
            ui.add_space(6.0);
        }
        let remove = vm.i18n.t("plugin-repo-remove");
        for (idx, url) in vm.plugin_page.repositories.iter().enumerate() {
            let clicked = two_col_row(
                ui,
                80.0,
                |ui| {
                    ui.add(egui::Label::new(RichText::new(url).monospace().size(12.5)).truncate());
                },
                |ui| subtle_button(ui, &remove, false, tokens).clicked(),
            );
            if clicked {
                action = Some(RepositoryAction::Remove(idx));
            }
            ui.add_space(4.0);
        }
        if !vm.plugin_page.has_repositories() {
            ui.label(RichText::new(vm.i18n.t("plugin-repo-empty")).color(tokens.text_muted));
            ui.add_space(tokens.spacing_sm);
        }
        if repository_input(ui, vm, tokens) {
            action = Some(RepositoryAction::Add);
        }
        row_divider(ui, tokens);
        let can_check = !busy && vm.plugin_page.has_repositories();
        let check = two_col_row(
            ui,
            130.0,
            |ui| {
                title_block(
                    ui,
                    &vm.i18n.t("plugin-check-updates"),
                    None,
                    &vm.i18n.t("plugin-check-updates-desc"),
                    tokens,
                );
            },
            |ui| {
                ui.add_enabled_ui(can_check, |ui| {
                    let label = format!(
                        "{} {}",
                        icons::CLOUD_ARROW_DOWN,
                        vm.i18n.t("plugin-check-updates")
                    );
                    subtle_button(ui, &label, false, tokens).clicked()
                })
                .inner
            },
        );
        if check {
            action = Some(RepositoryAction::Check);
        }
        if let Some(copy) = update_results(ui, vm, tokens) {
            action = Some(RepositoryAction::CopyDownload(copy));
        }
    });
    match action {
        Some(RepositoryAction::Add) => vm.add_plugin_repository(),
        Some(RepositoryAction::Remove(idx)) => vm.remove_plugin_repository(idx),
        Some(RepositoryAction::Check) => vm.start_plugin_task(PluginTask::CheckUpdates),
        Some(RepositoryAction::CopyDownload(url)) => {
            ui.ctx().copy_text(url);
            vm.status_toast = Some(vm.i18n.t("mcp-copied"));
        }
        None => {}
    }
}

/// URL field with an "add" button; returns `true` when the user submits it.
fn repository_input(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) -> bool {
    let button_width = 84.0;
    let left_width = (ui.available_width() - button_width - 12.0).max(80.0);
    let hint = vm.i18n.t("plugin-repo-input");
    let add = format!("{} {}", icons::PLUS, vm.i18n.t("plugin-repo-add"));
    let page = &mut vm.plugin_page;
    let (submitted, clicked) = split_row(
        ui,
        left_width,
        12.0,
        28.0,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut page.repository_input)
                    .margin(Margin::symmetric(8, 5))
                    .hint_text(hint)
                    .desired_width(f32::INFINITY),
            );
            if edit.changed() {
                page.repository_error = None;
            }
            edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
        },
        |ui| subtle_button(ui, &add, false, tokens).clicked(),
    );
    if let Some(key) = vm.plugin_page.repository_error {
        ui.add_space(4.0);
        ui.label(
            RichText::new(vm.i18n.t(key))
                .size(12.5)
                .color(tokens.error_fg),
        );
    }
    let entered = !vm.plugin_page.repository_input.trim().is_empty();
    (submitted || clicked) && entered
}

/// Lists available updates; returns a download URL to copy, if one was clicked.
fn update_results(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) -> Option<String> {
    let updates = vm.plugin_page.updates.as_ref()?;
    ui.add_space(tokens.spacing_sm);
    if updates.is_empty() {
        ui.label(
            RichText::new(format!(
                "{} {}",
                icons::CHECK_CIRCLE,
                vm.i18n.t("plugin-up-to-date")
            ))
            .color(tokens.status_2xx),
        );
        return None;
    }
    let copy = format!("{} {}", icons::COPY, vm.i18n.t("plugin-copy-download"));
    let mut clicked = None;
    for update in updates {
        let name = vm
            .plugin(&update.id)
            .map_or_else(|| update.id.to_string(), |p| p.name.clone());
        let versions = format!("{} → {}", update.installed, update.available);
        let pressed = two_col_row(
            ui,
            140.0,
            |ui| {
                title_block(ui, &name, Some(&versions), "", tokens);
                ui.add(
                    egui::Label::new(
                        RichText::new(&update.download_url)
                            .monospace()
                            .size(11.5)
                            .color(tokens.text_muted),
                    )
                    .truncate(),
                );
            },
            |ui| subtle_button(ui, &copy, false, tokens).clicked(),
        );
        if pressed {
            clicked = Some(update.download_url.clone());
        }
        ui.add_space(4.0);
    }
    clicked
}
