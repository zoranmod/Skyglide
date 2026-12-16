//! A single outline pinches at the seam and opens on the next computer.
//! Work in edge coordinates so mirrored and rotated screens share the same samples.
use super::{Motion, Ripple, Side, Trail};
use crate::ui::electric::{brightest, color, flicker, smooth, V};

#[derive(Clone, Copy)]
struct Knot {
    p: V,
    power: f32,
    tint: f32,
}

struct Canvas<'a> {
    fx: Ripple,
    buf: &'a mut [u8],
    gain: f32,
}

impl Canvas<'_> {
    // Closest point on a short segment. Keep only the strongest contribution
    // at joins, and share one distance calculation between the core and glow.
    fn line(&mut self, a: Knot, b: Knot, width: f32, halo: f32) {
        let fx = self.fx;
        let vertical = fx.cue.side.vertical();
        let reverse = matches!(fx.cue.side, Side::Right | Side::Bottom);
        let (depth, span) = if vertical { (fx.h, fx.w) } else { (fx.w, fx.h) };
        let center = V(0., span as f32 * 0.5);
        let start = a.p * fx.scale + center;
        let end = b.p * fx.scale + center;
        let delta = end - start;
        let inv = 1. / (delta.0 * delta.0 + delta.1 * delta.1).max(0.00001);
        let unit = (fx.scale * width).max(0.43);
        let peak = self.gain * a.power.max(b.power);
        if peak < 0.003 {
            return;
        }
        // Beyond d = 4 only the cubic halo contributes. Ignore pixels whose
        // maximum alpha rounds down to zero, retaining a small safety margin.
        let visible = (halo * (1. - (0.995 / (255. * peak * 0.58)).cbrt())).max(4.);
        let pad = (unit * halo).min(unit * (0.52 + 0.48 * a.power.max(b.power)) * visible + 0.01);
        let x0 = ((start.0.min(end.0) - pad).floor() as i32).max(0);
        let x1 = ((start.0.max(end.0) + pad).ceil() as i32).min(depth);
        let y0 = ((start.1.min(end.1) - pad).floor() as i32).max(0);
        let y1 = ((start.1.max(end.1) + pad).ceil() as i32).min(span);
        for y in y0..y1 {
            let v = y as f32 + 0.5 - start.1;
            for x in x0..x1 {
                let u = x as f32 + 0.5 - start.0;
                let f = ((u * delta.0 + v * delta.1) * inv).clamp(0., 1.);
                let r2 = (u - f * delta.0).powi(2) + (v - f * delta.1).powi(2);
                if r2 >= pad * pad {
                    continue;
                }
                let i = if reverse { depth - 1 - x } else { x };
                let index = (if vertical {
                    i * span + y
                } else {
                    y * depth + i
                }) as usize
                    * 4;
                let power = a.power + (b.power - a.power) * f;
                let d = r2.sqrt() / (unit * (0.52 + 0.48 * power));
                let core = (1. - d / 1.74).max(0.);
                let glow = (1. - d / halo).max(0.).powi(3);
                let alpha = 255.
                    * self.gain
                    * power
                    * (0.96 * core + 0.58 * glow + 0.21 * (1. - d / 4.).max(0.).powi(2));
                if alpha <= self.buf[index + 3] as f32 {
                    continue;
                }
                let hue = 0.5 + (a.tint + f * (b.tint - a.tint)) / 84.;
                brightest(
                    &mut self.buf[index..index + 4],
                    color(fx.mac_color, hue, core, alpha),
                );
            }
        }
    }
}

impl Ripple {
    pub(super) fn arrow(
        self,
        buf: &mut [u8],
        ms: f32,
        motion: Motion,
        strength: f32,
        path: Option<&Trail>,
    ) {
        buf.fill(0);
        let opening = self.cue.arriving;
        let e = motion.energy;
        let contact = motion.contact_ms;
        let age = contact.unwrap_or(ms + 180.);
        let beat = age / 440. + age.min(780.) / 940.;
        let phase = beat * std::f32::consts::TAU;
        let breath = phase.sin();
        let expand = 185. - 80. * e;
        let p = if opening {
            1. - (ms / expand).clamp(0., 1.)
        } else {
            ((ms + 180.) / 310.).clamp(0., 1.)
        };
        let gain = strength
            * if opening {
                1. - smooth((ms - 145.) / 179.)
            } else {
                1. - smooth((ms - 56.) / 74.)
            };
        if gain <= 0. {
            return;
        }
        // The wings and travelling current keep moving with a motionless pointer.
        let shell = if contact.is_some() {
            0.58 + 0.42 * (1. - (1. - (age / 95.).min(1.)).powi(3))
        } else {
            1.
        };
        let length = motion.reach() * (1. - p.powf(2.65)) * shell;
        let width = (41. + 46. * e) * (1. - p.powf(1.55)) * shell * (1. + 0.084 * breath);
        let height = (63. + 40. * e) * (1. - p.powf(1.85)) * shell;
        let handoff = if opening {
            1. - smooth((ms - 65.) / 84.)
        } else {
            1.
        };
        let pulse = if contact.is_some() {
            0.5 + 0.5 * phase.cos()
        } else {
            (-(ms / 38.).powi(2)).exp()
        };
        let center = |d: f32| {
            let axis = path
                .filter(|_| d > 0.)
                .map_or(motion.axis, |trail| trail.axis_at(self, d));
            V(axis.inward * d, axis.along * d + motion.offset)
        };
        let mut canvas = Canvas {
            fx: self,
            buf,
            gain,
        };
        // Evaluate both wings at the same distance along the sampled path.
        let segments = (length.max(height) / 6.).ceil().max(5.) as usize;
        let mut previous = [Knot {
            p: V(0., 0.),
            power: 0.,
            tint: 0.,
        }; 9];
        for i in 0..=segments {
            let u = i as f32 / segments as f32;

            let fade = if opening {
                1. - smooth((ms - 114. - 121. * u) / 88.)
            } else {
                1.
            };
            let tail = fade * (1. - smooth((u - 0.57) / 0.43));
            let bend = width
                * (u.powf(1.64)
                    + 0.052 * (std::f32::consts::PI * u).sin() * (phase * 1.23 + 5. * u).sin());
            let axis = center(length * u);
            let inner = center(length * u * 0.84);
            let mut stroke = |key: usize, k: Knot, weight, halo| {
                if i > 0 || (key >= 7 && previous[key].power > 0.) {
                    canvas.line(previous[key], k, weight, halo);
                }
                previous[key] = k;
            };
            for (j, sign) in [-1., 1.].into_iter().enumerate() {
                let delay = 0.13 * j as f32;
                let cycle = (beat - delay).rem_euclid(1.);
                let crest = if contact.is_some() {
                    1.02 - cycle * 1.22
                } else if opening {
                    -0.06 + 1.15 * (ms / (expand + 65.) - delay * 0.52).clamp(0., 1.)
                } else {
                    0.20 - 0.96 * (ms / 130.) - delay * 0.48
                };
                let bright = (-((u - crest) / 0.105).powi(2)).exp();
                let amp = tail
                    * (0.72 - 0.26 * u
                        + 0.91 * bright
                        + 0.15 * (14. * u + if opening { -1. } else { 1. } * age * 0.031).cos());

                stroke(
                    j,
                    Knot {
                        p: axis + V(0., sign * bend),
                        power: amp,
                        tint: sign * (9. + 33. * u),
                    },
                    1.03 + 0.19 * e,
                    18.,
                );
                stroke(
                    j + 2,
                    Knot {
                        p: inner + V(0., sign * bend * 0.43),
                        power: amp * 0.65,
                        tint: sign * (7. + 21. * u),
                    },
                    0.68,
                    14.,
                );
                // Short electrical links between the two strands, only at the travelling crest.
                if i == 0 && (0.08..0.88).contains(&crest) {
                    let a = crest.clamp(0.13, 0.72);
                    let power = smooth((crest - 0.08) / 0.21)
                        * (1. - smooth((crest - 0.66) / 0.22))
                        * if opening {
                            1. - smooth((ms - 144.) / 108.)
                        } else {
                            1.
                        };

                    for k in 0..=10 {
                        let f = k as f32 / 10.;
                        let v = a + 0.145 * f;
                        let drift = (std::f32::consts::PI * f).sin()
                            * (2.6 * flicker(k * 81 + sign as i32, age, 53.)
                                + 1.1 * (8. * k as f32 + age * 0.063).sin());
                        let offset = width
                            * (v.powf(1.64)
                                + 0.052
                                    * (std::f32::consts::PI * v).sin()
                                    * (phase * 1.23 + 5. * v).sin());
                        let node = Knot {
                            p: center(length * v * (1. - 0.14 * f))
                                + V(0., sign * offset * (1. - 0.55 * f) + drift),
                            power,
                            tint: sign * 35.,
                        };
                        stroke(j + 7, node, 0.54, 12.);
                    }
                }
                if !opening {
                    let at = if contact.is_some() {
                        1. - cycle
                    } else {
                        0.94 - 0.94 * p
                    };
                    let spark = (-((u - at) / 0.16).powi(2)).exp();
                    stroke(
                        j + 4,
                        Knot {
                            p: V(0., motion.offset + sign * height * u),
                            power: (1. - u * u) * (0.93 - 0.64 * u + 0.58 * spark),
                            tint: sign * 40. * u,
                        },
                        1.32,
                        16.,
                    );
                }
            }
            stroke(
                6,
                Knot {
                    p: axis,
                    power: handoff * (1. - u.powf(1.3)) * (0.70 + 0.28 * pulse),
                    tint: 0.,
                },
                1.04,
                19.,
            );
        }
    }
}
