//! Layout of the Flows page (FR-VIEW-001..003).

use egui::{Frame, Margin};

use crate::model::AppViewModel;
use crate::theme::DesignTokens;
use crate::views;

/// Smallest height of the detail panel below the flow table.
const DETAIL_MIN_HEIGHT: f32 = 180.0;

/// Flows workspace: toolbar on top, the selected flow's detail across the full width at
/// the bottom (resizable, or maximized over the list), the host list on the left and the
/// flow table in the center. Panels touch edge to edge, separated by hairlines only.
pub(crate) fn show_flows_page(ctx: &egui::Context, vm: &mut AppViewModel, tokens: &DesignTokens) {
    egui::TopBottomPanel::top("mitmora_toolbar")
        .frame(
            Frame::new()
                .fill(tokens.bg_surface)
                .inner_margin(Margin::symmetric(12, 10)),
        )
        .show(ctx, |ui| {
            views::toolbar::show_toolbar(ui, vm, tokens);
            views::notices::show_tls_failure_banner(ui, vm, tokens);
            views::system::show_upstream_banner(ui, vm, tokens);
        });

    let detail_frame = Frame::new()
        .fill(tokens.bg_canvas)
        .inner_margin(Margin::symmetric(14, 10));
    let has_detail = vm.selected_flow.is_some();
    if !has_detail {
        vm.detail_maximized = false;
    }
    if vm.detail_maximized {
        egui::CentralPanel::default()
            .frame(detail_frame)
            .show(ctx, |ui| views::detail::show_detail(ui, vm, tokens));
        return;
    }
    if has_detail {
        let height = ctx.content_rect().height();
        egui::TopBottomPanel::bottom("mitmora_detail_panel")
            .resizable(true)
            .default_height((height * 0.45).max(DETAIL_MIN_HEIGHT))
            .min_height(DETAIL_MIN_HEIGHT)
            .max_height((height * 0.8).max(DETAIL_MIN_HEIGHT))
            .frame(detail_frame)
            .show(ctx, |ui| views::detail::show_detail(ui, vm, tokens));
    }
    if !vm.rows.is_empty() {
        egui::SidePanel::left("mitmora_host_panel")
            .resizable(true)
            .default_width(220.0)
            .width_range(160.0..=380.0)
            .frame(
                Frame::new()
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(8, 8)),
            )
            .show(ctx, |ui| views::hosts::show_host_list(ui, vm, tokens));
    }
    egui::CentralPanel::default()
        .frame(Frame::new().fill(tokens.bg_surface).inner_margin(Margin {
            left: 8,
            right: 8,
            top: 4,
            bottom: 0,
        }))
        .show(ctx, |ui| {
            views::flow_table::show_flow_table(ui, vm, tokens);
        });
}
