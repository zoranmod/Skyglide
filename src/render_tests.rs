//! Offline render tests never open a window, hook devices, or start the LAN transport.
use crate::{
    app::{Action, App, Page},
    config::{Peer, Settings},
    engine::{Point, Role, Screen, Screens},
    ui::{anim, icons, Panel},
};
use std::{fs, path::Path};
pub(crate) fn image(p: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut bytes = p.data().to_vec();
    for q in bytes.as_chunks_mut::<4>().0 {
        q.swap(0, 2);
        let a = q[3] as u32;
        if let Some(a) = std::num::NonZeroU32::new(a) {
            for v in &mut q[..3] {
                *v = (((*v as u32) * 255 + a.get() / 2) / a).min(255) as u8
            }
        }
    }
    let mut result = vec![];
    let mut enc = png::Encoder::new(&mut result, p.width(), p.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&bytes)
        .unwrap();
    result
}

#[test]
#[ignore = "Generates icon artwork for the release build"]
fn artwork() {
    let mut frames = vec![];
    for size in [16, 20, 24, 32, 40, 48, 64, 128, 256, 1024] {
        let mut p = tiny_skia::Pixmap::new(size, size).unwrap();
        icons::logo(&mut p.as_mut(), 0., 0., size as f32, None);
        let png = image(&p);
        if size == 1024 {
            fs::write("assets/SkyGlide.png", png).unwrap()
        } else {
            frames.push((size, png))
        }
    }
    let mut ico = vec![0u8, 0, 1, 0, frames.len() as u8, 0];
    let mut start = 6 + 16 * frames.len() as u32;
    for (size, bytes) in &frames {
        ico.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bytes.len() as u32).to_le_bytes());
        ico.extend(start.to_le_bytes());
        start += bytes.len() as u32;
    }
    for (_, data) in frames {
        ico.extend(data)
    }
    fs::write("assets/SkyGlide.ico", ico).unwrap()
}

fn example() -> App {
    let cfg = Settings::new("Desktop").unwrap();
    App::new(
        cfg,
        Screens(vec![Screen {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        }]),
        false,
    )
}
#[test]
fn home_swaps_screens_in_one_click_and_drag_never_starts_sharing() {
    for scale in [0.75, 1., 1.25, 1.5, 2.] {
        let mut app = example();
        let local = app.cfg.me;
        let other = [9; 32];
        app.cfg.row.push(Peer {
            id: other,
            mac: false,
            name: "Studio PC".into(),
            alias: None,
        });
        app.route.row.push(other);
        app.show();
        let mut panel = Panel::new(&app, scale);
        let [left, right, row, x, y] = [125., 267., 155., 196., 240.].map(|v| (v * scale) as i32);
        assert_eq!(panel.hit(left, row), Some(Action::Pick(local)));
        assert_eq!(panel.hit(right, row), Some(Action::Pick(other)));
        panel.down(x, y);
        let swap = panel.up(x, y).unwrap();
        assert_eq!(swap, Action::SwapSides);
        app.click(swap, Point::default());
        assert_eq!(app.cfg.row[0].id, other);
        assert!(app.open && !app.engine.active());
        panel.sync(&app);
        panel.down(left, row);
        panel.motion(left + (10. * scale) as i32, row);
        assert_eq!(panel.up(left, row), None);
        panel.down(right, row);
        panel.motion(left, row);
        assert_eq!(panel.up(left, 0), None);
        panel.down(right, row);
        let drag = panel.up(left, row).unwrap();
        assert_eq!(drag, Action::Place(local, 0));
        app.click(drag, Point::default());
        panel.sync(&app);
        assert_eq!(app.cfg.row[0].id, local);
        panel.down(right, row);
        let click = panel.up(right, row).unwrap();
        assert_eq!(click, Action::Pick(other));
        assert!(app.click(click, Point::default()) == crate::app::Command::None);
        app.route.row.push(other);
        assert!(app.click(click, Point::default()) == crate::app::Command::Close);
    }
}

#[test]
fn home_allows_edge_pressure_while_settings_and_drags_stay_local() {
    let mut app = example();
    app.route.row.push([9; 32]);
    let edge = Point { x: 1919, y: 300 };
    app.show();
    app.local_move(edge, 10, true);
    assert!(app.open && app.engine.pressure().is_none());
    app.local_move(edge, 10, false);
    assert!(app.open && app.engine.pressure().is_some());
    app.click(Action::Settings, Point::default());
    app.engine.cancel_pressure();
    app.local_move(edge, 10, false);
    assert!(app.open && app.engine.pressure().is_none());
    app.show();
    app.route.edge_resistance = false;
    app.local_move(edge, 10, false);
    assert!(!app.open);
}

#[test]
#[ignore = "Render two fictional paired computers without starting a session"]
fn home_preview() {
    anim::set_reduced(true);
    fs::create_dir_all("target/previews").unwrap();
    for theme in 0..=2 {
        let mut a = example();
        a.cfg.theme = theme;
        a.cfg.row[0].name = "MacBook".into();
        a.cfg.row[0].mac = true;
        a.cfg.row.push(Peer {
            id: [2; 32],
            name: "Studio PC".into(),
            alias: None,
            mac: false,
        });
        a.route.row.push([2; 32]);
        a.show();
        let mut panel = Panel::new(&a, 2.);
        let (w, h) = panel.size();
        let mut p = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
        panel.paint(p.data_mut(), None);
        fs::write(format!("target/previews/home-017-{theme}.png"), image(&p)).unwrap();
    }
}
#[test]
fn panel_hit_testing() {
    let app = example();
    for scale in [1., 1.25, 1.5, 2.] {
        let v = Panel::new(&app, scale);
        let (x, y) = ((196. * scale) as i32, (216. * scale) as i32);
        assert_eq!(v.hit(x, y), Some(Action::Pair));
        assert!(!v.inside(0, 0));
        assert!(v.inside(x, y))
    }
}
#[test]
fn posting_pane_tracks_mac_version_including_27_2_1() {
    use crate::app::Permission;
    for (major, minor, expected) in [
        (13, 0, Permission::Accessibility),
        (26, 6, Permission::Accessibility),
        (27, 0, Permission::DeviceControl),
        (27, 2, Permission::DeviceControl),
        (27, 3, Permission::AppControl),
    ] {
        assert_eq!(Permission::posting(major, minor), expected);
    }
}
#[test]
fn revoking_event_access_stops_the_session_and_clears_pending_actions() {
    use crate::app::{Command, InputStatus, Permission};
    use crate::engine::{Input, Msg};
    let mut app = example();
    let peer = [9; 32];
    app.route.row.push(peer);
    let now = std::time::Instant::now();
    app.engine
        .start(&app.route, peer, None, Point::default(), now);
    app.engine
        .network(&app.route, peer, Msg::Ready(1), now, true);
    assert!(app.engine.sending());
    let needs = InputStatus::Needs(Permission::DeviceControl);
    app.set_input(needs);
    assert!(!app.engine.active());
    assert!(!app.forward(Input::Move(7, 0)));
    assert!(
        app.click(
            Action::Permissions(Permission::Accessibility),
            Point::default()
        ) == Command::None
    );
    assert_eq!(app.requested, None);
    app.click(
        Action::Permissions(Permission::DeviceControl),
        Point::default(),
    );
    app.set_input(needs);
    assert_eq!(app.requested, Some(Permission::DeviceControl));
    app.set_input(InputStatus::Ready);
    assert_eq!(app.requested, None);
    assert!(!app.engine.active());
}
#[test]
fn permission_rows_track_each_change_and_never_cover_network_errors() {
    use crate::app::{Command, InputStatus, Permission};
    let mut app = example();
    let mut panel = Panel::new(&app, 1.);
    let position = |p: &Panel| p.hit(116, 119);
    for p in [
        Permission::Accessibility,
        Permission::DeviceControl,
        Permission::AppControl,
        Permission::InputMonitoring,
    ] {
        app.set_input(InputStatus::Needs(p));
        panel.sync(&app);
        assert_eq!(position(&panel), Some(Action::Permissions(p)));
        for prompt in [true, false] {
            assert!(
                app.click(Action::Permissions(p), Point::default())
                    == Command::Permissions {
                        permission: p,
                        prompt
                    }
            );
            app.set_input(InputStatus::Needs(p));
        }
        panel.pressed = position(&panel);
    }
    app.network_failed = true;
    panel.sync(&app);
    assert!(panel.pressed.is_none());
    assert!(position(&panel).is_none());
    app.network_failed = false;
    for status in [
        InputStatus::Unavailable,
        InputStatus::Idle,
        InputStatus::Ready,
    ] {
        app.set_input(status);
        panel.sync(&app);
        assert!(!matches!(position(&panel), Some(Action::Permissions(_))));
        assert!(
            app.click(
                Action::Permissions(Permission::Accessibility),
                Point::default()
            ) == Command::None
        );
    }
}
#[test]
fn arrangement_survives_reopen_with_six_devices_and_long_names() {
    let mut a = example();
    a.show();
    a.click(Action::Settings, Point::default());
    for i in 1..crate::config::MAX {
        a.cfg.row.push(Peer {
            id: [i as u8; 32],
            mac: i % 2 == 1,
            name: "ČćžšđABCDEFGHIJKLMNO012345678910".into(),
            alias: Some("Mac u radnoj sobi".into()),
        });
    }
    let me = a.cfg.me;
    for s in [0.75, 1., 1.25, 1.5, 2.] {
        let mut p = Panel::new(&a, s);
        for (i, item) in a.cfg.row.iter().enumerate() {
            let x = ((36. + 18. + (i as f32 + 0.5) * 628. / 6.) * s) as i32;
            assert_eq!(p.hit(x, (160. * s) as i32), Some(Action::Pick(item.id)));
        }
        let (w, h) = p.size();
        p.paint(&mut vec![0; (w * h * 4) as usize], None);
        p.down((105. * s) as i32, (160. * s) as i32);
        p.motion((630. * s) as i32, (160. * s) as i32);
        a.network_failed = true;
        p.sync(&a);
        assert_eq!(p.up((630. * s) as i32, (160. * s) as i32), None);
        a.network_failed = false;
    }
    a.click(Action::Place(me, 6), Point::default());
    assert_eq!(a.cfg.row.first().unwrap().id, me);
    a.click(Action::Place(me, 5), Point::default());
    a.close();
    let cfg: Settings = serde_json::from_slice(&serde_json::to_vec(&a.cfg).unwrap()).unwrap();
    assert_eq!(cfg.row.last().unwrap().id, me);
    assert_eq!(cfg.row[0].label(), "Mac u radnoj sobi");
    assert!(cfg.row[0].mac && !cfg.row[1].mac);
    assert_eq!(cfg.local().mac, cfg!(target_os = "macos"));
}
#[test]
fn drag_reorders_only_on_release_and_can_be_cancelled() {
    for scale in [1., 1.25, 1.5, 2.] {
        let mut a = example();
        let me = a.cfg.me;
        for i in 1..=2 {
            a.cfg.row.push(Peer {
                id: [i; 32],
                mac: i == 1,
                name: format!("Screen {i}"),
                alias: None,
            });
        }
        a.show();
        a.click(Action::Settings, Point::default());
        let mut panel = Panel::new(&a, scale);
        let [left, mid, right, y] = [108., 216., 324., 155.].map(|x| (x * scale) as i32);
        assert_eq!(panel.hit(left, y), Some(Action::Pick(me)));
        panel.down(left, y);
        panel.motion(mid, y);
        panel.sync(&a);
        panel.motion(right, y);
        assert_eq!(a.cfg.row[0].id, me);
        assert!(panel.cancel_drag());
        assert!(panel.up(right, y).is_none());
        panel.down(left, y);
        assert_eq!(panel.up(right, 0), None);
        panel.down(left, y);
        panel.motion(right, y);
        let drop = panel.up(right, y).unwrap();
        assert_eq!(drop, Action::Place(me, 2));
        a.click(drop, Point::default());
        panel.sync(&a);
        assert_eq!(
            a.cfg.row.iter().map(|d| d.id).collect::<Vec<_>>(),
            [[1; 32], [2; 32], me]
        );
        assert_eq!(panel.reorder(true), None);
        assert_eq!(panel.reorder(false), Some(Action::Place(me, 1)));
        panel.down(right, y);
        assert_eq!(panel.up(left, y), Some(Action::Place(me, 0)));
        panel.down(mid, y);
        assert_eq!(panel.up(mid + 1, y), Some(Action::Pick([2; 32])));
        assert_eq!(
            panel.hit((215. * scale) as i32, (410. * scale) as i32),
            Some(Action::Login)
        );
        a.click(Action::Login, Point::default());
        assert!(!a.login);
    }
}
#[test]
fn rename_then_cancel_save_and_reset() {
    use crate::name_field::Edit;
    let mut a = example();
    let id = a.cfg.me;
    let p = Point::default();
    a.show();
    a.click(Action::Settings, p);
    for s in [1., 1.25, 1.5, 2.] {
        let panel = Panel::new(&a, s);
        assert_eq!(
            panel.hit((217. * s) as i32, (244. * s) as i32),
            Some(Action::Rename(id))
        );
    }
    a.click(Action::Rename(id), p);
    a.edit_name(Edit::Type("Cancel me"), false);
    a.click(Action::Cancel, p);
    assert_eq!(a.cfg.local().label(), "Desktop");
    a.click(Action::Rename(id), p);
    a.edit_name(Edit::Backspace, false);
    a.click(Action::SaveName, p);
    assert_eq!(a.page, Page::Rename(id));
    assert!(a.warning.is_some());
    a.edit_name(Edit::Type("  Kućni PC  "), false);
    let panel = Panel::new(&a, 1.25);
    assert!(panel.name_click(&mut a, 88, 191));
    assert_eq!(a.name.caret, 0);
    a.edit_name(Edit::End, false);
    a.click(Action::SaveName, p);
    assert_eq!(a.cfg.local().label(), "Kućni PC");
    let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&a.cfg).unwrap()).unwrap();
    assert_eq!(restored.local().label(), "Kućni PC");
    assert_eq!(restored.me, id);
    a.click(Action::Rename(id), p);
    a.click(Action::ResetName, p);
    assert_eq!(a.cfg.local().label(), "Desktop");
    let old_format = serde_json::to_string(&a.cfg).unwrap();
    assert!(!old_format.contains("alias"));
    assert_eq!(
        serde_json::from_str::<Settings>(&old_format)
            .unwrap()
            .local()
            .label(),
        "Desktop"
    );
}
#[test]
fn edge_resistance_migrates_and_toggles_without_changing_other_preferences() {
    let mut app = example();
    let mut legacy = serde_json::to_value(&app.cfg).unwrap();
    legacy.as_object_mut().unwrap().remove("edge_resistance");
    let migrated: Settings = serde_json::from_value(legacy.clone()).unwrap();
    assert!(migrated.edge_resistance && app.route.edge_resistance);
    app.show();
    app.click(Action::Settings, Point::default());
    for scale in [1., 1.25, 1.5, 2.] {
        let panel = Panel::new(&app, scale);
        let x = (160. * scale) as i32;
        let (w, h) = panel.size();
        let y = (0..h)
            .find(|&y| panel.hit(x, y) == Some(Action::EdgeResistance))
            .unwrap();
        assert_eq!(
            panel.hit(
                w - ((crate::ui::M + 42.) * scale) as i32,
                y + (26. * scale) as i32
            ),
            Some(Action::EdgeResistance)
        );
    }
    app.click(Action::EdgeResistance, Point::default());
    assert!(!app.route.edge_resistance);
    let restored: Settings =
        serde_json::from_slice(&serde_json::to_vec(&app.cfg).unwrap()).unwrap();
    assert!(!restored.edge_resistance);
    let mut saved = serde_json::to_value(restored).unwrap();
    saved.as_object_mut().unwrap().remove("edge_resistance");
    assert!(saved == legacy);
}
#[test]
fn local_preferences_and_pair_cancellation() {
    let mut a = example();
    let p = Point::default();
    assert!(!a.cfg.keyboard);
    a.click(Action::Keyboard, p);
    assert!(a.cfg.keyboard && a.route.keyboard);
    a.show();
    a.click(Action::Pair, p);
    assert_eq!(a.page, Page::Pair);
    a.close();
    assert_eq!(a.page, Page::Home);
}
#[test]
#[ignore = "Renders design fixtures to target/previews"]
fn preview() {
    let dir = Path::new("target/previews");
    fs::create_dir_all(dir).unwrap();
    anim::set_reduced(true);
    for theme in 0..=2 {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut a = example();
            a.cfg.theme = theme;
            for example in [
                "start", "pair", "panel", "settings", "rename", "access", "control", "retry",
                "apps", "listen", "lost", "forget",
            ] {
                a.input = crate::app::InputStatus::Ready;
                a.requested = None;
                match example {
                    "pair" => a.page = Page::Pair,
                    "panel" => {
                        a.page = Page::Home;
                        a.cfg.row.insert(
                            0,
                            Peer {
                                id: [1; 32],
                                name: "MacBook".into(),
                                alias: None,
                                mac: true,
                            },
                        );
                        a.cfg.row.push(Peer {
                            id: [2; 32],
                            name: "Studio PC".into(),
                            alias: None,
                            mac: false,
                        });
                        a.route.row = a.cfg.row.iter().map(|p| p.id).collect();
                        a.engine.role = Role::Sender;
                        a.engine.peer = Some([1; 32]);
                    }
                    "settings" => a.page = Page::Settings,
                    "rename" => {
                        a.click(Action::Rename(a.cfg.me), Point::default());
                    }
                    "access" | "control" | "retry" | "apps" | "listen" => {
                        use crate::app::{InputStatus, Permission};
                        a.page = Page::Home;
                        a.engine.role = Role::Local;
                        a.engine.peer = None;
                        a.input = InputStatus::Needs(match example {
                            "access" => Permission::Accessibility,
                            "control" | "retry" => Permission::DeviceControl,
                            "apps" => Permission::AppControl,
                            _ => Permission::InputMonitoring,
                        });
                        if example == "retry" {
                            a.requested = Some(Permission::DeviceControl);
                        }
                    }
                    "lost" => {
                        a.page = Page::Home;
                        a.route.row.remove(0);
                        a.engine.role = Role::Local;
                        a.engine.peer = None;
                    }
                    "forget" => a.page = Page::Forget([1; 32]),
                    _ => {}
                }
                if matches!(example, "control" | "retry") {
                    a.cfg.row[0].name = "Desktop".into();
                    a.cfg.row[0].mac = false;
                    a.cfg.row[1].name = "MacBook".into();
                    a.cfg.row[1].mac = true;
                }
                let mut panel = Panel::new(&a, scale);
                let (w, h) = panel.size();
                let mut p = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
                panel.paint(p.data_mut(), None);
                if matches!(example, "control" | "retry") {
                    a.cfg.row[1].name = "Desktop".into();
                    a.cfg.row[1].mac = cfg!(target_os = "macos");
                    a.cfg.row[0].name = "MacBook".into();
                    a.cfg.row[0].mac = true;
                }
                fs::write(
                    dir.join(format!("{example}-{theme}-{scale}.png")),
                    image(&p),
                )
                .unwrap();
            }
        }
    }
}
pub(crate) fn demo_layout(n: usize, theme: u8) -> App {
    let mut a = example();
    a.cfg.theme = theme;
    a.cfg.keyboard = true;
    let devices = [
        ("MacBook Pro", true),
        ("Studio PC", false),
        ("MacBook Air", true),
        ("Office PC", false),
        ("Work PC", false),
    ];
    for (i, &(name, mac)) in devices.iter().take(n - 1).enumerate() {
        let id = [i as u8 + 1; 32];
        a.cfg.add_peer(Peer {
            id,
            name: name.into(),
            mac,
            alias: None,
        });
        a.route.row.push(id);
        if i == 0 {
            a.cfg.place(0, 1)
        }
    }
    a.show();
    a
}

#[test]
fn vertical_drag_resize_swap_cancel_and_restore_at_five_scales() {
    use crate::layout::{Cell, Position};
    for s in [0.75, 1., 1.25, 1.5, 2.] {
        let mut a = demo_layout(2, 1);
        let mut p = Panel::new(&a, s);
        let first = a.cfg.row[0].id;
        let initial = p.size();
        let [x, y, top, bottom, mid, side] =
            [112., 155., 70., 243., 196., 84.].map(|v| (v * s) as i32);
        p.down(x, y);
        p.motion(x, top);
        assert!(p.cancel_drag());
        assert_eq!(p.up(x, top), None);
        p.down(x, y);
        p.motion(x, top);
        let act = p.up(x, top).unwrap();
        assert_eq!(act, Action::Position(first, Position::Above));
        a.click(act, Point::default());
        p.sync(&a);
        assert_eq!(p.size().1, initial.1 + (112. * s) as i32);
        assert_eq!(p.hit(mid, y), Some(Action::Pick(first)));
        assert_eq!(
            p.hit(mid, y + (112. * s) as i32),
            Some(Action::Pick(a.cfg.me))
        );
        let cfg: Settings = serde_json::from_slice(&serde_json::to_vec(&a.cfg).unwrap()).unwrap();
        assert_eq!(cfg.cells(), [Cell(0, -1), Cell(0, 0)]);
        a.click(Action::SwapSides, Point::default());
        p.sync(&a);
        assert_eq!(p.hit(mid, y), Some(Action::Pick(a.cfg.me)));
        p.down(mid, y);
        let act = p.up(side, y).unwrap();
        a.click(act, Point::default());
        p.sync(&a);
        assert_eq!(p.size(), initial);
        assert_eq!(a.cfg.row[0].id, a.cfg.me);
        p.down(x, y);
        let act = p.up(x, bottom).unwrap();
        assert_eq!(act, Action::Position(a.cfg.me, Position::Below));
        a.click(act, Point::default());
        p.sync(&a);
        assert_eq!(a.cfg.cells(), [Cell(0, 1), Cell(0, 0)]);
        assert!(!a.engine.active());
    }
}

#[test]
fn layout_is_connected_and_unique_when_rearranging_and_removing_devices() {
    use crate::layout::{Cell, Position::*};
    for n in 2..=6 {
        let mut cfg = demo_layout(n, 1).cfg;
        if n == 5 {
            assert_eq!(
                cfg.cells(),
                [Cell(0, 0), Cell(1, 0), Cell(2, 0), Cell(1, -1), Cell(1, 1)]
            )
        }
        for i in 0..160 {
            let id = cfg.row[(i * 7 + i / 4) % n].id;
            cfg.position(id, [Left, Above, Right, Below][i % 4]);
            if i % 3 == 0 {
                cfg.place(i % n, (i + 1) % n)
            }
            for k in 0..n {
                let mut copy = cfg.clone();
                if copy.row[k].id != copy.me {
                    copy.row.remove(k);
                    copy.normalize_layout()
                }
                let cells = copy.cells();
                for (j, c) in cells.iter().enumerate() {
                    assert!(!cells[..j].contains(c));
                    assert!(c.1 == 0 || cells.contains(&Cell(c.0, 0)));
                }
            }
        }
    }
}

#[test]
#[ignore = "Offline artwork from fictional devices, without a network or desktop capture"]
fn press_preview() {
    anim::set_reduced(true);
    fs::create_dir_all("target/previews").unwrap();
    for (name, n, theme) in [
        ("desk", 2, 1),
        ("column", 2, 0),
        ("row", 3, 0),
        ("cross", 5, 1),
        ("settings", 5, 0),
        ("guide", 2, 1),
        ("paused", 2, 1),
        ("paused-dark", 5, 0),
        ("magnet-many", 5, 0),
        ("six", 6, 1),
    ] {
        let mut a = demo_layout(n, theme);
        if name == "settings" {
            a.page = Page::Settings;
        }
        if name == "column" {
            a.cfg.position([1; 32], crate::layout::Position::Above);
        }
        let mut panel = Panel::new(&a, 3.);
        if name.starts_with("paused") {
            a.click(Action::TogglePause([1; 32]), Point::default());
            panel.sync(&a);
        }
        if name == "magnet-many" {
            panel.down(330, 800);
            panel.motion(650, 800);
        }
        if name == "guide" {
            panel.down(330, 465);
            panel.motion(344, 212);
        }
        let (w, h) = panel.size();
        let mut p = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
        panel.paint(p.data_mut(), None);
        fs::write(format!("target/previews/{name}.png"), image(&p)).unwrap();
    }
}

#[test]
fn secondary_click_only_toggles_the_same_remote_tile_and_survives_restart() {
    for scale in [0.75, 1., 1.25, 1.5, 2.] {
        let mut app = demo_layout(2, 1);
        let id = app.cfg.row[0].id;
        let original = app.cfg.cells();
        let legacy = serde_json::to_vec(&app.cfg).unwrap();
        assert!(!String::from_utf8_lossy(&legacy).contains("paused"));
        let mut panel = Panel::new(&app, scale);
        let [left, right, y] = [120., 270., 155.].map(|v| (v * scale) as i32);
        assert!(!panel.right_down(right, y));
        assert_eq!(panel.right_up(left, y), None);
        assert!(panel.right_down(left, y));
        assert_eq!(panel.right_up(right, y), None);
        panel.down(left, y);
        assert!(!panel.right_down(left, y));
        panel.cancel_drag();
        assert!(panel.right_down(left, y));
        let action = panel.right_up(left, y).unwrap();
        assert_eq!(action, Action::TogglePause(id));
        app.click(action, Point::default());
        assert!(!app.online(&id));
        assert!(app.click(Action::Pick(id), Point::default()) == crate::app::Command::None);
        assert!(!app.engine.active());
        let cfg: Settings = serde_json::from_slice(&serde_json::to_vec(&app.cfg).unwrap()).unwrap();
        assert_eq!(cfg.paused, [id]);
        assert_eq!(cfg.cells(), original);
        assert_eq!(cfg.row[0].id, id);
        app = App::new(cfg, Screens(vec![]), false);
        app.show();
        app.page = Page::Settings;
        let mut panel = Panel::new(&app, scale);
        assert!(panel.right_down(left, y));
        app.click(panel.right_up(left, y).unwrap(), Point::default());
        assert!(app.cfg.paused.is_empty());
        assert_eq!(app.cfg.cells(), original);
        app.click(Action::TogglePause(app.cfg.me), Point::default());
        assert!(app.cfg.paused.is_empty());
        app.click(Action::TogglePause(id), Point::default());
        app.click(Action::Forget(id), Point::default());
        app.click(Action::Remove, Point::default());
        assert!(app.cfg.paused.is_empty());
    }
}

#[test]
fn magnetic_preview_is_reversible_and_can_reach_all_four_positions() {
    use crate::layout::Cell;
    for scale in [0.75, 1., 1.25, 1.5, 2.] {
        let mut app = demo_layout(2, 1);
        let id = app.cfg.row[0].id;
        let mut panel = Panel::new(&app, scale);
        for target in [Cell(0, -1), Cell(1, 0), Cell(0, 1), Cell(-1, 0)] {
            let cells = app.cfg.cells();
            let from = cells[app.cfg.row.iter().position(|p| p.id == id).unwrap()];
            let top = cells.iter().map(|c| c.1).min().unwrap();
            let stack = app.cfg.stack.is_some();
            let px = |v: f32| (v * scale) as i32;
            let x = px(if stack {
                196.
            } else {
                125. + 142. * from.0 as f32
            });
            let y = px(161. + 112. * (from.1 - top) as f32);
            let dx = px(196. + 104. * target.0 as f32);
            let dy = px(if stack { 217. } else { 161. } + 84. * target.1 as f32);
            assert_eq!(panel.hit(x, y), Some(Action::Pick(id)));
            panel.down(x, y);
            panel.motion(dx, dy);
            panel.sync(&app);
            assert_eq!(cells, app.cfg.cells());
            assert_eq!(panel.up(0, 0), None);
            panel.down(x, y);
            panel.motion(dx, dy);
            let action = panel.up(dx, dy).unwrap();
            app.click(action, Point::default());
            panel.sync(&app);
            let at = app.cfg.row.iter().position(|p| p.id == id).unwrap();
            let c = app.cfg.cells();
            assert_eq!(Cell(c[at].0 - c[1 - at].0, c[at].1 - c[1 - at].1), target);
            assert!(!app.engine.active());
        }
    }
}

#[test]
#[ignore = "Offline electrical feedback on fictional devices with a deterministic animation clock"]
fn electric_panel() {
    anim::set_film_time(Some(0));
    anim::set_reduced(false);
    let mut app = example();
    let remote = [9; 32];
    app.cfg.row.push(Peer {
        id: remote,
        mac: true,
        name: "MacBook Pro".into(),
        alias: None,
    });
    app.route.row.push(remote);
    app.show();
    let mut panel = Panel::new(&app, 2.);
    anim::set_film_time(Some(500000));
    app.cfg.theme = 0;
    app.page = Page::Settings;
    panel.sync(&app);
    app.selected = remote;
    app.cfg.edge_resistance = !app.cfg.edge_resistance;
    panel.sync(&app);
    let (w, h) = panel.size();
    let mut p = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
    fs::create_dir_all("target/previews").unwrap();
    for ms in [125, 285, 680] {
        anim::set_film_time(Some(500000 + ms * 1000));
        panel.paint(p.data_mut(), None);
        fs::write(format!("target/previews/charge-{ms}.png"), image(&p)).unwrap();
    }
    app.cfg.theme = 1;
    app.selected = app.cfg.me;
    panel.sync(&app);
    anim::set_film_time(Some(1320000));
    panel.paint(p.data_mut(), None);
    fs::write("target/previews/charge-light.png", image(&p)).unwrap();
    anim::set_film_time(None);
}
