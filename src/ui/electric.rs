//! Short, event-driven discharges. Coordinates are logical pixels. Only
//! pixels inside the padded bounds of a strand are visited. BGRA premultiplied.
use std::f32::consts::{PI, TAU};
use tiny_skia::PixmapMut;

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct V(pub f32, pub f32);
impl V {
    pub fn len(self) -> f32 {
        self.0.hypot(self.1)
    }
    pub fn unit(self) -> Self {
        self * (1. / self.len().max(0.001))
    }
    pub fn polar(a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self(c, s)
    }
    pub fn normal(self) -> Self {
        Self(-self.1, self.0)
    }
    pub fn mix(self, b: Self, t: f32) -> Self {
        self + (b - self) * t
    }
}
impl std::ops::Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        V(self.0 - b.0, self.1 - b.1)
    }
}
impl std::ops::Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        V(self.0 + b.0, self.1 + b.1)
    }
}
impl std::ops::Mul<f32> for V {
    type Output = Self;
    fn mul(self, b: f32) -> Self {
        V(self.0 * b, self.1 * b)
    }
}

pub(super) fn smooth(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
fn noise(seed: i32) -> f32 {
    let n = (seed as f64 * 67.17 + 8.18).sin() * 13923.812;
    (n - n.floor()) as f32
}
pub(super) fn flicker(seed: i32, time: f32, period: f32) -> f32 {
    let tick = time / period;
    let k = seed + 181 * tick.floor() as i32;
    2. * super::anim::mix(noise(k), noise(k + 181), smooth(tick.fract())) - 1.
}
pub(super) fn voltage(i: i32, t: f32) -> (f32, f32) {
    if i == 0 || i == 32 {
        return (0., 0.);
    }
    let j = i * 37;
    let swing = 2.35 * flicker(j, t, 37.) + 1.24 * flicker(j + 3, t, 21.);
    let tooth = if i % 2 == 1 { 1. } else { -1. } * (0.27 + 1.18 * noise(j + 1));
    let drift = 0.66 * (TAU * i as f32 / 8. - t * 0.037).sin();
    (
        (1. - 0.29 * smooth((t - 342.) / 48.)) * (swing + tooth + drift).clamp(-3.15, 3.8),
        0.086 * flicker(j + 11, t, 44.),
    )
}
pub(super) fn color(mac: bool, hue: f32, light: f32, alpha: f32) -> [u8; 4] {
    let a = alpha.clamp(0., 255.);
    let h = hue.clamp(0., 1.);
    let c = if mac {
        [0.19 + 0.38 * h, 0.42 - 0.35 * h, 1.]
    } else {
        [1., 0.65 - 0.38 * h, 0.08 + 0.40 * h]
    };
    let [b, g, r] = c.map(|v| (a * (v + (1. - v) * light.clamp(0., 1.))) as u8);
    [b, g, r, a as u8]
}
// An unclamped alpha can exceed 255 near a bright tip. A neighbouring
// segment's dimmer halo must never paint over an already white core.
pub(super) fn brightest(dst: &mut [u8], c: [u8; 4]) {
    if dst[3] == 255 && dst[0].min(dst[2]) >= c[0].min(c[2]) {
        return;
    }
    dst.copy_from_slice(&c);
}
pub(super) struct Brush<'a> {
    pub buf: &'a mut [u8],
    pub w: i32,
    pub scale: f32,
    pub mac: bool,
    pub panel: bool,
}
impl<'a> Brush<'a> {
    pub fn panel(p: &'a mut PixmapMut, s: f32, mac: bool) -> Self {
        Self {
            w: p.width() as i32,
            buf: p.data_mut(),
            scale: s,
            mac,
            panel: true,
        }
    }
    // Max coverage avoids brighter joints on the transparent cursor layer.
    pub fn line(&mut self, a: V, b: V, width: f32, power: f32, hue: f32) {
        if power < 0.003 {
            return;
        }
        let s = self.scale;
        let V(ax, ay) = a * s;
        let V(bx, by) = b * s;
        let dx = bx - ax;
        let dy = by - ay;
        let inv = 1. / (dx * dx + dy * dy).max(0.00001);
        let unit = (s * width).max(0.43);
        let pad = unit * if self.panel { 4.5 } else { 9. };
        let h = self.buf.len() as i32 / 4 / self.w;
        let left = ((ax.min(bx) - pad).floor() as i32).max(0);
        let right = ((ax.max(bx) + pad).ceil() as i32).min(self.w);
        let top = ((ay.min(by) - pad).floor() as i32).max(0);
        let bottom = ((ay.max(by) + pad).ceil() as i32).min(h);
        for y in top..bottom {
            let v = y as f32 + 0.5 - ay;
            for x in left..right {
                let u = x as f32 + 0.5 - ax;
                let t = ((u * dx + v * dy) * inv).clamp(0., 1.);
                let rr = (u - t * dx).powi(2) + (v - t * dy).powi(2);
                if rr >= pad * pad {
                    continue;
                }
                let d = rr.sqrt() / unit;
                let core = (1. - d / 1.74).max(0.);
                let halo = (1. - d / if self.panel { 4.5 } else { 11. })
                    .max(0.)
                    .powi(3);
                let alpha = 255.
                    * power
                    * (0.96 * core + 0.51 * halo + 0.21 * (1. - d / 4.).max(0.).powi(2));
                let k = ((y * self.w + x) * 4) as usize;
                let dst = &mut self.buf[k..k + 4];
                if !self.panel && alpha <= dst[3] as f32 {
                    continue;
                }
                let c = color(self.mac, hue, core * 1.16, alpha);
                if self.panel {
                    let inverse = 255 - c[3] as u16;
                    for (out, v) in dst.iter_mut().zip(c) {
                        *out = v + ((*out as u16 * inverse) / 255) as u8
                    }
                } else {
                    brightest(dst, c)
                }
            }
        }
    }
    pub fn bolt(&mut self, a: V, b: V, t: f32, power: f32) {
        let n = (b - a).unit().normal();
        let size = ((b - a).len() * 0.09).min(4.);
        let steps = ((b - a).len() / 3.4).ceil().clamp(3., 110.) as i32;
        let mut prev = a;
        for i in 1..=steps {
            let u = i as f32 / steps as f32;
            let p = a.mix(b, u) + n * (size * flicker(77 + i, t, 39.) * (PI * u).sin());
            self.line(prev, p, 0.96, power, 1. - u);
            if i % 8 == 4 {
                let mid = p + (b - a).unit() * 3. + n * size;
                self.line(p, mid, 0.53, power * 0.72, u);
                self.line(
                    mid,
                    mid + (b - a).unit() * 5. - n * (size * 0.6),
                    0.42,
                    power * 0.45,
                    u,
                );
            }
            prev = p
        }
    }
    pub fn contact(&mut self, p: V, r: f32, t: f32, dir: f32) {
        if !(0. ..330.).contains(&t) {
            return;
        }
        let end = (t / 174.).min(1.);
        let start = ((t - 130.) / 200.).max(0.);
        let at = |i: i32| {
            let f = i as f32 / 32.;
            let angle = dir * (PI * 0.85 + TAU * (start + (end - start) * f));
            p + V::polar(angle) * (r + voltage(i, t).0 * 0.61)
        };
        let mut prev = at(0);
        for i in 1..=32 {
            let pt = at(i);
            self.line(prev, pt, 0.93, 1. - start, i as f32 / 32.);
            if t > 155. && i % 7 == 3 {
                let d = (pt - p).unit();
                let tip = pt + (d + d.normal()) * (3. + start * 2.);
                self.line(pt, tip, 0.56, 1. - start, 0.5);
                self.line(tip, tip + d.normal() * 3. - d * 2., 0.4, 1. - start, 0.4)
            }
            prev = pt;
        }
    }
}
