//! Colors, spacing and fonts of the app, in one place.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Theme, vec2,
};

/// The node canvas and plot backgrounds, the darkest surface.
pub const CANVAS: Color32 = Color32::from_rgb(20, 22, 27);
pub const GRID: Color32 = Color32::from_rgb(31, 34, 41);
/// Side panels and bars.
pub const PANEL: Color32 = Color32::from_rgb(28, 31, 37);
/// Nodes and cards, which sit on top of a panel or the canvas.
pub const SURFACE: Color32 = Color32::from_rgb(37, 41, 49);
pub const BORDER: Color32 = Color32::from_rgb(52, 57, 67);
pub const TEXT: Color32 = Color32::from_rgb(214, 219, 228);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(138, 146, 160);
pub const ACCENT: Color32 = Color32::from_rgb(84, 156, 240);
pub const GOOD: Color32 = Color32::from_rgb(92, 194, 128);
pub const WARN: Color32 = Color32::from_rgb(232, 178, 76);
pub const BAD: Color32 = Color32::from_rgb(238, 104, 104);

const WIDGET: Color32 = Color32::from_rgb(48, 53, 63);
const WIDGET_HOVERED: Color32 = Color32::from_rgb(60, 66, 79);
const FIELD: Color32 = Color32::from_rgb(24, 27, 32);

/// Distinct colors for outputs, shared by wires and plot lines.
pub const SIGNALS: [Color32; 8] = [
    Color32::from_rgb(240, 173, 78),
    Color32::from_rgb(92, 168, 245),
    Color32::from_rgb(98, 201, 140),
    Color32::from_rgb(231, 111, 125),
    Color32::from_rgb(177, 138, 240),
    Color32::from_rgb(77, 201, 205),
    Color32::from_rgb(226, 214, 98),
    Color32::from_rgb(240, 142, 196),
];

/// Applies the look to the whole app. Call once at startup.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, 11.0, FontFamily::Proportional),
            (TextStyle::Body, 13.0, FontFamily::Proportional),
            (TextStyle::Button, 13.0, FontFamily::Proportional),
            (TextStyle::Heading, 16.0, FontFamily::Proportional),
            (TextStyle::Monospace, 12.5, FontFamily::Monospace),
        ]
        .into_iter()
        .map(|(text_style, size, family)| (text_style, FontId::new(size, family)))
        .collect();

        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        style.spacing.interact_size.y = 22.0;
        style.spacing.menu_margin = Margin::same(6);

        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL;
        visuals.window_fill = SURFACE;
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.menu_corner_radius = CornerRadius::same(6);
        visuals.extreme_bg_color = CANVAS;
        visuals.text_edit_bg_color = Some(FIELD);
        visuals.faint_bg_color = GRID;
        visuals.weak_text_color = Some(TEXT_WEAK);
        visuals.error_fg_color = BAD;
        visuals.warn_fg_color = WARN;
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, TEXT);

        let widgets = &mut visuals.widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(4);
            widget.fg_stroke = Stroke::new(1.0, TEXT);
            widget.expansion = 0.0;
        }
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        for (widget, fill) in [
            (&mut widgets.inactive, WIDGET),
            (&mut widgets.hovered, WIDGET_HOVERED),
            (&mut widgets.active, ACCENT.gamma_multiply(0.5)),
            (&mut widgets.open, WIDGET_HOVERED),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
        }
    });
}

/// A small caption above a group of controls.
pub fn caption(text: &str) -> egui::RichText {
    egui::RichText::new(text.to_uppercase())
        .small()
        .color(TEXT_WEAK)
}

/// A raised box, used for plots and plant dials.
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(CANVAS)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(6)
        .inner_margin(8)
}

/// The box of a dialog in the middle of the window.
pub fn dialog(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style).inner_margin(16)
}
