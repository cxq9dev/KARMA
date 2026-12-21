//! Dark-obsidian + KARMA-turquoise visual theme, vector brand emblem, and reusable UI widgets.

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, Visuals,
};

// Design tokens matching KARMA DX12 dark-obsidian + turquoise palette.
pub const BG_APP: Color32 = Color32::from_rgb(0x0D, 0x11, 0x17);
pub const BG_HEADER: Color32 = Color32::from_rgb(0x10, 0x15, 0x1D);
pub const BG_CARD: Color32 = Color32::from_rgb(0x16, 0x1B, 0x22);
pub const BG_CARD_ALT: Color32 = Color32::from_rgb(0x1B, 0x22, 0x2C);
pub const BG_SELECTED: Color32 = Color32::from_rgb(0x13, 0x2A, 0x31);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x0B, 0x0F, 0x15);

pub const BORDER: Color32 = Color32::from_rgb(0x21, 0x26, 0x2D);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x30, 0x38, 0x44);

pub const ACCENT: Color32 = Color32::from_rgb(0x24, 0xE5, 0xDC);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x14, 0xC8, 0xBF);
pub const ACCENT_DARK_TEXT: Color32 = Color32::from_rgb(0x07, 0x16, 0x18);
pub const ACCENT_SOFT_BG: Color32 = Color32::from_rgb(0x11, 0x2E, 0x32);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xE6, 0xED, 0xF3);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xAD, 0xB8, 0xC6);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8B, 0x94, 0x9E);

pub const STATUS_GREEN: Color32 = Color32::from_rgb(0x3F, 0xB9, 0x50);
pub const STATUS_AMBER: Color32 = Color32::from_rgb(0xE3, 0xB3, 0x41);
pub const STATUS_RED: Color32 = Color32::from_rgb(0xF8, 0x51, 0x49);
pub const BADGE_LUA_FG: Color32 = Color32::from_rgb(0xC2, 0x97, 0xFF);
pub const BADGE_LUA_BG: Color32 = Color32::from_rgb(0x25, 0x1C, 0x3A);
pub const BADGE_PW_BG: Color32 = Color32::from_rgb(0x33, 0x28, 0x12);
pub const BADGE_PUBLIC_BG: Color32 = Color32::from_rgb(0x13, 0x2B, 0x1E);
pub const BADGE_DED_BG: Color32 = Color32::from_rgb(0x11, 0x2D, 0x33);

/// Applies the dark-obsidian + KARMA-turquoise theme to an `egui::Context`.
pub fn apply_karma_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_APP;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_CARD_ALT;
    visuals.code_bg_color = BG_INPUT;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = ACCENT_SOFT_BG;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.weak_bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x22, 0x2B, 0x37);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x22, 0x2B, 0x37);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = ACCENT_SOFT_BG;
    visuals.widgets.active.weak_bg_fill = ACCENT_SOFT_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.text_edit_width = 240.0;
    ctx.set_style(style);
}

/// Draws the vector KARMA Online turquoise globe + palm emblem cleanly inside `size x size`.
pub fn draw_brand_emblem(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.45;

    // Soft outer glow disc
    p.circle_filled(c, r + 2.0, Color32::from_rgba_unmultiplied(0x24, 0xE5, 0xDC, 24));
    p.circle_filled(c, r, ACCENT_SOFT_BG);
    p.circle_stroke(c, r, Stroke::new(1.8_f32, ACCENT));

    // Globe equator & meridians
    let grid_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x24, 0xE5, 0xDC, 95));
    p.line_segment([Pos2::new(c.x - r * 0.88, c.y), Pos2::new(c.x + r * 0.88, c.y)], grid_stroke);
    p.line_segment(
        [Pos2::new(c.x - r * 0.72, c.y - r * 0.42), Pos2::new(c.x + r * 0.72, c.y - r * 0.42)],
        grid_stroke,
    );
    p.line_segment(
        [Pos2::new(c.x - r * 0.72, c.y + r * 0.42), Pos2::new(c.x + r * 0.72, c.y + r * 0.42)],
        grid_stroke,
    );

    // Stylized coastal palm trunk + 4 fronds in crisp turquoise
    let trunk_base = Pos2::new(c.x - r * 0.08, c.y + r * 0.62);
    let trunk_mid = Pos2::new(c.x + r * 0.04, c.y + r * 0.14);
    let crown = Pos2::new(c.x + r * 0.02, c.y - r * 0.24);
    p.line_segment([trunk_base, trunk_mid], Stroke::new(2.4_f32, ACCENT));
    p.line_segment([trunk_mid, crown], Stroke::new(2.0_f32, ACCENT));

    let frond_stroke = Stroke::new(1.9_f32, TEXT_PRIMARY);
    let fronds = [
        Pos2::new(crown.x - r * 0.56, crown.y - r * 0.14),
        Pos2::new(crown.x - r * 0.44, crown.y + r * 0.22),
        Pos2::new(crown.x + r * 0.56, crown.y - r * 0.10),
        Pos2::new(crown.x + r * 0.44, crown.y + r * 0.24),
        Pos2::new(crown.x + r * 0.06, crown.y - r * 0.48),
    ];
    for tip in fronds {
        p.line_segment([crown, tip], frond_stroke);
    }
    p.circle_filled(crown, 2.0, ACCENT);
}

/// Renders a crisp rounded pill badge (e.g. `dedicated`, `Lua`, `password`, `public`, `v4.2.0`).
pub fn badge_pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let pad = Vec2::new(7.0, 2.5);
    let size = galley.size() + pad * 2.0;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let rounding = CornerRadius::same((size.y * 0.5).round() as u8);
    ui.painter().rect(
        rect,
        rounding,
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    ui.painter().galley(rect.min + pad, galley, fg);
}

/// Renders a high-contrast primary KARMA-turquoise CTA button (centered text).
pub fn accent_button(ui: &mut Ui, label: &str, min_size: Vec2) -> Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .color(ACCENT_DARK_TEXT)
            .strong()
            .size(13.0),
    )
    .fill(ACCENT)
    .stroke(Stroke::new(1.0_f32, ACCENT_HOVER))
    .corner_radius(CornerRadius::same(6));
    ui.add_sized(min_size, btn)
}

/// Renders a dark secondary button with subtle border (centered text).
pub fn secondary_button(ui: &mut Ui, label: &str, min_size: Vec2) -> Response {
    let btn = egui::Button::new(RichText::new(label).color(TEXT_PRIMARY).size(12.5))
        .fill(BG_CARD_ALT)
        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
        .corner_radius(CornerRadius::same(6));
    ui.add_sized(min_size, btn)
}

/// Renders a pill-shaped filter toggle button (`All (5)`, `Dedicated (4)`, etc.).
pub fn filter_pill_button(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let (bg, fg, border) = if selected {
        (ACCENT_SOFT_BG, ACCENT, ACCENT)
    } else {
        (BG_CARD, TEXT_SECONDARY, BORDER)
    };
    let btn = egui::Button::new(RichText::new(label).color(fg).size(12.0).strong())
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(14));
    ui.add(btn)
}

/// Renders a live turquoise player-capacity progress bar (`N / MAX`).
pub fn draw_player_bar(ui: &mut Ui, players: u16, max_players: u16, width: f32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let ratio = if max_players == 0 {
            0.0
        } else {
            (f32::from(players) / f32::from(max_players)).clamp(0.0, 1.0)
        };
        let label_color = if players >= max_players && max_players > 0 {
            STATUS_AMBER
        } else {
            TEXT_PRIMARY
        };
        ui.label(
            RichText::new(format!("{players} / {max_players}"))
                .color(label_color)
                .size(12.0)
                .strong(),
        );
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 5.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(0x21, 0x28, 0x33));
        if ratio > 0.0 {
            let fill_w = (rect.width() * ratio).max(4.0).min(rect.width());
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
            let bar_col = if ratio >= 0.95 { STATUS_AMBER } else { ACCENT };
            p.rect_filled(fill_rect, CornerRadius::same(3), bar_col);
        }
    });
}

/// Draws a live status dot (`●`) + label.
pub fn status_dot_label(ui: &mut Ui, dot_color: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.6, dot_color);
        ui.label(RichText::new(text).color(TEXT_SECONDARY).size(12.0));
    });
}

/// Draws a compact card frame (`#161B22` fill + `#21262D` border).
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
}

/// Draws a subtle ping badge color-coded by latency (`< 60 ms` green, `< 120 ms` turquoise, else amber).
pub fn ping_color(ping_ms: Option<u32>) -> Color32 {
    match ping_ms {
        Some(ms) if ms <= 60 => STATUS_GREEN,
        Some(ms) if ms <= 120 => ACCENT,
        Some(_) => STATUS_AMBER,
        None => TEXT_MUTED,
    }
}

/// Draws a centered placeholder empty state box.
pub fn draw_empty_state(ui: &mut Ui, title: &str, subtitle: &str) {
    let avail = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x.max(200.0), 140.0), Sense::hover());
    let p = ui.painter();
    p.text(
        Pos2::new(rect.center().x, rect.center().y - 12.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(15.0),
        TEXT_SECONDARY,
    );
    p.text(
        Pos2::new(rect.center().x, rect.center().y + 12.0),
        Align2::CENTER_CENTER,
        subtitle,
        FontId::proportional(12.5),
        TEXT_MUTED,
    );
}
