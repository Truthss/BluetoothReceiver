use eframe::egui;

use crate::control::ReceiverView;
use crate::domain::{DiagnosticSeverity, SessionState};
use crate::ui::copy;
use crate::ui::presentation::{
    ActionSet, FeedbackTone, PrimaryAction, PrimaryActionKind, UiActions, feedback_tone_for,
    primary_action_for, recommended_device_for, state_accent_token_name,
};
use crate::ui::theme::UiTheme;

const WIDE_LAYOUT_MIN_WIDTH: f32 = 620.0;
const CONNECTION_PANEL_WIDTH: f32 = 280.0;
const PANEL_GAP: f32 = 14.0;
const PANEL_MARGIN: i8 = 16;
const PANEL_RADIUS: u8 = 14;
const ACTION_BUTTON_SIZE: egui::Vec2 = egui::vec2(220.0, 40.0);
const SECONDARY_BUTTON_SIZE: egui::Vec2 = egui::vec2(96.0, 34.0);
const DEVICE_BUTTON_SIZE: egui::Vec2 = egui::vec2(88.0, 34.0);
const SECTION_TOP_SPACING: f32 = 14.0;

pub fn render_console(ui: &mut egui::Ui, view: &ReceiverView, tray_active: bool) -> UiActions {
    let theme = UiTheme::vercel_console();
    let mut actions = UiActions::default();

    egui::Frame::new()
        .fill(theme.canvas_soft.color())
        .inner_margin(egui::Margin::same(PANEL_MARGIN))
        .show(ui, |ui| {
            paint_shell_atmosphere(ui.painter(), ui.max_rect(), &theme);
            render_layout(ui, &theme, view, tray_active, &mut actions);
        });

    actions
}

fn render_layout(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    tray_active: bool,
    actions: &mut UiActions,
) {
    if ui.available_width() >= WIDE_LAYOUT_MIN_WIDTH {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(CONNECTION_PANEL_WIDTH, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| render_connection_panel(ui, theme, view, tray_active, actions),
            );
            ui.add_space(PANEL_GAP);
            ui.separator();
            ui.add_space(PANEL_GAP);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| render_device_workspace(ui, theme, view, actions),
            );
        });
    } else {
        render_connection_panel(ui, theme, view, tray_active, actions);
        ui.add_space(PANEL_GAP);
        render_device_workspace(ui, theme, view, actions);
    }
}

fn render_connection_panel(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    tray_active: bool,
    actions: &mut UiActions,
) {
    egui::Frame::new()
        .fill(theme.canvas.color())
        .stroke(egui::Stroke::new(1.0, theme.hairline.color()))
        .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            render_identity(ui, theme);
            ui.add_space(18.0);
            render_state_summary(ui, theme, view);
            ui.add_space(14.0);
            render_target_summary(ui, theme, view);
            ui.add_space(14.0);

            let primary = primary_action_for(view);
            if fixed_button(
                ui,
                theme,
                &primary.label,
                ButtonKind::Primary,
                primary.enabled,
                ACTION_BUTTON_SIZE,
            ) {
                apply_primary_action(&primary, actions);
            }

            ui.add_space(8.0);
            render_feedback_line(ui, theme, view, &primary);
            ui.add_space(12.0);
            render_secondary_actions(ui, theme, view, tray_active, actions);
        });
}

fn render_identity(ui: &mut egui::Ui, theme: &UiTheme) {
    ui.label(
        egui::RichText::new("LOCAL AUDIO SINK")
            .monospace()
            .size(11.0)
            .color(theme.mute.color()),
    );
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(copy::PRODUCT_NAME)
            .size(27.0)
            .strong()
            .color(theme.ink.color()),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Receive phone audio through this Windows PC.")
            .size(13.0)
            .color(theme.body.color()),
    );
}

fn render_state_summary(ui: &mut egui::Ui, theme: &UiTheme, view: &ReceiverView) {
    ui.horizontal(|ui| {
        status_dot(ui, theme, view.state);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(copy::STATUS_LABEL)
                    .monospace()
                    .size(11.0)
                    .color(theme.mute.color()),
            );
            ui.label(
                egui::RichText::new(view.state.label())
                    .size(20.0)
                    .strong()
                    .color(theme.ink.color()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            badge(ui, theme, copy::state_tone_label(view.state));
        });
    });
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(&view.status_text)
            .size(13.0)
            .color(theme.body.color()),
    );
}

fn render_target_summary(ui: &mut egui::Ui, theme: &UiTheme, view: &ReceiverView) {
    ui.label(
        egui::RichText::new("Recommended target")
            .monospace()
            .size(11.0)
            .color(theme.mute.color()),
    );
    ui.add_space(6.0);

    if let Some(recommended) = recommended_device_for(view) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&recommended.device.name)
                    .size(15.0)
                    .strong()
                    .color(theme.ink.color()),
            );
            badge(ui, theme, "Recommended");
        });
        ui.label(
            egui::RichText::new(if recommended.is_recent {
                "This paired device was used most recently."
            } else {
                "This paired device is available for one-click connection."
            })
            .size(12.0)
            .color(theme.body.color()),
        );
    } else {
        ui.label(
            egui::RichText::new("No paired device is ready yet. Refresh to scan again.")
                .size(12.0)
                .color(theme.body.color()),
        );
    }
}

fn render_feedback_line(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    primary: &PrimaryAction,
) {
    let tone = feedback_tone_for(view);
    let color = feedback_color(theme, tone);
    let text = primary
        .disabled_reason
        .map_or(view.status_text.as_str(), |reason| reason);

    ui.label(egui::RichText::new(text).size(12.0).color(color));
}

fn render_secondary_actions(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    tray_active: bool,
    actions: &mut UiActions,
) {
    let enabled = ActionSet::for_view(view, tray_active);
    ui.horizontal_wrapped(|ui| {
        actions.refresh_clicked =
            secondary_button(ui, theme, copy::ACTION_REFRESH, enabled.refresh_enabled);
        actions.retry_clicked =
            secondary_button(ui, theme, copy::ACTION_RETRY, enabled.retry_enabled);
        actions.disconnect_clicked = secondary_button(
            ui,
            theme,
            copy::ACTION_DISCONNECT,
            enabled.disconnect_enabled,
        );
        if enabled.hide_enabled {
            actions.hide_clicked = fixed_button(
                ui,
                theme,
                copy::ACTION_HIDE,
                ButtonKind::Ghost,
                true,
                SECONDARY_BUTTON_SIZE,
            );
        }
    });
}

fn render_device_workspace(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    actions: &mut UiActions,
) {
    ui.label(
        egui::RichText::new(copy::SECTION_DEVICES)
            .monospace()
            .size(11.0)
            .color(theme.mute.color()),
    );
    ui.add_space(8.0);

    if view.devices.is_empty() {
        ui.label(
            egui::RichText::new("No candidate devices yet. Refresh to scan paired phones.")
                .size(13.0)
                .color(theme.body.color()),
        );
        return;
    }

    let recommended_index = recommended_device_for(view).map(|item| item.index);
    for (index, device) in ordered_device_iter(view, recommended_index) {
        if render_device_row(ui, theme, view, device, recommended_index == Some(index)) {
            actions.connect_device_index = Some(index);
        }
        ui.add_space(8.0);
    }

    if !view.diagnostics.is_empty() {
        ui.add_space(SECTION_TOP_SPACING);
        ui.label(
            egui::RichText::new(copy::SECTION_DIAGNOSTICS)
                .monospace()
                .size(11.0)
                .color(theme.mute.color()),
        );
        ui.add_space(8.0);
        for entry in &view.diagnostics {
            render_diagnostic_entry(ui, theme, entry);
            ui.add_space(8.0);
        }
    }
}

fn ordered_device_iter<'a>(
    view: &'a ReceiverView,
    recommended_index: Option<usize>,
) -> Vec<(usize, &'a crate::domain::DeviceSummary)> {
    let mut devices = Vec::with_capacity(view.devices.len());
    if let Some(index) = recommended_index {
        if let Some(device) = view.devices.get(index) {
            devices.push((index, device));
        }
    }
    for (index, device) in view.devices.iter().enumerate() {
        if Some(index) != recommended_index {
            devices.push((index, device));
        }
    }
    devices
}

fn render_device_row(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    view: &ReceiverView,
    device: &crate::domain::DeviceSummary,
    is_recommended: bool,
) -> bool {
    let connect_enabled = view.state == SessionState::Ready && view.connection_actions_enabled;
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
                        egui::RichText::new(&device.name)
                            .size(14.0)
                            .strong()
                            .color(theme.ink.color()),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(device_marker_label(view, device, is_recommended))
                            .size(12.0)
                            .color(theme.body.color()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = if device.is_paired {
                        fixed_button(
                            ui,
                            theme,
                            copy::ACTION_CONNECT,
                            ButtonKind::Secondary,
                            connect_enabled,
                            DEVICE_BUTTON_SIZE,
                        )
                    } else {
                        badge(ui, theme, "Disabled");
                        false
                    };
                });
            });
        });
    ui.add_space(8.0);
    clicked
}

fn render_diagnostic_entry(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    entry: &crate::domain::DiagnosticEntry,
) {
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
}

fn apply_primary_action(action: &PrimaryAction, actions: &mut UiActions) {
    match action.kind {
        PrimaryActionKind::ConnectRecommended => {
            actions.connect_device_index = action.connect_device_index
        }
        PrimaryActionKind::Refresh => actions.refresh_clicked = true,
        PrimaryActionKind::Retry => actions.retry_clicked = true,
        PrimaryActionKind::Disconnect => actions.disconnect_clicked = true,
        PrimaryActionKind::None => {}
    }
}

fn secondary_button(ui: &mut egui::Ui, theme: &UiTheme, label: &str, enabled: bool) -> bool {
    fixed_button(
        ui,
        theme,
        label,
        ButtonKind::Secondary,
        enabled,
        SECONDARY_BUTTON_SIZE,
    )
}

fn fixed_button(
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
        ButtonKind::Primary => (
            if pressed {
                egui::Color32::BLACK
            } else {
                theme.ink.color()
            },
            egui::Stroke::new(
                1.0,
                if hovered {
                    theme.hairline_strong.color()
                } else {
                    theme.ink.color()
                },
            ),
            theme.on_primary.color(),
        ),
        ButtonKind::Secondary => (
            if hovered || pressed {
                theme.canvas_soft_2.color()
            } else {
                theme.canvas.color()
            },
            egui::Stroke::new(
                1.0,
                if hovered {
                    theme.hairline_strong.color()
                } else {
                    theme.hairline.color()
                },
            ),
            theme.ink.color(),
        ),
        ButtonKind::Ghost => (
            if hovered || pressed {
                theme.canvas.color()
            } else {
                theme.canvas_soft.color()
            },
            egui::Stroke::new(
                1.0,
                if hovered {
                    theme.hairline_strong.color()
                } else {
                    theme.hairline.color()
                },
            ),
            theme.body.color(),
        ),
    }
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

fn status_dot(ui: &mut egui::Ui, theme: &UiTheme, state: SessionState) {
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

fn feedback_color(theme: &UiTheme, tone: FeedbackTone) -> egui::Color32 {
    match tone {
        FeedbackTone::Neutral => theme.mute.color(),
        FeedbackTone::Pending => theme.warning.color(),
        FeedbackTone::Success => theme.gradient_develop_end.color(),
        FeedbackTone::Warning => theme.warning.color(),
        FeedbackTone::Error => theme.error.color(),
    }
}

fn device_marker_label(
    view: &ReceiverView,
    device: &crate::domain::DeviceSummary,
    is_recommended: bool,
) -> &'static str {
    if is_recommended {
        "Recommended"
    } else if view.recent_device_name.as_deref() == Some(device.name.as_str()) {
        "Recent"
    } else if device.is_paired {
        "Paired"
    } else {
        "Not paired"
    }
}

fn paint_shell_atmosphere(painter: &egui::Painter, rect: egui::Rect, theme: &UiTheme) {
    let top_rect = egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width(), 160.0));
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(top_rect.left_top(), theme.gradient_develop_start.alpha(22));
    mesh.colored_vertex(top_rect.right_top(), theme.gradient_preview_end.alpha(18));
    mesh.colored_vertex(top_rect.left_bottom(), theme.gradient_develop_end.alpha(10));
    mesh.colored_vertex(top_rect.right_bottom(), theme.gradient_ship_end.alpha(14));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    painter.circle_filled(
        top_rect.center_top() + egui::vec2(-90.0, 24.0),
        60.0,
        theme.gradient_preview_start.alpha(12),
    );
    painter.circle_filled(
        top_rect.center_top() + egui::vec2(105.0, 32.0),
        68.0,
        theme.gradient_ship_start.alpha(10),
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}
