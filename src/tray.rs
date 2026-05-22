#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowWindow,
    HideWindow,
    Quit,
}

impl TrayCommand {
    pub fn label(self) -> &'static str {
        match self {
            Self::ShowWindow => "Show",
            Self::HideWindow => "Hide",
            Self::Quit => "Quit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayMenuItem {
    Show,
    Hide,
    Quit,
}

impl TrayMenuItem {
    pub fn command(self) -> TrayCommand {
        match self {
            Self::Show => TrayCommand::ShowWindow,
            Self::Hide => TrayCommand::HideWindow,
            Self::Quit => TrayCommand::Quit,
        }
    }
}

#[cfg(target_os = "windows")]
pub struct TrayRuntime {
    _tray_icon: tray_icon::TrayIcon,
}

#[cfg(target_os = "windows")]
impl TrayRuntime {
    pub fn new(
        sender: std::sync::mpsc::Sender<TrayCommand>,
        egui_ctx: eframe::egui::Context,
    ) -> Result<Self, String> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{Icon, TrayIconBuilder};

        let menu = Menu::new();
        let show = MenuItem::new("Show", true, None);
        let hide = MenuItem::new("Hide", true, None);
        let quit = MenuItem::new("Quit", true, None);
        menu.append(&show).map_err(|err| err.to_string())?;
        menu.append(&hide).map_err(|err| err.to_string())?;
        menu.append(&quit).map_err(|err| err.to_string())?;

        let show_id = show.id().clone();
        let hide_id = hide.id().clone();
        let quit_id = quit.id().clone();

        let icon = Icon::from_rgba(vec![0, 128, 96, 255], 1, 1).map_err(|err| err.to_string())?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("BluetoothReceiver")
            .with_icon(icon)
            .build()
            .map_err(|err| err.to_string())?;

        std::thread::spawn(move || {
            let receiver = MenuEvent::receiver();
            while let Ok(event) = receiver.recv() {
                let command = if event.id == show_id {
                    Some(TrayCommand::ShowWindow)
                } else if event.id == hide_id {
                    Some(TrayCommand::HideWindow)
                } else if event.id == quit_id {
                    Some(TrayCommand::Quit)
                } else {
                    None
                };

                if let Some(command) = command {
                    if sender.send(command).is_ok() {
                        egui_ctx.request_repaint();
                    }
                }
            }
        });

        Ok(Self {
            _tray_icon: tray_icon,
        })
    }
}
