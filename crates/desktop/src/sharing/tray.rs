use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use tray_icon::{Icon, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

static RESTORE: AtomicBool = AtomicBool::new(false);

pub(super) struct HiddenWindow {
    _icon: TrayIcon,
}

impl HiddenWindow {
    pub(super) fn new(ctx: &egui::Context) -> Result<Self, Box<dyn std::error::Error>> {
        let image = crate::icons::app_icon();
        let icon = Icon::from_rgba(image.rgba, image.width, image.height)?;
        let repaint = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                request_restore(&repaint);
            }
        }));
        RESTORE.store(false, Ordering::Release);
        let tooltip = "PixelForge · MCP on · Click to restore";
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .with_tooltip(tooltip)
            .build()?;
        #[cfg(windows)]
        icon.set_tooltip(Some(tooltip))?;
        Ok(Self { _icon: icon })
    }

    pub(super) fn restore_requested(&self) -> bool {
        RESTORE.swap(false, Ordering::AcqRel)
    }
}

pub(super) fn request_restore(ctx: &egui::Context) {
    RESTORE.store(true, Ordering::Release);
    ctx.request_repaint();
}
