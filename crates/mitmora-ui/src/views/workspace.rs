//! Single-column workspace pages reached from the activity bar: capture modes, plugins and
//! About (version and the manual update check).

use egui::{Color32, OpenUrl, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icons;
use mitmora_runtime::{ApplicationUpdate, PROJECT_URL};

use crate::icon::paint_brand_mark;
use crate::model::{APP_VERSION, ActivePage, AppViewModel, UpdateState};
use crate::theme::DesignTokens;
use crate::views::widgets::{
    card_header, centered_column, page_header, primary_button, section_card, subtle_button,
    two_col_row,
};
use crate::views::{capture, plugins};

/// Maximum width of the page column.
const COLUMN_WIDTH: f32 = 760.0;
/// Width reserved for the update button.
const UPDATE_BUTTON_WIDTH: f32 = 160.0;

/// Renders the active workspace page (no-op for pages with their own layout).
pub(crate) fn show_workspace_page(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let (id, title, description) = match vm.active_page {
        ActivePage::Capture => ("capture", "settings-capture", "settings-capture-desc"),
        ActivePage::Plugins => ("plugins", "settings-plugins", "settings-plugins-desc"),
        ActivePage::About => ("about", "nav-about", ""),
        ActivePage::Flows | ActivePage::Settings => return,
    };
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(28.0);
            centered_column(ui, COLUMN_WIDTH, 28.0, |ui| {
                let description = if description.is_empty() {
                    String::new()
                } else {
                    vm.i18n.t(description)
                };
                page_header(ui, &vm.i18n.t(title), &description, tokens);
                match vm.active_page {
                    ActivePage::Capture => capture::show_capture_cards(ui, vm, tokens),
                    ActivePage::Plugins => plugins::show_plugin_cards(ui, vm, tokens),
                    _ => show_about(ui, vm, tokens),
                }
                ui.add_space(28.0);
            });
        });
}

/// What the user clicked on the About page.
enum AboutAction {
    OpenProject,
    Check,
    OpenRelease(String),
}

fn show_about(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let identity = section_card(ui, tokens, |ui| identity_row(ui, vm, tokens));
    ui.add_space(tokens.spacing_md);
    let update = section_card(ui, tokens, |ui| {
        card_header(
            ui,
            &vm.i18n.t("about-updates"),
            Some(&vm.i18n.t("about-update-note")),
            tokens,
        );
        ui.add_space(tokens.spacing_sm);
        update_row(ui, vm, tokens)
    });
    match identity.or(update) {
        Some(AboutAction::OpenProject) => ui.ctx().open_url(OpenUrl::new_tab(PROJECT_URL)),
        Some(AboutAction::OpenRelease(url)) => ui.ctx().open_url(OpenUrl::new_tab(url)),
        Some(AboutAction::Check) => {
            vm.check_for_update();
            ui.ctx().request_repaint();
        }
        None => {}
    }
}

fn identity_row(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) -> Option<AboutAction> {
    two_col_row(
        ui,
        96.0,
        |ui| {
            ui.horizontal(|ui| {
                paint_brand_mark(ui, 40.0, tokens.accent);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Mitmora")
                            .size(18.0)
                            .strong()
                            .color(tokens.text_primary),
                    );
                    let version = vm.i18n.t_text("about-version", &[("version", APP_VERSION)]);
                    ui.label(RichText::new(version).color(tokens.text_muted));
                });
            });
        },
        |ui| {
            let label = format!("{} GitHub", icons::GITHUB_LOGO);
            subtle_button(ui, &label, false, tokens)
                .clicked()
                .then_some(AboutAction::OpenProject)
        },
    )
}

fn update_row(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) -> Option<AboutAction> {
    let about = &vm.about;
    two_col_row(
        ui,
        UPDATE_BUTTON_WIDTH,
        |ui| {
            if about.state == UpdateState::Checking {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(vm.i18n.t("update-checking")).color(tokens.text_muted));
                });
            } else if let Some((text, color)) = status_line(vm, tokens) {
                ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
            }
        },
        |ui| {
            if let Some(url) = about.release_url() {
                return primary_button(ui, &vm.i18n.t("update-open-release"), tokens)
                    .clicked()
                    .then(|| AboutAction::OpenRelease(url.to_owned()));
            }
            let key = match about.state {
                UpdateState::Failed(_) => "update-retry",
                _ => "update-check",
            };
            ui.add_enabled_ui(!about.pending(), |ui| {
                subtle_button(ui, &vm.i18n.t(key), false, tokens).clicked()
            })
            .inner
            .then_some(AboutAction::Check)
        },
    )
}

/// Icon-prefixed status text and its color, `None` before the first check.
fn status_line(vm: &AppViewModel, tokens: &DesignTokens) -> Option<(String, Color32)> {
    let t = |key| vm.i18n.t(key);
    Some(match &vm.about.state {
        UpdateState::Idle | UpdateState::Checking => return None,
        UpdateState::Finished(ApplicationUpdate::UpToDate) => (
            format!("{} {}", icons::CHECK_CIRCLE, t("update-current")),
            tokens.status_2xx,
        ),
        UpdateState::Finished(ApplicationUpdate::NoRelease) => {
            (t("update-no-release"), tokens.text_muted)
        }
        UpdateState::Finished(ApplicationUpdate::Available { version, .. }) => {
            let text = vm.i18n.t_text("update-available", &[("version", version)]);
            (format!("{} {text}", icons::ARROW_CIRCLE_UP), tokens.accent)
        }
        UpdateState::Failed(key) => (
            format!("{} {}", icons::WARNING_CIRCLE, t(key)),
            tokens.error_fg,
        ),
    })
}
