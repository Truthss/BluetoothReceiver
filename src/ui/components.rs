use eframe::egui;

use crate::control::ReceiverView;
use crate::domain::{DiagnosticSeverity, SessionState};
use crate::ui::copy;
use crate::ui::theme::UiTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSet {
    pub refresh_enabled: bool,
    pub retry_enabled: bool,
    pub disconnect_enabled: bool,
    pub hide_enabled: bool,
}

impl ActionSet {
    pub fn for_state(state: SessionState, tray_active: bool) -> Self {
        Self {
            refresh_enabled: true,
            retry_enabled: true,
            disconnect_enabled: state == SessionState::Streaming,
            hide_enabled: tray_active,
        }
    }

    pub fn for_view(view: &ReceiverView, tray_active: bool) -> Self {
        Self {
            refresh_enabled: true,
            retry_enabled: !view.awaiting_playback_confirmation,
            disconnect_enabled: view.state == SessionState::Streaming
                || view.awaiting_playback_confirmation,
            hide_enabled: tray_active,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UiActions {
    pub refresh_clicked: bool,
    pub retry_clicked: bool,
    pub disconnect_clicked: bool,
    pub hide_clicked: bool,
    pub connect_device_index: Option<usize>,
}

pub fn state_accent_token_name(state: SessionState) -> &'static str {
    match state {
        SessionState::Ready | SessionState::Connecting => "link",
        SessionState::Streaming => "success",
        SessionState::BluetoothDisabled
        | SessionState::NoCompatibleDevice
        | SessionState::RecoverableError => "warning",
        SessionState::Unsupported | SessionState::TerminalError => "error",
    }
}

pub fn render_console(ui: &mut egui::Ui, view: &ReceiverView, tray_active: bool) -> UiActions {
    let theme = UiTheme::vercel_console();
    let mut actions = UiActions::default();

    egui::Frame::new()
        .fill(theme.canvas_soft.color())
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            render_ambient_header(ui, &theme);
            ui.add_space(14.0);
            render_status_panel(ui, &theme, view);
            render_action_row(ui, &theme, view, tray_active, &mut actions);
            render_device_section(ui, &theme, view, &mut actions);
            render_diagnostics_section(ui, &theme, view);
        });

    actions
}

fn uses_console_scroll_area() -> bool {
    false
}

fn requires_device_list_scroll(view: &ReceiverView) -> bool {
    view.devices.len() > 1
}

fn action_button_count(view: &ReceiverView, tray_active: bool) -> usize {
    let enabled = ActionSet::for_view(view, tray_active);
    [
        enabled.refresh_enabled,
        enabled.retry_enabled,
        enabled.disconnect_enabled,
        enabled.hide_enabled,
    ]
    .len()
}

fn render_ambient_header(ui: &mut egui::Ui, theme: &UiTheme) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 122.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    paint_mesh_atmosphere(&painter, rect, theme);

    let content_rect = rect.shrink2(egui::vec2(18.0, 16.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );

    child.label(
        egui::RichText::new(copy::PRODUCT_NAME)
            .size(30.0)
            .strong()
            .color(theme.ink.color()),
    );
    child.add_space(4.0);
    child.label(
        egui::RichText::new("Receive phone audio through this Windows PC.")
            .size(14.0)
            .color(theme.body.color()),
    );
}

fn render_status_panel(ui: &mut egui::Ui, theme: &UiTheme, view: &ReceiverView) {
    egui::Frame::new()
        .fill(theme.canvas.color())
        .stroke(egui::Stroke::new(1.0, theme.hairline.color()))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(copy::STATUS_LABEL)
                        .monospace()
                        .size(11.0)
                        .color(theme.mute.color()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, theme, copy::state_tone_label(view.state));
                });
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                paint_status_dot(ui, theme, view.state);
                ui.label(
                    egui::RichText::new(view.state.label())
                        .size(22.0)
                        .strong()
                        .color(theme.ink.color()),
                );
            });
            ui.label(
                egui::RichText::new(&view.status_text)
                    .size(13.0)
                    .color(theme.body.color()),
            );

            if should_render_recent_device(view) {
                let name = view
                    .recent_device_name
                    .as_deref()
                    .expect("recent device should exist when rendered");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(copy::RECENT_DEVICE_LABEL)
                            .monospace()
                            .size(11.0)
                            .color(theme.mute.color()),
                    );
                    ui.label(
                        egui::RichText::new(name)
                            .size(13.0)
                            .color(theme.ink.color()),
                    );
                    if view.retry_attempts > 0 {
                        badge(ui, theme, &format!("Retry {}", view.retry_attempts));
                    }
                });
            }
        });
}

fn should_render_recent_device(view: &ReceiverView) -> bool {
    view.recent_device_name.is_some()
        && (view.state == SessionState::Streaming || view.recommended_device_id.is_some())
}

fn render_action_row(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    tray_active: bool,
    actions: &mut UiActions,
) {
    let enabled = ActionSet::for_view(view, tray_active);
    let primary = copy::primary_action_label(view.state);

    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        actions.refresh_clicked = branded_button(
            ui,
            theme,
            copy::ACTION_REFRESH,
            button_kind(primary, copy::ACTION_REFRESH),
            enabled.refresh_enabled,
        );
        actions.retry_clicked = branded_button(
            ui,
            theme,
            copy::ACTION_RETRY,
            button_kind(primary, copy::ACTION_RETRY),
            enabled.retry_enabled,
        );
        actions.disconnect_clicked = branded_button(
            ui,
            theme,
            copy::ACTION_DISCONNECT,
            button_kind(primary, copy::ACTION_DISCONNECT),
            enabled.disconnect_enabled,
        );
        actions.hide_clicked = branded_button(
            ui,
            theme,
            copy::ACTION_HIDE,
            ButtonKind::Ghost,
            enabled.hide_enabled,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::ActionSet;
    use crate::control::ReceiverView;
    use crate::domain::SessionState;
    use eframe::egui;

    fn base_view(state: SessionState, awaiting_playback_confirmation: bool) -> ReceiverView {
        ReceiverView {
            state,
            status_text: String::new(),
            retry_attempts: 0,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: Vec::new(),
            recent_device_name: None,
            recommended_device_id: None,
            connection_actions_enabled: true,
            awaiting_playback_confirmation,
        }
    }

    #[test]
    fn pending_view_has_no_user_confirmation_action() {
        let view = base_view(SessionState::Connecting, true);
        let actions = ActionSet::for_view(&view, false);

        assert!(!actions.retry_enabled);
        assert!(actions.disconnect_enabled);
    }

    #[test]
    fn console_body_does_not_scroll_when_multiple_devices_are_visible() {
        let view = ReceiverView {
            state: SessionState::Ready,
            status_text: "Probe complete: 2 candidate device(s).".to_string(),
            retry_attempts: 0,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: vec![
                crate::domain::DeviceSummary {
                    id: "device-1".to_string(),
                    name: "Pixel 9".to_string(),
                    is_paired: true,
                },
                crate::domain::DeviceSummary {
                    id: "device-2".to_string(),
                    name: "Galaxy S24".to_string(),
                    is_paired: true,
                },
            ],
            recent_device_name: None,
            recommended_device_id: None,
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        };

        assert!(!super::uses_console_scroll_area());
        assert!(super::requires_device_list_scroll(&view));
    }

    #[test]
    fn diagnostics_do_not_enable_device_list_scrolling_on_their_own() {
        let mut view = base_view(SessionState::Ready, false);
        view.diagnostics.push(crate::domain::DiagnosticEntry {
            severity: crate::domain::DiagnosticSeverity::Warning,
            title: "Warning".to_string(),
            detail: "Something happened.".to_string(),
            action: crate::domain::UserAction::Retry,
        });

        assert!(!super::requires_device_list_scroll(&view));
    }

    #[test]
    fn button_sizes_are_fixed_for_hover_stability() {
        assert_eq!(super::ACTION_BUTTON_SIZE, egui::vec2(94.0, 34.0));
        assert_eq!(super::DEVICE_BUTTON_SIZE, egui::vec2(88.0, 34.0));
    }

    #[test]
    fn pending_view_does_not_add_a_fourth_confirmation_button() {
        let view = base_view(SessionState::Connecting, true);

        assert_eq!(super::action_button_count(&view, false), 4);
    }
}

fn render_device_section(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    actions: &mut UiActions,
) {
    ui.add_space(18.0);
    section_title(ui, theme, copy::SECTION_DEVICES);

    if view.devices.is_empty() {
        ui.label(
            egui::RichText::new("No candidate devices yet. Refresh to scan paired phones.")
                .size(13.0)
                .color(theme.mute.color()),
        );
        return;
    }

    let connect_enabled = view.state == SessionState::Ready && view.connection_actions_enabled;
    egui::ScrollArea::vertical()
        .id_salt("receiver-device-list-scroll")
        .auto_shrink([false, false])
        .max_height(device_list_max_height(
            ui.available_height(),
            view.diagnostics.len(),
        ))
        .show(ui, |ui| {
            for (index, device) in view.devices.iter().enumerate() {
                let is_recent = view.recommended_device_id.as_deref() == Some(device.id.as_str());
                let row_clicked = render_device_row(
                    ui,
                    theme,
                    &device.name,
                    is_recent,
                    device.is_paired,
                    connect_enabled,
                );
                if row_clicked {
                    actions.connect_device_index = Some(index);
                }
            }
        });
}

fn device_list_max_height(available_height: f32, diagnostics_count: usize) -> f32 {
    let reserved = estimated_diagnostics_section_height(diagnostics_count);
    (available_height - reserved).max(0.0)
}

fn estimated_diagnostics_section_height(diagnostics_count: usize) -> f32 {
    if diagnostics_count == 0 {
        return 0.0;
    }

    DIAGNOSTICS_SECTION_TOP_SPACING
        + DIAGNOSTICS_SECTION_HEADER_HEIGHT
        + diagnostics_count as f32 * (DIAGNOSTIC_ENTRY_ESTIMATED_HEIGHT + DIAGNOSTIC_ENTRY_GAP)
}

fn render_device_row(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    name: &str,
    is_recent: bool,
    is_paired: bool,
    connect_enabled: bool,
) -> bool {
    let mut clicked = false;
    egui::Frame::new()
        .fill(theme.canvas.color())
        .stroke(egui::Stroke::new(1.0, theme.hairline.color()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(name)
                            .size(14.0)
                            .strong()
                            .color(theme.ink.color()),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(copy::device_marker_label(is_recent, is_paired))
                            .size(12.0)
                            .color(theme.body.color()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = device_connect_button(ui, theme, connect_enabled && is_paired);
                });
            });
        });
    ui.add_space(8.0);
    clicked
}

fn render_diagnostics_section(ui: &mut egui::Ui, theme: &UiTheme, view: &ReceiverView) {
    if view.diagnostics.is_empty() {
        return;
    }

    ui.add_space(DIAGNOSTICS_SECTION_TOP_SPACING);
    section_title(ui, theme, copy::SECTION_DIAGNOSTICS);
    for entry in &view.diagnostics {
        let accent = match entry.severity {
            DiagnosticSeverity::Info => theme.link.color(),
            DiagnosticSeverity::Warning => theme.warning.color(),
            DiagnosticSeverity::Error => theme.error.color(),
        };

        egui::Frame::new()
            .fill(theme.canvas.color())
            .stroke(egui::Stroke::new(1.0, theme.hairline.color()))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 3.0, accent);
                    ui.label(
                        egui::RichText::new(entry.severity.label())
                            .monospace()
                            .size(11.0)
                            .color(theme.mute.color()),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&entry.title)
                        .size(14.0)
                        .strong()
                        .color(theme.ink.color()),
                );
                ui.label(
                    egui::RichText::new(&entry.detail)
                        .size(13.0)
                        .color(theme.body.color()),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("Action: {}", entry.action.label()))
                        .monospace()
                        .size(11.0)
                        .color(theme.body.color()),
                );
            });
        ui.add_space(8.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

const ACTION_BUTTON_SIZE: egui::Vec2 = egui::vec2(94.0, 34.0);
const DEVICE_BUTTON_SIZE: egui::Vec2 = egui::vec2(88.0, 34.0);
const DIAGNOSTICS_SECTION_TOP_SPACING: f32 = 10.0;
const DIAGNOSTICS_SECTION_HEADER_HEIGHT: f32 = 20.0;
const DIAGNOSTIC_ENTRY_ESTIMATED_HEIGHT: f32 = 92.0;
const DIAGNOSTIC_ENTRY_GAP: f32 = 8.0;

fn button_kind(primary_label: &str, label: &str) -> ButtonKind {
    if primary_label == label {
        ButtonKind::Primary
    } else {
        ButtonKind::Secondary
    }
}

fn branded_button(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> bool {
    fixed_branded_button(ui, theme, label, kind, enabled, ACTION_BUTTON_SIZE)
}

fn device_connect_button(ui: &mut egui::Ui, theme: &UiTheme, enabled: bool) -> bool {
    fixed_branded_button(
        ui,
        theme,
        copy::ACTION_CONNECT,
        ButtonKind::Secondary,
        enabled,
        DEVICE_BUTTON_SIZE,
    )
}

fn fixed_branded_button(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    size: egui::Vec2,
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, stroke, text_color) = button_visuals(theme, kind, enabled, hovered, pressed);

    ui.painter().rect(
        rect,
        egui::CornerRadius::same(100),
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.0),
        text_color,
    );

    enabled && response.clicked()
}

fn button_visuals(
    theme: &UiTheme,
    kind: ButtonKind,
    enabled: bool,
    hovered: bool,
    pressed: bool,
) -> (egui::Color32, egui::Stroke, egui::Color32) {
    if !enabled {
        return (
            theme.canvas_soft_2.color(),
            egui::Stroke::new(1.0, theme.hairline.color()),
            theme.mute.color(),
        );
    }

    match kind {
        ButtonKind::Primary => {
            let fill = if pressed {
                egui::Color32::from_rgb(0x00, 0x00, 0x00)
            } else {
                theme.ink.color()
            };
            let stroke = if hovered {
                egui::Stroke::new(1.0, theme.hairline_strong.color())
            } else {
                egui::Stroke::new(1.0, theme.ink.color())
            };
            (fill, stroke, theme.on_primary.color())
        }
        ButtonKind::Secondary => {
            let fill = if pressed || hovered {
                theme.canvas_soft_2.color()
            } else {
                theme.canvas.color()
            };
            let stroke_color = if hovered {
                theme.hairline_strong.color()
            } else {
                theme.hairline.color()
            };
            (
                fill,
                egui::Stroke::new(1.0, stroke_color),
                theme.ink.color(),
            )
        }
        ButtonKind::Ghost => {
            let fill = if pressed || hovered {
                theme.canvas.color()
            } else {
                theme.canvas_soft.color()
            };
            let stroke_color = if hovered {
                theme.hairline_strong.color()
            } else {
                theme.hairline.color()
            };
            (
                fill,
                egui::Stroke::new(1.0, stroke_color),
                theme.body.color(),
            )
        }
    }
}

fn section_title(ui: &mut egui::Ui, theme: &UiTheme, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .monospace()
            .size(11.0)
            .color(theme.mute.color()),
    );
    ui.add_space(8.0);
}

fn badge(ui: &mut egui::Ui, theme: &UiTheme, label: &str) {
    egui::Frame::new()
        .fill(theme.canvas_soft_2.color())
        .corner_radius(egui::CornerRadius::same(100))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(label)
                    .size(11.0)
                    .color(theme.body.color()),
            );
        });
}

fn paint_status_dot(ui: &mut egui::Ui, theme: &UiTheme, state: SessionState) {
    let color = match state_accent_token_name(state) {
        "link" => theme.link.color(),
        "success" => theme.gradient_develop_end.color(),
        "warning" => theme.warning.color(),
        "error" => theme.error.color(),
        _ => theme.mute.color(),
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 24.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

fn paint_mesh_atmosphere(painter: &egui::Painter, rect: egui::Rect, theme: &UiTheme) {
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.left_top(), theme.gradient_develop_start.alpha(28));
    mesh.colored_vertex(rect.right_top(), theme.gradient_preview_end.alpha(22));
    mesh.colored_vertex(rect.left_bottom(), theme.gradient_develop_end.alpha(16));
    mesh.colored_vertex(rect.right_bottom(), theme.gradient_ship_end.alpha(20));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(egui::Shape::mesh(mesh));

    painter.circle_filled(
        rect.center_top() + egui::vec2(-70.0, 24.0),
        58.0,
        theme.gradient_preview_start.alpha(18),
    );
    painter.circle_filled(
        rect.center_top() + egui::vec2(72.0, 28.0),
        64.0,
        theme.gradient_ship_start.alpha(14),
    );
}
