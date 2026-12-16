use super::*;
const A: Id = [1; 32];
const B: Id = [2; 32];
const C: Id = [3; 32];
fn route(me: Id) -> Route {
    Route {
        me,
        row: vec![A, B, C],
        macs: vec![],
        cells: Vec::new(),
        auto: true,
        edge_resistance: false,
        keyboard: true,
    }
}
fn new() -> Engine {
    Engine::new(Screens(vec![Screen {
        x: 0,
        y: 0,
        w: 1600,
        h: 900,
    }]))
}
fn resistant(me: Id) -> Route {
    Route {
        edge_resistance: true,
        ..route(me)
    }
}

#[test]
fn clipped_pointer_does_not_require_a_prior_hook_sample_to_enable_raw_input() {
    let mut pc = new();
    let mut r = resistant(B);
    r.row = vec![A, B];
    let at = Instant::now();
    let edge = Point { x: 0, y: 400 };
    // 0.1.4 skipped identical hook and OS coordinates and never enabled
    // the relative input needed to detect the next push from the edge.
    assert!(pc.needs_edge_motion(&r));
    pc.local_move(&r, Point { x: 10, ..edge }, -3, false, at);
    assert!(pc.needs_edge_motion(&r));
    for step in 0..=20 {
        if pc.raw_motion(&r, edge, Point { x: -8, y: 0 }) {
            pc.local_move(&r, edge, -8, false, at + Duration::from_millis(step * 10));
        }
    }
    assert!(matches!(
        pc.out.as_slice(),
        [
            Effect::Park(_),
            Effect::Send(
                A,
                Msg::Enter {
                    edge: Some(Edge {
                        side: Side::Right,
                        ..
                    }),
                    ..
                }
            )
        ]
    ));
    assert!(!pc.needs_edge_motion(&r));
}

#[test]
fn hook_overshoot_and_clipped_raw_samples_share_one_edge() {
    let mut pc = new();
    let r = resistant(B);
    let t = Instant::now();
    for i in 0..=20 {
        let at = t + Duration::from_millis(i * 10);
        let p = Point { x: 0, y: 370 };
        let proposed = Point { x: -4, ..p };
        if let Some(delta) = pc.hook_motion(&r, proposed, p, true) {
            pc.local_motion(&r, proposed, delta, false, at);
        }
        if pc.raw_motion(&r, p, Point { x: -5, y: 0 }) {
            pc.local_move(&r, p, -5, false, at);
        }
    }
    assert_eq!(pc.peer, Some(A));
    assert_eq!(pc.home, Point { x: 0, y: 370 });
}

#[test]
fn identical_hook_coordinates_start_a_wave_but_only_new_relative_motion_can_cross() {
    let mut pc = new();
    pc.screens.0[0].w = 2560;
    pc.screens.0[0].h = 1440;
    let r = resistant(B);
    let edge = Point { x: 0, y: 720 };
    let t = Instant::now();
    for i in 0..=20 {
        if let Some(delta) = pc.hook_motion(&r, edge, edge, true) {
            pc.local_motion(&r, edge, delta, false, t + Duration::from_millis(i * 10));
        }
        let (cue, fraction) = pc.pressure().unwrap();
        assert_eq!(cue.side, Side::Left);
        assert_eq!(fraction, 0.);
        assert!(pc.out.is_empty());
    }
    for i in 1..=8 {
        let t = t + Duration::from_millis(200 + i * 10);
        let proposed = Point { x: -45, ..edge };
        assert_eq!(pc.hook_motion(&r, proposed, edge, true), None);
        assert!(pc.out.is_empty());
        assert!(pc.raw_motion(&r, edge, Point { x: -10, y: 0 }));
        pc.local_move(&r, edge, -10, false, t);
    }
    assert!(pc.hidden() && pc.peer == Some(A));
    assert_eq!(pc.home, edge);
}

#[test]
fn raw_motion_stays_local_until_an_eligible_edge_and_cannot_echo() {
    let mut pc = new();
    let mut r = resistant(B);
    r.row = vec![A, B];
    let edge = Point { x: 0, y: 370 };
    for (x, y, dx) in [
        (10, 370, -12),
        (0, 370, 0),
        (0, 370, 1),
        (0, 0, -4),
        (1599, 370, 12),
    ] {
        assert!(!pc.raw_motion(&r, Point { x, y }, Point { x: dx, y: 0 }));
    }
    r.auto = false;
    assert!(!pc.raw_motion(&r, edge, Point { x: -10, y: 0 }));
    r.auto = true;
    r.row.remove(0);
    assert!(!pc.raw_motion(&r, edge, Point { x: -10, y: 0 }));
    r.row.insert(0, A);
    let t = Instant::now();
    pc.local_move(&r, edge, -10, true, t);
    assert!(pc.out.is_empty() && pc.pressure().is_none());
    r.edge_resistance = false;
    assert!(pc.raw_motion(&r, edge, Point { x: -10, y: 0 }));
    pc.local_move(&r, edge, -10, false, t);
    assert_eq!(pc.role, Role::Waiting);
    pc.network(&r, A, Msg::ReadyExclusive(1), t, true);
    assert!(!pc.raw_motion(&r, edge, Point { x: -10, y: 0 }));
    pc.network(&r, A, Msg::Handoff(1), t, true);
    assert!(pc.hidden() && !pc.raw_motion(&r, edge, Point { x: -10, y: 0 }));
    let (_, receiving, _) = pair(true);
    assert!(!receiving.raw_motion(&r, edge, Point { x: -10, y: 0 }));
}

#[test]
fn contact_or_waiting_never_crosses_but_a_continued_push_does() {
    for (host, destination, x, dir) in [(A, B, 1599, 1), (B, A, 0, -1)] {
        let mut e = new();
        let r = resistant(host);
        let p = Point { x, y: 300 };
        let t = Instant::now();
        e.local_move(&r, p, 900 * dir, false, t);
        assert_eq!(e.pressure().unwrap().1, 0.);
        assert!(e.out.is_empty() && !e.active() && e.cue.is_none());
        e.local_move(&r, p, 500 * dir, false, t + Duration::from_millis(12));
        assert!(e.pressure().unwrap().1 < 0.25);
        e.tick(t + PUSH_IDLE + Duration::from_millis(12));
        assert!(e.pressure().is_none() && e.out.is_empty());

        let t = t + DOUBLE;
        e.local_move(&r, p, 500 * dir, false, t);
        e.local_move(&r, p, 40 * dir, false, t + Duration::from_millis(100));
        assert_eq!(e.pressure().unwrap().1, 0.5);
        let p = Point { x, y: 310 };
        e.local_move(&r, p, 0, false, t + Duration::from_millis(115));
        assert_eq!(e.pressure().unwrap().1, 0.5);
        e.local_move(&r, p, 40 * dir, false, t + Duration::from_millis(200));
        assert_eq!(e.peer, Some(destination));
        assert!(matches!(
            e.out[..],
            [
                Effect::Park(_),
                Effect::Send(_, Msg::Enter { edge: Some(_), .. })
            ]
        ));
        assert!(e.cue.is_none());
        e.network(
            &r,
            destination,
            Msg::ReadyWithHandoff(1),
            t + Duration::from_millis(220),
            true,
        );
        assert!(e.pressure().is_none() && e.sending());
        assert_eq!(e.cue.unwrap().point, p);
    }
}

#[test]
fn pressure_does_not_survive_reversal_drag_click_escape_or_relayout() {
    for mode in 0..9 {
        let mut e = new();
        let mut r = resistant(A);
        let p = Point { x: 1599, y: 400 };
        let start = Instant::now();
        let t = start + Duration::from_millis(165);
        e.local_move(&r, p, 99, false, start);
        e.local_move(&r, p, 69, false, t);
        assert!(e.pressure().unwrap().1 > 0.8);
        match mode {
            0 => e.local_move(&r, Point { x: 1598, ..p }, -1, false, t),
            1 => e.local_move(&r, p, 77, true, t),
            2 => {
                assert!(!e.pointer_action(Input::Press(Held::Button(0), true), t));
            }
            3 => {
                assert!(!e.pointer_action(Input::Scroll(0, 120), t));
            }
            4 => {
                assert!(!e.escape(true, t));
            }
            5 => e.local_move(&r, Point { y: 435, ..p }, 0, false, t),
            6 => e.stop(t),
            7 => {
                r.auto = false;
                e.local_move(&r, p, 77, false, t);
                r.auto = true;
            }
            _ => {
                r.row.swap(1, 2);
                e.local_move(&r, p, 77, false, t);
                assert_eq!(e.pressure().unwrap().1, 0.);
                r.row.swap(1, 2);
            }
        }
        if mode != 8 {
            assert!(e.pressure().is_none());
        }
        e.local_move(&r, p, 99, false, t + Duration::from_millis(100));
        assert_eq!(e.pressure().unwrap().1, 0.);
        assert!(e.out.is_empty() && !e.active());
    }
}

#[test]
fn pressure_only_on_connected_exits_and_never_on_manual_selection() {
    let mut e = new();
    let r = resistant(A);
    let t = Instant::now();
    for (x, y, dx) in [(0, 490, -18), (1599, 2, 12), (1599, 899, 42)] {
        e.local_move(&r, Point { x, y }, dx, false, t);
        assert!(e.pressure().is_none() && e.out.is_empty());
    }
    e.start(&r, C, None, Point::default(), t);
    assert!(matches!(
        e.out[..],
        [Effect::Send(
            C,
            Msg::Enter {
                edge: None,
                push_edges: Some([true, false]),
                ..
            }
        )]
    ));
}

#[test]
fn receiver_uses_source_preference_before_signalling_a_return() {
    for enabled in [true, false] {
        let (mut a, mut b) = (new(), new());
        let t = Instant::now();
        let mut r = route(A);
        r.row.pop();
        r.edge_resistance = enabled;
        let mut other = route(B);
        other.edge_resistance = !enabled;
        a.start(&r, B, None, Point::default(), t);
        let Effect::Send(B, offer) = a.out.pop().unwrap() else {
            panic!()
        };
        b.network(&other, A, offer, t, true);
        let Effect::Send(A, ok) = b.out.pop().unwrap() else {
            panic!()
        };
        a.network(&r, B, ok, t, true);
        b.out.clear();
        b.network(&other, A, Msg::Input(1, Input::Move(-1500, 0)), t, true);
        let later = t + Duration::from_millis(200);
        if enabled {
            assert_eq!(b.out, [Effect::Move(Point { x: 0, y: 450 })]);
            assert_eq!(b.pressure().unwrap().1, 0.);
            assert!(b.cue.is_none());
            b.network(&other, A, Msg::Input(1, Input::Move(-80, 0)), later, true);
        }
        let Effect::Send(A, boundary @ Msg::Boundary(..)) = b.out.pop().unwrap() else {
            panic!()
        };
        a.network(&r, B, boundary, later, true);
        assert!(a.hidden() && a.sending());
        b.network(&other, A, Msg::Handoff(1), later, true);
        assert_eq!(b.out.pop(), Some(Effect::Send(A, Msg::Parked(1))));
        a.network(&r, B, Msg::Parked(1), later, true);
        assert!(!a.active() && !b.active());
        assert!(b.pressure().is_none() && a.cue.unwrap().arriving && !b.cue.unwrap().arriving);
    }
}

#[test]
fn trackpad_return_from_legacy_receiver_also_needs_new_motion() {
    let mut e = new();
    let r = resistant(A);
    let t = Instant::now();
    e.start(&r, B, None, Point::default(), t);
    e.network(&r, B, Msg::Ready(1), t, true);
    let edge = Msg::Boundary(
        1,
        Edge {
            side: Side::Left,
            height: 32768,
        },
    );
    e.forward(Input::Move(-900, 0));
    e.network(&r, B, edge, t, true);
    let t = t + Duration::from_millis(200);
    e.network(&r, B, edge, t, true);
    assert!(e.sending() && e.pressure().is_none());
    e.forward(Input::Move(-50, 0));
    e.network(&r, B, edge, t, true);
    e.network(&r, B, edge, t, true);
    assert!(e.sending());
    e.forward(Input::Move(-30, 0));
    e.network(&r, B, edge, t + Duration::from_millis(12), true);
    assert!(!e.active() && e.cue.unwrap().arriving);
}
fn pair(keys: bool) -> (Engine, Engine, Instant) {
    let mut a = new();
    let mut b = new();
    let t = Instant::now();
    let mut r = route(A);
    r.keyboard = keys;
    a.start(&r, B, None, Point::default(), t);
    assert!(!a.sending());
    let Effect::Send(B, m) = a.out.pop().unwrap() else {
        panic!()
    };
    b.network(&route(B), A, m, t, true);
    let Effect::Send(A, ok) = b.out.pop().unwrap() else {
        panic!()
    };
    a.network(&r, B, ok, t, true);
    assert!(a.sending());
    a.out.clear();
    b.out.clear();
    (a, b, t)
}

fn sent(e: &mut Engine, to: Id) -> Msg {
    let Effect::Send(id, m) = e.out.pop().expect("outgoing message") else {
        panic!("expected an outgoing message")
    };
    assert_eq!(id, to);
    m
}

#[test]
fn queued_hover_uses_the_last_position_but_keeps_every_drag_sample() {
    let (_, mut receiver, t) = pair(true);
    for _ in 0..64 {
        receiver.accept(A, Input::Move(2, -1), t);
    }
    assert!(receiver.pending_hover());
    assert_eq!(receiver.out, [Effect::Move(Point { x: 928, y: 386 })]);
    assert_eq!(receiver.wave_sample(Side::Right), (128, 386));
    let button = Held::Button(0);
    receiver.accept(A, Input::Press(button, true), t);
    assert!(!receiver.pending_hover());
    receiver.accept(A, Input::Move(5, 0), t);
    receiver.accept(A, Input::Move(-2, 1), t);
    receiver.accept(A, Input::Press(button, false), t);
    assert_eq!(
        receiver.out,
        [
            Effect::Move(Point { x: 928, y: 386 }),
            Effect::Press(button, true),
            Effect::Move(Point { x: 933, y: 386 }),
            Effect::Move(Point { x: 931, y: 387 }),
            Effect::Press(button, false),
        ]
    );
}

#[test]
fn burst_preserves_clipping_and_boundary_before_reversal() {
    let (_, mut receiver, t) = pair(true);
    receiver.accept(A, Input::Move(-10, 0), t);
    receiver.accept(A, Input::Move(-1200, 0), t);
    receiver.accept(A, Input::Move(10, 0), t);
    assert!(matches!(
        receiver.out.as_slice(),
        [
            Effect::Move(Point { x: 0, .. }),
            Effect::Send(
                A,
                Msg::Boundary(
                    _,
                    Edge {
                        side: Side::Left,
                        ..
                    }
                )
            ),
            Effect::Move(Point { x: 10, .. }),
        ]
    ));
}

#[test]
fn repeated_round_trips_keep_one_pointer_at_the_scaled_edge() {
    for (source, dest, dir, x, entry) in [(A, B, 1, 1599, -1916), (B, A, -1, 0, -5)] {
        let (mut a, mut b) = (new(), new());
        b.screens.0[0] = Screen {
            x: -1920,
            y: -100,
            w: 1920,
            h: 1080,
        };
        let (r, other) = (resistant(source), resistant(dest));
        let mut t = Instant::now();
        for cycle in 1..=100 {
            let y = 10 + (cycle * 113 % 880) as i32;
            let p = Point { x, y };
            let moved = |dx| Msg::Input(cycle, Input::Move(dx, 0));
            a.local_move(&r, p, dir, false, t);
            assert!(a.pressure().is_some() && !a.hidden());
            t += Duration::from_millis(200);
            a.local_move(&r, p, dir * 100, false, t);
            let enter = sent(&mut a, dest);
            assert_eq!(a.out, [Effect::Park(Point { x: x - dir * 32, y })]);
            assert!(a.hidden());
            b.network(&other, source, enter, t, true);
            let ok = sent(&mut b, source);
            assert_eq!(ok, Msg::ReadyExclusive(cycle));
            let q = b.cursor;
            assert_eq!(q.x, entry);
            assert!((q.y + 100 - (y * 1079 + 449) / 899).abs() <= 1);
            assert_eq!(b.out.first(), Some(&Effect::Warp(q)));
            a.network(&r, dest, ok, t, true);
            assert!(a.hidden() && !b.hidden());
            a.out.clear();
            b.out.clear();
            // A stale event and a spurious half-screen warp immediately
            // after entry must not become a click or a relative move.
            b.network(
                &other,
                source,
                Msg::Input(cycle - 1, Input::Press(Held::Button(0), true)),
                t,
                true,
            );
            b.network(&other, source, moved(dir as i16 * 960), t, true);
            assert!(b.out.is_empty() && b.cursor == q);
            b.network(&other, source, moved(dir as i16 * 8), t, true);
            assert_eq!(b.cursor.x, entry + dir * 8);
            b.network(&other, source, moved(dir as i16 * -20), t, true);
            t += Duration::from_millis(200);
            b.network(&other, source, moved(dir as i16 * -100), t, true);
            let boundary = sent(&mut b, source);
            a.network(&r, dest, boundary, t, true);
            a.network(&r, dest, boundary, t, true);
            assert_eq!(sent(&mut a, dest), Msg::Handoff(cycle));
            assert!(a.pointer_action(Input::Press(Held::Button(0), true), t));
            assert!(a.forward(Input::Move(400, 0)));
            assert!(a.out.is_empty() && a.hidden());
            b.network(&other, source, Msg::Handoff(cycle), t, true);
            assert!(a.hidden() && b.hidden());
            let parked = sent(&mut b, source);
            assert_eq!(b.out.last(), Some(&Effect::Park(b.cursor)));
            a.network(&r, dest, Msg::Parked(cycle - 1), t, true);
            assert!(a.hidden() && a.out.is_empty());
            a.network(&r, dest, parked, t, true);
            a.network(&r, dest, parked, t, true);
            assert!(!a.hidden() && b.hidden());
            assert!(a.pointer_action(Input::Press(Held::Button(0), false), t));
            assert_eq!(
                a.out,
                [Effect::Warp(Point { x: x - dir * 4, y }), Effect::Unpark]
            );
            a.out.clear();
            b.out.clear();
            t += DOUBLE;
        }
    }
}

#[test]
fn grant_requires_matching_peer_and_request_and_expires_even_with_pings() {
    let (mut a, _, t) = pair(true);
    a.network(&route(A), B, Msg::Handoff(1), t, true);
    a.out.clear();
    a.network(&route(A), B, Msg::Parked(1), t, true);
    assert!(a.hidden() && a.out.is_empty());
    let t = t + DOUBLE;
    for _ in 0..4 {
        a.local_move(&route(A), Point { x: 42, y: 42 }, 4, false, t);
    }
    assert_eq!(sent(&mut a, B), Msg::Claim(1));
    a.network(&route(A), C, Msg::Parked(1), t, true);
    a.network(&route(A), B, Msg::Parked(2), t, true);
    assert!(a.hidden() && a.out.is_empty());
    a.heartbeat(B, t + DOUBLE);
    a.tick(t + TIMEOUT);
    assert_eq!(a.out, [Effect::Send(B, Msg::Stop(1)), Effect::Unpark]);
    assert!(!a.hidden() && a.cursor_peer().is_none());
}

#[test]
fn simultaneous_motion_and_reentry_do_not_reveal_two_cursors() {
    let (mut a, mut b, t) = pair(true);
    let p = Point { x: 120, y: 400 };
    b.local_move(&route(B), p, 1, false, t);
    a.network(&route(A), B, sent(&mut b, A), t, true);
    let t = t + DOUBLE;
    a.local_move(&route(A), p, 1, false, t);
    b.local_move(&route(B), p, 1, false, t);
    b.network(&route(B), A, sent(&mut a, B), t, true);
    assert_eq!(sent(&mut b, A), Msg::Busy(1));
    a.network(&route(A), B, Msg::Busy(1), t, true);
    assert!(a.hidden() && !b.hidden());
    let t = t + DOUBLE;
    a.local_move(&route(A), p, 1, false, t);
    b.local_move(&route(B), Point { x: 0, ..p }, -1, false, t);
    let claim = sent(&mut a, B);
    a.network(&route(A), B, sent(&mut b, A), t, true);
    b.network(&route(B), A, claim, t, true);
    b.network(&route(B), A, sent(&mut a, B), t, true);
    a.network(&route(A), B, Msg::Parked(1), t, true);
    assert!(b.sending() && b.hidden() && !a.hidden());
    assert_eq!(a.role, Role::Receiver);
}
#[test]
fn ignores_corners_internal_seams_and_drag() {
    let mut a = new();
    a.screens.0.push(Screen {
        x: 1600,
        y: 0,
        w: 1024,
        h: 600,
    });
    for (x, y, drag) in [(1599, 800, false), (2623, 2, false), (2623, 300, true)] {
        a.local_move(&route(A), Point { x, y }, 5, drag, Instant::now());
        assert!(a.out.is_empty())
    }
    a.local_move(
        &route(A),
        Point { x: 2623, y: 300 },
        4,
        false,
        Instant::now(),
    );
    assert!(matches!(
        a.out[1],
        Effect::Send(
            B,
            Msg::Enter {
                edge: Some(Edge {
                    side: Side::Left,
                    ..
                }),
                ..
            }
        )
    ));
}
#[test]
fn two_esc_presses_never_escape_to_an_app() {
    for keys in [true, false] {
        let (mut a, _, t) = pair(keys);
        assert!(a.escape(true, t));
        assert!(a.escape(true, t));
        assert!(a.sending());
        assert!(a.escape(false, t));
        assert!(a.escape(true, t + Duration::from_millis(230)));
        assert!(!a.active());
        assert!(a.escape(false, t));
        assert!(matches!(
            a.out[..],
            [
                Effect::Send(B, Msg::Stop(1)),
                Effect::Warp(_),
                Effect::Unpark
            ]
        ));
        assert!(!a.escape(true, t));
    }
}
#[test]
fn one_escape_is_delivered_once() {
    let (mut a, _, t) = pair(true);
    a.escape(true, t);
    a.escape(false, t);
    a.tick(t + DOUBLE);
    assert_eq!(a.out.len(), 2);
    assert_eq!(
        a.out[1],
        Effect::Send(B, Msg::Input(1, Input::Press(ESC, false)))
    );
}
#[test]
fn loss_releases_all_inputs_once() {
    let (_, mut b, t) = pair(true);
    for k in [Held::Button(0), Held::Key(42), Held::Key(42)] {
        b.network(&route(B), A, Msg::Input(1, Input::Press(k, true)), t, true)
    }
    b.out.clear();
    b.tick(t + TIMEOUT);
    b.tick(t + TIMEOUT);
    assert_eq!(b.role, Role::Local);
    assert_eq!(
        b.out,
        vec![
            Effect::Send(A, Msg::Stop(1)),
            Effect::Press(Held::Button(0), false),
            Effect::Press(Held::Key(42), false)
        ]
    );
}
#[test]
fn keyboard_off_in_both_directions() {
    let (mut a, mut b, t) = pair(false);
    let key = Input::Press(Held::Key(30), true);
    assert!(!a.forward(key));
    b.network(&route(B), A, Msg::Input(1, key), t, true);
    assert!(b.out.is_empty());
    assert!(a.forward(Input::Scroll(1, 0)));
}
#[test]
fn stale_and_foreign_messages_are_ignored() {
    let (_, mut b, t) = pair(true);
    for (id, epoch) in [(A, 0), (C, 1), ([99; 32], 1)] {
        b.network(
            &route(B),
            id,
            Msg::Input(epoch, Input::Move(4, 34)),
            t,
            true,
        );
    }
    assert!(b.out.is_empty());
    b.network(
        &route(B),
        C,
        Msg::Enter {
            epoch: 8,
            edge: None,
            keyboard: true,
            auto: true,
            handoff: true,
            exclusive: false,
            push_edges: None,
            mac_exits: None,
            vertical: None,
        },
        t,
        true,
    );
    assert_eq!(b.peer, Some(A));
    assert_eq!(b.out, [Effect::Send(C, Msg::Stop(8))]);
}
#[test]
fn both_edges_animate_only_after_successful_handoff() {
    for (source, dest, side, dir, x, entry) in [
        (A, B, Side::Right, 4, 1599, 0),
        (B, A, Side::Left, -4, 0, 1599),
    ] {
        for available in [false, true] {
            let (mut a, mut b) = (new(), new());
            let t = Instant::now();
            let point = Point { x, y: 340 };
            a.local_move(&route(source), point, dir, false, t);
            assert!(a.cue.is_none());
            let Effect::Send(_, enter) = a.out.pop().unwrap() else {
                panic!()
            };
            b.network(&route(dest), source, enter, t, available);
            let Effect::Send(_, reply) = b.out.pop().unwrap() else {
                panic!()
            };
            a.network(&route(source), dest, reply, t, true);
            if !available {
                assert!(a.cue.is_none() && b.cue.is_none() && !a.active() && !b.active());
                continue;
            }
            assert_eq!(
                a.cue.take(),
                Some(Cue {
                    point,
                    side,
                    arriving: false
                })
            );
            assert_eq!(
                b.cue.take(),
                Some(Cue {
                    point: Point { x: entry, y: 340 },
                    side: side.other(),
                    arriving: true
                })
            );
            assert!(a.forward(Input::Move(-2 * dir as i16, 0)));
            let Effect::Send(_, movement) = a.out.pop().unwrap() else {
                panic!()
            };
            b.network(&route(dest), source, movement, t, true);
            let Effect::Send(_, boundary) = b.out.pop().unwrap() else {
                panic!()
            };
            assert!(b.cue.is_none());
            a.network(&route(source), dest, boundary, t, true);
            let stop = a
                .out
                .iter()
                .find_map(|out| match out {
                    Effect::Send(_, m @ Msg::Handoff(_)) => Some(*m),
                    _ => None,
                })
                .unwrap();
            b.network(&route(dest), source, stop, t, true);
            assert!(a.hidden() && b.hidden());
            assert_eq!(b.out.pop(), Some(Effect::Send(source, Msg::Parked(1))));
            a.network(&route(source), dest, Msg::Parked(1), t, true);
            assert!(a
                .out
                .ends_with(&[Effect::Warp(Point { x: x - dir, y: 340 }), Effect::Unpark]));
            assert_eq!(
                b.out.last(),
                Some(&Effect::Park(Point { x: entry, y: 340 }))
            );
            assert_eq!(
                a.cue.take(),
                Some(Cue {
                    point,
                    side,
                    arriving: true
                })
            );
            assert_eq!(
                b.cue.take(),
                Some(Cue {
                    point: Point { x: entry, y: 340 },
                    side: side.other(),
                    arriving: false
                })
            );
            assert!(!a.active() && !b.active());
        }
    }
}
#[test]
fn no_false_edge_on_manual_control_or_expired_boundary() {
    let (mut a, mut b, t) = pair(false);
    assert!(a.cue.is_none() && b.cue.is_none());
    b.network(&route(B), A, Msg::Input(1, Input::Move(900, 0)), t, true);
    a.stop(t);
    b.network(
        &route(B),
        A,
        Msg::Stop(1),
        t + Duration::from_millis(250),
        true,
    );
    assert!(a.cue.is_none() && b.cue.is_none());
}
#[test]
fn returns_or_traverses_a_third_screen() {
    for (dx, destination) in [(-840, None), (900, Some(C))] {
        let (mut a, mut b, t) = pair(false);
        b.network(&route(B), A, Msg::Input(1, Input::Move(dx, 0)), t, true);
        let Effect::Send(A, m) = b.out.pop().unwrap() else {
            panic!()
        };
        a.network(&route(A), B, m, t, true);
        if destination.is_none() {
            assert!(a.sending() && a.hidden());
            b.network(&route(B), A, Msg::Handoff(1), t, true);
            assert_eq!(b.out.pop(), Some(Effect::Send(A, Msg::Parked(1))));
            a.network(&route(A), B, Msg::Parked(1), t, true);
        }
        assert_eq!(a.peer, destination);
        if destination.is_none() {
            assert!(a
                .out
                .ends_with(&[Effect::Warp(Point { x: 1595, y: 450 }), Effect::Unpark]))
        } else {
            assert!(a.cue.is_none());
            a.network(&route(A), C, Msg::Ready(2), t, true);
            assert!(a.sending() && a.cue.is_none());
        }
    }
}
#[test]
fn missing_ack_does_not_capture_input() {
    let mut a = new();
    let t = Instant::now();
    a.start(&route(A), B, None, Point::default(), t);
    assert!(!a.forward(Input::Press(Held::Button(0), true)));
    a.tick(t + TIMEOUT);
    assert!(!a.active());
}
#[test]
fn cannot_enter_when_panel_is_open() {
    let mut a = new();
    a.network(
        &route(A),
        B,
        Msg::Enter {
            epoch: 8,
            edge: None,
            keyboard: false,
            auto: true,
            handoff: true,
            exclusive: false,
            push_edges: None,
            mac_exits: None,
            vertical: None,
        },
        Instant::now(),
        false,
    );
    assert_eq!(a.role, Role::Local);
    assert_eq!(a.out, [Effect::Send(B, Msg::Stop(8))]);
}

#[test]
fn first_physical_motion_takes_over_and_drops_late_input() {
    let (mut a, mut b, t) = pair(true);
    let mut r = route(B);
    r.auto = false;
    let key = Held::Key(42);
    let button = Held::Button(0);
    for k in [key, button] {
        b.network(&r, A, Msg::Input(1, Input::Press(k, true)), t, true);
    }
    b.out.clear();
    // Vertical-only movement on the receiving machine, even in manual mode.
    b.local_move(&r, Point { x: 800, y: 460 }, 0, false, t);
    assert_eq!(b.role, Role::Local);
    assert_eq!(
        b.out,
        [
            Effect::Send(A, Msg::Handoff(1)),
            Effect::Press(button, false),
            Effect::Press(key, false),
        ]
    );
    b.out.clear();
    for input in [
        Input::Move(12, 0),
        Input::Press(button, true),
        Input::Scroll(0, 120),
    ] {
        b.network(&r, A, Msg::Input(1, input), t, true);
    }
    assert!(!b.pointer_action(Input::Press(button, true), t));
    assert!(b.out.is_empty());
    for (id, epoch) in [(B, 0), (C, 1)] {
        a.network(&route(A), id, Msg::Handoff(epoch), t, true);
        assert!(a.sending() && a.out.is_empty());
    }
    a.network(&route(A), B, Msg::Handoff(1), t, true);
    assert_eq!(a.out, [Effect::Park(a.home)]);
    assert!(!a.sending() && !a.forward(Input::Move(10, 0)));
    assert_eq!(a.cursor_peer(), Some(B));
    a.out.clear();
    a.local_move(&route(A), Point { x: 1599, y: 456 }, 7, false, t + DOUBLE);
    assert_eq!(a.out, [Effect::Send(B, Msg::Claim(1))]);
    assert!(a.hidden() && !b.hidden());
    // B is still holding a local button. A must not steal a drag.
    b.network(&r, A, Msg::Claim(1), t + DOUBLE, true);
    assert_eq!(b.out.pop(), Some(Effect::Send(A, Msg::Busy(1))));
    a.network(&route(A), B, Msg::Busy(1), t + DOUBLE, true);
    assert!(!b.pointer_action(Input::Press(button, false), t + DOUBLE));
    let t = t + DOUBLE * 2;
    a.out.clear();
    a.local_move(&route(A), Point { x: 1599, y: 456 }, 7, false, t);
    assert_eq!(a.out.pop(), Some(Effect::Send(B, Msg::Claim(1))));
    b.network(&r, A, Msg::Claim(1), t, true);
    assert_eq!(
        b.out,
        [
            Effect::Park(Point { x: 800, y: 460 }),
            Effect::Send(A, Msg::Parked(1))
        ]
    );
    a.network(&route(A), B, Msg::Parked(1), t, true);
    assert_eq!(a.out, [Effect::Unpark]);
    assert!(!a.hidden() && b.hidden());
}

#[test]
fn hidden_idle_pointer_has_a_single_safe_exit() {
    for exit in 0..5 {
        let (mut a, _, t) = pair(true);
        a.network(&route(A), B, Msg::Handoff(1), t, true);
        a.out.clear();
        match exit {
            0 => {
                let b = Held::Button(0);
                assert!(a.pointer_action(Input::Press(b, true), t));
                assert!(a.pointer_action(Input::Press(b, false), t));
                assert!(a.pointer_action(Input::Press(b, true), t));
            }
            1 => {
                a.heartbeat(B, t + DOUBLE);
                a.tick(t + TIMEOUT);
                assert!(a.out.is_empty());
                a.tick(t + TIMEOUT + DOUBLE);
            }
            2 => {
                assert!(a.escape(true, t));
                assert!(a.escape(false, t));
            }
            3 => assert!(a.pointer_action(Input::Scroll(0, 120), t)),
            _ => a.stop(t),
        }
        a.stop(t);
        assert_eq!(a.out, [Effect::Send(B, Msg::Stop(1)), Effect::Unpark]);
        assert_eq!(a.cursor_peer(), None);
    }
}

#[test]
fn releasing_a_forwarded_drag_does_not_wake_or_click_the_old_desktop() {
    let (mut a, _, t) = pair(true);
    let button = Held::Button(0);
    assert!(a.pointer_action(Input::Press(button, true), t));
    a.network(&route(A), B, Msg::Handoff(1), t, true);
    a.out.clear();
    assert!(a.pointer_action(Input::Press(button, false), t));
    assert!(a.out.is_empty());
    assert_eq!(a.cursor_peer(), Some(B));
    a.local_move(&route(A), Point { x: 8, y: 14 }, 2, false, t);
    assert!(a.out.is_empty() && a.hidden());
    a.local_move(&route(A), Point { x: 9, y: 14 }, 1, false, t + DOUBLE);
    assert_eq!(a.out.pop(), Some(Effect::Send(B, Msg::Claim(1))));
    a.network(&route(A), B, Msg::Parked(1), t + DOUBLE, true);
    assert_eq!(a.out, [Effect::Unpark]);
    assert!(!a.pointer_action(Input::Press(button, true), t));
    assert!(!a.pointer_action(Input::Press(button, false), t));
}

#[test]
fn reentry_warps_before_revealing_at_scaled_height() {
    let (mut a, mut b, t) = pair(true);
    a.screens.0[0] = Screen {
        x: -1920,
        y: -100,
        w: 1920,
        h: 1080,
    };
    a.network(&route(A), B, Msg::Handoff(1), t, true);
    b.local_move(&route(B), Point { x: 900, y: 225 }, 3, false, t);
    a.out.clear();
    b.out.clear();
    let t = t + DOUBLE;
    b.local_move(&route(B), Point { x: 0, y: 225 }, -5, false, t);
    let Effect::Send(A, enter) = b.out.pop().unwrap() else {
        panic!()
    };
    a.network(&route(A), B, enter, t, true);
    assert_eq!(
        a.out,
        [
            Effect::Warp(Point { x: -5, y: 170 }),
            Effect::Unpark,
            Effect::Send(B, Msg::ReadyExclusive(2)),
        ]
    );
    a.out.clear();
    a.network(
        &route(A),
        B,
        Msg::Input(2, Input::Press(Held::Button(0), true)),
        t,
        true,
    );
    assert_eq!(a.out, [Effect::Press(Held::Button(0), true)]);
}

#[test]
fn cancellation_and_pending_click_do_not_park_the_pointer() {
    let (_, mut b, t) = pair(true);
    b.network(&route(B), A, Msg::Input(1, Input::Move(-900, 0)), t, true);
    b.out.clear();
    b.network(&route(B), A, Msg::Stop(1), t, true);
    assert!(b.out.is_empty() && b.cue.is_none());
    assert_eq!(b.cursor_peer(), None);
    b.start(&route(B), A, None, Point::default(), t + DOUBLE);
    b.out.clear();
    assert!(!b.pointer_action(Input::Press(Held::Button(0), true), t + DOUBLE));
    b.network(&route(B), A, Msg::ReadyWithHandoff(2), t + DOUBLE, true);
    assert_eq!(b.out, [Effect::Send(A, Msg::Stop(2))]);
    assert!(!b.active());
}

#[test]
fn legacy_peers_only_receive_legacy_replies() {
    #[derive(Deserialize)]
    enum Legacy {
        Enter {
            epoch: u64,
            edge: Option<Edge>,
            keyboard: bool,
            auto: bool,
        },
    }
    let (mut a, mut b) = (new(), new());
    let t = Instant::now();
    a.start(&route(A), B, None, Point::default(), t);
    let Effect::Send(B, offer) = a.out.pop().unwrap() else {
        panic!()
    };
    let Legacy::Enter {
        epoch,
        edge,
        keyboard,
        auto,
    } = serde_json::from_slice(&serde_json::to_vec(&offer).unwrap()).unwrap();
    assert_eq!((epoch, edge, keyboard, auto), (1, None, true, true));
    a.network(&route(A), B, Msg::Ready(1), t, true);
    a.out.clear();
    a.network(
        &route(A),
        B,
        Msg::Boundary(
            1,
            Edge {
                side: Side::Left,
                height: 25000,
            },
        ),
        t,
        true,
    );
    assert_eq!(a.out[0], Effect::Send(B, Msg::Stop(1)));

    let legacy =
        serde_json::from_str(r#"{"Enter":{"epoch":2,"edge":null,"keyboard":true,"auto":true}}"#)
            .unwrap();
    b.network(&route(B), A, legacy, t, true);
    assert_eq!(b.out.pop(), Some(Effect::Send(A, Msg::Ready(2))));
    b.local_move(&route(B), Point { x: 804, y: 450 }, 4, false, t);
    assert_eq!(b.out.pop(), Some(Effect::Send(A, Msg::Stop(2))));
}
#[test]
fn vertical_roundtrips_resist_and_keep_relative_x_with_opposite_receiver_layout() {
    for dir in [-1, 1] {
        let (mut a, mut b) = (new(), new());
        b.screens = Screens(vec![Screen {
            x: -2300,
            y: -900,
            w: 2300,
            h: 1080,
        }]);
        let mut r = resistant(A);
        r.cells = vec![Cell(1, 0), Cell(1, dir), Cell(0, 0)];
        let other = route(B);
        let mut t = Instant::now();
        for epoch in 1..=40 {
            let x = 50 + (epoch as i32 * 223 % 1500);
            let dir = i32::from(dir);
            let y = if dir < 0 { 0 } else { 899 };
            let p = Point { x, y };
            let d = Point { x: 0, y: dir * 90 };
            assert!(a.raw_motion(&r, p, d));
            let first = a.hook_motion(&r, p, p, true).unwrap();
            assert_eq!(first, Point { x: 0, y: dir });
            a.local_motion(&r, p, first, false, t);
            assert_eq!(a.pressure().unwrap().1, 0.);
            t += Duration::from_millis(200);
            a.local_motion(&r, p, d, false, t);
            let enter = sent(&mut a, B);
            assert_eq!(a.out, [Effect::Park(Point { x, y: y - dir * 32 })]);
            let wire = serde_json::to_vec(&enter).unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&wire).unwrap()["Enter"]["edge"],
                serde_json::Value::Null
            );
            b.network(&other, A, serde_json::from_slice(&wire).unwrap(), t, true);
            assert_eq!(b.cursor.y, if dir < 0 { 175 } else { -896 });
            assert!((b.cursor.x + 2300 - (x * 2299 + 799) / 1599).abs() <= 1);
            a.network(&r, B, sent(&mut b, A), t, true);
            assert!(a.hidden() && !b.hidden() && a.sending());
            assert_eq!(
                a.cue.unwrap().side,
                if dir < 0 { Side::Top } else { Side::Bottom }
            );
            a.out.clear();
            b.out.clear();
            b.network(
                &other,
                A,
                Msg::Input(epoch, Input::Move(0, -12 * dir as i16)),
                t,
                true,
            );
            assert!(b.pressure().is_some());
            t += Duration::from_millis(200);
            b.network(
                &other,
                A,
                Msg::Input(epoch, Input::Move(0, -90 * dir as i16)),
                t,
                true,
            );
            a.network(&r, B, sent(&mut b, A), t, true);
            b.network(&other, A, sent(&mut a, B), t, true);
            a.network(&r, B, sent(&mut b, A), t, true);
            assert_eq!(
                a.out,
                [Effect::Warp(Point { x, y: y - dir * 4 }), Effect::Unpark]
            );
            assert!(!a.hidden() && b.hidden());
            a.out.clear();
            b.out.clear();
            t += DOUBLE;
        }
    }
}
#[test]
fn four_neighbours_and_offline_gaps_never_choose_diagonals() {
    let d = [4; 32];
    let e = [5; 32];
    let mut r = route(B);
    r.row = vec![A, B, C, d, e];
    r.cells = vec![Cell(0, 0), Cell(1, 0), Cell(2, 0), Cell(1, -1), Cell(1, 1)];
    for (side, peer) in [
        (Side::Top, d),
        (Side::Bottom, e),
        (Side::Left, A),
        (Side::Right, C),
    ] {
        assert_eq!(r.adjacent(B, side), Some(peer));
        assert_eq!(r.adjacent(peer, side.other()), Some(B));
    }
    assert_eq!(r.adjacent(A, Side::Top), None);
    r.row.remove(1);
    r.cells.remove(1);
    assert_eq!(r.adjacent(A, Side::Right), Some(C));
    assert_eq!(r.adjacent(e, Side::Top), Some(d));
}
#[test]
fn no_vertical_exit_across_local_monitors_corners_drag_or_legacy_sender() {
    let mut a = new();
    let mut r = route(A);
    r.cells = vec![Cell(0, 0), Cell(0, -1), Cell(0, 1)];
    a.screens.0.push(Screen {
        x: 0,
        y: -800,
        w: 1200,
        h: 800,
    });
    for (x, y, drag) in [(300, 0, false), (3, -800, false), (150, -800, true)] {
        a.local_motion(
            &r,
            Point { x, y },
            Point { x: 0, y: -8 },
            drag,
            Instant::now(),
        );
        assert!(a.out.is_empty());
    }
    let old:Msg=serde_json::from_str(r#"{"Enter":{"epoch":1,"edge":null,"auto":true,"keyboard":false,"handoff":true,"exclusive":true,"push_edges":[false,false]}}"#).unwrap();
    a.network(&r, B, old, Instant::now(), true);
    a.out.clear();
    a.network(
        &r,
        B,
        Msg::Input(1, Input::Move(0, -1500)),
        Instant::now(),
        true,
    );
    assert!(matches!(a.out[..], [Effect::Move(_)]));
}
#[test]
fn trail_follows_arrival_and_ends_on_stop_or_physical_takeover() {
    let (_, manual, _) = pair(true);
    assert_eq!(manual.arrival_point(), None);
    for takeover in [false, true] {
        let (mut a, mut b, t) = (new(), new(), Instant::now());
        a.local_move(&route(A), Point { x: 1599, y: 400 }, 8, false, t);
        b.network(&route(B), A, sent(&mut a, B), t, true);
        a.network(&route(A), B, sent(&mut b, A), t, true);
        assert_eq!(a.arrival_point(), None);
        let seam = Point { x: 0, y: 400 };
        assert_eq!(b.arrival_point(), Some(Point { x: 4, y: 400 }));
        assert_eq!(b.arrival_path_point(seam), Some(seam));
        b.accept(A, Input::Move(35, 14), t);
        assert_eq!(b.arrival_point(), Some(Point { x: 39, y: 414 }));
        assert_eq!(b.arrival_path_point(seam), Some(Point { x: 35, y: 414 }));
        if takeover {
            b.local_move(&route(B), Point { x: 44, y: 416 }, 5, false, t)
        } else {
            b.stop(t)
        }
        assert_eq!(b.arrival_point(), None);
    }
}

#[test]
fn diagonal_contact_survives_pressure_ack_and_arrival_inset() {
    for (cell, edge, delta) in [
        (Cell(-1, 0), Point { x: 0, y: 420 }, Point { x: -80, y: 60 }),
        (
            Cell(1, 0),
            Point { x: 1599, y: 420 },
            Point { x: 80, y: -60 },
        ),
        (Cell(0, -1), Point { x: 600, y: 0 }, Point { x: 60, y: -80 }),
        (
            Cell(0, 1),
            Point { x: 600, y: 899 },
            Point { x: -60, y: 80 },
        ),
    ] {
        for resistance in [false, true] {
            let (mut a, mut b) = (new(), new());
            let mut r = route(A);
            r.cells = vec![Cell(0, 0), cell, Cell(2, 2)];
            r.edge_resistance = resistance;
            let mut now = Instant::now();
            a.local_motion(&r, edge, delta, false, now);
            if resistance {
                let (cue, _) = a.pressure().unwrap();
                assert_eq!(
                    a.wave_push(cue.side),
                    (80., -(cue.side.along(delta) as f32))
                );
                now += Duration::from_millis(205);
                a.local_motion(&r, edge, delta, false, now);
            }
            b.network(&route(B), A, sent(&mut a, B), now, true);
            a.network(&r, B, sent(&mut b, A), now, true);
            let exit = a.cue.unwrap();
            assert_eq!(
                a.wave_push(exit.side),
                (80., -(exit.side.along(delta) as f32))
            );
            let entry = b.cue.unwrap();
            assert!(entry.arriving && !exit.arriving && exit.side.other() == entry.side);
            let p = entry.point;
            assert_eq!(b.arrival_path_point(p), Some(p));
            b.accept(A, Input::Move(delta.x as i16, delta.y as i16), now);
            assert_eq!(
                b.arrival_path_point(p),
                Some(Point {
                    x: p.x + delta.x,
                    y: p.y + delta.y
                })
            );
        }
    }
}

#[test]
fn moving_diagonal_crosses_and_returns_at_the_final_contact_on_every_edge() {
    for (cell, start) in [
        (Cell(-1, 0), Point { x: 0, y: 450 }),
        (Cell(1, 0), Point { x: 1599, y: 450 }),
        (Cell(0, -1), Point { x: 800, y: 0 }),
        (Cell(0, 1), Point { x: 800, y: 899 }),
    ] {
        for tangent in [-18, -6, -2, 2, 6, 18] {
            let (mut a, mut b) = (new(), new());
            let mut r = resistant(A);
            r.cells = vec![Cell(0, 0), cell, Cell(2, 2)];
            let other = route(B);
            let vertical = cell.1 != 0;
            let axes = |n, along| {
                if vertical {
                    Point {
                        x: along,
                        y: n * i32::from(cell.1),
                    }
                } else {
                    Point {
                        x: n * i32::from(cell.0),
                        y: along,
                    }
                }
            };
            let delta = axes(6, tangent);
            let mut now = Instant::now();
            let mut p = start;
            // Like the OS, clip only the normal coordinate. The pointer moves
            // 36 to 324 pixels ALONG the edge while the push builds.
            for i in 0..=18 {
                let shift = axes(0, i * tangent);
                p = Point {
                    x: start.x + shift.x,
                    y: start.y + shift.y,
                };
                a.local_motion(&r, p, delta, false, now);
                if i < 18 {
                    assert!(!a.active() && a.out.is_empty());
                }
                now += Duration::from_millis(10);
            }
            assert_eq!(a.peer, Some(B), "exit {cell:?}, tangent {tangent}");
            b.network(&other, A, sent(&mut a, B), now, true);
            a.network(&r, B, sent(&mut b, A), now, true);
            let side = a.cue.unwrap().side;
            assert_eq!(a.cue.unwrap().point, p);
            assert_eq!(side.along(b.cursor), side.along(p));
            a.out.clear();
            b.out.clear();
            let send = |a: &mut Engine, b: &mut Engine, d: Point, at| {
                assert!(a.forward(Input::Move(d.x as i16, d.y as i16)));
                b.network(&other, A, sent(a, B), at, true);
            };
            let landing = b.cursor;
            send(&mut a, &mut b, delta, now);
            assert_eq!(
                b.cursor,
                Point {
                    x: landing.x + delta.x,
                    y: landing.y + delta.y
                }
            );
            now += DOUBLE;
            for i in 0..=18 {
                send(
                    &mut a,
                    &mut b,
                    axes(if i == 0 { -10 } else { -6 }, -tangent),
                    now,
                );
                if i < 18 {
                    assert!(!b
                        .out
                        .iter()
                        .any(|e| matches!(e, Effect::Send(_, Msg::Boundary(..)))));
                }
                now += Duration::from_millis(10);
            }
            assert_eq!(side.along(b.cursor), side.along(start));
            a.network(&r, B, sent(&mut b, A), now, true);
            b.network(&other, A, sent(&mut a, B), now, true);
            a.network(&r, B, sent(&mut b, A), now, true);
            assert_eq!(a.cue.unwrap().point, start);
            assert!(a.cue.unwrap().arriving && !a.hidden() && b.hidden());
        }
    }
}

#[test]
fn fast_hook_slide_waits_for_the_full_raw_vector_and_keeps_one_wave() {
    use crate::ui::ripple::{Animation, Ripple};
    for scale in [1., 1.5, 2.] {
        let mut pc = new();
        let r = resistant(B);
        let t = Instant::now();
        let mut p = Point { x: 0, y: 200 };
        let delta = Point { x: -12, y: 32 };
        pc.local_motion(&r, p, delta, false, t);
        let mut animation = Animation::next(&mut pc, None).unwrap();
        let mut fx = Ripple::new(animation.cue, scale);
        let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
        for i in 1..=9 {
            let old = p;
            p.y += delta.y;
            let at = t + Duration::from_millis(20 * i);
            assert_eq!(pc.hook_motion(&r, p, old, true), None);
            assert!(pc.raw_motion(&r, p, delta));
            pc.local_motion(&r, p, delta, false, at);
            if i < 9 {
                assert!(!pc.active());
                assert!(Animation::next(&mut pc, Some(&animation)).is_none());
                assert!(animation.frame(&mut fx, &mut buf, &pc));
                assert_eq!(fx.cue.point, p);
                assert_eq!(fx.origin(fx.w, fx.h).1 + fx.h / 2, p.y);
            }
        }
        assert_eq!(pc.peer, Some(A));
        assert_eq!(pc.home, p);
    }
}

#[test]
fn sliding_along_a_moving_contact_never_finishes_a_push() {
    let mut pc = new();
    let r = resistant(B);
    let t = Instant::now();
    let mut p = Point { x: 0, y: 200 };
    pc.local_move(&r, p, -10, false, t);
    p.y += 150;
    pc.local_move(&r, p, -80, false, t + Duration::from_millis(170));
    let progress = pc.pressure().unwrap().1;
    assert!(progress > 0.9 && progress < 1.);
    for i in 1..=5 {
        p.y += 6;
        pc.local_motion(
            &r,
            p,
            Point { x: 0, y: 6 },
            false,
            t + Duration::from_millis(170 + i * 15),
        );
        if i < 5 {
            assert_eq!(pc.pressure().unwrap().1, progress);
        }
        assert!(!pc.active() && pc.out.is_empty());
    }
    assert!(pc.pressure().is_none());
    pc.local_move(&r, p, -90, false, t + Duration::from_millis(250));
    assert_eq!(pc.pressure().unwrap().1, 0.);
    let away = Point { x: 1, ..p };
    let delta = pc.hook_motion(&r, away, p, true).unwrap();
    pc.local_motion(&r, away, delta, false, t + Duration::from_millis(251));
    assert!(pc.pressure().is_none());
}

#[test]
fn cosmetic_palette_uses_the_next_exit_even_on_a_third_machine() {
    for (cell, delta) in [
        (Cell(1, 0), (960, 0)),
        (Cell(-1, 0), (-960, 0)),
        (Cell(0, -1), (0, -640)),
        (Cell(0, 1), (0, 640)),
    ] {
        for mac in [false, true] {
            let mut source = new();
            let mut receiver = new();
            let mut previous = new();
            let t = Instant::now();
            let mut r = route(A);
            r.cells = vec![Cell(-cell.0, -cell.1), Cell(0, 0), cell];
            r.macs = if mac { vec![C] } else { vec![A] };
            source.start(&r, B, None, Point::default(), t);
            let offer = sent(&mut source, B);
            let mut old = serde_json::to_value(offer).unwrap();
            old["Enter"]
                .as_object_mut()
                .unwrap()
                .remove("mac_exits")
                .unwrap();
            let legacy: Msg = serde_json::from_value(old).unwrap();
            let mut opposite = route(B);
            opposite.row = vec![B, A];
            opposite.macs = vec![A];
            receiver.network(&opposite, A, offer, t, true);
            receiver.accept(A, Input::Move(delta.0, delta.1), t);
            assert!(receiver.boundary.is_some());
            assert_eq!(receiver.wave_mac, mac);
            previous.network(&opposite, A, legacy, t, true);
            previous.accept(A, Input::Move(-delta.0, -delta.1), t);
            assert!(previous.wave_mac);
        }
    }
}

#[test]
fn pressure_and_release_keep_the_destination_color() {
    let mut r = resistant(B);
    r.macs = vec![A];
    for (x, dx, mac) in [(0, -7, true), (1599, 7, false)] {
        let mut source = new();
        let t = Instant::now();
        for i in 0..=18 {
            source.local_move(
                &r,
                Point { x, y: 450 },
                dx,
                false,
                t + Duration::from_millis(i * 10),
            );
            assert_eq!(source.wave_mac, mac);
        }
        assert_eq!(source.role, Role::Waiting);
        source.network(
            &r,
            source.peer.unwrap(),
            Msg::ReadyExclusive(1),
            t + Duration::from_millis(200),
            true,
        );
        assert!(source.cue.is_some());
        assert_eq!(source.wave_mac, mac);
    }
}
#[test]
fn resting_light_never_keeps_pressure_or_switches_on_a_timer() {
    let mut pc = new();
    let r = resistant(B);
    let edge = Point { x: 0, y: 400 };
    let at = Instant::now();
    pc.local_move(&r, edge, -8, false, at);
    let cue = pc.pressure().unwrap().0;
    pc.tick(at + PUSH_IDLE);
    assert!(pc.resting(cue) && pc.pressure().is_none());
    pc.tick(at + Duration::from_secs(10));
    assert!(pc.resting(cue) && !pc.active() && pc.cue.is_none());
    pc.local_move(&r, edge, -150, false, at + Duration::from_secs(11));
    assert!(!pc.resting(cue) && pc.pressure().unwrap().1 == 0.);
    pc.tick(at + Duration::from_secs(12));
    pc.local_move(
        &r,
        Point { x: 12, ..edge },
        12,
        false,
        at + Duration::from_secs(13),
    );
    assert!(!pc.resting(cue) && pc.pressure().is_none());
}
#[test]
fn visual_speed_uses_both_axes_and_accepts_batched_motion() {
    let mut e = new();
    let at = Instant::now();
    for i in 1..20 {
        e.sample_motion(
            Point { x: 6, y: 8 },
            Point::default(),
            at + Duration::from_millis(10 * i),
        );
    }
    assert!((e.approach_speed() - 1000.).abs() < 10.);
    e.sample_motion(
        Point { x: 1, y: 0 },
        Point::default(),
        at + Duration::from_secs(1),
    );
    assert!(e.approach_speed() < 40.);
}

#[test]
fn first_frame_includes_motion_before_the_sampling_interval() {
    let mut e = new();
    let at = e.wave_start;
    e.sample_motion(Point { x: 36, y: 48 }, Point::default(), at);
    assert_eq!(e.wave_velocity, 0.);
    assert!((e.approach_speed() - 60. / 0.035).abs() < 0.1);
}

#[test]
fn held_diagonal_ignores_a_tiny_straight_tail_on_every_edge() {
    for (cell, edge, diagonal, tail) in [
        (
            Cell(-1, 0),
            Point { x: 0, y: 400 },
            Point { x: -8, y: 6 },
            Point { x: -1, y: 0 },
        ),
        (
            Cell(1, 0),
            Point { x: 1599, y: 400 },
            Point { x: 8, y: -6 },
            Point { x: 1, y: 0 },
        ),
        (
            Cell(0, -1),
            Point { x: 500, y: 0 },
            Point { x: -6, y: -8 },
            Point { x: 0, y: -1 },
        ),
        (
            Cell(0, 1),
            Point { x: 500, y: 899 },
            Point { x: 6, y: 8 },
            Point { x: 0, y: 1 },
        ),
    ] {
        let mut e = new();
        let mut r = resistant(A);
        r.cells = vec![Cell(0, 0), cell, Cell(2, 2)];
        let t = Instant::now();
        e.local_motion(&r, edge, diagonal, false, t);
        let cue = e.pressure().unwrap().0;
        let angle = e.wave_push(cue.side);
        for i in 1..=3 {
            e.local_motion(&r, edge, tail, false, t + Duration::from_millis(i * 9));
        }
        assert_eq!(e.wave_push(cue.side), angle);
        assert_eq!(e.pressure().unwrap().1, 3. / PUSH_DISTANCE as f32);
        e.tick(t + Duration::from_millis(500));
        assert!(e.resting(cue) && !e.active() && e.out.is_empty());
        assert_eq!(e.wave_push(cue.side), angle);
        e.local_motion(&r, edge, tail, false, t + Duration::from_secs(1));
        assert_eq!(e.wave_push(cue.side), angle);
        assert_eq!(e.pressure().unwrap().1, 0.);
        e.cancel_pressure();
        e.local_motion(&r, edge, tail, false, t + Duration::from_millis(1005));
        assert_eq!(e.wave_push(cue.side).1, 0.);
    }
}

#[test]
fn remote_held_diagonal_survives_a_clipped_final_sample_and_reacts_to_a_turn() {
    let (mut a, mut b) = (new(), new());
    let t = Instant::now();
    let (r, other) = (resistant(A), route(B));
    a.start(&r, B, None, Point::default(), t);
    b.network(&other, A, sent(&mut a, B), t, true);
    a.network(&r, B, sent(&mut b, A), t, true);
    b.out.clear();
    let send = |b: &mut Engine, x, y, ms| {
        b.network(
            &other,
            A,
            Msg::Input(1, Input::Move(x, y)),
            t + Duration::from_millis(ms),
            true,
        )
    };
    send(&mut b, -791, 0, 100);
    send(&mut b, -8, -6, 110);
    send(&mut b, -1, 0, 116);
    let cue = b.pressure().unwrap().0;
    assert_eq!(b.wave_push(cue.side), (8., 6.));
    send(&mut b, -1, 0, 119);
    assert_eq!(b.wave_push(cue.side), (8., 6.));
    send(&mut b, -3, 5, 122);
    assert_eq!(b.wave_push(cue.side), (3., -5.));
    for i in 1..=8 {
        send(&mut b, -1, 0, 122 + i * 4);
    }
    assert_eq!(b.wave_push(cue.side).1, 0.);
    assert!(!b
        .out
        .iter()
        .any(|e| matches!(e, Effect::Send(_, Msg::Boundary(..)))));
}

#[test]
fn aligned_displays_preserve_the_span_in_both_directions() {
    for side in [Side::Right, Side::Left, Side::Top, Side::Bottom] {
        let at = |along| {
            if side.vertical() {
                Point {
                    x: along,
                    y: if side == Side::Top { 0 } else { 899 },
                }
            } else {
                Point {
                    x: if side == Side::Left { 0 } else { 1599 },
                    y: along,
                }
            }
        };
        let screen = |start, len| {
            if side.vertical() {
                Screen {
                    x: start,
                    y: 0,
                    w: len,
                    h: 900,
                }
            } else {
                Screen {
                    x: 0,
                    y: start,
                    w: 1600,
                    h: len,
                }
            }
        };
        let mut screens = Screens(vec![screen(-900, 900), screen(0, 1200)]);
        let delta = match side {
            Side::Right => Point { x: 1, y: 0 },
            Side::Left => Point { x: -1, y: 0 },
            Side::Top => Point { x: 0, y: -1 },
            Side::Bottom => Point { x: 0, y: 1 },
        };
        for coord in [-840, -100, 440, 1140] {
            let edge = screens.edge(at(coord), delta).unwrap();
            screens.0.reverse();
            assert_eq!(side.along(screens.arrive(Some(edge))), coord);
        }
        // A gap has no active pixels. Select the nearer end consistently.
        let gap = Screens(vec![screen(0, 600), screen(800, 600)]);
        let target = gap.arrive(Some(Edge {
            side,
            height: 32768,
        }));
        assert_eq!(side.along(target), 800);
    }
}

#[test]
fn round_trip_returns_to_the_lower_display() {
    let (mut a, mut b) = (new(), new());
    a.screens.0.push(Screen {
        x: 0,
        y: 900,
        w: 1600,
        h: 900,
    });
    let t = Instant::now();
    let p = Point { x: 1599, y: 1350 };
    a.local_motion(&route(A), p, Point { x: 10, y: 0 }, false, t);
    b.network(&route(B), A, sent(&mut a, B), t, true);
    a.network(&route(A), B, sent(&mut b, A), t, true);
    let t = t + Duration::from_millis(400);
    assert!(a.forward(Input::Move(-10, 0)));
    b.network(&route(B), A, sent(&mut a, B), t, true);
    a.network(&route(A), B, sent(&mut b, A), t, true);
    b.network(&route(B), A, sent(&mut a, B), t, true);
    a.network(&route(A), B, sent(&mut b, A), t, true);
    assert_eq!(p.y, a.cue.unwrap().point.y);
    assert!(a.out.contains(&Effect::Warp(Point { x: 1595, y: p.y })));
}

#[test]
fn transit_releases_the_previous_mouse_on_request_without_stopping_the_new_peer() {
    for accepted in [true, false] {
        let mut c = new();
        let (mut a, mut b, t) = pair(false);
        b.network(&route(B), A, Msg::Input(1, Input::Move(900, 0)), t, true);
        a.network(&route(A), B, sent(&mut b, A), t, true);
        let offer = sent(&mut a, C);
        b.network(&route(B), A, sent(&mut a, B), t, true);
        a.network(&route(A), B, sent(&mut b, A), t, true);
        c.network(&route(C), A, offer, t, accepted);
        a.network(&route(A), C, sent(&mut c, A), t, true);
        assert!(b.hidden());
        let at = t + Duration::from_millis(400);
        b.local_move(&route(B), Point { x: 500, y: 600 }, -3, false, at);
        a.network(&route(A), B, sent(&mut b, A), at, true);
        let reply = sent(&mut a, B);
        assert_eq!(reply, Msg::Stop(1));
        b.network(&route(B), A, reply, at, true);
        assert!(!b.hidden() && b.cursor_peer().is_none());
        assert_eq!(a.sending(), accepted);
        assert_eq!(a.peer, accepted.then_some(C));
        assert_eq!(c.active(), accepted);
    }
}

#[test]
fn mac_modifier_pairs_release_independently_and_allow_an_edge_return() {
    for (l, r, mask) in [(56, 60, 17), (59, 62, 18), (58, 61, 19), (54, 55, 20)] {
        for (first, second) in [(l, r), (r, l)] {
            let (mut a, mut b, t) = pair(true);
            let mut modifiers = crate::keys::Modifiers::default();
            let flag = 1u64 << mask;
            for (key, flags, expected) in [
                (l, flag, true),
                (r, flag, true),
                (first, flag, false),
                (second, 0, false),
            ] {
                let scan = crate::keys::from_mac(key).unwrap();
                let down = a.mac_modifier(key, scan, flags);
                assert_eq!(down, expected);
                assert!(a.forward(Input::Press(Held::Key(scan), down)));
                b.network(&route(B), A, sent(&mut a, B), t, true);
                assert_eq!(modifiers.change(key, down), flags);
            }
            assert!(a.held.is_empty() && b.held.is_empty());
            b.network(&route(B), A, Msg::Input(1, Input::Move(-900, 0)), t, true);
            assert!(matches!(sent(&mut b, A), Msg::Boundary(1, _)));
        }
    }
}

#[test]
fn long_sleep_releases_input_and_old_packets_cannot_resume_the_session() {
    let (mut a, mut b, t) = pair(true);
    let held = [Held::Key(42), Held::Button(0)];
    for key in held {
        assert!(a.forward(Input::Press(key, true)));
        b.network(&route(B), A, sent(&mut a, B), t, true);
    }
    b.out.clear();
    let wake = t + Duration::from_secs(3600);
    a.tick(wake);
    b.tick(wake);
    assert!(!a.hidden() && !a.active() && !b.hidden() && !b.active());
    assert!(a.out.contains(&Effect::Unpark));
    for key in held {
        assert_eq!(
            b.out
                .iter()
                .filter(|op| **op == Effect::Press(key, false))
                .count(),
            1
        );
    }
    a.out.clear();
    b.out.clear();
    b.network(
        &route(B),
        A,
        Msg::Input(1, Input::Move(100, 100)),
        wake,
        true,
    );
    assert!(b.out.is_empty());
    let later = wake + Duration::from_secs(1);
    a.start(&route(A), B, None, Point::default(), later);
    b.network(&route(B), A, sent(&mut a, B), later, true);
    a.network(&route(A), B, sent(&mut b, A), later, true);
    assert!(a.sending() && b.active());
    b.out.clear();
    b.network(
        &route(B),
        A,
        Msg::Input(1, Input::Press(held[0], true)),
        later,
        true,
    );
    assert!(b.out.is_empty() && b.held.is_empty());
}
