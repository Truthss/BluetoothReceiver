#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowWindow,
    HideWindow,
    Quit,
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
