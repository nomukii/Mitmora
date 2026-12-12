//! Native Windows system tray icon and menu (FR-SYS-003, ADR-0009).
//!
//! Non-Windows platforms compile a no-op tray stub so Linux CI builds cleanly without GTK.

use std::sync::Arc;

use mitmora_ui::HostCommand;

/// Thread-safe callback invoked whenever the user interacts with the tray icon or menu.
pub(crate) type TrayCallback = Arc<dyn Fn(HostCommand) + Send + Sync>;

#[cfg(windows)]
mod imp {
    use std::sync::Arc;

    use mitmora_ui::HostCommand;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::TrayCallback;

    pub(crate) struct SystemTray {
        _tray: TrayIcon,
    }

    impl SystemTray {
        pub(crate) fn create(on_command: TrayCallback) -> anyhow::Result<Self> {
            let menu = Menu::new();
            let show_item = MenuItem::new("显示 Mitmora / Show", true, None);
            let proxy_item = MenuItem::new("切换系统代理 / Toggle System Proxy", true, None);
            let quit_item = MenuItem::new("退出 / Quit", true, None);

            let show_id = show_item.id().clone();
            let proxy_id = proxy_item.id().clone();
            let quit_id = quit_item.id().clone();

            menu.append(&show_item)?;
            menu.append(&proxy_item)?;
            menu.append(&PredefinedMenuItem::separator())?;
            menu.append(&quit_item)?;

            let on_menu = Arc::clone(&on_command);
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
                if ev.id == show_id {
                    on_menu(HostCommand::ShowWindow);
                } else if ev.id == proxy_id {
                    on_menu(HostCommand::ToggleSystemProxy);
                } else if ev.id == quit_id {
                    on_menu(HostCommand::Quit);
                }
            }));

            let on_click = Arc::clone(&on_command);
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } = ev
                {
                    on_click(HostCommand::ShowWindow);
                }
            }));

            let icon = mitmora_ui::app_icon();
            let tray = TrayIconBuilder::new()
                .with_tooltip("Mitmora")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_icon(Icon::from_rgba(icon.rgba, icon.width, icon.height)?)
                .build()?;

            Ok(Self { _tray: tray })
        }
    }

    impl Drop for SystemTray {
        fn drop(&mut self) {
            MenuEvent::set_event_handler(None::<fn(MenuEvent)>);
            TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::TrayCallback;

    #[expect(
        dead_code,
        reason = "there is no tray on this platform, so `create` always fails"
    )]
    pub(crate) struct SystemTray;

    impl SystemTray {
        /// There is no tray on this platform; failing keeps close-to-tray from hiding a
        /// window that nothing could bring back.
        pub(crate) fn create(_on_command: TrayCallback) -> anyhow::Result<Self> {
            anyhow::bail!("no system tray on this platform")
        }
    }
}

pub(crate) use imp::SystemTray;
