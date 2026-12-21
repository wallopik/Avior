// Port of kozelfrontend/wtf/public/wordmark.js (f764502).
use eframe::egui::*;
use std::time::Duration;

// Golos Text 750, 160 px/em, tracking -0.04 em, centered alpha mask.
const W: usize = 400;
const H: usize = 148;
const SIZE: f32 = 160.;
const MASK: &[u8; W * H] = include_bytes!("../fonts/avior.mask");

struct Ray {
    pixel: usize,
    uv: Vec2,
    bend: Vec2,
    fresnel: f32,
    ambient: f32,
}

fn pool(x: f32, y: f32, stretch: f32, shear: f32) -> f32 {
    let u = x + y * shear;
    (1. - u * u * stretch - y * y).max(0.).powi(2)
}
fn light(p: Vec2) -> f32 {
    let x = p.x;
    let y = p.y + 0.19 * (x * 4.6).sin();
    (0.95 * pool(x + 0.97, (y + 0.12) * 2.7, 4.6, 0.55)
        + 0.76 * pool(x + 0.24, (y - 0.14) * 3.1, 3.4, -0.61)
        + 0.99 * pool(x - 0.49, (y + 0.19) * 2.6, 4.8, -0.48)
        + 0.81 * pool(x - 1.04, (y - 0.09) * 2.8, 5.8, 0.49))
    .min(1.)
}

fn rays() -> Vec<Ray> {
    let mut d: Vec<f32> = MASK
        .iter()
        .map(|&a| if a < 128 { 0. } else { f32::INFINITY })
        .collect();
    // Two chamfer passes, then convert distance to glass height.
    for reverse in [false, true] {
        for j in W..d.len() - W {
            let i = if reverse { d.len() - 1 - j } else { j };
            if d[i] == 0. {
                continue;
            }
            let (side, row) = if reverse {
                (i + 1, i + W)
            } else {
                (i - 1, i - W)
            };
            d[i] = d[i]
                .min(1. + d[side].min(d[row]))
                .min(std::f32::consts::SQRT_2 + d[row - 1].min(d[row + 1]));
        }
    }
    for h in &mut d {
        *h = 0.09 * (1. - (-23. * *h / SIZE).exp());
    }
    let mut rays = Vec::new();
    let s = (SIZE * 0.024).round() as usize;
    let scale = SIZE / (8 * s) as f32;
    for (i, &alpha) in MASK.iter().enumerate() {
        if alpha == 0 {
            continue;
        }
        let uv = vec2(
            (i % W) as f32 - W as f32 / 2.,
            (i / W) as f32 - H as f32 / 2.,
        ) / SIZE;
        let l = i - s;
        let r = i + s;
        let t = s * W;
        let a = d[l - t] - d[r + t];
        let b = d[l + t] - d[r - t];
        let slope = vec2(
            (2. * (d[l] - d[r]) + a + b) * scale + 0.36 * (uv.x * 7.1 + uv.y * 5.3).sin(),
            (2. * (d[i - t] - d[i + t]) + a - b) * scale + 0.29 * (uv.x * 5.5 - uv.y * 8.8).cos(),
        );
        let nz = 1. / (1. + slope.length_sq()).sqrt();
        let eta = 1. / 1.5;
        let bend = eta * nz - (1. - eta * eta * (1. - nz * nz)).sqrt();
        let bend = slope * (nz * 0.8 * bend / (eta - bend * nz));
        rays.push(Ray {
            pixel: i,
            uv,
            bend,
            fresnel: 0.04 + 0.96 * (1. - nz).powi(5),
            ambient: 0.55 + 0.32 * light(uv + bend + vec2(-0.13, 0.13)),
        });
    }
    rays
}

pub struct Glass {
    rays: Vec<Ray>,
    texture: Option<TextureHandle>,
    pointer: Vec2,
}
impl Default for Glass {
    fn default() -> Self {
        Self {
            rays: rays(),
            texture: None,
            pointer: Vec2::ZERO,
        }
    }
}
impl Glass {
    pub fn show(&mut self, ui: &mut Ui) {
        let size = (ui.available_width() * 0.09).clamp(60., 96.);
        let rect = Rect::from_min_size(ui.min_rect().min, vec2(W as f32, H as f32) * (size / SIZE));
        let ctx = ui.ctx().clone();
        let (time, target, dt) = ctx.input(|i| {
            (
                i.time,
                i.pointer
                    .hover_pos()
                    .map_or(Vec2::ZERO, |p| p - rect.center()),
                i.stable_dt,
            )
        });
        self.pointer += (target - self.pointer) * (1. - (-dt * 5.).exp());
        let image = self.render(time, self.pointer, size, ui.available_size());
        let tex = match &mut self.texture {
            Some(tex) => {
                tex.set(image, TextureOptions::LINEAR);
                tex
            }
            None => self
                .texture
                .insert(ctx.load_texture("Avior", image, TextureOptions::LINEAR)),
        };
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        ui.add_space(rect.height());
        ctx.request_repaint_after(Duration::from_millis(32));
    }

    fn render(&self, time: f64, pointer: Vec2, size: f32, viewport: Vec2) -> ColorImage {
        let t = (time % 60.) as f32 * std::f32::consts::TAU / 60.;
        let delta = vec2(2.6 * (t * 5.).sin(), 1.7 * (t * 7.).cos()) + pointer * (0.25 / size);
        let shift = vec2(0.54 * (delta.x / 2.6).tanh(), 0.40 * (delta.y / 2.6).tanh());
        let radius = viewport.length() * 0.94 / size;
        let mut image = ColorImage::filled([W, H], Color32::TRANSPARENT);
        for ray in &self.rays {
            let falloff = (1. - (delta - ray.uv).length_sq() / radius.powi(2))
                .max(0.)
                .powi(2);
            let base = ray.ambient + ray.fresnel * (0.2 + 0.22 * falloff);
            let transmission = 0.83 * falloff * (1. - ray.fresnel);
            let channel = |tint: f32, k, weight: f32| {
                (tint * (base + light(ray.uv - shift + ray.bend * k) * transmission * weight))
                    .round() as u8
            };
            image.pixels[ray.pixel] = Color32::from_rgba_unmultiplied(
                channel(crate::theme::ACCENT.r() as f32, 0.86, 0.82),
                channel(crate::theme::ACCENT.g() as f32, 1., 1.),
                channel(crate::theme::ACCENT.b() as f32, 1.14, 1.),
                MASK[ray.pixel],
            );
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_light_moves_only_inside_the_letters() {
        let glass = Glass::default();
        let frame = |time| glass.render(time, Vec2::ZERO, 72., vec2(850., 640.));
        let a = frame(0.);
        let b = frame(2.);
        assert_ne!(a.pixels, b.pixels);
        assert_eq!(a.pixels, frame(60.).pixels);
        for ((x, y), alpha) in a.pixels.iter().zip(&b.pixels).zip(MASK) {
            assert_eq!(x.a(), *alpha);
            assert_eq!(y.a(), *alpha);
        }
    }
}
