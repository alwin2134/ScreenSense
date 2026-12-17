use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

const TRAY_ICON_RGBA: &[u8] = include_bytes!("assets/tray-icon-32.rgba");

pub enum TrayAction {
    ToggleVisible,
    OpenDetails,
    TogglePaused,
    ResetStretch,
    ResetPosition,
    Quit,
}

pub struct TrayState {
    tray: TrayIcon,
    open_details_id: MenuId,
    toggle_visible_id: MenuId,
    toggle_paused_item: MenuItem,
    toggle_paused_id: MenuId,
    reset_stretch_id: MenuId,
    reset_position_id: MenuId,
    quit_id: MenuId,
}

impl TrayState {
    pub fn new(initially_paused: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let menu = Menu::new();
        let open_details = MenuItem::new("Open Insights", true, None);
        let toggle_visible = MenuItem::new("Show / Hide Widget", true, None);
        let pause_label = if initially_paused {
            "Resume Tracking"
        } else {
            "Pause Tracking"
        };
        let toggle_paused_item = MenuItem::new(pause_label, true, None);
        let reset_stretch = MenuItem::new("Reset Eye-Break Timer", true, None);
        let reset_position = MenuItem::new("Reset Widget Position", true, None);
        let quit = MenuItem::new("Quit ScreenSense", true, None);

        let open_details_id = open_details.id().clone();
        let toggle_visible_id = toggle_visible.id().clone();
        let toggle_paused_id = toggle_paused_item.id().clone();
        let reset_stretch_id = reset_stretch.id().clone();
        let reset_position_id = reset_position.id().clone();
        let quit_id = quit.id().clone();

        menu.append(&open_details)?;
        menu.append(&toggle_visible)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&toggle_paused_item)?;
        menu.append(&reset_stretch)?;
        menu.append(&reset_position)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        let icon = Icon::from_rgba(TRAY_ICON_RGBA.to_vec(), 32, 32)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("ScreenSense")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            tray,
            open_details_id,
            toggle_visible_id,
            toggle_paused_item,
            toggle_paused_id,
            reset_stretch_id,
            reset_position_id,
            quit_id,
        })
    }

    pub fn update_status(&self, tooltip: &str, paused: bool) {
        let _ = self.tray.set_tooltip(Some(tooltip));
        let label = if paused {
            "Resume Tracking"
        } else {
            "Pause Tracking"
        };
        self.toggle_paused_item.set_text(label);
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open_details_id {
                actions.push(TrayAction::OpenDetails);
            } else if event.id == self.toggle_visible_id {
                actions.push(TrayAction::ToggleVisible);
            } else if event.id == self.toggle_paused_id {
                actions.push(TrayAction::TogglePaused);
            } else if event.id == self.reset_stretch_id {
                actions.push(TrayAction::ResetStretch);
            } else if event.id == self.reset_position_id {
                actions.push(TrayAction::ResetPosition);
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
