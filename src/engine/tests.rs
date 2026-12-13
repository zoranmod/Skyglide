use super::*;
const A: Id = [1; 32];
const B: Id = [2; 32];
const C: Id = [3; 32];
fn route(me: Id) -> Route {
    Route {
        me,
        row: vec![A, B, C],
        auto: true,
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
        a.out[0],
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
                Effect::Unpark,
                Effect::Warp(_)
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
                    Effect::Send(_, m @ Msg::Stop(_)) => Some(*m),
                    _ => None,
                })
                .unwrap();
            b.network(&route(dest), source, stop, t, true);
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
        assert_eq!(a.peer, destination);
        if destination.is_none() {
            assert_eq!(a.out.last(), Some(&Effect::Warp(Point { x: 1595, y: 450 })))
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
        },
        Instant::now(),
        false,
    );
    assert_eq!(a.role, Role::Local);
    assert_eq!(a.out, [Effect::Send(B, Msg::Stop(8))]);
}
