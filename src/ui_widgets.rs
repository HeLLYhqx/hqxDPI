use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

/// Cyber-Glass Bento Pro color palette (Deep Obsidian Dark + Frosted Daylight Light).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg_canvas: Color32,
    pub bg_rail: Color32,
    pub bg_card: Color32,
    pub bg_card_alt: Color32,
    pub bg_input: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub specular: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub emerald: Color32,
    pub emerald_soft: Color32,
    pub cyan: Color32,
    pub cyan_soft: Color32,
    pub indigo: Color32,
    pub indigo_soft: Color32,
    pub amber: Color32,
    pub amber_soft: Color32,
    pub rose: Color32,
    pub rose_soft: Color32,
}

impl Palette {
    pub fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg_canvas: Color32::from_rgb(8, 12, 20),       // #080C14
                bg_rail: Color32::from_rgb(12, 18, 30),        // #0C121E
                bg_card: Color32::from_rgb(16, 24, 39),        // #101827
                bg_card_alt: Color32::from_rgb(22, 33, 53),    // #162135
                bg_input: Color32::from_rgb(10, 15, 26),       // #0A0F1A
                border: Color32::from_rgb(36, 51, 79),         // #24334F
                border_subtle: Color32::from_rgb(26, 38, 60),  // #1A263C
                specular: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                text_primary: Color32::from_rgb(248, 250, 252),
                text_secondary: Color32::from_rgb(203, 213, 225),
                text_muted: Color32::from_rgb(132, 149, 174),
                emerald: Color32::from_rgb(16, 185, 129),
                emerald_soft: Color32::from_rgba_unmultiplied(16, 185, 129, 26),
                cyan: Color32::from_rgb(6, 182, 212),
                cyan_soft: Color32::from_rgba_unmultiplied(6, 182, 212, 26),
                indigo: Color32::from_rgb(99, 102, 241),
                indigo_soft: Color32::from_rgba_unmultiplied(99, 102, 241, 28),
                amber: Color32::from_rgb(245, 158, 11),
                amber_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 28),
                rose: Color32::from_rgb(244, 63, 94),
                rose_soft: Color32::from_rgba_unmultiplied(244, 63, 94, 28),
            }
        } else {
            Self {
                dark: false,
                bg_canvas: Color32::from_rgb(241, 245, 249),
                bg_rail: Color32::from_rgb(255, 255, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_alt: Color32::from_rgb(244, 247, 251),
                bg_input: Color32::from_rgb(248, 250, 252),
                border: Color32::from_rgb(209, 219, 232),
                border_subtle: Color32::from_rgb(226, 232, 240),
                specular: Color32::from_rgba_unmultiplied(255, 255, 255, 160),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_secondary: Color32::from_rgb(51, 65, 85),
                text_muted: Color32::from_rgb(100, 116, 139),
                emerald: Color32::from_rgb(5, 150, 105),
                emerald_soft: Color32::from_rgba_unmultiplied(5, 150, 105, 22),
                cyan: Color32::from_rgb(8, 145, 178),
                cyan_soft: Color32::from_rgba_unmultiplied(8, 145, 178, 22),
                indigo: Color32::from_rgb(79, 70, 229),
                indigo_soft: Color32::from_rgba_unmultiplied(79, 70, 229, 22),
                amber: Color32::from_rgb(217, 119, 6),
                amber_soft: Color32::from_rgba_unmultiplied(217, 119, 6, 22),
                rose: Color32::from_rgb(225, 29, 72),
                rose_soft: Color32::from_rgba_unmultiplied(225, 29, 72, 22),
            }
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut visuals = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = self.bg_canvas;
        visuals.window_fill = self.bg_card;
        visuals.extreme_bg_color = self.bg_input;
        visuals.faint_bg_color = self.bg_card_alt;
        visuals.window_corner_radius = CornerRadius::same(14);
        visuals.widgets.noninteractive.bg_fill = self.bg_card;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);
        visuals.widgets.inactive.bg_fill = self.bg_card_alt;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
        visuals.widgets.hovered.bg_fill = self.bg_card_alt;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, self.cyan);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
        visuals.widgets.active.bg_fill = self.emerald_soft;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, self.emerald);
        visuals.widgets.active.corner_radius = CornerRadius::same(10);
        visuals.selection.bg_fill = self.cyan_soft;
        visuals.selection.stroke = Stroke::new(1.2_f32, self.cyan);
        ctx.set_visuals(visuals);
    }
}

pub fn semibold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name("semibold".into())))
        .color(color)
}

pub fn regular(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Proportional))
        .color(color)
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Monospace))
        .color(color)
}

pub fn bento_frame(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

/// Renders a polished glass Bento card with a subtle 1px top specular sheen.
pub fn glass_card<R>(ui: &mut Ui, p: Palette, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let resp = bento_frame(p).show(ui, add_contents);
    let r = resp.response.rect;
    if ui.is_rect_visible(r) && r.width() > 36.0 {
        ui.painter().line_segment(
            [
                Pos2::new(r.left() + 14.0, r.top() + 1.0),
                Pos2::new(r.right() - 14.0, r.top() + 1.0),
            ],
            Stroke::new(1.0_f32, p.specular),
        );
    }
    resp.inner
}

pub fn pill_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, fg.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(100))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(semibold(text, 11.0, fg));
        });
}

/// Custom vector Sun / Moon theme toggle button (32x32 glass pill).
pub fn theme_toggle_button(ui: &mut Ui, dark: bool, p: Palette) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if resp.hovered() { p.bg_card_alt } else { p.bg_card };
        painter.rect_filled(rect, CornerRadius::same(9), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, if resp.hovered() { p.cyan } else { p.border }),
            StrokeKind::Inside,
        );

        let c = rect.center();
        if dark {
            // Crisp sun icon (click to switch to Light)
            let sun = p.amber;
            painter.circle_stroke(c, 4.2, Stroke::new(1.6_f32, sun));
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment(
                    [c + dir * 6.5, c + dir * 8.6],
                    Stroke::new(1.5_f32, sun),
                );
            }
        } else {
            // Crisp crescent moon icon (click to switch to Dark)
            let moon = p.indigo;
            painter.circle_filled(c, 6.5, moon);
            painter.circle_filled(c + Vec2::new(3.2, -2.5), 5.6, fill);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if dark { "Aydınlık temaya geç" } else { "Karanlık temaya geç" })
}

/// Custom animated iOS / Linear-style pill toggle switch.
pub fn ios_switch(ui: &mut Ui, on: &mut bool, accent: Color32, p: Palette) -> Response {
    let desired = Vec2::new(42.0, 23.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let painter = ui.painter();
        let radius = rect.height() * 0.5;

        let off_fill = if p.dark {
            Color32::from_rgb(38, 51, 74)
        } else {
            Color32::from_rgb(203, 213, 225)
        };
        let track_fill = lerp_color(off_fill, accent, how_on);

        if how_on > 0.1 {
            painter.rect_filled(
                rect.expand(1.5),
                CornerRadius::same((radius + 1.5) as u8),
                accent.gamma_multiply(0.20 * how_on),
            );
        }

        painter.rect_filled(rect, CornerRadius::same(radius as u8), track_fill);
        if response.hovered() {
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius as u8),
                Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 85)),
                StrokeKind::Inside,
            );
        }

        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob_center = Pos2::new(knob_x, rect.center().y);
        painter.circle_filled(
            knob_center + Vec2::new(0.0, 1.0),
            radius - 3.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 50),
        );
        painter.circle_filled(knob_center, radius - 3.2, Color32::WHITE);
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Sleek macOS / Fluent-style settings row with title, muted description, and iOS switch.
pub fn setting_row_switch(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    accent: Color32,
    p: Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 60.0).max(160.0));
            ui.label(semibold(title, 13.2, p.text_primary));
            ui.add_space(2.0);
            ui.label(regular(subtitle, 11.6, p.text_muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ios_switch(ui, value, accent, p).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Custom vector icon identifiers for the navigation rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavIcon {
    Shield,
    Filter,
    Signal,
    Sliders,
    Info,
}

/// Draws a crisp 18x18 geometric vector icon directly via `egui::Painter`.
pub fn draw_nav_icon(painter: &egui::Painter, center: Pos2, icon: NavIcon, color: Color32) {
    let s = Stroke::new(1.65_f32, color);
    match icon {
        NavIcon::Shield => {
            let pts = vec![
                Pos2::new(center.x, center.y - 7.5),
                Pos2::new(center.x + 6.4, center.y - 4.8),
                Pos2::new(center.x + 5.7, center.y + 1.5),
                Pos2::new(center.x, center.y + 7.5),
                Pos2::new(center.x - 5.7, center.y + 1.5),
                Pos2::new(center.x - 6.4, center.y - 4.8),
            ];
            painter.add(egui::Shape::closed_line(pts, s));
            painter.line_segment(
                [
                    Pos2::new(center.x - 2.5, center.y + 0.2),
                    Pos2::new(center.x - 0.5, center.y + 2.3),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 0.5, center.y + 2.3),
                    Pos2::new(center.x + 3.1, center.y - 2.2),
                ],
                s,
            );
        }
        NavIcon::Filter => {
            painter.circle_stroke(center, 6.6, s);
            painter.line_segment(
                [Pos2::new(center.x - 6.4, center.y), Pos2::new(center.x + 6.4, center.y)],
                Stroke::new(1.25_f32, color),
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 6.6), Pos2::new(center.x, center.y + 6.6)],
                Stroke::new(1.25_f32, color),
            );
        }
        NavIcon::Signal => {
            let bolt = vec![
                Pos2::new(center.x + 1.1, center.y - 7.3),
                Pos2::new(center.x - 4.6, center.y + 0.8),
                Pos2::new(center.x - 0.2, center.y + 0.8),
                Pos2::new(center.x - 1.4, center.y + 7.3),
                Pos2::new(center.x + 4.6, center.y - 1.0),
                Pos2::new(center.x + 0.2, center.y - 1.0),
            ];
            painter.add(egui::Shape::closed_line(bolt, s));
        }
        NavIcon::Sliders => {
            for (dy, kx) in [(-4.6_f32, -2.5_f32), (0.0, 2.8), (4.6, -1.2)] {
                let y = center.y + dy;
                painter.line_segment(
                    [Pos2::new(center.x - 6.8, y), Pos2::new(center.x + 6.8, y)],
                    Stroke::new(1.45_f32, color),
                );
                painter.circle_filled(Pos2::new(center.x + kx, y), 2.2, color);
            }
        }
        NavIcon::Info => {
            painter.circle_stroke(center, 6.6, s);
            painter.circle_filled(Pos2::new(center.x, center.y - 2.6), 1.2, color);
            painter.line_segment(
                [Pos2::new(center.x, center.y - 0.2), Pos2::new(center.x, center.y + 3.6)],
                Stroke::new(1.75_f32, color),
            );
        }
    }
}

/// Custom vector icon for styled search / domain input capsules.
#[derive(Debug, Clone, Copy)]
pub enum InputIcon {
    GlobePlus,
    Search,
}

/// Sleek inset dark input bar with custom painted vector leading icon & cyan focus ring.
pub fn pro_input_bar(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    icon: InputIcon,
    p: Palette,
) -> Response {
    let mut inner_resp = None;
    let frame = Frame::new()
        .fill(p.bg_input)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 6));

    let outer = frame.show(ui, |ui| {
        ui.set_width((width - 20.0).max(120.0));
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            let painter = ui.painter();
            let c = icon_rect.center();
            match icon {
                InputIcon::Search => {
                    painter.circle_stroke(c + Vec2::new(-1.5, -1.5), 5.0, Stroke::new(1.5_f32, p.text_muted));
                    painter.line_segment(
                        [c + Vec2::new(2.2, 2.2), c + Vec2::new(6.2, 6.2)],
                        Stroke::new(1.7_f32, p.text_muted),
                    );
                }
                InputIcon::GlobePlus => {
                    painter.circle_stroke(c, 6.2, Stroke::new(1.4_f32, p.cyan));
                    painter.line_segment(
                        [Pos2::new(c.x - 3.0, c.y), Pos2::new(c.x + 3.0, c.y)],
                        Stroke::new(1.5_f32, p.cyan),
                    );
                    painter.line_segment(
                        [Pos2::new(c.x, c.y - 3.0), Pos2::new(c.x, c.y + 3.0)],
                        Stroke::new(1.5_f32, p.cyan),
                    );
                }
            }
            let r = ui.add_sized(
                Vec2::new((ui.available_width()).max(80.0), 22.0),
                egui::TextEdit::singleline(value)
                    .frame(false)
                    .hint_text(hint),
            );
            inner_resp = Some(r);
        });
    });

    let r = inner_resp.unwrap();
    if r.has_focus() {
        ui.painter().rect_stroke(
            outer.response.rect,
            CornerRadius::same(10),
            Stroke::new(1.3_f32, p.cyan),
            StrokeKind::Inside,
        );
    }
    r
}

/// Custom-painted interactive 136x136 "Quantum Shield Power Orb".
pub fn quantum_shield_orb(
    ui: &mut Ui,
    active: bool,
    service_mode: bool,
    p: Palette,
) -> Response {
    let size = Vec2::splat(136.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());

    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let active_t = ctx.animate_bool_responsive(response.id.with("orb_active"), active);
        let hover_t = ctx.animate_bool_responsive(response.id.with("orb_hover"), response.hovered());

        let painter = ui.painter();
        let c = rect.center();

        let accent = if service_mode && active { p.cyan } else { p.emerald };
        let core_color = lerp_color(p.indigo, accent, active_t);

        // Layered radial ambient glow
        let halo_alpha = (0.08 + 0.14 * active_t + 0.06 * hover_t).clamp(0.0, 0.34);
        painter.circle_filled(c, 64.0 + 2.0 * hover_t, core_color.gamma_multiply(halo_alpha * 0.5));
        painter.circle_filled(c, 53.0 + 1.5 * hover_t, core_color.gamma_multiply(halo_alpha));

        // Precision outer ring
        painter.circle_stroke(
            c,
            56.0 + hover_t,
            Stroke::new(
                1.4_f32,
                lerp_color(p.border, core_color, 0.35 + 0.65 * active_t),
            ),
        );

        // Inner elevated glass disk
        let disk_fill = if active {
            lerp_color(p.bg_card_alt, core_color, 0.22 + 0.08 * hover_t)
        } else {
            lerp_color(p.bg_card_alt, p.indigo_soft, hover_t * 0.65)
        };
        painter.circle_filled(c, 47.0, disk_fill);
        painter.circle_stroke(
            c,
            47.0,
            Stroke::new(2.0_f32, lerp_color(p.border, core_color, 0.45 + 0.55 * active_t)),
        );

        // Geometric vector shield
        let shield_pts = vec![
            Pos2::new(c.x, c.y - 22.0),
            Pos2::new(c.x + 19.5, c.y - 14.0),
            Pos2::new(c.x + 17.0, c.y + 4.5),
            Pos2::new(c.x, c.y + 22.0),
            Pos2::new(c.x - 17.0, c.y + 4.5),
            Pos2::new(c.x - 19.5, c.y - 14.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            shield_pts,
            core_color.gamma_multiply(if active { 0.92 } else { 0.28 + 0.14 * hover_t }),
            Stroke::new(1.8_f32, if active { Color32::WHITE } else { core_color }),
        ));

        if active {
            let check = Stroke::new(3.0_f32, Color32::WHITE);
            painter.line_segment([Pos2::new(c.x - 8.0, c.y + 0.5), Pos2::new(c.x - 2.0, c.y + 7.0)], check);
            painter.line_segment([Pos2::new(c.x - 2.0, c.y + 7.0), Pos2::new(c.x + 9.5, c.y - 7.0)], check);
        } else {
            let pwr = if p.dark { Color32::WHITE } else { p.text_primary };
            painter.circle_stroke(Pos2::new(c.x, c.y + 1.5), 7.8, Stroke::new(2.2_f32, pwr));
            painter.line_segment([Pos2::new(c.x, c.y - 9.0), Pos2::new(c.x, c.y + 0.5)], Stroke::new(2.4_f32, pwr));
        }
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Enhanced 3-Stage Live Network Architecture Card (fixed 166px height for flush Bento alignment).
pub fn traffic_pipeline_card(
    ui: &mut Ui,
    width: f32,
    active: bool,
    profile_short: &str,
    dns_short: &str,
    filter_short: &str,
    anticheat_on: bool,
    p: Palette,
) {
    let desired = Vec2::new(width.max(280.0), 166.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(14), p.bg_card);
        painter.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        painter.line_segment(
            [Pos2::new(rect.left() + 14.0, rect.top() + 1.0), Pos2::new(rect.right() - 14.0, rect.top() + 1.0)],
            Stroke::new(1.0_f32, p.specular),
        );

        // Card Header
        painter.text(
            Pos2::new(rect.left() + 16.0, rect.top() + 22.0),
            Align2::LEFT_CENTER,
            "Canlı Ağ Mimarisi",
            FontId::new(13.5, FontFamily::Name("semibold".into())),
            p.text_primary,
        );

        // Right status pill
        let (ac_txt, ac_fg, ac_bg) = if anticheat_on {
            ("Oyun Kalkanı • 0 ms", p.emerald, p.emerald_soft)
        } else {
            ("Oyun Kalkanı Kapalı", p.amber, p.amber_soft)
        };
        let pill_w = 132.0;
        let pill_r = Rect::from_min_size(
            Pos2::new(rect.right() - pill_w - 14.0, rect.top() + 11.0),
            Vec2::new(pill_w, 22.0),
        );
        painter.rect_filled(pill_r, CornerRadius::same(11), ac_bg);
        painter.rect_stroke(pill_r, CornerRadius::same(11), Stroke::new(1.0_f32, ac_fg.gamma_multiply(0.5)), StrokeKind::Inside);
        painter.text(
            pill_r.center(),
            Align2::CENTER_CENTER,
            ac_txt,
            FontId::new(10.8, FontFamily::Name("semibold".into())),
            ac_fg,
        );

        // 3 Pipeline Nodes
        let inner_left = rect.left() + 16.0;
        let inner_w = rect.width() - 32.0;
        let node_w = ((inner_w - 40.0) / 3.0).clamp(80.0, 185.0);
        let gap = ((inner_w - node_w * 3.0) / 2.0).max(12.0);
        let node_top = rect.top() + 46.0;
        let node_h = 74.0;
        let y_mid = node_top + node_h * 0.5;

        let nodes = [
            ("1. İstemci", "Discord / Tarayıcı", "TCP 443 • UDP 53", if active { p.cyan } else { p.text_muted }),
            ("2. Cerrahi Motor", profile_short, "SNI Split • Ring-0", if active { p.emerald } else { p.text_muted }),
            ("3. Şifreli Çıkış", dns_short, "RFC-8484 DoH", if active { p.indigo } else { p.text_muted }),
        ];

        let mut rects = [Rect::NOTHING; 3];
        for (i, (title, sub, proto, accent)) in nodes.iter().enumerate() {
            let x = inner_left + (i as f32) * (node_w + gap);
            let nr = Rect::from_min_size(Pos2::new(x, node_top), Vec2::new(node_w, node_h));
            rects[i] = nr;

            painter.rect_filled(nr, CornerRadius::same(11), p.bg_card_alt);
            painter.rect_stroke(
                nr,
                CornerRadius::same(11),
                Stroke::new(1.0_f32, if active { accent.gamma_multiply(0.55) } else { p.border_subtle }),
                StrokeKind::Inside,
            );
            painter.circle_filled(Pos2::new(nr.left() + 11.0, nr.top() + 17.0), 3.3, *accent);
            painter.text(
                Pos2::new(nr.left() + 20.0, nr.top() + 17.0),
                Align2::LEFT_CENTER,
                *title,
                FontId::new(11.3, FontFamily::Name("semibold".into())),
                p.text_primary,
            );
            painter.text(
                Pos2::new(nr.left() + 10.0, nr.top() + 39.0),
                Align2::LEFT_CENTER,
                *sub,
                FontId::new(10.8, FontFamily::Proportional),
                p.text_secondary,
            );
            painter.text(
                Pos2::new(nr.left() + 10.0, nr.bottom() - 14.0),
                Align2::LEFT_CENTER,
                *proto,
                FontId::new(9.8, FontFamily::Monospace),
                *accent,
            );
        }

        let line_color = if active { p.emerald } else { p.border };
        for pair in [(0usize, 1usize), (1usize, 2usize)] {
            let start = Pos2::new(rects[pair.0].right() + 2.0, y_mid);
            let end = Pos2::new(rects[pair.1].left() - 2.0, y_mid);
            painter.line_segment([start, end], Stroke::new(1.7_f32, line_color));
            painter.line_segment([end, Pos2::new(end.x - 5.0, end.y - 3.8)], Stroke::new(1.7_f32, line_color));
            painter.line_segment([end, Pos2::new(end.x - 5.0, end.y + 3.8)], Stroke::new(1.7_f32, line_color));
        }

        // Bottom spec strip inside pipeline card
        painter.text(
            Pos2::new(rect.left() + 16.0, rect.bottom() - 18.0),
            Align2::LEFT_CENTER,
            format!("Filtre: {filter_short}  •  Oyun UDP portları çekirdekte hariç tutulur"),
            FontId::new(11.0, FontFamily::Proportional),
            p.text_muted,
        );
    }
}

/// Fixed-size glass telemetry tile with glowing top bar and 24-point vector sparkline.
pub fn telemetry_spark_tile(
    ui: &mut Ui,
    width: f32,
    height: f32,
    title: &str,
    value: u64,
    subtitle: &str,
    history: &[u32],
    accent: Color32,
    p: Palette,
) {
    let desired = Vec2::new(width.max(100.0), height);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(14), p.bg_card);
        painter.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        painter.line_segment(
            [Pos2::new(rect.left() + 12.0, rect.top() + 1.0), Pos2::new(rect.right() - 12.0, rect.top() + 1.0)],
            Stroke::new(1.0_f32, p.specular),
        );

        // Glowing top accent pill
        let bar = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top() + 1.0), Vec2::new(34.0, 3.0));
        painter.rect_filled(bar, CornerRadius::same(2), accent);

        painter.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 20.0),
            Align2::LEFT_CENTER,
            title,
            FontId::new(11.3, FontFamily::Proportional),
            p.text_muted,
        );
        painter.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 46.0),
            Align2::LEFT_CENTER,
            value.to_string(),
            FontId::new(23.5, FontFamily::Name("semibold".into())),
            accent,
        );
        painter.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 67.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::new(10.2, FontFamily::Proportional),
            p.text_muted,
        );

        // Subtle 24-sample vector sparkline at bottom
        let spark_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 12.0, rect.bottom() - 28.0),
            Pos2::new(rect.right() - 12.0, rect.bottom() - 10.0),
        );
        if history.len() >= 2 && spark_rect.width() > 20.0 {
            let max_v = history.iter().copied().max().unwrap_or(1).max(1) as f32;
            let step = spark_rect.width() / (history.len() - 1) as f32;
            let mut pts = Vec::with_capacity(history.len());
            for (i, &v) in history.iter().enumerate() {
                let x = spark_rect.left() + (i as f32) * step;
                let norm = (v as f32) / max_v;
                let y = spark_rect.bottom() - norm * spark_rect.height();
                pts.push(Pos2::new(x, y));
            }
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(1.5_f32, accent.gamma_multiply(0.75)),
            ));
        }
    }
}

/// Sliding capsule segmented control.
pub fn segmented_two_way(
    ui: &mut Ui,
    left_label: &str,
    right_label: &str,
    is_left: bool,
    p: Palette,
) -> Option<bool> {
    let mut clicked_left = None;
    Frame::new()
        .fill(p.bg_input)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            let inner_w = (ui.available_width() - 6.0).max(200.0);
            let half = inner_w * 0.5;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (idx, (label, selected)) in [(left_label, is_left), (right_label, !is_left)]
                    .iter()
                    .enumerate()
                {
                    let btn = egui::Button::new(semibold(
                        *label,
                        12.5,
                        if *selected { Color32::WHITE } else { p.text_secondary },
                    ))
                    .fill(if *selected { p.emerald } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(half, 34.0));
                    if ui.add(btn).clicked() {
                        clicked_left = Some(idx == 0);
                    }
                }
            });
        });
    clicked_left
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}
