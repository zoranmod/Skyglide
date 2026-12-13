use super::*;
use crate::{
    config::{Id, Settings},
    layout::{Cell, Position},
};
pub(super) fn columns(cfg: &Settings) -> usize {
    cfg.row.len()
        - cfg.stack.map_or(0, |s| {
            usize::from(s.above.is_some()) + usize::from(s.below.is_some())
        })
}
fn stride(app: &App) -> f32 {
    if app.page == Page::Settings && app.cfg.stack.is_some() {
        70.
    } else {
        112.
    }
}
pub(super) fn extra_height(app: &App) -> f32 {
    let levels = app.cfg.row.len() - columns(&app.cfg) + 1;
    stride(app) * levels as f32 - 112.
}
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
    y: Glide,
    cell: Cell,
}

#[derive(Clone, Copy)]
struct Grab {
    from: usize,
    target: Option<Action>,
    start: [f32; 2],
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
    width: f32,
    stride: f32,
    columns: usize,
    grab: Option<Grab>,
}

impl Row {
    pub(super) fn new(app: &App, w: f32, y: f32) -> Self {
        let columns = columns(&app.cfg);
        let n = columns as f32;
        let cells = app.cfg.cells();
        let stride = stride(app);
        let y = if cells.iter().any(|c| c.1 < 0) {
            y + stride
        } else {
            y
        };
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
                x: Glide::at(x + pitch * (cells[i].0 as f32 + 0.5)),
                cell: cells[i],
                y: Glide::at(y + cells[i].1 as f32 * stride),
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
            width: w,
            stride,
            columns,
            grab: None,
        }
    }
    pub(super) fn rect(&self, i: usize) -> Rect {
        let Cell(col, level) = self.items[i].cell;
        [
            self.x + self.pitch * col as f32,
            self.y + self.stride * level as f32,
            self.pitch,
            self.stride - 6.,
        ]
    }
    pub(super) fn inherit(&mut self, old: &Self, same: bool) {
        if same {
            self.grab = old.grab
        }
        for item in &mut self.items {
            if let Some(prev) = old.items.iter().find(|p| p.id == item.id) {
                item.x = prev.x;
                item.y = prev.y;
            }
        }
        self.arrange()
    }
    fn arrange(&mut self) {
        for i in 0..self.items.len() {
            if self.grab.is_some_and(|g| g.active && g.from == i) {
                continue;
            }
            let [x, y, w, _] = self.rect(i);
            let p = &mut self.items[i];
            p.x.go(x + w * 0.5, 0.155, !anim::reduced());
            p.y.go(y, 0.155, !anim::reduced());
        }
    }
    pub(super) fn begin(&mut self, id: Id, x: f32, y: f32) {
        if let Some(from) = self.items.iter().position(|p| p.id == id) {
            self.grab = Some(Grab {
                from,
                target: None,
                start: [x, y],
                active: false,
            })
        }
    }
    pub(super) fn dragging(&self) -> bool {
        self.grab.is_some_and(|g| g.active)
    }
    // Expand the drop area over the header and controls only during a drag.
    // Keeping the underlying window anchored avoids a jump under the pointer.
    fn guides(&self, from: usize) -> Vec<(Rect, Action, &'static str)> {
        let mut slots = Vec::with_capacity(4);
        let d = &self.items[from];
        for (level, pos, title) in [
            (-1, Position::Above, "Above"),
            (1, Position::Below, "Below"),
        ] {
            if self.items.iter().any(|p| p.cell.1 == level) {
                continue;
            }
            let top = if level < 0 {
                self.y - 60.
            } else {
                self.y + self.stride
            };
            slots.push((
                [10., top, self.width - 20., 50.],
                Action::Position(d.id, pos),
                title,
            ));
        }
        if d.cell.1 != 0 || self.columns == 1 {
            let level = d.cell.1;
            let top = self.y + level as f32 * self.stride;
            let w = (self.width - self.pitch) * 0.5 - 12.;
            let [left, _, width, _] = self.rect(from);
            let gap = if self.columns == 1 {
                w
            } else {
                self.pitch.min(94.)
            };
            for (right, pos, label) in [
                (false, Position::Left, "Left"),
                (true, Position::Right, "Right"),
            ] {
                let x = if right { self.width - 9. - gap } else { 9. };
                if x < left + width - 4. && x + gap > left + 4. {
                    continue;
                }
                let action = if d.cell.1 != 0 {
                    Action::Position(d.id, pos)
                } else if self.items.len() == 2 {
                    Action::Position(
                        self.items[1 - from].id,
                        if right {
                            Position::Left
                        } else {
                            Position::Right
                        },
                    )
                } else {
                    continue;
                };
                slots.push(([x, top, gap, self.stride - 6.], action, label));
            }
        }
        slots
    }
    fn target(&self, from: usize, x: f32, y: f32) -> Option<Action> {
        let inside = |[u, v, w, h]: Rect| x >= u && x < u + w && y >= v && y < v + h;
        for (rect, a, _) in self.guides(from) {
            if inside(rect) {
                return Some(a);
            }
        }
        let i = (0..self.items.len()).find(|&i| inside(self.rect(i)))?;
        (i != from).then_some(Place(self.items[from].id, i))
    }
    pub(super) fn drag(&mut self, x: f32, y: f32) -> bool {
        let Some(mut g) = self.grab else { return false };
        if self.items.len() < 2 || (!g.active && (x - g.start[0]).hypot(y - g.start[1]) < 4.) {
            return false;
        }
        g.active = true;
        g.target = self.target(g.from, x, y);
        let d = &mut self.items[g.from];
        d.x = Glide::at(x.clamp(self.pitch / 2., self.width - self.pitch / 2.));
        d.y = Glide::at((y - self.stride / 2.).clamp(6., self.y + self.stride));
        self.grab = Some(g);
        true
    }
    pub(super) fn drop_at(&mut self, x: f32, y: f32) -> Option<Action> {
        self.drag(x, y);
        let g = self.grab.take()?;
        self.arrange();
        if g.active {
            return g.target;
        }
        let [u, v, w, h] = self.rect(g.from);
        (x >= u && x < u + w && y >= v && y < v + h).then_some(Pick(self.items[g.from].id))
    }
    fn focus(&self, hover: Option<Action>) -> Option<usize> {
        if self.grab.is_some() || self.items.len() < 2 {
            return None;
        }
        let id = match hover {
            Some(Pick(id)) => id,
            None => self.selected,
            _ => return None,
        };
        self.items.iter().position(|p| p.id == id)
    }
    pub(super) fn vertical(&self, hover: Option<Action>, above: bool) -> Option<Action> {
        let p = &self.items[self.focus(hover)?];
        Some(Action::Position(
            p.id,
            if above {
                Position::Above
            } else {
                Position::Below
            },
        ))
    }
    pub(super) fn step(&self, hover: Option<Action>, right: bool) -> Option<Action> {
        let p = &self.items[self.focus(hover)?];
        if p.cell.1 != 0 {
            return Some(Action::Position(
                p.id,
                if right {
                    Position::Right
                } else {
                    Position::Left
                },
            ));
        }
        let cell = Cell(p.cell.0 + if right { 1 } else { -1 }, 0);
        Some(Place(p.id, self.items.iter().position(|p| p.cell == cell)?))
    }
    pub(super) fn cancel(&mut self) -> bool {
        if self.grab.take().is_none() {
            return false;
        }
        self.arrange();
        true
    }
    pub(super) fn busy(&self) -> bool {
        self.items.iter().any(|p| p.x.busy() || p.y.busy())
    }

    pub(super) fn paint(&self, p: &mut PixmapMut, hover: Option<Action>, s: f32) {
        let lifted = self.grab.filter(|g| g.active).map(|g| g.from);
        let w = (self.pitch - 6.) * s;
        let h = self.stride - 6.;
        let compact = h < 100.;
        let target = self.grab.and_then(|g| g.target);
        if let Some(from) = lifted {
            for ([x, y, w, h], action, title) in self.guides(from) {
                let c = if target == Some(action) {
                    tool_ink()
                } else {
                    muted()
                };
                let (x, y) = ((M + x) * s, (M + y) * s);
                fill_rrect(p, x, y, w * s, h * s, 9. * s, solid_rgb(), 255);
                fill_rrect(
                    p,
                    x,
                    y,
                    w * s,
                    h * s,
                    9. * s,
                    ACCENT,
                    if target == Some(action) { 48 } else { 12 },
                );
                stroke_rrect(p, x, y, w * s, h * s, 9. * s, s, c, 170);
                label(
                    p,
                    x + w * s / 2.,
                    y + h * s / 2.,
                    w * s,
                    title,
                    Font::Strong,
                    c,
                    s,
                );
            }
        }
        for i in (0..self.items.len())
            .filter(|i| Some(*i) != lifted)
            .chain(lifted)
        {
            let d = &self.items[i];
            let held = Some(i) == lifted;
            let hot = if lifted.is_some() {
                matches!(target,Some(Place(_,at)) if at==i)
            } else {
                hover == Some(Pick(d.id))
            };
            let selected = if lifted.is_some() {
                hot
            } else {
                d.id == self.selected
            };
            let cx = ((M + d.x.val()) * s).round();
            let top = ((M + d.y.val() - if held { 5. } else { 0. }) * s).round();
            let left = cx - w / 2.;
            if held {
                let scale = if compact { 0.58 } else { 0.72 };
                display(
                    p,
                    cx,
                    top + (h * 0.5 - 31. * scale) * s,
                    s * scale,
                    d.mac,
                    d.online,
                );
                label(
                    p,
                    cx,
                    top + h * s * 0.5,
                    40. * s,
                    &(i + 1).to_string(),
                    Font::Strong,
                    0xffffff,
                    s,
                );
                continue;
            }
            if selected || hot {
                fill_rrect(
                    p,
                    left,
                    top,
                    w,
                    h * s,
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
                    h * s,
                    10. * s,
                    s,
                    if selected { ACCENT } else { layer() },
                    if selected { 200 } else { la(42) },
                );
            }
            let num = i;
            if compact {
                display(p, cx, top, s * 0.66, d.mac, d.online);
                label(
                    p,
                    cx,
                    top + 20. * s,
                    38. * s,
                    &(num + 1).to_string(),
                    Font::Strong,
                    0xffffff,
                    s,
                );
                label(
                    p,
                    cx,
                    top + 51. * s,
                    w - 8. * s,
                    &d.name,
                    Font::Strong,
                    if d.online { ink() } else { muted() },
                    s,
                );
                continue;
            }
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
                let total = text_w + (10. + 17. * count) * s;
                let mut x = cx - total * 0.5;
                fill_circle(
                    p,
                    x + 3. * s,
                    cy,
                    3. * s,
                    if d.online { 0x34c759 } else { 0x8e8e93 },
                    255,
                );
                x += 10. * s;
                label_x = x + text_w * 0.5;
                label_width = text_w + 2. * s;
                x += text_w + 9. * s;
                for (id, symbol) in icons {
                    if id == d.id {
                        icon(p, symbol, x, cy, 16. * s, tool_ink());
                        x += 17. * s;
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
