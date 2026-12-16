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
    paused: bool,
    slash: Glide,
    arrival: Option<Instant>,
    x: Glide,
    y: Glide,
    cell: Cell,
}

impl Device {
    fn pulse(&mut self) {
        self.arrival = (!anim::reduced()).then(anim::now);
    }
    fn elapsed(&self) -> f32 {
        self.arrival.map_or(1., |t| anim::since(t).as_secs_f32())
    }
    fn monitor(&self, p: &mut PixmapMut, cx: f32, cy: f32, s: f32, i: usize, font: Font) {
        let time = self.elapsed();
        let scale = if time < 0.31 {
            let keys = [
                (0., 0.95),
                (0.35, 1.055),
                (0.6, 0.986),
                (0.83, 1.008),
                (1., 1.),
            ];
            let t = time / 0.31;
            let [(a, l), (b, r)] = keys.windows(2).find(|pair| t <= pair[1].0).unwrap() else {
                unreachable!()
            };
            let u = (t - a) / (b - a);
            anim::mix(*l, *r, u * u * (3. - 2. * u))
        } else {
            1.
        };
        if time < 0.43 {
            let glow = if time < 0.18 {
                ((time - 0.07) / 0.11).max(0.)
            } else {
                (0.43 - time) / 0.25
            };
            for ring in 0..5 {
                let size = ring as f32;
                let w = (82. + size * 2.) * s;
                let h = (58. + size * 2.) * s;
                fill_rrect(
                    p,
                    [cx - w / 2., cy - h / 2., w, h],
                    (8. + size) * s,
                    if self.mac { 0xff4667 } else { ACCENT },
                    (glow * 18.) as u8,
                );
            }
        }
        let s = s * scale;
        let top = cy - 31. * s;
        let t = self.slash.val();
        display(
            p,
            cx,
            top,
            s,
            self.mac,
            self.online || (self.paused && self.slash.busy()),
            t,
        );
        if time < 0.55 && !anim::reduced() {
            let bezel = Bezel::new(V(cx, cy) * (1. / s), self.mac);
            bezel.wrap(&mut Brush::panel(p, s, self.mac), 0., time * 1000. - 105.);
        }
        if t < 0.36 {
            label(
                p,
                [cx, cy],
                42. * s,
                &(i + 1).to_string(),
                font,
                0xffffff,
                s,
            );
        }
        if t > 0.001 {
            let a = (cx - 37. * s, cy + 26. * s);
            let b = (a.0 + 74. * s * t, a.1 - 52. * s * t);
            let red = pick(0xff7b82, 0xdf4b55, 0xff7b82);
            let mut path = PathBuilder::new();
            path.move_to(a.0, a.1);
            path.line_to(b.0, b.1);
            if let Some(path) = path.finish() {
                for (c, w) in [(solid_rgb(), 6.2), (red, 3.3)] {
                    let stroke = tiny_skia::Stroke {
                        width: w * s,
                        line_cap: tiny_skia::LineCap::Round,
                        ..Default::default()
                    };
                    p.stroke_path(&path, &paint(c, 255), &stroke, Transform::identity(), None);
                }
            }
            if self.paused && self.slash.busy() {
                let tip = V(b.0, b.1) * (1. / s);
                Brush::panel(p, s, self.mac).bolt(tip - V(20., -14.) * t, tip, t * 320., 0.95);
                fill_circle(p, b.0, b.1, 5. * s, red, 90);
                fill_circle(p, b.0, b.1, 2.6 * s, solid_rgb(), 255);
            }
        }
    }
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
    transfer: Option<(Id, Instant)>,
    // The home panel shares Settings' drag model but clicks switch devices.
    inputs: Option<(Id, Id)>,
    x: f32,
    y: f32,
    pitch: f32,
    width: f32,
    stride: f32,
    layout: crate::layout::Arrangement,
    pub(super) bottom: f32,
    preview_width: f32,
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
                paused: app.cfg.paused.contains(&p.id),
                slash: Glide::at(if app.cfg.paused.contains(&p.id) {
                    1.
                } else {
                    0.
                }),
                arrival: None,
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
            transfer: None,
            selected: if home { pointer } else { app.selected },
            inputs: home.then_some((pointer, keyboard)),
            x,
            y,
            pitch,
            width: w,
            stride,
            layout: app.cfg.arrangement(),
            bottom: 0.,
            preview_width: 0.,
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
        if self.inputs.is_some() == old.inputs.is_some() && !anim::reduced() {
            self.transfer = if self.selected != old.selected
                && self
                    .items
                    .iter()
                    .all(|d| old.items.iter().any(|p| p.id == d.id && p.cell == d.cell))
            {
                Some((old.selected, anim::now()))
            } else if same {
                old.transfer
            } else {
                None
            };
        }
        if same {
            self.grab = old.grab;
            self.preview_width = old.preview_width;
        }
        for item in &mut self.items {
            if let Some(prev) = old.items.iter().find(|p| p.id == item.id) {
                item.x = prev.x;
                item.y = prev.y;
                item.arrival = prev.arrival;
                if item.cell != prev.cell && !item.paused && !item.local {
                    item.pulse()
                }
                item.slash = prev.slash;
                if item.paused != prev.paused {
                    item.slash.go(
                        if item.paused { 1. } else { 0. },
                        if item.paused { 0.32 } else { 0.215 },
                        !anim::reduced(),
                    );
                    if !item.paused {
                        item.pulse()
                    } else {
                        item.arrival = None
                    }
                }
            }
        }
        if !self.dragging() {
            self.arrange()
        }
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
    pub(super) fn remote(&self, id: Id) -> bool {
        self.items.iter().any(|d| d.id == id && !d.local)
    }
    // Compare against the fixed drag-start grid, never the animated tiles.
    // Moving the hit areas themselves here would make swaps oscillate.
    fn pair_target(&self, g: Grab, x: f32, y: f32) -> Option<Action> {
        let from = g.from;
        let d = &self.items[from];
        let other = &self.items[1 - from];
        let center = self.pair_center();
        let [u, v, w, h] = self.rect(from);
        if g.target.is_none()
            && x >= u
            && x < u + w
            && y >= v
            && y < v + h
            && (x - g.start[0]).hypot(y - g.start[1]) < 22.
        {
            return None;
        }
        let dx = x - self.width / 2.;
        let dy = y - center;
        let origin = (d.cell.0 - other.cell.0, d.cell.1 - other.cell.1);
        if dx.abs() < 38. && dy.abs() < 34. {
            return None;
        }
        let vertical = match g.target {
            Some(Action::Position(_, Position::Above | Position::Below)) => true,
            Some(Action::Position(_, Position::Left | Position::Right)) => false,
            _ => origin.1 != 0,
        };
        // A small dead band around the diagonals keeps a chosen side stable.
        let bias = if vertical { -6. } else { 6. };
        if dy.abs() * 1.24 > dx.abs() + bias {
            let up = dy < 0.;
            if origin.1 != 0 {
                return ((origin.1 < 0) != up).then_some(Place(d.id, 1 - from));
            }
            Some(Action::Position(
                d.id,
                if up { Position::Above } else { Position::Below },
            ))
        } else {
            let right = dx > 0.;
            if origin.0 != 0 {
                return ((origin.0 > 0) != right).then_some(Place(d.id, 1 - from));
            }
            // In a stack only the non-hub can be moved into the row.
            let (id, right) = if d.cell.1 != 0 {
                (d.id, right)
            } else {
                (other.id, !right)
            };
            Some(Action::Position(
                id,
                if right {
                    Position::Right
                } else {
                    Position::Left
                },
            ))
        }
    }
    fn pair_center(&self) -> f32 {
        let levels = self.items.iter().map(|d| d.cell.1 as f32).sum::<f32>();
        self.y + self.stride * (1. + levels) * 0.5
    }
    fn target(&self, g: Grab, x: f32, y: f32) -> Option<Action> {
        if !(0.0..self.width).contains(&x) || y < 0. || y >= self.bottom {
            return None;
        }
        if self.items.len() == 2 {
            return self.pair_target(g, x, y);
        }
        let d = &self.items[g.from];
        let dy = y - self.y;
        let top = dy < 0.;
        if dy < 0. || dy >= self.stride {
            let level = if top { -1 } else { 1 };
            if !self.items.iter().any(|p| p.cell.1 == level) {
                return Some(Action::Position(
                    d.id,
                    if top {
                        Position::Above
                    } else {
                        Position::Below
                    },
                ));
            }
        }
        let inside = |[u, v, w, h]: Rect| x >= u && x < u + w && y >= v && y < v + h;
        if d.cell.1 != 0 {
            let [left, top, w, h] = self.rect(g.from);
            if y >= top && y < top + h && (x < left || x >= left + w) {
                return Some(Action::Position(
                    d.id,
                    if x < left {
                        Position::Left
                    } else {
                        Position::Right
                    },
                ));
            }
        }
        let i = (0..self.items.len()).find(|&i| inside(self.rect(i)))?;
        (i != g.from).then_some(Place(d.id, i))
    }
    fn preview(&mut self, g: Grab) {
        let mut layout = self.layout.clone();
        match g.target {
            Some(Place(_, to)) => layout.place(g.from, to),
            Some(Action::Position(id, pos)) => {
                layout.position(id, pos);
            }
            _ => {}
        }
        let cells = layout.cells();
        let columns = 1. + cells.iter().map(|c| c.0).max().unwrap_or(0) as f32;
        let pitch = ((self.width - 20.) / columns).min(114.);
        let center = (self.bottom * 0.5).clamp(self.pair_center() - 22., self.pair_center() + 22.);
        let other = if self.items.len() == 2 {
            Some(
                cells[layout
                    .row
                    .iter()
                    .position(|p| p.id == self.items[1 - g.from].id)
                    .unwrap()],
            )
        } else {
            None
        };
        let mid = self.y + self.stride * 0.5;
        let mid = (self.bottom * 0.5).clamp(mid - 18., mid + 18.);
        for (p, c) in layout.row.iter().zip(cells) {
            let (cx, cy) = if let Some(o) = other {
                (
                    self.width / 2. + (c.0 - o.0) as f32 * self.width * 0.33,
                    center + (c.1 - o.1) as f32 * 84.,
                )
            } else {
                (
                    self.width / 2. + (c.0 as f32 - (columns - 1.) / 2.) * pitch,
                    mid + c.1 as f32 * 78.,
                )
            };
            let d = self.items.iter_mut().find(|d| d.id == p.id).unwrap();
            d.x.go(cx, 0.185, !anim::reduced());
            d.y.go(cy - (self.stride - 6.) * 0.5, 0.185, !anim::reduced());
        }
        self.preview_width = if other.is_some() {
            self.width * 0.30
        } else {
            (pitch - 5.).min(106.)
        };
        if g.target.is_some() {
            self.items[g.from].pulse()
        }
    }
    pub(super) fn drag(&mut self, x: f32, y: f32) -> bool {
        let Some(mut g) = self.grab else { return false };
        if self.items.len() < 2 || (!g.active && (x - g.start[0]).hypot(y - g.start[1]) < 4.) {
            return false;
        }
        let target = self.target(g, x, y);
        if !g.active || target != g.target {
            g.active = true;
            g.target = target;
            self.preview(g);
        }
        self.grab = Some(g);
        true
    }
    pub(super) fn drop_at(&mut self, x: f32, y: f32) -> Option<Action> {
        self.drag(x, y);
        let g = self.grab.take()?;
        self.arrange();
        if g.active {
            if g.target.is_some() {
                self.items[g.from].pulse()
            }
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
        self.items
            .iter()
            .any(|p| p.x.busy() || p.y.busy() || p.slash.busy() || p.elapsed() < 0.55)
            || self
                .transfer
                .is_some_and(|(_, at)| anim::since(at).as_secs_f32() < 0.62)
    }

    pub(super) fn paint_drag(&self, p: &mut PixmapMut, s: f32) {
        let Some(g) = self.grab else { return };
        let w = self.preview_width * s;
        let h = 70. * s;
        for i in (0..self.items.len())
            .filter(|&i| i != g.from)
            .chain([g.from])
        {
            let d = &self.items[i];
            let cx = (M + d.x.val()) * s;
            let cy = (M + d.y.val() + (self.stride - 6.) * 0.5) * s;
            let x = cx - w * 0.5;
            let y = cy - h * 0.5;
            if i == g.from {
                let active = g.target.is_some();
                let color = if active { ACCENT } else { muted() };
                fill_rrect(p, [x, y, w, h], 10. * s, solid_rgb(), 255);
                fill_rrect(
                    p,
                    [x, y, w, h],
                    10. * s,
                    color,
                    if active { 38 } else { 12 },
                );
                stroke_rrect(
                    p,
                    [x, y, w, h],
                    10. * s,
                    1.35 * s,
                    color,
                    if active { 230 } else { 110 },
                );
            }
            let k = (self.preview_width * 0.0105).min(0.78);
            d.monitor(p, cx, cy - 8. * s, s * k, i, Font::Strong);
            label(
                p,
                [cx, cy + 22. * s],
                w - 6. * s,
                &d.name,
                Font::Small,
                if d.online { ink() } else { muted() },
                s,
            );
        }
    }

    pub(super) fn paint(&self, p: &mut PixmapMut, hover: Option<Action>, s: f32) {
        let w = (self.pitch - 6.) * s;
        let h = self.stride - 6.;
        let compact = h < 100.;
        for (i, d) in self.items.iter().enumerate() {
            let hot = hover == Some(Pick(d.id));
            let selected = d.id == self.selected;
            let cx = ((M + d.x.val()) * s).round();
            let top = ((M + d.y.val()) * s).round();
            let left = cx - w / 2.;
            if selected || hot {
                fill_rrect(
                    p,
                    [left, top, w, h * s],
                    10. * s,
                    if selected {
                        if d.mac {
                            0xff5068
                        } else {
                            ACCENT
                        }
                    } else {
                        layer()
                    },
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
                    [left, top, w, h * s],
                    10. * s,
                    s,
                    if selected {
                        if d.mac {
                            0xff5068
                        } else {
                            ACCENT
                        }
                    } else {
                        layer()
                    },
                    if selected { 200 } else { la(42) },
                );
            }
            if compact {
                d.monitor(p, cx, top + 20. * s, s * 0.66, i, Font::Strong);
                label(
                    p,
                    [cx, top + 51. * s],
                    w - 8. * s,
                    &d.name,
                    Font::Strong,
                    if d.online { ink() } else { muted() },
                    s,
                );
                continue;
            }
            d.monitor(p, cx, top + 31. * s, s, i, Font::Title);
            label(
                p,
                [cx, top + 73. * s],
                w - 10. * s,
                &d.name,
                Font::Strong,
                if d.online { ink() } else { muted() },
                s,
            );
            let status = match (d.local, d.mac, d.online || d.paused) {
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
                [label_x, top + 90. * s],
                label_width,
                status,
                Font::Small,
                if d.local { tool_ink() } else { muted() },
                s,
            );
        }
        if let Some((from, at)) = self.transfer.filter(|_| !anim::reduced()) {
            let t = anim::since(at).as_secs_f32() * 1000.;
            if t >= 610. {
                return;
            }
            let screen = |id| {
                let d = self.items.iter().find(|p| p.id == id && !p.paused)?;
                let factor = if compact { 0.66 } else { 1. };
                let center = V(
                    M + d.x.val(),
                    M + d.y.val() + if compact { 20. } else { 31. },
                );
                Some((Bezel::new(center * (1. / factor), d.mac), d.mac, factor))
            };
            if let (Some((a, _, _)), Some((b, mac, factor))) = (screen(from), screen(self.selected))
            {
                let v = b.center - a.center;
                let angle = v.1.atan2(v.0);
                let start = a.at(angle);
                let end = b.at(angle + std::f32::consts::PI);
                let mut brush = Brush::panel(p, s * factor, mac);
                if t < 255. {
                    brush.bolt(
                        start.mix(end, anim::ease_out((t - 146.) / 109.)),
                        start.mix(end, (t / 150.).min(1.).powf(0.87)),
                        t,
                        1. - electric::smooth((t - 155.) / 100.),
                    )
                }
                b.wrap(&mut brush, angle + std::f32::consts::PI, t - 146.);
            }
        }
    }
}

// Split into two jagged fronts around the actual drawn monitor bezel.
struct Bezel {
    center: V,
    rx: f32,
    ry: f32,
}
impl Bezel {
    fn new(center: V, mac: bool) -> Self {
        if mac {
            Self {
                center: center + V(0., 1.5),
                rx: 35.,
                ry: 22.5,
            }
        } else {
            Self {
                center: center - V(0., 2.5),
                rx: 39.,
                ry: 21.5,
            }
        }
    }
    fn at(&self, angle: f32) -> V {
        let d = V::polar(angle);
        self.center + d * ((d.0 / self.rx).powi(8) + (d.1 / self.ry).powi(8)).powf(-0.125)
    }
    fn wrap(&self, brush: &mut Brush, start: f32, t: f32) {
        if !(0. ..440.).contains(&t) {
            return;
        }
        let head = 1. - (1. - (t / 234.).min(1.)).powf(1.35);
        let fade = 1. - electric::smooth((t - 234.) / 200.);
        for sign in [-1., 1.] {
            let mut prev = self.at(start);
            for j in 1..=(head * 47.).ceil() as i32 {
                let f = (j as f32 / 47.).min(head);
                let base = self.at(start + sign * std::f32::consts::PI * f);
                let k = j + sign as i32 * 55;
                let pt = base
                    + V(
                        electric::flicker(k, t, 42.),
                        electric::flicker(k + 32, t, 42.),
                    ) * (2.05 * (std::f32::consts::PI * f).sin().max(0.).powf(0.35));
                brush.line(prev, pt, 1., fade, 0.5 + sign * (f - 0.5));
                if j % 13 == 10 {
                    let outer = (pt - self.center).unit();
                    let mid = pt + outer * 3. + outer.normal() * 2.;
                    brush.line(pt, mid, 0.6, fade * 0.8, f);
                    brush.line(
                        mid,
                        mid + outer * 3. - outer.normal() * 2.,
                        0.44,
                        fade * 0.62,
                        f,
                    );
                }
                prev = pt
            }
            if head < 1. {
                brush.line(prev, prev, 1.6, fade, 0.5)
            }
        }
    }
}

fn label(p: &mut PixmapMut, [cx, cy]: [f32; 2], max: f32, text: &str, font: Font, c: u32, s: f32) {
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
        [
            w,
            h,
            (cx - tw * 0.5).round() as i32,
            (cy - th * 0.5).round() as i32,
        ],
        label,
        font,
        (c, 255),
        s,
    )
}

fn display(p: &mut PixmapMut, cx: f32, top: f32, s: f32, mac: bool, online: bool, t: f32) {
    let tint = |c: u32| {
        if t == 0. {
            return c;
        }
        let channel = |k: u32| ((c >> k) & 255) as f32;
        let gray = channel(16) * 0.30 + channel(8) * 0.59 + channel(0) * 0.11;
        let target = gray * 0.58 + if theme() == 1 { 89. } else { 35. };
        let value = |k| anim::mix(channel(k), target, t) as u32;
        (value(16) << 16) | (value(8) << 8) | value(0)
    };
    let tr = Transform::from_scale(s, s).post_translate(cx, top);
    let rect = |p: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, a: u8| {
        fill_rrect(
            p,
            [cx + x * s, top + y * s, w * s, h * s],
            r * s,
            tint(c),
            a,
        )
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
    let colors = colors.map(tint);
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
