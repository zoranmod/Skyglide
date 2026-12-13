use crate::draw::*;
use tiny_skia::{
    FillRule, GradientStop, LineCap, LineJoin, LinearGradient, PathBuilder, PixmapMut, Point,
    SpreadMode, Stroke, Transform,
};

pub fn logo(p: &mut PixmapMut, x: f32, y: f32, size: f32, mono: Option<u32>) {
    let s = size / 40.;
    let tr = Transform::from_scale(s, s).post_translate(x, y);
    let mut brush = paint(mono.unwrap_or(0x428bff), 255);
    if mono.is_none() {
        let stops = vec![
            GradientStop::new(0., col(0x8c52e5, 255)),
            GradientStop::new(0.55, col(0x446cfa, 255)),
            GradientStop::new(1., col(0x17b7f2, 255)),
        ];
        if let Some(g) = LinearGradient::new(
            Point::from_xy(4., 37.),
            Point::from_xy(28., 4.),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            brush.shader = g
        }
    }
    let mut b = PathBuilder::new();
    b.move_to(8., 4.);
    b.quad_to(7., 1., 10., 2.);
    b.line_to(30., 11.);
    b.quad_to(33., 12.5, 30., 13.5);
    b.line_to(20.7, 15.9);
    b.line_to(17., 25.);
    b.quad_to(15.5, 28., 14.7, 25.);
    b.close();
    b.move_to(27., 7.);
    b.cubic_to(47., 7., 46., 28., 8., 36.);
    b.line_to(7., 32.);
    b.cubic_to(38., 26., 44., 11., 27., 7.);
    b.close();
    b.push_circle(6.5, 34., 3.3);
    if let Some(path) = b.finish() {
        p.fill_path(&path, &brush, FillRule::Winding, tr, None)
    }
}
#[derive(Clone, Copy)]
pub enum Icon {
    Display,
    Laptop,
    Mouse,
    Keyboard,
    Swap,
    Cog,
    Quit,
    Add,
    Right,
    Remove,
    Tick,
    Shield,
    Pencil,
    Update,
}
pub fn icon(p: &mut PixmapMut, i: Icon, cx: f32, cy: f32, z: f32, rgb: u32) {
    let mut b = PathBuilder::new();
    let line = |b: &mut PathBuilder, x, y, u, v| {
        b.move_to(x, y);
        b.line_to(u, v)
    };
    let rect = |b: &mut PathBuilder, x, y, w, h, r| {
        if let Some(q) = rrect(x, y, w, h, r) {
            b.push_path(&q)
        }
    };
    match i {
        Icon::Display => {
            rect(&mut b, 1.5, 2.5, 17., 12., 2.);
            line(&mut b, 10., 14.5, 10., 17.5);
            line(&mut b, 6., 17.5, 14., 17.5);
        }
        Icon::Laptop => {
            rect(&mut b, 3., 3., 14., 10.5, 1.5);
            b.move_to(3., 13.5);
            b.line_to(1., 16.);
            b.quad_to(1., 17., 3., 17.);
            b.line_to(17., 17.);
            b.quad_to(19., 17., 19., 16.);
            b.line_to(17., 13.5);
        }
        Icon::Mouse => {
            b.move_to(2., 3.);
            b.quad_to(1.5, 1.2, 3.3, 1.9);
            b.line_to(18., 8.1);
            b.quad_to(19.8, 9., 17.8, 9.8);
            b.line_to(11.8, 11.7);
            b.line_to(9.7, 17.9);
            b.quad_to(9., 19.6, 8.2, 18.);
            b.close();
        }
        Icon::Keyboard => {
            rect(&mut b, 0.3, 3., 19.4, 14., 2.3);
            for y in [6.5, 10.] {
                for x in [3.6, 6.8, 10., 13.2, 16.4] {
                    b.push_circle(x, y, 0.98);
                }
            }
            rect(&mut b, 5., 12.6, 10., 1.8, 0.8);
        }
        Icon::Swap => {
            line(&mut b, 2., 6., 17., 6.);
            b.move_to(14., 2.5);
            b.line_to(17.5, 6.);
            b.line_to(14., 9.5);
            line(&mut b, 18., 14., 3., 14.);
            b.move_to(6., 10.5);
            b.line_to(2.5, 14.);
            b.line_to(6., 17.5);
        }
        Icon::Quit => {
            line(&mut b, 10., 1.5, 10., 9.);
            b.move_to(5., 4.5);
            b.cubic_to(-2., 10.5, 4., 18.5, 10., 18.);
            b.cubic_to(16., 18.5, 22., 10.5, 15., 4.5);
        }
        Icon::Cog => {
            b.push_circle(10., 10., 3.);
            for j in 0..32 {
                let a = (j as f32 + 0.5) * std::f32::consts::TAU / 32.;
                let radius = if matches!(j % 4, 0 | 3) { 8.9 } else { 7. };
                let (x, y) = (10. + a.cos() * radius, 10. + a.sin() * radius);
                if j == 0 {
                    b.move_to(x, y)
                } else {
                    b.line_to(x, y)
                }
            }
            b.close()
        }
        Icon::Add => {
            line(&mut b, 3., 10., 17., 10.);
            line(&mut b, 10., 3., 10., 17.);
        }
        Icon::Right => {
            line(&mut b, 7., 4., 13., 10.);
            b.line_to(7., 16.)
        }
        Icon::Remove => {
            line(&mut b, 5., 5., 15., 15.);
            line(&mut b, 15., 5., 5., 15.);
        }
        Icon::Tick => {
            line(&mut b, 3., 10., 8., 15.);
            b.line_to(17., 5.)
        }
        Icon::Update => {
            b.move_to(16.5, 7.);
            b.cubic_to(13., -0.8, 2.8, 2., 2.8, 10.);
            b.cubic_to(2.8, 18.8, 15., 20.5, 17.3, 11.8);
            b.move_to(16.7, 2.5);
            b.line_to(16.7, 7.2);
            b.line_to(12., 7.2);
        }
        Icon::Pencil => {
            b.move_to(3., 17.);
            b.line_to(4., 12.6);
            b.line_to(13.6, 3.);
            b.quad_to(14.8, 1.8, 16., 3.);
            b.line_to(17., 4.);
            b.quad_to(18.2, 5.2, 17., 6.4);
            b.line_to(7.4, 16.);
            b.close();
            line(&mut b, 12., 4.6, 15.4, 8.);
        }
        Icon::Shield => {
            b.move_to(10., 1.);
            b.line_to(17., 4.);
            b.line_to(17., 9.);
            b.quad_to(17., 15., 10., 19.);
            b.quad_to(3., 15., 3., 9.);
            b.line_to(3., 4.);
            b.close();
        }
    }
    let stroke = Stroke {
        width: 1.6,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    if let Some(q) = b.finish() {
        if matches!(i, Icon::Mouse | Icon::Keyboard) {
            p.fill_path(
                &q,
                &paint(rgb, 255),
                FillRule::EvenOdd,
                Transform::from_scale(z / 20., z / 20.).post_translate(cx - z / 2., cy - z / 2.),
                None,
            );
            return;
        }
        p.stroke_path(
            &q,
            &paint(rgb, 255),
            &stroke,
            Transform::from_scale(z / 20., z / 20.).post_translate(cx - z / 2., cy - z / 2.),
            None,
        )
    }
}
