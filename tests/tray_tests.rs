#[path = "../src/tray.rs"]
mod tray;

use tray::{TrayCommand, TrayMenuItem};

#[test]
fn tray_menu_items_map_to_commands() {
    assert_eq!(TrayMenuItem::Show.command(), TrayCommand::ShowWindow);
    assert_eq!(TrayMenuItem::Hide.command(), TrayCommand::HideWindow);
    assert_eq!(TrayMenuItem::Quit.command(), TrayCommand::Quit);
}

#[test]
fn tray_command_labels_are_stable() {
    assert_eq!(TrayCommand::ShowWindow.label(), "Show");
    assert_eq!(TrayCommand::HideWindow.label(), "Hide");
    assert_eq!(TrayCommand::Quit.label(), "Quit");
}
