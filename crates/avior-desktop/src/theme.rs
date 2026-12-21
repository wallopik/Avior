use eframe::egui::*;
pub const BG: Color32 = Color32::from_rgb(35, 37, 39);

pub const ACCENT: Color32 = Color32::from_rgb(121, 255, 211);
pub const INK: Color32 = Color32::from_rgb(27, 29, 30);
const MUTED: Color32 = Color32::from_rgb(201, 207, 205);
const EDGE: Color32 = Color32::from_rgb(68, 87, 81);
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
        v.panel_fill = BG;
        v.hyperlink_color = ACCENT;
        v.extreme_bg_color = INK;
        v.override_text_color = Some(TEXT);
        v.selection.stroke = Stroke::new(1.5, ACCENT);
        v.selection.bg_fill = Color32::from_rgb(24, 76, 62);
        for (w, brightness) in [
            (&mut v.widgets.inactive, 44),
            (&mut v.widgets.hovered, 84),
            (&mut v.widgets.active, 95),
        ] {
            w.weak_bg_fill = Color32::from_rgb(brightness, brightness + 11, brightness + 7);
            w.bg_stroke = Stroke::new(1., if brightness == 44 { EDGE } else { ACCENT });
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

pub fn paired_buttons<R>(ui: &mut Ui, buttons: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(364. + ui.spacing().item_spacing.x, 44.),
        Layout::left_to_right(Align::Center),
        buttons,
    )
    .inner
}
