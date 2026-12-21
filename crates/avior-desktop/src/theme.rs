use eframe::egui::*;

pub const ACCENT: Color32 = Color32::from_rgb(143, 206, 255);
pub const INK: Color32 = Color32::from_rgb(9, 12, 15);
const MUTED: Color32 = Color32::from_rgb(142, 150, 159);
const EDGE: Color32 = Color32::from_rgb(43, 53, 61);
const TEXT: Color32 = Color32::from_rgb(247, 248, 250);

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Golos".into(),
        FontData::from_static(include_bytes!("../fonts/GolosText.ttf")).into(),
    );
    fonts.font_data.insert(
        "Bold".into(),
        FontData::from_static(include_bytes!("../fonts/GolosBold.ttf")).into(),
    );
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "Golos".into());
    fonts
        .families
        .insert(FontFamily::Name("Bold".into()), vec!["Bold".into()]);
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::dark());
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(12., 14.);
        s.spacing.button_padding = vec2(20., 10.);
        s.spacing.interact_size.y = 32.;
        for style in [TextStyle::Body, TextStyle::Button] {
            s.text_styles.insert(style, FontId::proportional(16.));
        }
        let v = &mut s.visuals;
        v.panel_fill = Color32::BLACK;
        v.extreme_bg_color = INK;
        v.override_text_color = Some(TEXT);
        v.selection.stroke = Stroke::new(1.5, ACCENT);
        v.selection.bg_fill = Color32::from_rgb(32, 64, 90);
        for (w, brightness) in [
            (&mut v.widgets.inactive, 18),
            (&mut v.widgets.hovered, 35),
            (&mut v.widgets.active, 48),
        ] {
            w.weak_bg_fill = Color32::from_rgb(brightness, brightness + 5, brightness + 11);
            w.bg_stroke = Stroke::new(1., if brightness == 18 { EDGE } else { ACCENT });
            w.corner_radius = 20.into();
        }
    });
}
pub fn primary(ui: &mut Ui, name: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(name).font(FontId::new(16., FontFamily::Name("Bold".into()))))
            .corner_radius(26)
            .min_size(vec2(0., 50.)),
    )
    .clicked()
}
pub fn title(ui: &mut Ui, text: &str) {
    let size = (ui.available_width() * 0.085).clamp(34., 50.);
    ui.label(
        RichText::new(text)
            .font(FontId::new(size, FontFamily::Name("Bold".into())))
            .extra_letter_spacing(-size * 0.04),
    );
}
pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED));
}
