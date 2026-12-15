//! Exercise both sides of the real TCP transport without touching physical devices.
use super::*;
use crate::engine::{Effect, Engine, Held, Input, Point, Role, Route, Screen, Screens};
fn host(c: &Settings, pairing: bool) -> (Arc<Host>, Receiver<Event>) {
    let policy = Access(Arc::default());
    policy.update(c, pairing.then(|| Instant::now() + WAIT));
    let (events, rx) = mpsc::sync_channel(16);
    (
        Arc::new(Host {
            me: c.local().clone(),
            secret: c.private,
            policy,
            events,
        }),
        rx,
    )
}
fn session(a: &Settings, b: &Settings, pairing: bool) -> (Receiver<Event>, Receiver<Event>) {
    let (ha, ra) = host(a, pairing);
    let (hb, rb) = host(b, pairing);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let s = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let reply = listener.accept().unwrap().0;
    let ta = tag(&a.me);
    let tb = tag(&b.me);
    thread::spawn(move || serve(ha, s, true, tb));
    thread::spawn(move || serve(hb, reply, false, ta));
    (ra, rb)
}
fn next(r: &Receiver<Event>) -> Event {
    loop {
        match r.recv_timeout(Duration::from_secs(5)).unwrap() {
            Event::Message(_, _, Msg::Ping, _) => continue,
            e => return e,
        }
    }
}

#[test]
fn burst_frames_keep_exact_order_and_do_not_wait_for_a_full_batch() {
    let a = Settings::new("A").unwrap();
    let b = Settings::new("B").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let client = thread::spawn(move || {
        let mut stream = TcpStream::connect(addr).unwrap();
        handshake(&mut stream, &a.private, true).unwrap().1
    });
    let mut server = listener.accept().unwrap().0;
    let key = handshake(&mut server, &b.private, false).unwrap().1;
    let peer = client.join().unwrap();
    let mut messages: Vec<_> = (1..=32)
        .map(|x| Msg::Input(1, Input::Move(x, -x)))
        .collect();
    messages[15] = Msg::Input(1, Input::Press(Held::Button(0), true));
    messages[17] = Msg::Input(1, Input::Press(Held::Button(0), false));
    messages.push(Msg::Stop(1));
    let (tx, rx) = mpsc::sync_channel(64);
    for &msg in &messages {
        tx.send(msg).unwrap();
    }
    let (mut batch, mut plain, mut bytes) = (vec![], vec![], vec![]);
    for count in [16, 16, 1] {
        write_ready(
            &mut bytes,
            &peer,
            rx.try_recv().unwrap(),
            &rx,
            &mut batch,
            &mut plain,
        )
        .unwrap();
        let mut input = io::BufReader::with_capacity(7, bytes.as_slice());
        let mut buf = [0; LIMIT];
        for msg in messages.drain(..count) {
            let n = receive(&mut input, &key, &mut buf).unwrap();
            assert_eq!(serde_json::from_slice::<Msg>(&buf[..n]).unwrap(), msg);
        }
        assert!(input.buffer().is_empty() && input.get_ref().is_empty());
        bytes.clear();
    }
    assert!(rx.try_recv().is_err() && messages.is_empty());
}
fn trust(a: &mut Settings, b: &mut Settings) {
    let (ra, rb) = session(a, b, true);
    let Event::Review(left) = next(&ra) else {
        panic!("No local review")
    };
    let Event::Review(right) = next(&rb) else {
        panic!("No remote review")
    };
    assert_eq!(left.code, right.code);
    assert_eq!(left.peer.id, b.me);
    assert_eq!(right.peer.id, a.me);
    left.reply.send(true).unwrap();
    assert!(ra.recv_timeout(Duration::from_millis(80)).is_err());
    right.reply.send(true).unwrap();
    let Event::Online(la) = next(&ra) else {
        panic!("A not connected")
    };
    let Event::Online(lb) = next(&rb) else {
        panic!("B not connected")
    };
    a.row.push(la.peer.clone());
    b.row.push(lb.peer.clone());
}
#[test]
fn no_input_session_after_one_side_declines() {
    let (ra, rb) = session(
        &Settings::new("A").unwrap(),
        &Settings::new("B").unwrap(),
        true,
    );
    let Event::Review(left) = next(&ra) else {
        panic!()
    };
    let Event::Review(right) = next(&rb) else {
        panic!()
    };
    left.reply.send(true).unwrap();
    right.reply.send(false).unwrap();
    assert!(matches!(next(&ra), Event::Down(..)));
    assert!(matches!(next(&rb), Event::Down(..)));
}
#[test]
fn platform_follows_the_paired_computer_even_with_misleading_names() {
    let mut pc = Settings::new("MacBook").unwrap();
    let mut mac = Settings::new("Desktop").unwrap();
    pc.row[0].mac = false;
    mac.row[0].mac = true;
    trust(&mut pc, &mut mac);
    assert!(pc.row[1].mac);
    assert!(!mac.row[1].mac);
    pc.row[1].rename("My Windows display");
    mac.row[1].rename("My Mac");
    let (ra, rb) = session(&pc, &mac, false);
    let Event::Online(a) = next(&ra) else {
        panic!()
    };
    let Event::Online(b) = next(&rb) else {
        panic!()
    };
    assert!(a.peer.mac && !b.peer.mac);
    assert_eq!(pc.row[1].label(), "My Windows display");
    assert_eq!(mac.row[1].label(), "My Mac");
}
#[test]
fn reconnect_shares_our_name_but_never_a_local_nickname_for_the_other_device() {
    let mut a = Settings::new("PC").unwrap();
    let mut b = Settings::new("Mac").unwrap();
    trust(&mut a, &mut b);
    a.row[0].rename("Radni PC");
    a.row[1].rename("My Mac");
    b.row[0].rename("MacBook");
    let (ra, rb) = session(&a, &b, false);
    let Event::Online(la) = next(&ra) else {
        panic!()
    };
    let Event::Online(lb) = next(&rb) else {
        panic!()
    };
    assert_eq!(la.peer.label(), "MacBook");
    assert_eq!(lb.peer.label(), "Radni PC");
    assert!(lb.peer.alias.is_none());
    assert_eq!(a.row[1].label(), "My Mac");
    assert_eq!(lb.peer.id, a.me);
}
#[test]
fn two_approvals_reconnect_send_input_and_release() {
    let mut a = Settings::new("PC").unwrap();
    let mut b = Settings::new("Mac").unwrap();
    trust(&mut a, &mut b);
    let (ra, rb) = session(&a, &b, false);
    let Event::Online(la) = next(&ra) else {
        panic!()
    };
    let Event::Online(lb) = next(&rb) else {
        panic!()
    };
    let mut sender = Engine::new(Screens(vec![Screen {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    }]));
    let mut receiver = Engine::new(Screens(vec![Screen {
        x: 0,
        y: 0,
        w: 2560,
        h: 1440,
    }]));
    let r = Route {
        cells: Vec::new(),
        me: a.me,
        row: vec![a.me, b.me],
        macs: vec![],
        auto: true,
        edge_resistance: false,
        keyboard: true,
    };
    let other = Route {
        cells: Vec::new(),
        me: b.me,
        row: r.row.clone(),
        macs: vec![],
        auto: true,
        edge_resistance: false,
        keyboard: true,
    };
    let send = |e: &mut Engine, l: &Link| {
        let Effect::Send(_, m) = e.out.pop().unwrap() else {
            panic!()
        };
        l.tx.send(m).unwrap();
    };
    let process = |e: &mut Engine, rx: &Receiver<Event>, route: &Route| {
        let Event::Message(peer, _, m, t) = next(rx) else {
            panic!()
        };
        e.network(route, peer, m, t, true)
    };
    sender.local_move(&r, Point { x: 1919, y: 540 }, 4, false, Instant::now());
    send(&mut sender, &la);
    process(&mut receiver, &rb, &other);
    send(&mut receiver, &lb);
    process(&mut sender, &ra, &r);
    assert!(sender.sending());
    assert_eq!(receiver.role, Role::Receiver);
    // Take over with the destination's physical mouse. The old source
    // should stay hidden, ignore a stale click, and accept a new crossing.
    let now = Instant::now();
    receiver.local_move(&other, Point { x: 12, y: 720 }, 8, false, now);
    assert!(!receiver.active());
    let click = Input::Press(Held::Button(0), true);
    assert!(sender.pointer_action(click, now));
    send(&mut sender, &la);
    send(&mut receiver, &lb);
    receiver.out.clear();
    process(&mut receiver, &rb, &other);
    assert!(receiver.out.is_empty());
    process(&mut sender, &ra, &r);
    assert!(!sender.active());
    assert!(matches!(sender.out.last(), Some(Effect::Park(_))));
    assert!(sender.pointer_action(Input::Press(Held::Button(0), false), now));
    sender.local_move(&r, Point { x: 1890, y: 540 }, -29, false, now);
    assert!(sender.hidden() && !receiver.hidden());
    thread::sleep(Duration::from_millis(300));
    sender.local_move(&r, Point { x: 1890, y: 540 }, -29, false, Instant::now());
    send(&mut sender, &la);
    process(&mut receiver, &rb, &other);
    assert!(sender.hidden() && receiver.hidden());
    send(&mut receiver, &lb);
    process(&mut sender, &ra, &r);
    assert_eq!(sender.out.last(), Some(&Effect::Unpark));
    assert!(!sender.hidden() && receiver.hidden());
    receiver.out.clear();
    thread::sleep(Duration::from_millis(300));
    sender.local_move(&r, Point { x: 1919, y: 540 }, 29, false, Instant::now());
    send(&mut sender, &la);
    process(&mut receiver, &rb, &other);
    send(&mut receiver, &lb);
    process(&mut sender, &ra, &r);
    assert!(sender.sending());
    for input in [
        Input::Move(87, -3),
        Input::Press(Held::Key(42), true),
        Input::Press(Held::Button(0), true),
    ] {
        assert!(sender.forward(input));
        send(&mut sender, &la);
        process(&mut receiver, &rb, &other)
    }
    assert!(matches!(
        receiver.out[..],
        [
            Effect::Warp(_),
            Effect::Unpark,
            Effect::Move(Point { x: 91, .. }),
            Effect::Press(Held::Key(42), true),
            Effect::Press(Held::Button(0), true)
        ]
    ));
    drop(la);
    assert!(matches!(next(&rb), Event::Down(..)));
    receiver.stop(Instant::now());
    assert!(receiver.out.contains(&Effect::Press(Held::Key(42), false)));
    assert!(receiver
        .out
        .contains(&Effect::Press(Held::Button(0), false)));
}
#[test]
fn unilateral_removal_blocks_reconnect() {
    let mut a = Settings::new("A").unwrap();
    let mut b = Settings::new("B").unwrap();
    trust(&mut a, &mut b);
    b.row.retain(|p| p.id == b.me);
    let (ra, rb) = session(&a, &b, false);
    for r in [ra, rb] {
        assert!(!matches!(
            r.recv_timeout(Duration::from_secs(3)),
            Ok(Event::Online(_) | Event::Review(_))
        ))
    }
}

#[test]
fn paused_peer_cannot_reconnect_in_either_direction_until_resumed() {
    let mut a = Settings::new("A").unwrap();
    let mut b = Settings::new("B").unwrap();
    trust(&mut a, &mut b);
    a.paused.push(b.me);
    for (sender, receiver) in [(&a, &b), (&b, &a)] {
        for pairing in [false, true] {
            let (left, right) = session(sender, receiver, pairing);
            for rx in [left, right] {
                assert!(matches!(
                    rx.recv_timeout(Duration::from_secs(5)),
                    Ok(Event::Down(..)) | Err(mpsc::RecvTimeoutError::Disconnected)
                ))
            }
        }
    }
    a.paused.clear();
    let (left, right) = session(&a, &b, false);
    let Event::Online(_a) = next(&left) else {
        panic!("Resume failed")
    };
    let Event::Online(_b) = next(&right) else {
        panic!("Resume failed")
    };
}
