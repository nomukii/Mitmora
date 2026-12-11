//! Toasts float at the top of every page; TLS handshake failures fold into one line.

use egui_kittest::Harness;
use mitmora_runtime::TlsFailureRecord;

use super::*;

fn failure(host: &str, timestamp: f64) -> TlsFailureRecord {
    TlsFailureRecord {
        host: host.into(),
        port: 443,
        sni: Some(host.into()),
        error: "received fatal alert: CertificateUnknown".into(),
        timestamp,
        ignored: false,
    }
}

#[test]
fn toasts_show_at_the_top_right_of_every_page_until_closed() {
    for page in [ActivePage::Flows, ActivePage::Capture, ActivePage::Settings] {
        for size in SIZES {
            let mut app = MitmoraApp::new(build_runtime(), Arc::new(NoopMcpController));
            app.vm.set_active_page(page);
            app.vm
                .notify_error("cannot chain the upstream proxy: address in use");
            let items = render_items(app, size);
            let toast = items
                .iter()
                .find(|item| item.text.contains("address in use"))
                .unwrap_or_else(|| panic!("{page:?} {size:?}: toast not shown"));
            assert!(
                toast.rect.top() < 160.0,
                "{page:?} {size:?}: {:?}",
                toast.rect
            );
            assert!(toast.rect.right() <= size.0 && toast.rect.left() >= size.0 / 2.0);
        }
    }

    let mut app = MitmoraApp::new(build_runtime(), Arc::new(NoopMcpController));
    app.vm.notify("copied");
    let close = app.vm.i18n.t("toast-close");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
    harness.run_steps(2);
    harness.get_by_label(egui_phosphor::regular::X).click();
    harness.run_steps(2);
    assert!(harness.state().vm.toasts.items().is_empty(), "{close}");
}

#[test]
fn tls_failures_fold_into_one_line_and_dismiss_all_at_once() {
    for size in SIZES {
        let mut app = MitmoraApp::new(build_runtime(), Arc::new(NoopMcpController));
        app.vm.tls_failures = (0..5)
            .map(|i| failure(&format!("host{i}.mitmora.com"), f64::from(i)))
            .collect();
        let t = |key: &str| app.vm.i18n.t(key);
        let (ignore, dismiss_all, details) = (
            t("tls-fail-ignore"),
            t("tls-fail-dismiss-all"),
            t("tls-fail-expand"),
        );
        let summary = app.vm.i18n.t_with("tls-fail-summary", &[("count", 5)]);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(size.0, size.1))
            .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
        harness.run_steps(2);

        // Collapsed: one summary line naming the latest host, no per-host buttons.
        let items = collect_items(&harness);
        let line = find(&items, &summary).rect;
        assert!(find_all(&items, &ignore).is_empty(), "{size:?}");
        let latest = items
            .iter()
            .find(|item| item.text.contains("host4.mitmora.com"))
            .expect("latest host");
        assert!((latest.rect.center().y - line.center().y).abs() < 8.0);
        assert!(find(&items, &dismiss_all).rect.right() <= size.0);

        // Expanded: every host with its own buttons.
        harness.get_by_label(&details).click();
        harness.run_steps(2);
        let items = collect_items(&harness);
        assert_eq!(find_all(&items, &ignore).len(), 5, "{size:?}");

        harness.get_by_label(&dismiss_all).click();
        harness.run_steps(2);
        assert!(harness.state().vm.active_tls_failures().is_empty());
        assert!(find_all(&collect_items(&harness), &summary).is_empty());
    }
}
