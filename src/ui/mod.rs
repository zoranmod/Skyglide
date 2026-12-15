pub mod anim;
mod electric;
pub mod icons;
pub mod ripple;
mod screens;
pub mod status;
use crate::{
    app::{Action, App, InputStatus, Page},
    config::MAX,
    draw::*,
    glass,
    name_field::NameField,
    text::{self, Font},
};
use anim::Glide;
use electric::{Brush, V};
use icons::{icon, logo, Icon};
use screens::Row;
use std::time::Instant;
use tiny_skia::Pixmap;
use Action::*;
pub const W: f32 = 320.;
pub const M: f32 = 36.;
const X: f32 = 12.;
type Rect = [f32; 4];

pub fn panel_width(app: &App) -> f32 {
    let columns = screens::columns(&app.cfg);
    let row_width = 40. + if columns == 3 { 116. } else { 104. } * columns as f32;
    match app.page {
        Page::Settings => row_width.max(360.),
        Page::Home => row_width.max(W),
        _ => W,
    }
}

struct Scene {
    slots: Vec<(Action, Rect)>,
    parts: Vec<Part>,
    h: f32,
    w: f32,
    row: Option<Row>,
}
enum Part {
    Card(f32, f32),
    Text(f32, f32, f32, String, Font, u32),
    Symbol(f32, f32, Icon, u32),
    Tile(f32, Icon, u32),
    Line(f32, f32),
    Fill(Rect, u32, u8),
    Toggle(f32, usize),
    Dot(f32, bool),
    Name(f32, NameField),
}

// Keep the insertion point visible at every DPI, including wide Unicode labels.
fn visible_name(field: &NameField, scale: f32) -> (usize, usize) {
    let mut start = 0;
    let mut end = field.text.len();
    let fits = |s: &str| text::measure(s, Font::Body, scale).0 as f32 <= 244. * scale;
    while start < field.caret && !fits(&field.text[start..field.caret]) {
        start += field.text[start..].chars().next().unwrap().len_utf8();
    }
    while end > field.caret && !fits(&field.text[start..end]) {
        end -= field.text[..end].chars().next_back().unwrap().len_utf8();
    }
    (start, end)
}
impl Scene {
    fn text(&mut self, x: f32, cy: f32, max: f32, s: impl Into<String>, font: Font, c: u32) {
        self.parts.push(Part::Text(x, cy, max, s.into(), font, c));
    }
    fn symbol(&mut self, x: f32, y: f32, i: Icon, c: u32) {
        self.parts.push(Part::Symbol(x, y, i, c))
    }
    fn button(&mut self, r: Rect, a: Action, label: &str, ic: Option<Icon>, active: bool) {
        let [x, y, w, h] = r;
        self.slots.push((a, r));
        let cy = y + h / 2.;
        let c = if active {
            0xffffff
        } else if matches!(a, Remove) {
            warn()
        } else {
            ink()
        };
        if active {
            self.parts.push(Part::Fill(r, ACCENT_FILL, 255))
        }
        let weight = if label.is_empty() {
            0.
        } else {
            text::measure(label, Font::Body, 1.).0 as f32
        };
        let space = if ic.is_some() && !label.is_empty() {
            22.
        } else {
            0.
        };
        let start = x + (w - weight - space).max(2.) / 2.;
        if let Some(i) = ic {
            self.symbol(
                if label.is_empty() {
                    x + w / 2.
                } else {
                    start + 8.
                },
                cy,
                i,
                c,
            )
        }
        if !label.is_empty() {
            self.text(start + space, cy, w - space - 4., label, Font::Body, c)
        }
    }
    fn screens(&mut self, app: &App, y: f32) {
        let row = Row::new(app, self.w, y + 8.);
        for (i, p) in app.cfg.row.iter().enumerate() {
            self.slots.push((Pick(p.id), row.rect(i)));
        }
        self.row = Some(row);
    }
    fn build(app: &App) -> Self {
        use Part::*;
        let w = panel_width(app);
        let width = w - 2. * X;
        let mut v = Self {
            w,
            row: None,
            parts: Vec::new(),
            slots: Vec::new(),
            h: 0.,
        };
        let cfg = &app.cfg;
        let extra = screens::extra_height(app);
        let paired = cfg.row.len() > 1;
        let header = match app.page {
            Page::Home if paired => ("SkyGlide", "Click to control · Drag to arrange"),
            Page::Home => ("SkyGlide", "Mouse and keyboard sharing"),
            Page::Settings => ("Settings", "Drag screens to match your desk"),
            Page::Pair => ("Pair a computer", "Private network · SkyGlide"),
            Page::Forget(_) => ("Remove computer", "End access in both directions"),
            Page::Rename(id) => (
                "Rename computer",
                if id == cfg.me {
                    "Visible to paired computers"
                } else {
                    "Only on this computer"
                },
            ),
        };
        v.text(64., 28., 236., header.0, Font::Title, ink());
        v.text(64., 48., 236., header.1, Font::Small, muted());
        let mut y = 64.;
        let (warn_text, action): (_, Option<Action>) = if matches!(app.page, Page::Rename(_)) {
            (app.warning, None)
        } else if app.network_failed {
            (Some("Network unavailable. Check port 47919."), None)
        } else {
            match app.input {
                InputStatus::Idle | InputStatus::Ready => (app.warning, None),
                InputStatus::Unavailable => (Some("Input unavailable. Reopen SkyGlide."), None),
                #[cfg(any(target_os = "macos", test))]
                InputStatus::Needs(p) => {
                    use crate::app::Permission;
                    let message = match p {
                        Permission::Accessibility => "Accessibility",
                        Permission::DeviceControl => "Device Control and Data Access",
                        Permission::AppControl => "System & App Protection Override",
                        Permission::InputMonitoring => "Input Monitoring",
                    };
                    (Some(message), Some(Permissions(p)))
                }
            }
        };
        if let Some(msg) = warn_text {
            let height = if action.is_some() { 50. } else { 38. };
            v.parts.push(Card(y, height));
            v.symbol(32., y + height / 2., Icon::Shield, warn());
            if let Some(a) = action {
                let face = if text::measure(msg, Font::Strong, 1.).0 as f32 > w - 102. {
                    Font::Small
                } else {
                    Font::Strong
                };
                v.text(50., y + 16., w - 98., msg, face, warn());
                #[cfg(any(target_os = "macos", test))]
                if let Permissions(permission) = a {
                    let hint = if app.requested == Some(permission) {
                        if permission == crate::app::Permission::AppControl {
                            "Select SkyGlide in System Settings."
                        } else {
                            "Use + to add the Applications copy."
                        }
                    } else if permission == crate::app::Permission::InputMonitoring {
                        "Click to request input monitoring."
                    } else {
                        "Click to request input control."
                    };
                    v.text(50., y + 34., w - 98., hint, Font::Small, soft());
                }
                v.symbol(w - 33., y + height / 2., Icon::Right, tool_ink());
                v.slots.push((a, [X, y, width, height]))
            } else {
                v.text(50., y + 19., 248., msg, Font::Small, warn());
            }
            y += height + 10.;
        }
        let mut foot = if app.route.row.len() == 1 && !cfg.paused.is_empty() {
            format!("{} paused", cfg.paused.len())
        } else {
            format!("{} connected", app.route.row.len() - 1)
        };
        match app.page {
            Page::Home => {
                if paired {
                    let two = cfg.row.len() == 2;
                    let height = extra + if two { 160. } else { 122. };
                    v.parts.push(Card(y, height));
                    v.screens(app, y);
                    if two {
                        v.parts.push(Line(20., y + 120. + extra));
                        v.button(
                            [X + 5., y + 123. + extra, width - 10., 34.],
                            SwapSides,
                            if cfg.stack.is_some() {
                                "Swap positions"
                            } else {
                                "Swap sides"
                            },
                            Some(Icon::Swap),
                            false,
                        );
                    }
                    y += height + 10.;
                    v.parts.push(Card(y, 84.));
                    for (index, (a, label, i)) in [
                        (Auto, "Auto switch", Icon::Swap),
                        (Keyboard, "Keyboard follows mouse", Icon::Keyboard),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if index > 0 {
                            v.parts.push(Line(24., y))
                        }
                        v.slots.push((a, [X + 2., y + 2., width - 4., 38.]));
                        v.symbol(32., y + 21., i, muted());
                        v.text(51., y + 21., 198., label, Font::Body, soft());
                        v.parts.push(Toggle(y + 21., index));
                        y += 42.;
                    }
                } else {
                    let p = cfg.local();
                    v.parts.push(Card(y, 54.));
                    v.slots
                        .push((Select(p.id), [X + 2., y + 2., width - 4., 50.]));
                    let (device, color, label) = if p.mac {
                        (Icon::Laptop, 0xb6a3ff, "This Mac")
                    } else {
                        (Icon::Display, 0x7dacff, "This PC")
                    };
                    v.parts.push(Tile(y + 27., device, color));
                    v.text(64., y + 18., 176., p.label(), Font::Strong, ink());
                    v.parts.push(Dot(y + 36., true));
                    v.text(77., y + 36., 168., label, Font::Small, muted());
                    v.symbol(260., y + 27., Icon::Mouse, tool_ink());
                    v.symbol(286., y + 27., Icon::Keyboard, tool_ink());
                    y += 64.;
                    v.parts.push(Card(y, 82.));
                    v.text(
                        24.,
                        y + 19.,
                        269.,
                        "Open SkyGlide on both computers.",
                        Font::Body,
                        ink(),
                    );
                    if !app.network_failed {
                        v.button(
                            [24., y + 36., 272., 34.],
                            Pair,
                            "Pair a computer",
                            Some(Icon::Add),
                            true,
                        )
                    }
                    y += 82.;
                    foot = "Getting started".into();
                }
            }
            Page::Settings => {
                v.parts.push(Card(y, 166. + extra));
                v.screens(app, y);
                y += 122. + extra;
                v.parts.push(Line(24., y));
                let device = cfg
                    .row
                    .iter()
                    .find(|p| p.id == app.selected)
                    .unwrap_or(&cfg.row[0]);
                let end = if device.id == cfg.me {
                    w - 20.
                } else {
                    w - 58.
                };
                v.slots
                    .push((Rename(device.id), [X + 3., y + 4., end - X, 36.]));
                v.symbol(33., y + 22., Icon::Pencil, tool_ink());
                v.text(
                    51.,
                    y + 22.,
                    end - 57.,
                    format!("Rename {}", device.label()),
                    Font::Body,
                    ink(),
                );
                if device.id != cfg.me {
                    v.button(
                        [w - 53., y + 6., 32., 32.],
                        Forget(device.id),
                        "",
                        Some(Icon::Remove),
                        false,
                    );
                }
                y += 44.;
                if cfg.row.len() < MAX && !app.network_failed {
                    y += 10.;
                    v.parts.push(Card(y, 40.));
                    v.button(
                        [X + 2., y + 2., width - 4., 36.],
                        Pair,
                        "Pair a computer",
                        Some(Icon::Add),
                        false,
                    );
                    y += 40.;
                }
                y += 10.;
                v.parts.push(Card(y, 150.));
                v.text(24., y + 25., 68., "Theme", Font::Body, ink());
                for (t, label) in [(1, "Light"), (0, "Dark"), (2, "OLED")]
                    .into_iter()
                    .enumerate()
                {
                    v.button(
                        [w - 219. + 66. * t as f32, y + 9., 64., 32.],
                        Theme(label.0),
                        label.1,
                        None,
                        cfg.theme == label.0,
                    )
                }
                y += 50.;
                v.parts.push(Line(24., y));
                v.slots.push((Login, [X + 2., y + 2., width - 4., 40.]));
                v.text(24., y + 22., 200., "Start at login", Font::Body, ink());
                v.parts.push(Toggle(y + 22., 2));
                y += 44.;
                v.parts.push(Line(24., y));
                v.slots
                    .push((EdgeResistance, [X + 2., y + 2., width - 4., 52.]));
                v.text(24., y + 18., 236., "Edge resistance", Font::Body, ink());
                v.text(
                    24.,
                    y + 37.,
                    w - 96.,
                    "Push past the edge to switch.",
                    Font::Small,
                    muted(),
                );
                v.parts.push(Toggle(y + 28., 3));
                y += 56.;
                y += 10.;
                v.parts.push(Card(y, 40.));
                let (caption, step) = app.updater.button();
                if let Some(step) = step {
                    v.button(
                        [X + 2., y + 2., width - 4., 36.],
                        Update(step),
                        &caption,
                        Some(Icon::Update),
                        step != crate::update::Step::Check,
                    );
                } else {
                    v.symbol(32., y + 20., Icon::Update, muted());
                    v.text(51., y + 20., 246., caption, Font::Body, muted());
                }
                y += 40.;
                v.text(
                    22.,
                    y + 24.,
                    282.,
                    "Press Esc twice to return control.",
                    Font::Small,
                    muted(),
                );
                y += 36.;
                foot = crate::build_name();
            }
            Page::Pair => {
                let (review, pending) = app.pair_view();
                if let Some((name, code)) = review {
                    v.parts.push(Card(y, 155.));
                    v.text(26., y + 22., 267., name, Font::Strong, ink());
                    v.text(
                        26.,
                        y + 51.,
                        265.,
                        format!("{:03}  {:03}", code / 1000, code % 1000),
                        Font::Title,
                        tool_ink(),
                    );
                    v.text(
                        26.,
                        y + 80.,
                        267.,
                        "Confirm only if both codes match.",
                        Font::Body,
                        ink(),
                    );
                    v.text(
                        26.,
                        y + 107.,
                        267.,
                        "Each computer can control the other's",
                        Font::Small,
                        muted(),
                    );
                    v.text(
                        26.,
                        y + 125.,
                        267.,
                        "mouse and keyboard until removed.",
                        Font::Small,
                        muted(),
                    );
                    y += 155.;
                    if pending {
                        v.text(
                            22.,
                            y + 23.,
                            282.,
                            "Waiting for confirmation on the other side…",
                            Font::Small,
                            muted(),
                        );
                        y += 38.;
                    }
                } else {
                    v.parts.push(Card(y, 132.));
                    v.symbol(35., y + 24., Icon::Shield, tool_ink());
                    v.text(
                        53.,
                        y + 24.,
                        236.,
                        "Looking for a computer…",
                        Font::Strong,
                        ink(),
                    );
                    v.text(
                        25.,
                        y + 55.,
                        270.,
                        "On the other computer, open SkyGlide",
                        Font::Body,
                        ink(),
                    );
                    v.text(
                        25.,
                        y + 76.,
                        270.,
                        "and select Pair a computer.",
                        Font::Body,
                        ink(),
                    );
                    v.text(
                        25.,
                        y + 106.,
                        270.,
                        "Both must be on the same local network.",
                        Font::Small,
                        muted(),
                    );
                    y += 132.;
                }
            }
            Page::Rename(id) => {
                v.parts.push(Card(y, 108.));
                v.text(26., y + 19., 196., "Display name", Font::Strong, ink());
                v.text(
                    255.,
                    y + 19.,
                    43.,
                    format!("{}/32", app.name.text.chars().count()),
                    Font::Small,
                    muted(),
                );
                v.parts.push(Name(y + 53., app.name.clone()));
                if let Some(p) = cfg.row.iter().find(|p| p.id == id) {
                    v.text(
                        26.,
                        y + 88.,
                        267.,
                        format!("Original name · {}", p.name),
                        Font::Small,
                        muted(),
                    );
                }
                y += 108.;
            }
            Page::Forget(id) => {
                v.parts.push(Card(y, 92.));
                if let Some(p) = cfg.row.iter().find(|p| p.id == id) {
                    v.text(24., y + 21., 268., p.label(), Font::Strong, ink())
                }
                v.text(
                    24.,
                    y + 47.,
                    268.,
                    "To connect again, you will need to",
                    Font::Body,
                    muted(),
                );
                v.text(
                    24.,
                    y + 65.,
                    268.,
                    "pair both computers again.",
                    Font::Body,
                    muted(),
                );
                y += 92.;
            }
        }
        let f = y + 22.;
        match app.page {
            Page::Home => {
                v.text(21., f + 16., 97., foot, Font::Small, muted());
                v.button(
                    [w - 197., f, 78., 32.],
                    Quit,
                    "Quit",
                    Some(Icon::Quit),
                    false,
                );
                v.button(
                    [w - 114., f, 100., 32.],
                    Settings,
                    "Settings",
                    Some(Icon::Cog),
                    false,
                );
            }
            Page::Settings => {
                v.text(22., f + 16., 171., foot, Font::Small, muted());
                v.button(
                    [w - 105., f, 91., 32.],
                    Back,
                    "Done",
                    Some(Icon::Tick),
                    true,
                )
            }
            Page::Pair => {
                v.button([16., f, 94., 32.], Cancel, "Cancel", None, false);
                if let (Some(_), false) = app.pair_view() {
                    v.button(
                        [142., f, 160., 32.],
                        Agree,
                        "Codes match",
                        Some(Icon::Tick),
                        true,
                    )
                }
            }
            Page::Rename(_) => {
                v.button([16., f, 78., 32.], Cancel, "Cancel", None, false);
                v.button([105., f, 74., 32.], ResetName, "Reset", None, false);
                v.button(
                    [212., f, 92., 32.],
                    SaveName,
                    "Save",
                    Some(Icon::Tick),
                    true,
                );
            }
            Page::Forget(_) => {
                v.button([16., f, 94., 32.], Cancel, "Cancel", None, false);
                v.button(
                    [186., f, 114., 32.],
                    Remove,
                    "Remove",
                    Some(Icon::Remove),
                    false,
                );
            }
        }
        v.h = f + 42.;
        if let Some(row) = &mut v.row {
            row.bottom = v.h - 52.;
        }
        v
    }
}

struct Base {
    size: (u32, u32),
    theme: u8,
    pix: Pixmap,
}
pub struct Panel {
    scene: Scene,
    pub scale: f32,
    pub hover: Option<Action>,
    pub pressed: Option<Action>,
    hover_box: [Glide; 4],
    on: Glide,
    toggles: [f32; 4],
    goals: [f32; 4],
    switches_at: [Option<Instant>; 4],
    page: Page,
    page_at: Option<Instant>,
    palette: u8,
    palette_at: Option<(Instant, u8)>,
    start: Instant,
    last: Instant,
    base: Option<Base>,
}
impl Panel {
    fn switches(a: &App) -> [f32; 4] {
        [
            a.cfg.auto as u8 as f32,
            a.cfg.keyboard as u8 as f32,
            a.login as u8 as f32,
            a.cfg.edge_resistance as u8 as f32,
        ]
    }
    pub fn new(a: &App, scale: f32) -> Self {
        set_theme(a.cfg.theme);
        let values = Self::switches(a);
        Self {
            scene: Scene::build(a),
            scale,
            hover: None,
            pressed: None,
            hover_box: [Glide::at(0.); 4],
            on: Glide::at(0.),
            toggles: values,
            goals: values,
            switches_at: [None; 4],
            page: a.page,
            page_at: None,
            palette: a.cfg.theme,
            palette_at: None,
            start: anim::now(),
            last: anim::now(),
            base: None,
        }
    }
    pub fn sync(&mut self, a: &App) {
        set_theme(a.cfg.theme);
        let next = Self::switches(a);
        if next != self.goals {
            self.last = anim::now();
        }
        if self.page != a.page || anim::reduced() {
            self.switches_at = [None; 4];
            self.palette_at = None;
            self.page_at = (!anim::reduced()
                && matches!(
                    (self.page, a.page),
                    (Page::Home, Page::Settings) | (Page::Settings, Page::Home)
                ))
            .then(anim::now);
            self.page = a.page;
            self.toggles = next;
        } else {
            for (i, &value) in next.iter().enumerate() {
                if self.goals[i] != value {
                    self.switches_at[i] = Some(anim::now())
                }
            }
            if a.cfg.theme != self.palette {
                self.palette_at = Some((anim::now(), self.palette))
            }
        }
        self.palette = a.cfg.theme;
        self.goals = next;
        let mut scene = Scene::build(a);
        if let (Some(old), Some(next)) = (&self.scene.row, &mut scene.row) {
            next.inherit(old, scene.slots == self.scene.slots);
        }
        if scene.slots != self.scene.slots {
            self.hover = None;
            self.on = Glide::at(0.);
            self.pressed = None;
        }
        self.scene = scene;
    }
    pub fn size(&self) -> (i32, i32) {
        (
            ((self.scene.w + 2. * M) * self.scale).round() as i32,
            ((self.scene.h + 2. * M) * self.scale).round() as i32,
        )
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x as f32 / self.scale - M, y as f32 / self.scale - M);
        (0.0..self.scene.w).contains(&x) && (0.0..self.scene.h).contains(&y)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Action> {
        let (u, v) = (x as f32 / self.scale - M, y as f32 / self.scale - M);
        self.scene
            .slots
            .iter()
            .find(|(_, [x, y, w, h])| u >= *x && u < x + w && v >= *y && v < y + h)
            .map(|p| p.0)
    }
    pub fn name_click(&self, app: &mut App, x: i32, y: i32) -> bool {
        if !app.editing_name() {
            return false;
        }
        let u = x as f32 / self.scale - M;
        let v = y as f32 / self.scale - M;
        if !(24.0..296.).contains(&u)
            || !self
                .scene
                .parts
                .iter()
                .any(|part| matches!(part, Part::Name(cy, _) if (v-cy).abs() < 18.))
        {
            return false;
        }
        let (start, end) = visible_name(&app.name, self.scale);
        let distance = (u - 36.) * self.scale;
        let at = app.name.text[start..end]
            .char_indices()
            .map(|(i, _)| start + i)
            .chain(std::iter::once(end))
            .min_by_key(|i| {
                (text::measure(&app.name.text[start..*i], Font::Body, self.scale).0 as f32
                    - distance)
                    .abs()
                    .round() as u32
            })
            .unwrap();
        app.name.position(at, false);
        app.dirty = true;
        true
    }
    pub fn right_down(&mut self, x: i32, y: i32) -> bool {
        if self.pressed.is_some() {
            return false;
        }
        if let Some(Pick(id)) = self.hit(x, y) {
            if self.scene.row.as_ref().is_some_and(|r| r.remote(id)) {
                self.pressed = Some(TogglePause(id));
                return true;
            }
        }
        false
    }
    pub fn right_up(&mut self, x: i32, y: i32) -> Option<Action> {
        let Some(TogglePause(id)) = self.pressed else {
            return None;
        };
        self.pressed = None;
        (self.hit(x, y) == Some(Pick(id))).then_some(TogglePause(id))
    }
    pub fn down(&mut self, x: i32, y: i32) {
        self.pressed = self.hit(x, y);
        if let (Some(Pick(id)), Some(row)) = (self.pressed, &mut self.scene.row) {
            row.begin(id, x as f32 / self.scale - M, y as f32 / self.scale - M)
        }
    }
    pub fn motion(&mut self, x: i32, y: i32) -> bool {
        if let Some(row) = &mut self.scene.row {
            if row.drag(x as f32 / self.scale - M, y as f32 / self.scale - M) {
                return true;
            }
        }
        self.point(self.hit(x, y))
    }
    pub fn up(&mut self, x: i32, y: i32) -> Option<Action> {
        let pressed = self.pressed.take();
        let hit = self.hit(x, y);
        if let (Some(Pick(_)), Some(row)) = (pressed, &mut self.scene.row) {
            return row.drop_at(x as f32 / self.scale - M, y as f32 / self.scale - M);
        }
        pressed.filter(|a| Some(*a) == hit)
    }
    pub fn cancel_drag(&mut self) -> bool {
        self.pressed = None;
        self.scene.row.as_mut().is_some_and(Row::cancel)
    }
    pub fn vertical(&self, above: bool) -> Option<Action> {
        self.scene.row.as_ref()?.vertical(self.hover, above)
    }
    pub fn reorder(&self, right: bool) -> Option<Action> {
        self.scene.row.as_ref()?.step(self.hover, right)
    }
    pub fn point(&mut self, to: Option<Action>) -> bool {
        if self.hover == to {
            return false;
        }
        let smooth =
            self.hover.is_some() && !matches!(self.hover, Some(Pick(_))) && !anim::reduced();
        self.hover = to;
        if matches!(to, Some(Pick(_))) {
            self.on = Glide::at(0.);
        } else if let Some((_, r)) = self.scene.slots.iter().find(|(a, _)| Some(*a) == to) {
            for (i, f) in r.iter().enumerate() {
                self.hover_box[i].go(*f, 0.12, smooth)
            }
            self.on.go(1., 0.09, !anim::reduced())
        } else {
            self.on.go(0., 0.12, !anim::reduced())
        }
        true
    }
    pub fn step(&mut self, back: bool) {
        let n = self.scene.slots.len();
        let cur = self
            .scene
            .slots
            .iter()
            .position(|s| Some(s.0) == self.hover);
        let i = match (cur, back) {
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + 1) % n,
            (None, true) => n - 1,
            _ => 0,
        };
        self.point(Some(self.scene.slots[i].0));
    }
    pub fn escape(&self, a: &App) -> Option<Action> {
        (a.page != Page::Home).then_some(Back)
    }
    #[cfg(windows)]
    pub fn progress(&self) -> f32 {
        if anim::reduced() {
            1.
        } else {
            anim::ease_out(anim::since(self.start).as_secs_f32() / 0.16)
        }
    }
    pub fn animating(&self) -> bool {
        !anim::reduced()
            && (anim::since(self.start).as_secs_f32() < 0.4
                || self.hover_box.iter().any(Glide::busy)
                || self.on.busy()
                || self.scene.row.as_ref().is_some_and(Row::busy)
                || self.goals != self.toggles
                || self
                    .switches_at
                    .iter()
                    .flatten()
                    .any(|at| anim::since(at).as_secs_f32() < 0.45)
                || self
                    .page_at
                    .is_some_and(|at| anim::since(at).as_secs_f32() < 0.35)
                || self
                    .palette_at
                    .is_some_and(|(at, _)| anim::since(at).as_secs_f32() < 0.42))
    }
    pub fn paint(&mut self, buf: &mut [u8], behind: Option<&Pixmap>) {
        let (w, h) = self.size();
        let s = self.scale;
        let u = |a: f32| ((M + a) * s).round();
        let elapsed = anim::since(self.start).as_secs_f32();
        let dt = anim::since(self.last).as_secs_f32();
        self.last = anim::now();
        for (v, t) in self.toggles.iter_mut().zip(self.goals) {
            anim::approach(v, t, dt, 0.14);
        }
        if !self
            .base
            .as_ref()
            .is_some_and(|b| b.theme == theme() && b.size == (w as u32, h as u32))
        {
            let mut pix = Pixmap::new(w as u32, h as u32).unwrap();
            let mut p = pix.as_mut();
            let o = u(0.);
            glass::panel(
                &mut p,
                behind,
                o,
                o,
                u(self.scene.w) - o,
                u(self.scene.h) - o,
                12. * s,
                s,
                132,
            );
            let foot = u(self.scene.h - 52.);
            let (x0, x1, y1, r) = (o + 1., u(self.scene.w) - 1., u(self.scene.h) - 1., 11. * s);
            let mut path = tiny_skia::PathBuilder::new();
            let k = 0.5523 * r;
            path.move_to(x0, foot);
            path.line_to(x1, foot);
            path.line_to(x1, y1 - r);
            path.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
            path.line_to(x0 + r, y1);
            path.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
            path.close();
            if let Some(q) = path.finish() {
                p.fill_path(
                    &q,
                    &paint(0, la(34)),
                    tiny_skia::FillRule::Winding,
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
            fill_rect(
                &mut p,
                o + 1.,
                foot,
                u(self.scene.w) - o - 2.,
                1.,
                layer(),
                la(20),
            );
            logo(&mut p, u(18.), u(18.), 40. * s, None);
            self.base = Some(Base {
                size: (w as u32, h as u32),
                theme: theme(),
                pix,
            });
        }
        buf.copy_from_slice(self.base.as_ref().unwrap().pix.data());
        let mut p = tiny_skia::PixmapMut::from_bytes(buf, w as u32, h as u32).unwrap();
        if let Some(row) = self.scene.row.as_ref().filter(|row| row.dragging()) {
            fill_rrect(
                &mut p,
                u(0.),
                u(0.),
                self.scene.w * s,
                (self.scene.h - 52.) * s,
                12. * s,
                glass_rgb(),
                255,
            );
            row.paint_drag(&mut p, s);
        } else {
            for part in &self.scene.parts {
                match *part {
                    Part::Card(y, height) => {
                        let args = (u(X), u(y), u(self.scene.w - X) - u(X), u(y + height) - u(y));
                        fill_rrect(
                            &mut p,
                            args.0,
                            args.1,
                            args.2,
                            args.3,
                            10. * s,
                            layer(),
                            la(13),
                        );
                        stroke_rrect(
                            &mut p,
                            args.0,
                            args.1,
                            args.2,
                            args.3,
                            10. * s,
                            1.,
                            layer(),
                            la(20),
                        );
                    }
                    Part::Line(x, y) => fill_rect(
                        &mut p,
                        u(x),
                        u(y),
                        u(self.scene.w - X - 8.) - u(x),
                        1.,
                        layer(),
                        la(16),
                    ),
                    Part::Fill([x, y, r, t], color, alpha) => fill_rrect(
                        &mut p,
                        u(x),
                        u(y),
                        u(x + r) - u(x),
                        u(y + t) - u(y),
                        7. * s,
                        color,
                        alpha,
                    ),
                    _ => {}
                }
            }
            let [x, y, r, t] = self.hover_box.map(|v| v.val());
            let danger = matches!(self.hover, Some(Quit | Forget(_) | Remove));
            let filled = matches!(
                self.hover,
                Some(
                    Agree
                        | Back
                        | SaveName
                        | Update(crate::update::Step::Install | crate::update::Step::Download)
                )
            ) || matches!(self.hover,Some(Theme(n))if n==theme());
            if let Some(row) = &self.scene.row {
                row.paint(&mut p, self.hover, s);
            }
            if !filled && !matches!(self.hover, Some(Pick(_))) {
                hover_tile(
                    &mut p,
                    u(x),
                    u(y),
                    r * s,
                    t * s,
                    7. * s,
                    self.on.val(),
                    danger,
                    r < 160.,
                    s,
                )
            }
        }
        let rise = |cy: f32| {
            if cy < 64. || cy > self.scene.h - 52. || anim::reduced() {
                0.
            } else {
                8. * (1. - anim::ease_out((elapsed - ((cy - 64.) / 54.).floor() * 0.03) / 0.2))
            }
        };
        let moving = self.scene.row.as_ref().is_some_and(Row::dragging);
        for part in &self.scene.parts {
            if moving
                && !matches!(part,Part::Symbol(_,y,..)|Part::Text(_,y,..)|Part::Fill([_,y,_,_],..) if *y>=self.scene.h-52.)
            {
                continue;
            }
            match *part {
                Part::Symbol(x, y, i, c) => {
                    icon(&mut p, i, u(x), u(y + rise(y)), 17. * s, c);
                    if matches!(i, Icon::Cog | Icon::Tick)
                        && y > self.scene.h - 52.
                        && !anim::reduced()
                    {
                        if let Some(at) = self.page_at {
                            Brush::panel(&mut p, s, cfg!(target_os = "macos")).contact(
                                V(u(x) / s, u(y) / s),
                                11.,
                                anim::since(at).as_secs_f32() * 1000.,
                                if self.page == Page::Home { -1. } else { 1. },
                            )
                        }
                    }
                }
                Part::Tile(y, i, c) => {
                    let cy = u(y + rise(y));
                    fill_rrect(
                        &mut p,
                        u(24.),
                        cy - 16. * s,
                        32. * s,
                        32. * s,
                        8. * s,
                        c,
                        46,
                    );
                    icon(&mut p, i, u(40.), cy, 18. * s, tinted(c));
                }
                Part::Toggle(y, key) => {
                    let t = self.toggles[key];
                    let cy = u(y + rise(y));
                    fill_rrect(
                        &mut p,
                        u(self.scene.w - 60.),
                        cy - 10. * s,
                        36. * s,
                        20. * s,
                        10. * s,
                        layer(),
                        (54. * (1. - t)) as u8,
                    );
                    fill_rrect(
                        &mut p,
                        u(self.scene.w - 60.),
                        cy - 10. * s,
                        36. * s,
                        20. * s,
                        10. * s,
                        ACCENT,
                        (255. * t) as u8,
                    );
                    fill_circle(
                        &mut p,
                        u(self.scene.w - 50. + 16. * t),
                        cy,
                        (6. + 0.5 * t) * s,
                        0xffffff,
                        255,
                    );
                    if let Some(at) = self.switches_at[key].filter(|_| !anim::reduced()) {
                        let ms = anim::since(at).as_secs_f32() * 1000.;
                        let dir = self.goals[key] * 2. - 1.;
                        let center = V(u(self.scene.w - 42.) / s, cy / s);
                        let mut brush = Brush::panel(&mut p, s, cfg!(target_os = "macos"));
                        if ms < 215. {
                            brush.bolt(
                                center - V(8. * dir, 0.),
                                center + V(16. * t - 8., 0.),
                                ms,
                                1. - electric::smooth((ms - 105.) / 110.),
                            )
                        }
                        brush.contact(center + V(8. * dir, 0.), 9., ms - 105., dir)
                    }
                }
                Part::Dot(y, on) => fill_circle(
                    &mut p,
                    u(67.5),
                    u(y + rise(y)),
                    3.5 * s,
                    if on { 0x34c759 } else { 0x8e8e93 },
                    255,
                ),
                Part::Name(y, ref field) => {
                    let cy = u(y + rise(y));
                    let (start, end) = visible_name(field, s);
                    let label = &field.text[start..end];
                    let px = |i: usize| {
                        u(36.)
                            + text::measure(&field.text[start..i.clamp(start, end)], Font::Body, s)
                                .0 as f32
                    };
                    let (a, b) = (px(field.anchor), px(field.caret));
                    fill_rrect(
                        &mut p,
                        u(24.),
                        cy - 18. * s,
                        272. * s,
                        36. * s,
                        7. * s,
                        solid_rgb(),
                        240,
                    );
                    stroke_rrect(
                        &mut p,
                        u(24.),
                        cy - 18. * s,
                        272. * s,
                        36. * s,
                        7. * s,
                        1.5 * s,
                        ACCENT,
                        255,
                    );
                    if a != b {
                        fill_rect(
                            &mut p,
                            a.min(b),
                            cy - 10. * s,
                            (b - a).abs(),
                            20. * s,
                            ACCENT,
                            70,
                        );
                    } else {
                        fill_rect(&mut p, b, cy - 9. * s, s.max(1.), 18. * s, tool_ink(), 255);
                    }
                    let height = text::measure("Ag", Font::Body, s).1 as f32;
                    text::draw(
                        p.data_mut(),
                        w,
                        h,
                        u(36.) as i32,
                        (cy - height / 2.).round() as i32,
                        label,
                        Font::Body,
                        ink(),
                        255,
                        s,
                    );
                }
                Part::Text(x, y, max, ref value, f, c) => {
                    let mut label = value.clone();
                    if text::measure(value, f, s).0 as f32 > max * s {
                        while !label.is_empty() {
                            label.pop();
                            let temp = format!("{label}…");
                            if text::measure(&temp, f, s).0 as f32 <= max * s {
                                label = temp;
                                break;
                            }
                        }
                    }
                    let height = text::measure("Ag", f, s).1 as f32;
                    text::draw(
                        p.data_mut(),
                        w,
                        h,
                        u(x) as i32,
                        (u(y + rise(y)) - height / 2.).round() as i32,
                        &label,
                        f,
                        c,
                        255,
                        s,
                    )
                }
                _ => {}
            }
        }
        if let Some((at, old)) = self.palette_at.filter(|_| !moving && !anim::reduced()) {
            let ms = anim::since(at).as_secs_f32() * 1000.;
            let anchor = |key| {
                self.scene
                    .slots
                    .iter()
                    .find(|(a, _)| *a == Theme(key))
                    .map(|(_, [x, y, w, h])| V(M + x + w * 0.5, M + y + h - 4.))
            };
            if ms < 420. {
                if let (Some(a), Some(b)) = (anchor(old), anchor(self.palette)) {
                    let dir = (b.0 - a.0).signum();
                    let a = a - V(dir * 18., 0.);
                    let b = b + V(dir * 18., 0.);
                    Brush::panel(&mut p, s, cfg!(target_os = "macos")).bolt(
                        a.mix(b, anim::ease_out((ms - 141.) / 270.)),
                        a.mix(b, anim::ease_out(ms / 234.)),
                        ms,
                        1. - electric::smooth((ms - 204.) / 203.),
                    );
                }
            }
        }
    }
}
