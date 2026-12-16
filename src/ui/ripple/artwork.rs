//! Offline README images. Synthetic input, normal Rust renderers, no desktop capture.
use super::*;
use crate::{
    draw,
    engine::Point,
    render_tests::{demo_layout, image},
    text::{self, Font},
    ui::{anim, icons, Panel},
};
use tiny_skia::{Pixmap, PixmapRef, Transform};

fn label(p: &mut Pixmap, x: i32, y: i32, s: &str, scale: f32, rgb: u32) {
    let (w, h) = (p.width() as i32, p.height() as i32);
    text::draw(
        p.data_mut(),
        [w, h, x, y],
        s,
        Font::Title,
        (rgb, 255),
        scale,
    );
}

fn backdrop(w: u32, h: u32) -> Pixmap {
    let mut p = Pixmap::new(w, h).unwrap();
    for (i, c) in p.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i as u32 % w) as f32 / w as f32;
        let y = (i as u32 / w) as f32 / h as f32;
        let blue = (-4. * ((x - 0.91).powi(2) + (y - 0.27).powi(2))).exp();
        let coral = (-6. * ((x - 0.05).powi(2) + (y - 0.82).powi(2))).exp();
        c.copy_from_slice(&[
            (34. + 66. * blue + 19. * coral) as u8,
            (17. + 27. * blue + 4. * coral) as u8,
            (12. + 41. * coral + 5. * blue) as u8,
            255,
        ]);
    }
    p
}

fn crossing(p: &mut Pixmap, x: i32, y: i32, to_mac: bool, scale: f32, slope: f32) {
    let sign = if to_mac { -1 } else { 1 };
    let ms = 44.;
    let mut tip = (0., 0.);
    for mac in [false, true] {
        let arriving = mac == to_mac;
        let cue = Cue {
            point: Point::default(),
            side: if mac { Side::Right } else { Side::Left },
            arriving,
        };
        let mut fx = Ripple::new(cue, scale);
        fx.mac_color = mac;
        let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
        let direction = if arriving { slope } else { -slope };
        let motion = Motion {
            energy: 0.86,
            axis: Axis::new(1., direction),
            ..Motion::default()
        };
        let mut companion = fx.following();
        let mut light = vec![0; (companion.w * companion.h * 4) as usize];
        if arriving {
            let mut trail = Trail::default();
            let mut f = filament::Filament::new(cue.point, cue.side);
            for i in 1..=8 {
                let t = ms * i as f32 / 8.;
                let d = scale * 2.4 * t;
                let pt = Point {
                    x: sign * (d * motion.axis.inward).round() as i32,
                    y: (d * motion.axis.along).round() as i32,
                };
                trail.frame(fx, &mut buf, t / 1000., pt, motion);
                f.frame(&mut companion, &mut light, t, pt);
                tip = ((x + pt.x) as f32, (y + pt.y) as f32);
            }
        } else {
            fx.release(&mut buf, ms / 1000., motion);
        }
        let offset = if mac { x - 3 } else { x + 3 };
        let blit = |p: &mut Pixmap, fx: Ripple, buf: &[u8], ox: i32, oy: i32| {
            let layer = PixmapRef::from_bytes(buf, fx.w as u32, fx.h as u32).unwrap();
            p.draw_pixmap(
                offset + ox,
                y + oy,
                layer,
                &Default::default(),
                Transform::identity(),
                None,
            );
        };
        blit(p, fx, &buf, if mac { -fx.w } else { 0 }, -fx.h / 2);
        if arriving {
            let (ox, oy) = companion.origin(0, 0);
            blit(p, companion, &light, ox, oy);
        }
    }
    let pts = [(0., 0.), (13., 5.4), (7.9, 7.8), (5.4, 13.)]
        .map(|(u, v)| (tip.0 + u * scale, tip.1 + v * scale));
    draw::stroke_outline(&mut p.as_mut(), &pts, scale * 1.35, 0x060a19);
    p.fill_path(
        &draw::outline_path(&pts, 0., 0.).unwrap(),
        &draw::paint(0xfafcff, 255),
        tiny_skia::FillRule::Winding,
        Transform::identity(),
        None,
    );
}

#[test]
#[ignore = "Render the GitHub cover and both crossing directions"]
fn arrow_artwork() {
    std::fs::create_dir_all("target/previews").unwrap();
    anim::set_reduced(true);
    let mut p = backdrop(1440, 880);
    draw::fill_rect(&mut p.as_mut(), 718., 0., 4., 880., 0xa7afdc, 48);
    draw::fill_rect(&mut p.as_mut(), 0., 439., 1440., 2., 0xa7afdc, 40);
    for (row, to_mac) in [true, false].into_iter().enumerate() {
        let y = 220 + row as i32 * 440;
        crossing(
            &mut p,
            720,
            y,
            to_mac,
            2.2,
            if to_mac { -0.30 } else { 0.30 },
        );
        label(&mut p, 58, y - 44, "macOS", 2.35, 0xff9a9b);
        label(
            &mut p,
            58,
            y + 13,
            if to_mac { "Arrival" } else { "Departure" },
            1.5,
            0xe4d9ee,
        );
        label(&mut p, 1160, y - 44, "Windows", 2.35, 0x88c6ff);
        label(
            &mut p,
            1160,
            y + 13,
            if to_mac { "Departure" } else { "Arrival" },
            1.5,
            0xd4e5ff,
        );
    }
    std::fs::write("target/previews/trail.png", image(&p)).unwrap();

    let mut p = backdrop(1600, 960);
    icons::logo(&mut p.as_mut(), 82., 68., 70., None);
    label(&mut p, 167, 76, "SkyGlide", 2.6, 0xffffff);
    label(&mut p, 87, 202, "One mouse.", 5.0, 0xf9fbff);
    label(&mut p, 87, 305, "Two computers.", 5.0, 0x86c9ff);
    draw::fill_rect(&mut p.as_mut(), 437., 476., 3., 300., 0xa7afdc, 50);
    crossing(&mut p, 438, 626, true, 1.95, -0.32);
    label(&mut p, 88, 778, "macOS", 1.9, 0xff9a9b);
    label(&mut p, 628, 778, "Windows", 1.9, 0x88c6ff);
    let a = demo_layout(2, 1);
    let mut panel = Panel::new(&a, 1.6);
    let (w, h) = panel.size();
    let mut pix = Pixmap::new(w as u32, h as u32).unwrap();
    panel.paint(pix.data_mut(), None);
    let (x, y) = (1510 - w, (960 - h) / 2);
    for i in 1..=28 {
        let j = i as f32 * 1.5;
        draw::fill_rrect(
            &mut p.as_mut(),
            [
                x as f32 - j,
                y as f32 + 14. - j,
                w as f32 + j * 2.,
                h as f32 + j * 2.,
            ],
            24. + j,
            0x030613,
            5,
        );
    }
    p.draw_pixmap(
        x,
        y,
        pix.as_ref(),
        &Default::default(),
        Transform::identity(),
        None,
    );
    std::fs::write("target/previews/skyglide.png", image(&p)).unwrap();
}
