use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbToken {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbToken {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn color(self) -> egui::Color32 {
        egui::Color32::from_rgb(self.r, self.g, self.b)
    }

    pub fn alpha(self, alpha: u8) -> egui::Color32 {
        egui::Color32::from_rgba_premultiplied(self.r, self.g, self.b, alpha)
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiTheme {
    pub ink: RgbToken,
    pub canvas: RgbToken,
    pub canvas_soft: RgbToken,
    pub canvas_soft_2: RgbToken,
    pub hairline: RgbToken,
    pub hairline_strong: RgbToken,
    pub body: RgbToken,
    pub mute: RgbToken,
    pub on_primary: RgbToken,
    pub link: RgbToken,
    pub error: RgbToken,
    pub warning: RgbToken,
    pub gradient_develop_start: RgbToken,
    pub gradient_develop_end: RgbToken,
    pub gradient_preview_start: RgbToken,
    pub gradient_preview_end: RgbToken,
    pub gradient_ship_start: RgbToken,
    pub gradient_ship_end: RgbToken,
}

impl UiTheme {
    pub const fn vercel_console() -> Self {
        Self {
            ink: RgbToken::new(0x17, 0x17, 0x17),
            canvas: RgbToken::new(0xff, 0xff, 0xff),
            canvas_soft: RgbToken::new(0xfa, 0xfa, 0xfa),
            canvas_soft_2: RgbToken::new(0xf5, 0xf5, 0xf5),
            hairline: RgbToken::new(0xeb, 0xeb, 0xeb),
            hairline_strong: RgbToken::new(0xa1, 0xa1, 0xa1),
            body: RgbToken::new(0x4d, 0x4d, 0x4d),
            mute: RgbToken::new(0x88, 0x88, 0x88),
            on_primary: RgbToken::new(0xff, 0xff, 0xff),
            link: RgbToken::new(0x00, 0x70, 0xf3),
            error: RgbToken::new(0xee, 0x00, 0x00),
            warning: RgbToken::new(0xf5, 0xa6, 0x23),
            gradient_develop_start: RgbToken::new(0x00, 0x7c, 0xf0),
            gradient_develop_end: RgbToken::new(0x00, 0xdf, 0xd8),
            gradient_preview_start: RgbToken::new(0x79, 0x28, 0xca),
            gradient_preview_end: RgbToken::new(0xff, 0x00, 0x80),
            gradient_ship_start: RgbToken::new(0xff, 0x4d, 0x4d),
            gradient_ship_end: RgbToken::new(0xf9, 0xcb, 0x28),
        }
    }
}

pub fn install_visual_theme(ctx: &egui::Context) {
    let theme = UiTheme::vercel_console();
    let mut style = (*ctx.global_style()).clone();

    style.visuals = egui::Visuals::light();
    style.visuals.window_fill = theme.canvas_soft.color();
    style.visuals.panel_fill = theme.canvas_soft.color();
    style.visuals.extreme_bg_color = theme.canvas.color();
    style.visuals.faint_bg_color = theme.canvas_soft_2.color();
    style.visuals.widgets.noninteractive.bg_fill = theme.canvas_soft.color();
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, theme.ink.color());
    style.visuals.widgets.inactive.bg_fill = theme.canvas.color();
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, theme.body.color());
    style.visuals.widgets.hovered.bg_fill = theme.canvas_soft_2.color();
    style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, theme.ink.color());
    style.visuals.widgets.active.bg_fill = theme.ink.color();
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, theme.on_primary.color());
    style.visuals.window_corner_radius = egui::CornerRadius::same(12);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(8);
    style.visuals.selection.bg_fill = theme.link.alpha(32);
    style.visuals.selection.stroke = egui::Stroke::new(1.0, theme.link.color());

    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(16);

    ctx.set_global_style(style);
}
