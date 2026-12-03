use crate::{font, Engine, Settings};
pub const CAPACITY: usize = 262144;
pub struct Scene {
    pub buffer: Box<[f32]>,
    fixed: Vec<f32>,
    len: usize,
    title: String,
    caption: String,
}
const WHITE: u32 = 0xb9bdc6;
impl Scene {
    pub fn new() -> Self {
        let mut s = Self {
            buffer: vec![0.; CAPACITY].into_boxed_slice(),
            fixed: Vec::new(),
            len: 0,
            title: "MEGA BOOM BLASTER".into(),
            caption: "SERIOUS SUBWOOFER".into(),
        };
        s.rebuild();
        s
    }
    pub fn set_text(&mut self, title: String, caption: String) {
        self.title = title;
        self.caption = caption;
        self.rebuild();
    }
    fn rebuild(&mut self) {
        self.len = 0;
        let title = self.title.clone();
        let caption = self.caption.clone();
        self.rect(0., 0., 1280., 720., 0x080b0b, 1.);
        self.text_fit(&title, 234., 73., 780., 55., false);
        self.text("ST", 95., 99., 47., 24., false);
        for (a, b) in [
            ([80., 91.], [160., 91.]),
            ([160., 91.], [137., 129.]),
            ([137., 129.], [80., 129.]),
            ([80., 129.], [80., 91.]),
            ([174., 142.], [143., 142.]),
            ([143., 142.], [143., 530.]),
            ([143., 530.], [166., 530.]),
            ([1110., 142.], [1140., 142.]),
            ([1140., 142.], [1140., 530.]),
            ([1140., 530.], [1117., 530.]),
        ] {
            self.line(a, b, 2., 0x747a7c);
        }
        for col in 0..12 {
            let x = 231. + col as f32 * 70.;
            let corners = [
                point(x, 0.),
                point(x + 48., 0.),
                point(x + 48., 1.),
                point(x, 1.),
            ];
            for i in 0..4 {
                self.line(corners[i], corners[(i + 1) % 4], 1.6, 0x3e4543);
            }
            for row in 0..25 {
                self.cell(x, row, color(row), 0.027);
            }
        }
        for right in [false, true] {
            // Circular side edges, clipped to common horizontal top/bottom ends.
            for i in 0..6 {
                let bottom = 658. - i as f32 * 15.8;
                let top = bottom - 11.;
                for j in 0..2 {
                    self.curved_cell(right, j as f32 * 16.5, 13.5, bottom, top, 0x959aa5);
                }
                self.curved_cell(right, -12., 4., bottom, top, 0x345d68);
                self.curved_cell(right, 39., 4., bottom, top, 0x345d68);
            }
        }
        self.line([239., 529.], [412., 529.], 2., WHITE);
        self.line([852., 529.], [1060., 529.], 2., WHITE);
        self.text_fit(&caption, 438., 518., 391., 23., true);
        self.fixed = self.buffer[..self.len].to_vec();
    }

    pub fn draw(&mut self, e: &Engine, s: &Settings, volume: u32) -> i32 {
        self.len = self.fixed.len();
        self.buffer[..self.len].copy_from_slice(&self.fixed);
        // Stack formatting avoids heap allocation in the frame loop.
        let digits = [
            b'0' + (volume / 100) as u8,
            b'0' + ((volume / 10) % 10) as u8,
            b'0' + (volume % 10) as u8,
        ];
        let start = if volume < 10 {
            2
        } else if volume < 100 {
            1
        } else {
            0
        };
        let end = 3;
        let number = std::str::from_utf8(&digits[start..end]).unwrap_or("0");
        let width = font::measure(number) * 36. / 8.;
        // Center the number on the short top edge of the right bracket.
        let center = (1110. + 1140.) / 2.;
        self.text(number, center - width / 2., 91., width, 36., false);
        for i in 0..12 {
            let value = e.levels[i] * 24. + 1.;
            let x = 231. + i as f32 * 70.;
            for row in 0..25 {
                let coverage = if s.smoothing == 3 {
                    if (row as f32) < value.round() {
                        1.
                    } else {
                        0.
                    }
                } else {
                    (value - row as f32).clamp(0., 1.)
                };
                if coverage > 0.001 {
                    self.cell(x, row, color(row), coverage);
                }
            }
            let cap = (e.peaks[i] * 24. + 1.).min(24.);
            if cap > value + 0.7 {
                let row = cap as usize;
                let f = cap - row as f32;
                let c = color(row);
                self.cell(x, row, c, 1. - f);
                if row < 24 {
                    self.cell(x, row + 1, c, f);
                }
            }
        }
        for right in [false, true] {
            // Only illuminated LEDs; full audio level reaches the spectrum's top edge.
            for row in 0..25 {
                let coverage = (e.meter * 25. - row as f32).clamp(0., 1.);
                if coverage > 0.001 {
                    self.side(right, row, WHITE, coverage);
                }
            }
            // One floating LED row above the body; no permanent background track.
            let peak = (e.meter_peak * 25. - 1.).clamp(0., 24.);
            if e.meter_peak > 0.001 && peak > e.meter * 25. + 0.7 {
                let row = peak as usize;
                let fraction = peak - row as f32;
                self.side(right, row, WHITE, 1. - fraction);
                if row < 24 && fraction > 0.001 {
                    self.side(right, row + 1, WHITE, fraction);
                }
            }
        }
        for i in 0..11 {
            let x = 360. + i as f32 * 56.;
            self.rect(x - 14., 625., 29., 9., 0x303337, 1.);
            self.rect(x - 14., 615. - e.dots[i] * 48., 29., 9., WHITE, 1.);
        }
        (self.len / 6) as i32
    }
    fn vertex(&mut self, p: [f32; 2], c: u32, a: f32) {
        assert!(self.len + 6 <= CAPACITY, "scene buffer capacity");
        self.buffer[self.len..self.len + 6].copy_from_slice(&[
            p[0],
            p[1],
            ((c >> 16) & 255) as f32 / 255.,
            ((c >> 8) & 255) as f32 / 255.,
            (c & 255) as f32 / 255.,
            a,
        ]);
        self.len += 6;
    }
    fn quad(&mut self, p: [[f32; 2]; 4], c: u32, a: f32) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.vertex(p[i], c, a);
        }
    }
    fn quad_mirror(&mut self, mut p: [[f32; 2]; 4], c: u32, a: f32, right: bool) {
        if right {
            for v in &mut p {
                v[0] = 1280. - v[0];
            }
        }
        self.quad(p, c, a);
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32, a: f32) {
        self.quad([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], c, a);
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], w: f32, c: u32) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let d = dx.hypot(dy).max(0.001);
        let x = -dy / d * w / 2.;
        let y = dx / d * w / 2.;
        self.quad(
            [
                [a[0] + x, a[1] + y],
                [b[0] + x, b[1] + y],
                [b[0] - x, b[1] - y],
                [a[0] - x, a[1] - y],
            ],
            c,
            1.,
        );
    }
    fn cell(&mut self, x: f32, row: usize, c: u32, a: f32) {
        let t0 = row as f32 / 25. + 0.004;
        let t1 = (row + 1) as f32 / 25. - 0.004;
        for sub in 0..3 {
            let l = x + 48. * sub as f32 / 3. + 0.7;
            let r = x + 48. * (sub + 1) as f32 / 3. - 0.7;
            self.quad(
                [point(l, t0), point(r, t0), point(r, t1), point(l, t1)],
                c,
                a,
            );
        }
    }
    fn side(&mut self, right: bool, row: usize, c: u32, a: f32) {
        let y = 493. - row as f32 * ((340. - 9.) / 24.);
        let x = 163. + row as f32 * 4.4;
        for j in 0..3 {
            let z = x + j as f32 * 17.5;
            self.quad_mirror(
                [[z, y], [z + 14.5, y], [z + 17.5, y - 9.], [z + 3., y - 9.]],
                c,
                a,
                right,
            );
        }
    }
    fn curved_cell(
        &mut self,
        right: bool,
        offset: f32,
        width: f32,
        bottom: f32,
        top: f32,
        color: u32,
    ) {
        self.quad_mirror(curved_band(offset, width, bottom, top), color, 1., right);
    }
    fn text_fit(&mut self, text: &str, x: f32, y: f32, w: f32, h: f32, italic: bool) {
        self.text(text, x, y, w, h, italic);
    }
    fn text(&mut self, text: &str, x: f32, y: f32, w: f32, h: f32, italic: bool) {
        let units = font::measure(text);
        if units <= 0. {
            return;
        }
        // One scale for both axes: preserve the font's strokes and natural proportions.
        let scale = (h / 8.).min(w / units);
        let origin = [x + (w - units * scale) / 2., y + (h - 8. * scale) / 2.];
        let mut offset = 0.;
        let mut previous = None;
        for ch in text.chars() {
            if let Some(left) = previous {
                offset += font::kerning(left, ch);
            }
            for p in font::glyph(ch) {
                let u = p[0] + offset - if italic { p[1] * 0.18 } else { 0. };
                self.vertex(
                    [origin[0] + u * scale, origin[1] + p[1] * scale],
                    0xb9bdc2,
                    1.,
                );
            }
            offset += font::advance(ch);
            previous = Some(ch);
        }
    }
}
fn point(x: f32, t: f32) -> [f32; 2] {
    [640. + (x - 640.) * (1. - 0.25 * t), 493. - t * 340.]
}
fn color(row: usize) -> u32 {
    // Earlier green/yellow/orange transitions and a wider red zone, like the intro.
    // Bottom to top: 1 blue, 8 green/lime, 4 yellow/amber, 4 orange, 8 red rows.
    // Bright, saturated LED cores; no additional glow/render pass.
    const PALETTE: [u32; 25] = [
        0x1e5cec, 0x1ad810, 0x3de60e, 0x64e60e, 0x7de70e, 0x91ea0f, 0xa2eb0f, 0xb5e814, 0xc8e619,
        0xe0e01b, 0xf0d518, 0xefc510, 0xebb00b, 0xeb9507, 0xeb7a07, 0xeb6007, 0xeb490a, 0xeb350c,
        0xeb270f, 0xeb1f11, 0xeb1914, 0xe71717, 0xe2141a, 0xdc121c, 0xd4101e,
    ];
    PALETTE[row.min(PALETTE.len() - 1)]
}

fn curved_band(offset: f32, width: f32, bottom: f32, top: f32) -> [[f32; 2]; 4] {
    // A large-radius arc through the existing endpoints: same lean, mild curvature.
    let radius = 600f32;
    let top_point = [
        390. - (180f32.powi(2) - (568f32 - 700.).powi(2)).sqrt(),
        568.,
    ];
    let bottom_point = [
        390. - (180f32.powi(2) - (658f32 - 700.).powi(2)).sqrt(),
        658.,
    ];
    let dx = bottom_point[0] - top_point[0];
    let dy = bottom_point[1] - top_point[1];
    let length = dx.hypot(dy);
    let distance = (radius * radius - length * length / 4.).sqrt();
    let cx = (top_point[0] + bottom_point[0]) / 2. + distance * dy / length;
    let cy = (top_point[1] + bottom_point[1]) / 2. - distance * dx / length;
    let x = |y: f32| cx - (radius * radius - (y - cy).powi(2)).sqrt() + offset;
    [
        [x(bottom), bottom],
        [x(bottom) + width, bottom],
        [x(top) + width, top],
        [x(top), top],
    ]
}
#[cfg(test)]
mod geometry_tests {
    #[test]
    fn master_peak_is_one_floating_row_and_silence_has_no_side_track() {
        let mut scene = super::Scene::new();
        let mut engine = crate::Engine::default();
        let settings = crate::Settings::default();
        let side_white = |buffer: &[f32]| {
            buffer
                .chunks_exact(6)
                .filter(|v| {
                    v[0] >= 160.
                        && v[0] <= 325.
                        && v[1] >= 150.
                        && v[1] <= 494.
                        && v[2] == 185. / 255.
                        && v[3] == 189. / 255.
                        && v[4] == 198. / 255.
                })
                .count()
        };
        let n = scene.draw(&engine, &settings, 15) as usize;
        assert_eq!(side_white(&scene.buffer[..n * 6]), 0);
        engine.meter_peak = 1.;
        let n = scene.draw(&engine, &settings, 15) as usize;
        assert_eq!(side_white(&scene.buffer[..n * 6]), 18); // 3 LED cells, 2 triangles each.
    }
    #[test]
    fn curved_strip_has_horizontal_caps() {
        for row in 0..6 {
            let b = 658. - row as f32 * 15.8;
            let p = super::curved_band(0., 13.5, b, b - 11.);
            assert_eq!(p[0][1], p[1][1]);
            assert_eq!(p[2][1], p[3][1]);
        }
        let x = |y: f32| super::curved_band(0., 6., y, y - 1.)[0][0];
        assert!(((x(658.) + x(568.)) / 2. - x(613.)).abs() > 1.);
    }
}
