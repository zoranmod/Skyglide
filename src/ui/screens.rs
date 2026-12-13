use super::*;
use crate::config::Id;
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, PathBuilder, PixmapMut, Point, SpreadMode, Transform,
};

struct Device {
    id: Id,
    name: String,
    mac: bool,
    local: bool,
    online: bool,
    x: Glide,
}

#[derive(Clone, Copy)]
struct Grab {
    from: usize,
    to: usize,
    start: f32,
    active: bool,
}

pub(super) struct Row {
    items: Vec<Device>,
    selected: Id,
    // The home panel shares Settings' drag model but clicks switch devices.
    inputs: Option<(Id, Id)>,
    x: f32,
    y: f32,
    pitch: f32,
    grab: Option<Grab>,
}

impl Row {
    pub(super) fn new(app: &App, w: f32, y: f32) -> Self {
        let n = app.cfg.row.len() as f32;
        let pitch = ((w - 36.) / n).min(152.);
        let x = (w - n * pitch) * 0.5;
        let items = app
            .cfg
            .row
            .iter()
            .enumerate()
            .map(|(i, p)| Device {
                id: p.id,
                name: p.label().to_string(),
                mac: p.mac,
                local: p.id == app.cfg.me,
                online: app.online(&p.id),
                x: Glide::at(x + pitch * (i as f32 + 0.5)),
            })
            .collect();
        let local = app.cfg.me;
        let pointer = if app.engine.sending() {
            app.engine.peer.unwrap_or(local)
        } else {
            local
        };
        let keyboard = if app.engine.keys {
            app.engine.peer.unwrap_or(local)
        } else {
            local
        };
        let home = app.page == Page::Home;
        Self {
            items,
            selected: if home { pointer } else { app.selected },
            inputs: home.then_some((pointer, keyboard)),
            x,
            y,
            pitch,
            grab: None,
        }
    }
    pub(super) fn rect(&self, i: usize) -> Rect {
        [self.x + self.pitch * i as f32, self.y, self.pitch, 106.]
    }
    pub(super) fn inherit(&mut self, old: &Self, same: bool) {
        if same {
            self.grab = old.grab
        }
        for item in &mut self.items {
            if let Some(prev) = old.items.iter().find(|p| p.id == item.id) {
                item.x = prev.x;
            }
        }
        self.arrange()
    }
    fn arrange(&mut self) {
        for (i, p) in self.items.iter_mut().enumerate() {
            let slot = match self.grab {
                Some(g) if g.active && g.from == i => continue,
                Some(g) if i > g.from && i <= g.to => i - 1,
                Some(g) if i < g.from && i >= g.to => i + 1,
                _ => i,
            };
            p.x.go(
                self.x + (slot as f32 + 0.5) * self.pitch,
                0.155,
                !anim::reduced(),
            );
        }
    }
    pub(super) fn begin(&mut self, id: Id, x: f32) {
        if let Some(from) = self.items.iter().position(|p| p.id == id) {
            self.grab = Some(Grab {
                from,
                to: from,
                start: x,
                active: false,
            })
        }
    }
    pub(super) fn drag(&mut self, x: f32) -> bool {
        let Some(mut g) = self.grab else { return false };
        let delta = x - g.start;
        if self.items.len() < 2 || (!g.active && delta.abs() < 4.) {
            return false;
        }
        g.active = true;
        let pos = (g.from as f32 + delta / self.pitch).clamp(0., (self.items.len() - 1) as f32);
        self.items[g.from].x = Glide::at(self.x + (pos + 0.5) * self.pitch);
        g.to = pos.round() as usize;
        self.grab = Some(g);
        self.arrange();
        true
    }
    pub(super) fn drop_at(&mut self, x: f32, y: f32) -> Option<Action> {
        self.drag(x);
        let g = self.grab.take()?;
        self.arrange();
        if !(self.x..self.x + self.pitch * self.items.len() as f32).contains(&x)
            || !(self.y..self.y + 106.).contains(&y)
        {
            return None;
        }
        let id = self.items[g.from].id;
        if g.active {
            return (g.from != g.to).then_some(Place(id, g.to));
        }
        (x >= self.rect(g.from)[0] && x < self.rect(g.from)[0] + self.pitch).then_some(Pick(id))
    }
    pub(super) fn step(&self, hover: Option<Action>, right: bool) -> Option<Action> {
        if self.grab.is_some() {
            return None;
        }
        let id = match hover {
            Some(Pick(id)) => id,
            None => self.selected,
            _ => return None,
        };
        let from = self.items.iter().position(|p| p.id == id)?;
        let dest = if right {
            from + 1
        } else {
            from.checked_sub(1)?
        };
        (dest < self.items.len()).then_some(Place(id, dest))
    }
    pub(super) fn cancel(&mut self) -> bool {
        if self.grab.take().is_none() {
            return false;
        }
        self.arrange();
        true
    }
    pub(super) fn busy(&self) -> bool {
        self.items.iter().any(|p| p.x.busy())
    }

    pub(super) fn paint(&self, p: &mut PixmapMut, hover: Option<Action>, s: f32) {
        let lifted = self.grab.filter(|g| g.active).map(|g| g.from);
        let w = (self.pitch - 6.) * s;
        for i in (0..self.items.len())
            .filter(|i| Some(*i) != lifted)
            .chain(lifted)
        {
            let d = &self.items[i];
            let held = Some(i) == lifted;
            let hot = hover == Some(Pick(d.id));
            let selected = if lifted.is_some() {
                held
            } else {
                d.id == self.selected
            };
            let cx = ((M + d.x.val()) * s).round();
            let top = ((M + self.y - if held { 5. } else { 0. }) * s).round();
            let left = cx - w / 2.;
            if held {
                for (r, a) in [(6., 13), (3., 24), (1., 40)] {
                    fill_rrect(
                        p,
                        left - r * s,
                        top + (5. - r) * s,
                        w + 2. * r * s,
                        (106. + r * 2.) * s,
                        (10. + r) * s,
                        0,
                        a,
                    );
                }
                fill_rrect(p, left, top, w, 106. * s, 10. * s, solid_rgb(), 255);
            }
            if selected || hot {
                fill_rrect(
                    p,
                    left,
                    top,
                    w,
                    106. * s,
                    10. * s,
                    if selected { ACCENT } else { layer() },
                    if selected && hot {
                        50
                    } else if selected {
                        34
                    } else {
                        la(18)
                    },
                );
                stroke_rrect(
                    p,
                    left,
                    top,
                    w,
                    106. * s,
                    10. * s,
                    s,
                    if selected { ACCENT } else { layer() },
                    if selected { 200 } else { la(42) },
                );
            }
            let num = lifted.map_or(i, |from| {
                let to = self.grab.unwrap().to;
                if i == from {
                    to
                } else if from < i && i <= to {
                    i - 1
                } else if to <= i && i < from {
                    i + 1
                } else {
                    i
                }
            });
            display(p, cx, top, s, d.mac, d.online);
            label(
                p,
                cx,
                top + 31. * s,
                42. * s,
                &(num + 1).to_string(),
                Font::Title,
                0xffffff,
                s,
            );
            label(
                p,
                cx,
                top + 73. * s,
                w - 10. * s,
                &d.name,
                Font::Strong,
                if d.online { ink() } else { muted() },
                s,
            );
            let status = match (d.local, d.mac, d.online) {
                (true, true, _) => "This Mac",
                (true, false, _) => "This PC",
                (_, _, false) => "Offline",
                (_, true, _) => "macOS",
                _ => "Windows",
            };
            let mut label_x = cx;
            let mut label_width = w - 8. * s;
            if let Some((pointer, keyboard)) = self.inputs {
                let icons = [(pointer, Icon::Mouse), (keyboard, Icon::Keyboard)];
                let count = icons.iter().filter(|(id, _)| *id == d.id).count() as f32;
                let text_w = text::measure(status, Font::Small, s).0 as f32;
                let cy = top + 90. * s;
                let total = text_w + (12. + 16. * count) * s;
                let mut x = cx - total * 0.5;
                fill_circle(
                    p,
                    x + 3. * s,
                    cy,
                    3. * s,
                    if d.online { 0x34c759 } else { 0x8e8e93 },
                    255,
                );
                x += 12. * s;
                label_x = x + text_w * 0.5;
                label_width = text_w + 2. * s;
                x += text_w + 9. * s;
                for (id, symbol) in icons {
                    if id == d.id {
                        icon(p, symbol, x, cy, 14. * s, tool_ink());
                        x += 16. * s;
                    }
                }
            }
            label(
                p,
                label_x,
                top + 90. * s,
                label_width,
                status,
                Font::Small,
                if d.local { tool_ink() } else { muted() },
                s,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn label(p: &mut PixmapMut, cx: f32, cy: f32, max: f32, text: &str, font: Font, c: u32, s: f32) {
    let mut short = String::new();
    let mut label = text;
    if text::measure(text, font, s).0 as f32 > max {
        for (i, _) in text.char_indices().rev() {
            short.clear();
            short.push_str(&text[..i]);
            short.push('…');
            if text::measure(&short, font, s).0 as f32 <= max {
                break;
            }
        }
        label = &short;
    }
    let tw = text::measure(label, font, s).0 as f32;
    let th = text::measure("Ag", font, s).1 as f32;
    let (w, h) = (p.width() as i32, p.height() as i32);
    text::draw(
        p.data_mut(),
        w,
        h,
        (cx - tw * 0.5).round() as i32,
        (cy - th * 0.5).round() as i32,
        label,
        font,
        c,
        255,
        s,
    )
}

fn display(p: &mut PixmapMut, cx: f32, top: f32, s: f32, mac: bool, online: bool) {
    let tr = Transform::from_scale(s, s).post_translate(cx, top);
    let rect = |p: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, a: u8| {
        fill_rrect(p, cx + x * s, top + y * s, w * s, h * s, r * s, c, a)
    };
    let metal = pick(0xc0cad8, 0x8393ad, 0xb8c1ce);
    if !mac {
        rect(p, -6., 48., 12., 11., 1., metal, 255);
        rect(p, -6., 49., 12., 6., 1., 0x0c1b37, 64);
        rect(p, -15., 58., 30., 2.5, 1.2, metal, 255);
    }
    let y = if mac { 12. } else { 9. };
    let r = if mac { 33. } else { 37. };
    let h = if mac { 41. } else { 39. };
    rect(p, -r - 2.5, y - 2.5, 2. * r + 5., h + 5., 5.5, metal, 255);
    rect(
        p,
        -r - 1.8,
        y - 1.8,
        2. * r + 3.6,
        h + 3.6,
        4.8,
        0x141b2b,
        255,
    );
    let colors = if !online {
        [0x526078, 0x75859b, 0xa8b8bf, 0x465571, 0x34415b]
    } else if mac {
        [0x40238b, 0x9b55db, 0xffadad, 0x7447bc, 0x432885]
    } else {
        [0x102794, 0x147bee, 0x6ee3ff, 0x145fdb, 0x1a3198]
    };
    let mut brush = paint(colors[0], 255);
    brush.shader = LinearGradient::new(
        Point::from_xy(-r, y),
        Point::from_xy(r, y + h * 0.4),
        vec![
            GradientStop::new(0., col(colors[0], 255)),
            GradientStop::new(0.6, col(colors[1], 255)),
            GradientStop::new(1., col(colors[2], 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    let path = rrect(-r, y, 2. * r, h, 3.).unwrap();
    p.fill_path(&path, &brush, FillRule::Winding, tr, None);
    for (j, c) in colors[3..].iter().enumerate() {
        let mut b = PathBuilder::new();
        let delta = j as f32 * 9.;
        b.move_to(-r, y + 17. + delta);
        b.cubic_to(
            -r * 0.5,
            y + 26. + delta,
            3.,
            y + 39. - delta,
            r,
            y + 7. + delta * 2.,
        );
        b.line_to(r, y + h - 3.);
        b.quad_to(r, y + h, r - 3., y + h);
        b.line_to(-r + 3., y + h);
        b.quad_to(-r, y + h, -r, y + h - 3.);
        b.close();
        p.fill_path(
            &b.finish().unwrap(),
            &paint(*c, 185),
            FillRule::Winding,
            tr,
            None,
        );
    }
    if mac {
        rect(p, -6., y - 0.5, 12., 2.6, 1., 0x141b2b, 255);
        rect(p, -40., 55., 80., 4., 2., metal, 255);
        rect(p, -8., 55., 16., 1.6, 0.8, 0x283454, 128);
    }
}
