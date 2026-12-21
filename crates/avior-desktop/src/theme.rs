use eframe::egui::{self, *};

pub const MINT: Color32 = Color32::from_rgb(112, 234, 193);
pub const BG: Color32 = Color32::from_rgb(25, 28, 33);
pub const INK: Color32 = Color32::from_rgb(15, 19, 23);
pub const MUTED: Color32 = Color32::from_rgb(167, 179, 190);
const LINE: Color32 = Color32::from_rgb(56, 64, 71);

pub fn install(ctx: &Context) {
    ctx.set_visuals(Visuals::dark());
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(10., 10.);
        s.spacing.button_padding = vec2(14., 9.);
        s.spacing.interact_size.y = 34.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(16.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.extreme_bg_color = INK;
        v.override_text_color = Some(Color32::from_gray(237));
        v.selection.stroke = Stroke::new(1.5, MINT);
        v.selection.bg_fill = Color32::from_rgb(32, 96, 80);
        v.widgets.inactive.weak_bg_fill = LINE;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(69, 82, 88);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = 8.into();
        }
    });
}

pub fn rail(ui: &mut Ui, step: usize) {
    egui::Panel::left("steps")
        .exact_size(202.)
        .resizable(false)
        .frame(Frame::new().fill(INK))
        .show(ui, |ui| {
            let r = ui.max_rect();
            let p = ui.painter();
            let at = |x, y| r.min + vec2(x, y);
            for x in [24., 56.] {
                p.add(Shape::convex_polygon(
                    vec![
                        at(x, 61.),
                        at(40., 29.),
                        at(40., 47.),
                        at((x + 40.) / 2., 61.),
                    ],
                    MINT,
                    Stroke::NONE,
                ));
            }
            p.text(
                at(66., 44.),
                Align2::LEFT_CENTER,
                "Avior",
                FontId::proportional(29.),
                Color32::WHITE,
            );
            for (i, name) in ["Подключение", "Выбор данных", "Отчёт"].iter().enumerate()
            {
                let y = 131. + i as f32 * 60.;
                let c = at(39., y);
                let active = i <= step;
                if i < 2 {
                    p.line_segment(
                        [at(39., y + 15.), at(39., y + 45.)],
                        Stroke::new(1.5, if i < step { MINT } else { LINE }),
                    );
                }
                p.circle_filled(c, 14., if active { MINT } else { LINE });
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    FontId::proportional(15.),
                    if active { INK } else { MUTED },
                );
                p.text(
                    at(65., y),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(16.),
                    if step == i { MINT } else { MUTED },
                );
            }
            // Three overlapping, block-stepped ridges.
            for (heights, color) in [
                (
                    [
                        8, 9, 10, 11, 12, 11, 9, 8, 7, 8, 9, 10, 9, 8, 7, 6, 6, 7, 8, 9, 10,
                    ],
                    Color32::from_rgb(30, 75, 70),
                ),
                (
                    [
                        7, 7, 6, 5, 5, 4, 5, 6, 6, 7, 8, 8, 7, 6, 5, 5, 4, 5, 6, 7, 7,
                    ],
                    Color32::from_rgb(23, 52, 53),
                ),
                (
                    [
                        4, 4, 3, 3, 2, 2, 1, 1, 2, 2, 3, 3, 4, 4, 5, 4, 4, 3, 3, 2, 2,
                    ],
                    BG,
                ),
            ] {
                for (i, h) in heights.iter().enumerate() {
                    let x = i as f32 * 10.;
                    p.rect_filled(
                        Rect::from_min_max(
                            at(x, r.height() - *h as f32 * 10.),
                            at(x + 10., r.height()),
                        ),
                        0,
                        color,
                    );
                }
            }
        });
}

pub fn primary(ui: &mut Ui, name: &str, enabled: bool) -> bool {
    let b = Button::new(RichText::new(name).color(INK).size(16.).strong())
        .fill(MINT)
        .min_size(vec2(ui.available_width(), 44.));
    ui.add_enabled(enabled, b).clicked()
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(29.).strong());
}
pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED));
}
