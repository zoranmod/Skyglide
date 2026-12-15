//! The cursor layer moves independently of the seam. Never retain a route
//! beyond the current arrival. Distances are in logical pixels.
use super::{Ripple, Side};
use crate::engine::Point;
use crate::ui::electric::{flicker, smooth, voltage, Brush, V};
use std::f32::consts::{PI, TAU};

pub(super) const SIZE: i32 = 276;
const BURST: f32 = 390.;
pub(super) struct Filament {
    path: [V; 64],
    len: usize,
    anchor: Point,
    dir: V,
    frozen: bool,
    pub(super) limit: f32,
}
impl Filament {
    pub fn new(p: Point, side: Side) -> Self {
        let dir = match side {
            Side::Left => V(1., 0.),
            Side::Right => V(-1., 0.),
            Side::Top => V(0., 1.),
            Side::Bottom => V(0., -1.),
        };
        Self {
            path: [V::default(); 64],
            len: 1,
            anchor: p,
            dir,
            frozen: false,
            limit: 132.,
        }
    }
    fn sample(&mut self, point: Point, factor: f32) {
        let d = V(
            point.x.saturating_sub(self.anchor.x) as f32,
            point.y.saturating_sub(self.anchor.y) as f32,
        ) * factor;
        if d.len() < 0.01 {
            return;
        }
        self.anchor = point;
        let mut length = 0.;
        let mut prev = V::default();
        let mut direction = None;
        let mut keep = 0;
        for p in &mut self.path[..self.len] {
            *p = *p - d;
            let step = (*p - prev).len();
            let at =
                |distance: f32| prev.mix(*p, ((distance - length) / step.max(0.001)).clamp(0., 1.));
            if length + step >= 32. && direction.is_none() {
                direction = Some(at(32.))
            }
            keep += 1;
            if length + step >= self.limit {
                *p = at(self.limit);
                break;
            }
            prev = *p;
            length += step;
        }
        let tangent = direction.unwrap_or(self.path[keep - 1]);
        if tangent.len() > 0.1 {
            self.dir = tangent.unit() * -1.
        }
        keep = keep.min(self.path.len() - 1);
        self.path.copy_within(0..keep, 1);
        self.path[0] = V::default();
        self.len = keep + 1;
    }
    pub fn frame(&mut self, fx: &mut Ripple, buf: &mut [u8], t: f32, point: Point) -> bool {
        if t >= 610. {
            return false;
        }
        let scale = fx.scale / fx.pixels_per_coord;
        if !self.frozen {
            self.sample(point, 1. / scale);
            self.frozen = t >= BURST
        }
        let wind = smooth((t - 130.) / 144.);
        let turn = smooth((t - 66.) / 64.);
        let side = fx.cue.side;
        let spin = if matches!(side, Side::Left | Side::Bottom) {
            1.
        } else {
            -1.
        };
        let n = self.dir.normal() * spin;
        let radius = (11. - 4. * smooth((t - 342.) / 48.)) * turn;
        let mut length = 0.;
        let mut lo = V::default();
        let mut hi = lo;
        for p in self.path[..self.len].windows(2) {
            length += (p[1] - p[0]).len();
            lo = V(lo.0.min(p[1].0), lo.1.min(p[1].1));
            hi = V(hi.0.max(p[1].0), hi.1.max(p[1].1))
        }
        // Centre on the path bounds while winding, then on the pointer.
        let shift = (lo + hi) * (0.5 * (1. - wind) * scale);
        let origin = Point {
            x: self.anchor.x + (shift.0.round() as i32) - fx.w / (2 * fx.pixels_per_coord as i32),
            y: self.anchor.y + (shift.1.round() as i32) - fx.h / (2 * fx.pixels_per_coord as i32),
        };
        fx.follow = Some(origin);
        let c = V(
            (self.anchor.x - origin.x) as f32,
            (self.anchor.y - origin.y) as f32,
        ) * (1. / scale);
        let mut brush = Brush {
            buf,
            w: fx.w,
            mac: fx.mac_color,
            scale: fx.scale,
            panel: false,
        };
        brush.buf.fill(0);
        let hue = |v: V| 0.5 + 0.476 * if side.vertical() { v.0 } else { v.1 };
        let joint = c - n * radius;
        let mut wire = [joint; 33];
        let mut last = joint;
        let mut distance = 0.;
        let uncoiled = length * (1. - wind);
        let bend = length.clamp(0.001, 54.);
        // Subdivide long deltas so a fast flick still curls into the tangent.
        for pair in self.path[..self.len].windows(2) {
            if distance >= uncoiled {
                break;
            }
            let d = (pair[1] - pair[0]).len();
            let visible = d.min(uncoiled - distance);
            let steps = (visible / 3.).ceil() as i32;
            for step in 1..=steps {
                let advance = visible * step as f32 / steps as f32;
                let back = distance + advance;
                let shift = smooth(1. - back / bend);
                let p = c + pair[0].mix(pair[1], advance / d.max(0.001)) - n * (shift * radius);
                let gain = 0.04 + 0.96 * smooth(1. - back / uncoiled);
                brush.line(
                    last,
                    p,
                    1.16 * (0.52 + 0.48 * gain),
                    gain,
                    hue(n * (-turn * shift)),
                );
                last = p
            }
            distance += d;
        }
        let time = t.min(BURST);
        let count = (32. * wind).ceil() as usize;
        for i in 1..=count {
            let (offset, skew) = voltage(i as i32, time);
            let a = TAU * i as f32 / 32. + skew;
            let v = self.dir * a.sin() - n * a.cos();
            let p = wire[i - 1].mix(
                c + v * (radius + offset),
                (32. * wind - i as f32 + 1.).clamp(0., 1.),
            );
            wire[i] = p;
            if t < BURST {
                let current = (2. * a - t * 0.056).cos().max(0.).powi(4);
                let power = 0.8 + 0.27 * current + 0.13 * flicker(i as i32 * 71, t, 26.);
                brush.line(wire[i - 1], p, 1., power, hue(v));
            }
        }
        if t < BURST {
            for (k, (first, end)) in [(2, 8), (10, 15), (18, 24), (25, 31)]
                .into_iter()
                .enumerate()
            {
                if count < end {
                    break;
                }
                let phase = t * 0.043 + k as f32 * 3.41;
                let gain = smooth((t - 165.) / 44.)
                    * smooth((wind - end as f32 / 32.) * 17.)
                    * (0.57 + 0.31 * phase.sin());
                let mut prev = wire[first];
                for (j, &base) in wire.iter().enumerate().take(end + 1).skip(first + 1) {
                    let u = (j - first) as f32 / (end - first) as f32;
                    let v = (base - c).unit();
                    let q = base
                        + v * ((PI * u).sin()
                            * (3.8
                                + 1.9 * flicker(410 + j as i32, t, 26.)
                                + 1.4 * (3. * j as f32 + phase).sin()));
                    brush.line(prev, q, 0.48, gain, hue(v));
                    if j == first + 3 {
                        let tip = q + v * 2. + v.normal() * spin * 2.;
                        brush.line(q, tip, 0.39, gain, hue(v));
                        brush.line(tip, tip + v * 2. - v.normal(), 0.33, gain * 0.7, hue(v));
                    }
                    prev = q
                }
            }
            let flash = (-((t - 274.) / 17.).powi(2)).exp();
            let tip = wire[count];
            brush.line(
                tip,
                tip,
                1.95,
                0.23 * turn * (1. - smooth((t - 261.) / 48.)) + 0.65 * flash,
                hue(n * (-1.)),
            );
        } else {
            let age = t - BURST;
            let spread = 1. - (-age / 43.).exp();
            let tear = smooth(age / 34.);
            let nodes = [0., 0.167, 0.396, 0.514, 0.777, 1.];
            for (k, life) in [177., 215., 148., 193., 164.].into_iter().enumerate() {
                if age >= life {
                    continue;
                }
                let gain = 1. - smooth((age / life - 0.23) / 0.77);
                let width = nodes[k + 1] - nodes[k];
                let steps = (70_f32 * width).round() as i32;
                let gap = smooth((age - 24. - k as f32 * 4.) / 90.);
                let mut prev = None;
                let mut prev_bridge = None;
                for j in 0..=steps {
                    let u = j as f32 / steps as f32;
                    let f = nodes[k] + width * (0.16 * gap + u * (1. - 0.37 * gap));
                    let seed = k as i32 * 211 + j * 3;
                    let ix = (f * 32.).floor().min(31.) as usize;
                    let base = wire[ix].mix(wire[ix + 1], f * 32. - ix as f32);
                    let a = TAU * f + 0.17 * spread;
                    let v = self.dir * a.sin() - n * a.cos();
                    let angle = v.1.atan2(v.0);
                    let kink = 2.6 * flicker(seed, age, 21.)
                        + 3. * flicker(seed + 6, age, 49.)
                        + if j % 2 == 0 { 1.5 } else { -1.5 };
                    let e = (PI * u).sin().max(0.);
                    let r = 7.
                        + spread
                            * (28.
                                + 3.2 * (3. * angle + 0.5).sin()
                                + 2.3 * (5. * angle - 0.4).cos()
                                + 1.5 * (8. * angle + age * 0.028).sin())
                        + tear * kink * e.sqrt();
                    let q = base.mix(c + v * r, tear);
                    let branch = q + v
                        * ((if k % 2 == 0 { 1. } else { -1. })
                            * (PI * ((u - 0.18) / 0.67).clamp(0., 1.)).sin()
                            * tear
                            * (7.5 + 3. * flicker(seed + 21, age, 41.)));
                    if let Some(p) = prev {
                        brush.line(p, q, 0.96, gain, hue(v))
                    }
                    if let Some(p) = prev_bridge {
                        brush.line(p, branch, 0.48, gain * tear * 0.75, hue(v))
                    }
                    if j == steps / 2 {
                        let tip = q + v.normal() * 5. - v * 4.;
                        brush.line(q, tip, 0.47, gain * tear, hue(v));
                        brush.line(
                            tip,
                            tip + v.normal() * 2. - v * 6.,
                            0.35,
                            gain * tear,
                            hue(v),
                        )
                    }
                    prev = Some(q);
                    prev_bridge = Some(branch);
                }
            }
        }
        let dt = t - BURST;
        if (-26. ..73.).contains(&dt) {
            let energy = if dt < 0. {
                smooth(1. + dt / 26.)
            } else {
                1. - smooth(dt / 73.)
            };
            brush.line(c, c, 2.9, energy * 0.82, 0.5)
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Cue;
    fn layer(mac: bool) -> Ripple {
        let mut fx = Ripple::mac(Cue {
            side: Side::Left,
            arriving: true,
            point: Point { x: -1500, y: 200 },
        })
        .following();
        fx.mac_color = mac;
        fx
    }
    #[test]
    fn moving_ring_tracks_fast_motion_then_bursts_in_place_and_ends() {
        for mac in [false, true] {
            let mut fx = layer(mac);
            let mut f = Filament::new(fx.cue.point, fx.cue.side);
            let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
            for ms in [36, 78, 186, 274, 300, 335, 375, 390, 426, 460, 501, 548] {
                let p = Point {
                    x: ms * 3 - 1500,
                    y: 200 + ms,
                };
                assert!(f.frame(&mut fx, &mut buf, ms as f32, p));
                let (x, y) = fx.origin(0, 0);
                let mut count = 0;
                let mut sum = 0;
                for (i, b) in buf.as_chunks::<4>().0.iter().enumerate() {
                    if b[3] == 0 {
                        continue;
                    }
                    count += 1;
                    assert!(b[..3].iter().all(|v| *v <= b[3]));
                    sum += i32::from(b[2]) - i32::from(b[0]);
                    let xx = i as i32 % fx.w;
                    let yy = i as i32 / fx.w;
                    assert!(xx > 0 && yy > 0 && xx < fx.w - 1 && yy < fx.h - 1);
                }
                assert!(count > 30 && if mac { sum > 0 } else { sum < 0 });
                if ms >= 274 {
                    assert_eq!(
                        (x + SIZE / 2, y + SIZE / 2),
                        (ms.min(390) * 3 - 1500, 200 + ms.min(390))
                    )
                }
                if ms == 300 {
                    assert!(buf[((fx.h / 2 * fx.w + fx.w / 2) * 4 + 3) as usize] < 12)
                }
            }
            assert!(!f.frame(&mut fx, &mut buf, 610., Point::default()));
        }
    }

    #[test]
    #[ignore = "Offline reference of both native arrival palettes"]
    fn electric_sheet() {
        let w = 5 * 250usize;
        let h = 2 * 220usize;
        let mut image = vec![0; w * h * 3];
        for (row, mac) in [false, true].into_iter().enumerate() {
            let mut fx = layer(mac);
            let mut f = Filament::new(fx.cue.point, fx.cue.side);
            let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
            let mut col = 0;
            for ms in (0..=500).step_by(5) {
                let p = Point {
                    x: fx.cue.point.x + ms.min(200),
                    y: 200 + ms.min(200) / 3,
                };
                f.frame(&mut fx, &mut buf, ms as f32, p);
                if ![100, 200, 300, 395, 450].contains(&ms) {
                    continue;
                }
                let (x, y) = fx.origin(0, 0);
                for v in 0..220 {
                    for u in 0..250 {
                        let px = (p.x - x) * 2 + u - if col < 2 { 166 } else { 125 };
                        let py = (p.y - y) * 2 + v - 110;
                        let off = ((row * 220 + v as usize) * w + col * 250 + u as usize) * 3;
                        let b = if px >= 0 && px < fx.w && py >= 0 && py < fx.h {
                            let j = ((py * fx.w + px) * 4) as usize;
                            &buf[j..j + 4]
                        } else {
                            &[0; 4]
                        };
                        for k in 0..3 {
                            image[off + k] =
                                b[2 - k] + (([13u16, 16, 22][k] * (255 - b[3] as u16)) / 255) as u8;
                        }
                    }
                }
                col += 1;
            }
        }
        std::fs::create_dir_all("target/previews").unwrap();
        let file = std::fs::File::create("target/previews/electric.png").unwrap();
        let mut enc = png::Encoder::new(file, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&image)
            .unwrap();
    }
}
