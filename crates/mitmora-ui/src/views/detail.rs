//! Flow detail inspector: Overview, Request/Response (headers + syntax-highlighted
//! ContentView + interception/edit form), Cookies, Query, Timeline, Connection/TLS,
//! WebSocket/TCP messages and Diff (FR-VIEW-003/004/008/009/010, FR-ACT-001~004).

use egui::text::LayoutJob;
use egui::{FontId, RichText, ScrollArea, TextEdit, TextFormat, Ui};
use mitmora_model::{Flow, HttpFlow};
use mitmora_runtime::{ContentViewOutput, ExportFormat, FlowService};

use crate::extensions::{DetailTabId, UiActionId};
use crate::model::{AppViewModel, format_duration, format_size};
use crate::theme::DesignTokens;

/// Renders the right/bottom detail inspector for the currently selected flow.
pub(crate) fn show_detail(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let Some(flow) = vm.selected_flow_data() else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(vm.i18n.t("detail-empty")).color(tokens.text_muted));
        });
        return;
    };

    // Interception action banner when the selected flow is paused (FR-ACT-001).
    if let Flow::Http(http) = flow.as_ref()
        && http.intercepted
    {
        egui::Frame::new()
            .fill(tokens.warning_bg)
            .corner_radius(tokens.radius_sm as u8)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(vm.i18n.t("intercept-banner"))
                            .color(tokens.warning_fg)
                            .strong(),
                    );
                    if ui.button(vm.i18n.t("intercept-resume")).clicked() {
                        vm.resume_selected(vm.editing_selected);
                    }
                    if ui.button(vm.i18n.t("intercept-kill")).clicked() {
                        vm.kill_selected();
                    }
                });
            });
        ui.add_space(4.0);
    }

    // Detail action toolbar.
    ui.horizontal_wrapped(|ui| {
        if ui.button(vm.i18n.t("detail-replay")).clicked() {
            vm.dispatch_action(UiActionId::ReplayFlow);
        }
        if ui
            .selectable_label(vm.editing_selected, vm.i18n.t("detail-edit-replay"))
            .clicked()
        {
            vm.editing_selected = !vm.editing_selected;
        }
        if ui.button(vm.i18n.t("detail-duplicate")).clicked() {
            vm.dispatch_action(UiActionId::DuplicateFlow);
        }
        if vm.runtime().is_modified(flow.id()) && ui.button(vm.i18n.t("detail-revert")).clicked() {
            vm.dispatch_action(UiActionId::RevertFlow);
        }
        if ui.button(vm.i18n.t("detail-compare")).clicked() {
            vm.dispatch_action(UiActionId::PinForDiff);
        }
        ui.menu_button(vm.i18n.t("detail-copy-as"), |ui| {
            for &fmt in ExportFormat::ALL {
                if ui.button(fmt.id()).clicked() {
                    vm.dispatch_action(UiActionId::CopyAs(fmt));
                    if let Some(text) = &vm.last_exported {
                        ui.ctx().copy_text(text.clone());
                    }
                    ui.close();
                }
            }
        });
    });

    ui.separator();

    // Detail tabs.
    ui.horizontal_wrapped(|ui| {
        for &tab in DetailTabId::ALL {
            if ui
                .selectable_label(vm.detail_tab == tab, vm.i18n.t(tab.label_key()))
                .clicked()
            {
                vm.detail_tab = tab;
                if tab == DetailTabId::Diff {
                    vm.refresh_diff();
                }
            }
        }
    });

    ui.separator();

    ScrollArea::vertical().show(ui, |ui| match flow.as_ref() {
        Flow::Http(http) => show_http_detail(ui, vm, http, tokens),
        Flow::Tcp(tcp) => {
            ui.heading("TCP Flow");
            if let Some((h, p)) = &tcp.server_conn.address {
                ui.label(format!("Server: {h}:{p}"));
            }
            for msg in tcp.messages.iter() {
                let dir = if msg.from_client { "→" } else { "←" };
                ui.monospace(format!(
                    "{dir} [{} B] {}",
                    msg.content.len(),
                    String::from_utf8_lossy(&msg.content[..msg.content.len().min(256)])
                ));
            }
        }
        _ => {}
    });
}

fn show_http_detail(ui: &mut Ui, vm: &mut AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    match vm.detail_tab {
        DetailTabId::Overview => show_overview(ui, vm, http, tokens),
        DetailTabId::Request => show_message(ui, vm, http, false, tokens),
        DetailTabId::Response => show_message(ui, vm, http, true, tokens),
        DetailTabId::Cookies => show_cookies(ui, http, tokens),
        DetailTabId::Query => show_query(ui, http, tokens),
        DetailTabId::Timeline => show_timeline(ui, http, tokens),
        DetailTabId::Tls => show_tls(ui, http, tokens),
        DetailTabId::WebSocket => show_websocket(ui, http, tokens),
        DetailTabId::Diff => show_diff(ui, vm, tokens),
    }
}

fn show_overview(ui: &mut Ui, vm: &mut AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    egui::Grid::new("overview_grid")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label(RichText::new("URL").strong());
            ui.monospace(http.request.pretty_url());
            ui.end_row();

            ui.label(RichText::new("Method / Version").strong());
            ui.monospace(format!(
                "{} {}",
                http.request.method_str(),
                String::from_utf8_lossy(&http.request.http_version)
            ));
            ui.end_row();

            ui.label(RichText::new("Status").strong());
            if let Some(resp) = &http.response {
                ui.colored_label(
                    tokens.status_color(Some(resp.status_code)),
                    format!("{} {}", resp.status_code, resp.reason_str()),
                );
            } else if let Some(err) = &http.error {
                ui.colored_label(tokens.error_fg, &err.msg);
            } else {
                ui.label("Pending");
            }
            ui.end_row();

            ui.label(RichText::new("Sizes").strong());
            let resp_size = http.response.as_ref().map_or(0, |r| r.body.size());
            ui.label(format!(
                "Req {} / Resp {}",
                format_size(http.request.body.size()),
                format_size(resp_size)
            ));
            ui.end_row();

            ui.label(RichText::new(vm.i18n.t("detail-mark")).strong());
            let mark_changed = ui
                .add(TextEdit::singleline(&mut vm.draft.mark).desired_width(140.0))
                .lost_focus();
            ui.end_row();

            ui.label(RichText::new(vm.i18n.t("detail-comment")).strong());
            let comment_changed = ui
                .add(TextEdit::singleline(&mut vm.draft.comment).desired_width(320.0))
                .lost_focus();
            ui.end_row();

            if mark_changed || comment_changed {
                vm.save_mark_and_comment();
            }
        });
}

fn show_message(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    http: &HttpFlow,
    is_response: bool,
    tokens: &DesignTokens,
) {
    if vm.editing_selected || http.intercepted {
        show_message_editor(ui, vm, is_response);
        return;
    }

    let headers = if is_response {
        match &http.response {
            Some(resp) => &resp.headers,
            None => {
                ui.label(RichText::new("No response yet").color(tokens.text_muted));
                return;
            }
        }
    } else {
        &http.request.headers
    };

    ui.label(RichText::new(vm.i18n.t("detail-headers")).strong());
    egui::Grid::new(if is_response {
        "resp_headers"
    } else {
        "req_headers"
    })
    .num_columns(2)
    .striped(true)
    .show(ui, |ui| {
        for (k, v) in headers.iter() {
            ui.label(
                RichText::new(String::from_utf8_lossy(k).as_ref())
                    .color(tokens.tok_key)
                    .monospace(),
            );
            ui.label(RichText::new(String::from_utf8_lossy(v).as_ref()).monospace());
            ui.end_row();
        }
    });

    ui.add_space(8.0);

    // ContentView selector (FR-VIEW-004).
    let current_id = if is_response {
        vm.detail_cache.resp_view_id.clone()
    } else {
        vm.detail_cache.req_view_id.clone()
    };
    let mut chosen = current_id.clone();
    ui.horizontal(|ui| {
        ui.label(RichText::new(vm.i18n.t("detail-body")).strong());
        egui::ComboBox::from_id_salt(if is_response {
            "resp_view_combo"
        } else {
            "req_view_combo"
        })
        .selected_text(&chosen)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, "auto".into(), vm.i18n.t("detail-view-auto"));
            for info in &vm.content_views {
                ui.selectable_value(&mut chosen, info.id.clone(), &info.name);
            }
        });
    });
    if chosen != current_id {
        vm.set_content_view(is_response, chosen);
    }

    let rendered = if is_response {
        vm.detail_cache.resp_rendered.as_ref()
    } else {
        vm.detail_cache.req_rendered.as_ref()
    };
    if let Some((used_id, view)) = rendered {
        ui.label(
            RichText::new(format!("{} ({used_id})", view.description))
                .small()
                .color(tokens.text_muted),
        );
        show_highlighted_view(ui, view, tokens);
    }
}

fn show_message_editor(ui: &mut Ui, vm: &mut AppViewModel, is_response: bool) {
    if is_response {
        ui.horizontal(|ui| {
            ui.label("Status:");
            ui.add(TextEdit::singleline(&mut vm.draft.status_code).desired_width(80.0));
        });
        ui.label("Response Headers (Name: Value):");
        ui.add(
            TextEdit::multiline(&mut vm.draft.resp_headers)
                .code_editor()
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );
        ui.label("Response Body:");
        ui.add(
            TextEdit::multiline(&mut vm.draft.resp_body)
                .code_editor()
                .desired_rows(10)
                .desired_width(f32::INFINITY),
        );
    } else {
        ui.horizontal(|ui| {
            ui.label("Method:");
            ui.add(TextEdit::singleline(&mut vm.draft.method).desired_width(80.0));
            ui.label("URL:");
            ui.add(TextEdit::singleline(&mut vm.draft.url).desired_width(f32::INFINITY));
        });
        ui.label("Request Headers (Name: Value):");
        ui.add(
            TextEdit::multiline(&mut vm.draft.req_headers)
                .code_editor()
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );
        ui.label("Request Body:");
        ui.add(
            TextEdit::multiline(&mut vm.draft.req_body)
                .code_editor()
                .desired_rows(10)
                .desired_width(f32::INFINITY),
        );
    }
}

fn show_highlighted_view(ui: &mut Ui, view: &ContentViewOutput, tokens: &DesignTokens) {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(tokens.font_mono);
    for (idx, line) in view.lines.iter().take(2000).enumerate() {
        if idx > 0 {
            job.append(
                "\n",
                0.0,
                TextFormat::simple(font.clone(), tokens.text_primary),
            );
        }
        for span in &line.spans {
            job.append(
                &span.text,
                0.0,
                TextFormat::simple(font.clone(), tokens.token_color(span.kind)),
            );
        }
    }
    ui.label(job);
}

fn show_cookies(ui: &mut Ui, http: &HttpFlow, tokens: &DesignTokens) {
    let req_cookies = AppViewModel::parse_cookies(&http.request.headers, false);
    ui.label(RichText::new("Request Cookies").strong());
    show_kv_table(ui, "req_cookies", &req_cookies, tokens);

    if let Some(resp) = &http.response {
        ui.add_space(8.0);
        let resp_cookies = AppViewModel::parse_cookies(&resp.headers, true);
        ui.label(RichText::new("Response Set-Cookie").strong());
        show_kv_table(ui, "resp_cookies", &resp_cookies, tokens);
    }
}

fn show_query(ui: &mut Ui, http: &HttpFlow, tokens: &DesignTokens) {
    let path = String::from_utf8_lossy(&http.request.path);
    let params = AppViewModel::parse_query_params(&path);
    show_kv_table(ui, "query_params", &params, tokens);
}

fn show_kv_table(ui: &mut Ui, id: &str, items: &[(String, String)], tokens: &DesignTokens) {
    if items.is_empty() {
        ui.label(RichText::new("-").color(tokens.text_muted));
        return;
    }
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (k, v) in items {
                ui.label(RichText::new(k).color(tokens.tok_key).monospace());
                ui.monospace(v);
                ui.end_row();
            }
        });
}

fn show_timeline(ui: &mut Ui, http: &HttpFlow, tokens: &DesignTokens) {
    let ms = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(s), Some(e)) if e >= s => Some(((e - s) * 1000.0) as u64),
        _ => None,
    };
    let tcp_connect = ms(
        http.server_conn.timestamp_start,
        http.server_conn.timestamp_tcp_setup,
    );
    let tls_setup = ms(
        http.server_conn.timestamp_tcp_setup,
        http.server_conn
            .tls
            .as_ref()
            .and_then(|t| t.timestamp_tls_setup),
    );
    let ttfb = ms(
        http.request.timestamp_end,
        http.response.as_ref().and_then(|r| r.timestamp_start),
    );
    let total = ms(
        http.request.timestamp_start,
        http.response.as_ref().and_then(|r| r.timestamp_end),
    );
    let rows = [
        ("TCP Connect", tcp_connect),
        ("TLS Handshake", tls_setup),
        ("Wait (TTFB)", ttfb),
        ("Total", total),
    ];
    egui::Grid::new("timeline_grid")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (label, value) in rows {
                ui.label(RichText::new(label).strong());
                ui.label(RichText::new(format_duration(value)).color(tokens.accent));
                ui.end_row();
            }
        });
}

fn show_tls(ui: &mut Ui, http: &HttpFlow, tokens: &DesignTokens) {
    ui.label(RichText::new("Client Connection").strong());
    ui.monospace(format!("Peer: {}", http.client_conn.peername));
    if let Some(tls) = &http.client_conn.tls {
        ui.monospace(format!(
            "SNI: {:?}, Version: {:?}, Cipher: {:?}, ALPN: {:?}",
            tls.sni,
            tls.tls_version,
            tls.cipher,
            tls.alpn.as_deref().map(String::from_utf8_lossy)
        ));
        if !tls.cipher_list.is_empty() {
            ui.monospace(format!(
                "ClientHello ciphers ({}): {}",
                tls.cipher_list.len(),
                tls.cipher_list
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Server Connection").strong());
    if let Some((host, port)) = &http.server_conn.address {
        ui.monospace(format!("Address: {host}:{port}"));
    }
    if let Some(peer) = http.server_conn.peername {
        ui.monospace(format!("Resolved IP: {peer}"));
    }
    if let Some(tls) = &http.server_conn.tls {
        ui.monospace(format!(
            "SNI: {:?}, Version: {:?}, Cipher: {:?}",
            tls.sni, tls.tls_version, tls.cipher
        ));
    } else {
        ui.label(RichText::new("Plaintext upstream").color(tokens.text_muted));
    }
}

fn show_websocket(ui: &mut Ui, http: &HttpFlow, tokens: &DesignTokens) {
    let Some(ws) = &http.websocket else {
        ui.label(RichText::new("Not a WebSocket flow").color(tokens.text_muted));
        return;
    };
    ui.label(format!(
        "Messages: {} (omitted: {})",
        ws.messages.len(),
        ws.messages.omitted().messages
    ));
    ui.separator();
    for (idx, msg) in ws.messages.iter().enumerate() {
        let dir = if msg.from_client {
            "→ Client"
        } else {
            "← Server"
        };
        let color = if msg.from_client {
            tokens.accent
        } else {
            tokens.status_2xx
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color, format!("#{idx} {dir}"));
            ui.monospace(format!(
                "[{} B] {}",
                msg.content.len(),
                String::from_utf8_lossy(&msg.content[..msg.content.len().min(512)])
            ));
        });
    }
}

fn show_diff(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) {
    let Some(diff) = &vm.diff_result else {
        ui.label(
            RichText::new("Use 'Compare With…' on a flow, then select another flow to diff.")
                .color(tokens.text_muted),
        );
        return;
    };
    ui.monospace(format!("Left:  {}", diff.left_id));
    ui.monospace(format!("Right: {}", diff.right_id));
    if let Some((l, r)) = &diff.url {
        ui.colored_label(tokens.error_fg, format!("- URL: {l}"));
        ui.colored_label(tokens.status_2xx, format!("+ URL: {r}"));
    }
    if let Some((l, r)) = diff.status_code {
        ui.label(format!("Status: {l:?} → {r:?}"));
    }
    if !diff.response_headers.is_empty() {
        ui.label(RichText::new("Response Header Diff").strong());
        for h in &diff.response_headers {
            ui.monospace(format!("{}: {:?} → {:?}", h.name, h.left, h.right));
        }
    }
    if !diff.response_body_diff.is_empty() {
        ui.label(RichText::new("Response Body Diff").strong());
        for line in &diff.response_body_diff {
            let color = if line.starts_with('-') {
                tokens.error_fg
            } else {
                tokens.status_2xx
            };
            ui.colored_label(color, line);
        }
    }
}
