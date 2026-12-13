use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    ToggleVisible,
    OpenDetails,
    Quit,
}

pub struct TrayState {
    _tray: TrayIcon,
    open_details_id: MenuId,
    toggle_visible_id: MenuId,
    quit_id: MenuId,
}

impl TrayState {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let menu = Menu::new();
        let open_details = MenuItem::new("Open Details", true, None);
        let toggle_visible = MenuItem::new("Show / Hide Widget", true, None);
        let quit = MenuItem::new("Quit", true, None);

        let open_details_id = open_details.id().clone();
        let toggle_visible_id = toggle_visible.id().clone();
        let quit_id = quit.id().clone();

        menu.append(&open_details)?;
        menu.append(&toggle_visible)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        let icon = build_tray_icon()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("ScreenSense")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            _tray: tray,
            open_details_id,
            toggle_visible_id,
            quit_id,
        })
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open_details_id {
                actions.push(TrayAction::OpenDetails);
            } else if event.id == self.toggle_visible_id {
                actions.push(TrayAction::ToggleVisible);
            } else if event.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = event
            {
                actions.push(TrayAction::ToggleVisible);
            }
        }

        actions
    }
}

/// Generates a crisp 32x32 procedural ring icon in teal/emerald.
fn build_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let center = (size as f32 - 1.0) / 2.0;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * size + x) * 4;

            if dist <= 13.5 && dist >= 7.5 {
                rgba[idx] = 52;
                rgba[idx + 1] = 211;
                rgba[idx + 2] = 153;
                rgba[idx + 3] = 255;
            } else if dist < 7.5 {
                rgba[idx] = 18;
                rgba[idx + 1] = 24;
                rgba[idx + 2] = 32;
                rgba[idx + 3] = 240;
            }
        }
    }

    Ok(Icon::from_rgba(rgba, size as u32, size as u32)?)
}
