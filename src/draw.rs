// Adapted from Skyshot 0683cde (zoranmod), GPL-3.0-or-later.
//! Drawing with tiny-skia. Buffers are BGRA as Windows wants them, so colours swap R and B.

use tiny_skia::*;

// The look of every surface: 0 dark, 1 light, 2 OLED (nearly black). Chosen in the tray panel.
thread_local! {
    // A renderer owns its palette. Offline previews and other renderers must
    // never change the theme in the middle of a frame.
    static THEME: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

pub fn set_theme(t: u8) {
    THEME.set(t.min(2));
}

pub fn theme() -> u8 {
    THEME.get()
}

pub fn pick(dark: u32, light: u32, oled: u32) -> u32 {
    [dark, light, oled][theme() as usize]
}

/// Text.
pub fn ink() -> u32 {
    pick(0xf3f5f8, 0x1a1c21, 0xf5f6f8)
}

/// Text one step quieter (labels of settings).
pub fn soft() -> u32 {
    pick(0xdfe3e9, 0x2a2e35, 0xe3e6ea)
}

/// Secondary text and quiet icons.
pub fn muted() -> u32 {
    pick(0xb3bbc6, 0x566070, 0xb0b7c1)
}

/// The icon of the tool in use, on its accent tile.
pub fn tool_ink() -> u32 {
    pick(0xcfe2ff, 0x0b4fae, 0xcfe2ff)
}

/// The colour of the see-through layers laid over the glass (cards, hover, hairlines): light
/// on the dark themes, dark on the light one.
pub fn layer() -> u32 {
    pick(0xffffff, 0x000000, 0xffffff)
}

/// How strong such a layer is: a dark layer needs less than a light one to show the same,
/// and on the black theme, where the glass gives no light of its own, a light layer needs a
/// shade more (the owner's eye, 2 Dec 2026: the lines were too hard to see on OLED).
pub fn la(a: u8) -> u8 {
    match theme() {
        1 => ((a as u32 * 6 / 10).max(5)) as u8,
        2 => (a as u32 * 14 / 10).min(255) as u8,
        _ => a,
    }
}

/// The tint of the glass, and what a panel is filled with where glass is not possible.
pub fn glass_rgb() -> u32 {
    pick(0x1e2127, 0xf3f4f7, 0x000000)
}

pub fn solid_rgb() -> u32 {
    pick(0x2a2e35, 0xf8f9fb, 0x0b0b0c)
}
pub const ACCENT: u32 = 0x4a90ff;
/// The fill behind white words: a chosen chip or segment, the chosen tab, a main button, the
/// lit row of a menu. It is the accent's own hue, darker, so that white on it reads at 5.5 to 1
/// (on `ACCENT` itself it was 3.1 to 1, too little for small words). `ACCENT` stays for what
/// carries no words: glows, outlines, the hover tile, sliders and switches.
pub const ACCENT_FILL: u32 = 0x2466c9;
pub const RED: u32 = 0xff453a;

/// The words and the icon (`Icon::Warn`) of something that went wrong, the same in every
/// window: a red that reads at 4.5 to 1 or more on the theme's glass (the bright `RED` did
/// not on the light theme, nor the amber some windows used).
pub fn warn() -> u32 {
    WARN[theme() as usize]
}
/// `warn` in the dark, the light and the OLED theme.
pub const WARN: [u32; 3] = [0xff6b61, 0xa8221b, 0xff6b61];

/// A colour of the panel's action icons (`ui::panel::ACTS`) as this theme shows it: the pastels
/// are made for dark glass; on the light theme the same hues, darker, so that the icons stand
/// at 3 to 1 or more.
pub fn tinted(rgb: u32) -> u32 {
    if theme() == 1 {
        tinted_light(rgb)
    } else {
        rgb
    }
}

/// `tinted` on the light theme.
pub fn tinted_light(rgb: u32) -> u32 {
    let ch = |sh: u32| ((rgb >> sh) & 0xff) * 56 / 100;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

pub fn col(rgb: u32, a: u8) -> Color {
    Color::from_rgba8(
        (rgb & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        ((rgb >> 16) & 0xff) as u8,
        a,
    )
}

pub fn paint(rgb: u32, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(col(rgb, a));
    p.anti_alias = true;
    p
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.01);
    let k = r * 0.5523;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// A freeform outline as a closed path, moved by (dx, dy); None with fewer than three points.
#[cfg(test)]
pub fn outline_path(pts: &[(f32, f32)], dx: f32, dy: f32) -> Option<Path> {
    if pts.len() < 3 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0 + dx, pts[0].1 + dy);
    for &(x, y) in &pts[1..] {
        pb.line_to(x + dx, y + dy);
    }
    pb.close();
    pb.finish()
}

/// A freeform outline drawn as a line, with a dark edge under it so it shows on any picture.
#[cfg(test)]
pub fn stroke_outline(pm: &mut PixmapMut, pts: &[(f32, f32)], width: f32, rgb: u32) {
    if let Some(p) = outline_path(pts, 0.0, 0.0) {
        let under = Stroke {
            width: width + 2.0,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(
            &p,
            &paint(0x000000, 110),
            &under,
            Transform::identity(),
            None,
        );
        let st = Stroke {
            width,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(&p, &paint(rgb, 255), &st, Transform::identity(), None);
    }
}

pub fn fill_rrect(pm: &mut PixmapMut, [x, y, w, h]: [f32; 4], r: f32, rgb: u32, a: u8) {
    if let Some(p) = rrect(x, y, w, h, r) {
        pm.fill_path(
            &p,
            &paint(rgb, a),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// A hairline (or thicker) stroke that sits just inside the given rectangle.
pub fn stroke_rrect(pm: &mut PixmapMut, [x, y, w, h]: [f32; 4], r: f32, sw: f32, rgb: u32, a: u8) {
    let h2 = sw / 2.0;
    if let Some(p) = rrect(x + h2, y + h2, w - sw, h - sw, (r - h2).max(0.01)) {
        let stroke = Stroke {
            width: sw,
            ..Default::default()
        };
        pm.stroke_path(&p, &paint(rgb, a), &stroke, Transform::identity(), None);
    }
}

pub fn hover_tile(
    pm: &mut PixmapMut,
    [x, y, w, h]: [f32; 4],
    r: f32,
    on: f32,
    danger: bool,
    strong: bool,
    sc: f32,
) {
    if on <= 0.01 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let (hl, edge, k) = lit_colors(danger);
    let glow: &[(f32, f32)] = if strong {
        &[(10.0, 6.0), (6.0, 11.0), (3.0, 20.0)]
    } else {
        &[(7.0, 5.0), (3.5, 10.0)]
    };
    if let Some(path) = rrect(x, y, w, h, r) {
        for (wd, a) in glow {
            pm.stroke_path(
                &path,
                &paint(hl, (a * on) as u8),
                &Stroke {
                    width: wd * sc,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
    let fill = if strong { 110.0 } else { 52.0 } * k;
    fill_rrect(pm, [x, y, w, h], r, hl, (fill * on) as u8);
    stroke_rrect(
        pm,
        [x, y, w, h],
        r,
        1.0,
        edge,
        ((if strong { 150.0 } else { 110.0 }) * on) as u8,
    );
}

/// The colours of a lit or in-use tile in the current theme: the colour, its edge, and how much
/// of the colour a fill takes (a light theme needs less of it for the same weight).
pub fn lit_colors(danger: bool) -> (u32, u32, f32) {
    let hl = if danger { RED } else { ACCENT };
    if theme() == 1 {
        (hl, hl, 0.7)
    } else {
        (hl, if danger { 0xff8a80 } else { 0x97c0ff }, 1.0)
    }
}

pub fn fill_rect(pm: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, rgb: u32, a: u8) {
    if let Some(r) = Rect::from_xywh(x, y, w, h) {
        let mut p = paint(rgb, a);
        p.anti_alias = false;
        pm.fill_rect(r, &p, Transform::identity(), None);
    }
}

pub fn fill_circle(pm: &mut PixmapMut, cx: f32, cy: f32, r: f32, rgb: u32, a: u8) {
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        pm.fill_path(
            &p,
            &paint(rgb, a),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[test]
fn palettes_are_local_to_each_renderer() {
    set_theme(1);
    std::thread::spawn(|| {
        set_theme(2);
        assert_eq!(glass_rgb(), 0x000000);
    })
    .join()
    .unwrap();
    assert_eq!(glass_rgb(), 0xf3f4f7);
}
