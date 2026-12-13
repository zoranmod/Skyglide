//! Active only while another trusted computer is connected. No screen capture.
use super::{ffi::*, surface::Surface, with_host};
use crate::{
    app::{InputStatus, Permission},
    engine::{Effect, Held, Input, Point, Screen, Screens},
    keys,
};
use objc2_foundation::NSPoint;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
const TAG: i64 = 0x53474c44;
const USER_DATA: u32 = 42;
const SESSION: u32 = 1;
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayHideCursor(display: u32) -> i32;
    fn CGDisplayShowCursor(display: u32) -> i32;
    fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    fn CGEventGetFlags(event: Ref) -> u64;
    fn CGEventTapIsEnabled(port: Ref) -> bool;
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFMachPortInvalidate(port: Ref);
    fn CFRunLoopRemoveSource(loop_ref: Ref, source: Ref, mode: Ref);
}
#[derive(Clone, Copy)]
struct Parking {
    anchor: Point,
    wake: Point,
}
thread_local! {
    static TAP:Cell<Ref>=const{Cell::new(null())};
    static BUTTONS:Cell<u32>=const{Cell::new(0)};
    static FLAGS:Cell<u64>=const{Cell::new(0)};
    static HIDDEN:Cell<bool>=const{Cell::new(false)};
    static PARKED:Cell<Option<Parking>>=const{Cell::new(None)};
    static SHIELD:RefCell<Option<Surface>>=const{RefCell::new(None)};
    static INTERRUPTED:Cell<bool>=const{Cell::new(false)};
    static PIN_REQUEST:Cell<bool>=const{Cell::new(false)};
    static LAST_PIN:Cell<Option<Instant>>=const{Cell::new(None)};
    static LOCATION:Cell<Option<Point>>=const{Cell::new(None)};
    static LAST:RefCell<Option<(Instant,Point,u8,i64)>>=const{RefCell::new(None)};
}

fn posting_permission() -> Permission {
    let os = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    Permission::posting(os.majorVersion, os.minorVersion)
}

// SkyGlide posts Core Graphics events. Accessibility client trust is a
// different permission, even when macOS groups both under a single switch.
pub fn can_post() -> bool {
    unsafe { CGPreflightPostEventAccess() }
}

/// One-shot diagnostic for the installed bundle. No requests, event posting
/// or run loop. Drop the tap as soon as we know whether it could be enabled.
pub fn check_input() {
    let posting = can_post();
    let listening = unsafe { CGPreflightListenEventAccess() };
    let active = posting && Tap::new().is_some_and(|tap| tap.active());
    let state = classify(posting, active, posting_permission, || listening);
    println!(
        "{} pid={} post={posting} listen={listening} tap={active} status={state:?}",
        crate::build_name(),
        std::process::id()
    );
}

pub fn request(permission: Permission, prompt: bool) {
    // Called only by a click on the pending permission. Recheck before
    // requesting it because the user may have changed it in another window.
    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::NSString;
    unsafe {
        let pane = match permission {
            Permission::InputMonitoring => {
                if !can_post()
                    || CGPreflightListenEventAccess()
                    || (prompt && CGRequestListenEventAccess())
                {
                    return;
                }
                "?Privacy_ListenEvent"
            }
            p => {
                if p != posting_permission() || can_post() || (prompt && CGRequestPostEventAccess())
                {
                    return;
                }
                // The old Accessibility link can point to a different
                // permission after the 27.3 split. Show the parent pane there.
                if p == Permission::AppControl {
                    ""
                } else {
                    "?Privacy_Accessibility"
                }
            }
        };
        let workspace: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
        for suffix in [pane, ""] {
            let address = NSString::from_str(&format!(
                "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension{suffix}"
            ));
            let url: Option<Retained<AnyObject>> =
                msg_send![class!(NSURL), URLWithString: &*address];
            if let Some(url) = url {
                let opened: bool = msg_send![&*workspace, openURL: &*url];
                if opened {
                    break;
                }
            }
            if suffix.is_empty() {
                break;
            }
        }
    }
}

// Do not request an extra permission if the active event tap already works.
pub fn status(posting: bool, active: bool) -> InputStatus {
    classify(posting, active, posting_permission, || unsafe {
        CGPreflightListenEventAccess()
    })
}
fn classify(
    posting: bool,
    active: bool,
    pane: impl FnOnce() -> Permission,
    listening: impl FnOnce() -> bool,
) -> InputStatus {
    if !posting {
        InputStatus::Needs(pane())
    } else if active {
        InputStatus::Ready
    } else if !listening() {
        InputStatus::Needs(Permission::InputMonitoring)
    } else {
        InputStatus::Unavailable
    }
}
#[test]
fn request_only_the_missing_permission() {
    let skip = || panic!("never check listening when unnecessary");
    let unused = || panic!("no posting prompt once permission granted");
    for pane in [
        Permission::Accessibility,
        Permission::DeviceControl,
        Permission::AppControl,
    ] {
        for active in [false, true] {
            assert_eq!(
                classify(false, active, || pane, skip),
                InputStatus::Needs(pane)
            );
        }
    }
    assert_eq!(classify(true, true, unused, skip), InputStatus::Ready);
    assert_eq!(
        classify(true, false, unused, || false),
        InputStatus::Needs(Permission::InputMonitoring)
    );
    assert_eq!(
        classify(true, false, unused, || true),
        InputStatus::Unavailable
    );
}
pub fn screens() -> Screens {
    let mut ids = [0; 32];
    let mut n = 0;
    unsafe {
        if CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut n) != 0 || n == 0 {
            ids[0] = CGMainDisplayID();
            n = 1
        }
        ids[..n as usize].sort_by_key(|id| *id != CGMainDisplayID());
        Screens(
            ids[..n as usize]
                .iter()
                .map(|&id| {
                    let r = CGDisplayBounds(id);
                    Screen {
                        x: r.origin.x.round() as i32,
                        y: r.origin.y.round() as i32,
                        w: (r.size.width as i32).max(1),
                        h: (r.size.height as i32).max(1),
                    }
                })
                .collect(),
        )
    }
}
pub fn cursor() -> Point {
    unsafe {
        let e = CGEventCreate(null());
        if e.is_null() {
            return Point::default();
        }
        let p = position(e);
        CFRelease(e);
        p
    }
}
unsafe fn position(e: Ref) -> Point {
    let p = CGEventGetLocation(e);
    Point {
        x: p.x.floor() as i32,
        y: p.y.floor() as i32,
    }
}
pub struct Tap {
    port: Ref,
    source: Ref,
}
impl Tap {
    pub fn new() -> Option<Self> {
        if !can_post() {
            return None;
        }
        unsafe {
            let mask = [1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 22, 25, 26, 27]
                .into_iter()
                .fold(0u64, |m, i| m | (1u64 << i));
            let port = CGEventTapCreate(SESSION, 0, 0, mask, event, null_mut());
            if port.is_null() {
                return None;
            }
            let source = CFMachPortCreateRunLoopSource(null(), port, 0);
            if source.is_null() {
                CFRelease(port);
                return None;
            }
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            TAP.with(|p| p.set(port));
            CGEventTapEnable(port, true);
            Some(Self { port, source })
        }
    }
    pub fn active(&self) -> bool {
        unsafe { CGEventTapIsEnabled(self.port) }
    }
}
impl Drop for Tap {
    fn drop(&mut self) {
        apply(Effect::Unpark);
        LOCATION.with(|l| l.set(None));
        TAP.with(|p| p.set(null()));
        unsafe {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), self.source, kCFRunLoopCommonModes);
            CFMachPortInvalidate(self.port);
            CFRelease(self.source);
            CFRelease(self.port);
        }
    }
}
fn modifier(k: u16) -> u64 {
    match k {
        56 | 60 => 1 << 17,
        59 | 62 => 1 << 18,
        58 | 61 => 1 << 19,
        54 | 55 => 1 << 20,
        57 => 1 << 16,
        _ => 0,
    }
}
// Swallow motion even when AppKit re-enters the event tap during a paint.
// Key handling (especially the escape shortcut) stays independent.
fn suppress_pointer(kind: u32, parked: bool, handled: Option<bool>) -> bool {
    handled == Some(true)
        || (parked
            && (matches!(kind, 5..=7 | 27)
                || (handled.is_none() && matches!(kind, 1..=4 | 22 | 25 | 26))))
}

#[test]
fn parked_tap_never_leaks_motion_even_during_appkit_reentry() {
    for kind in [5, 6, 7, 27] {
        for handled in [None, Some(false), Some(true)] {
            assert!(suppress_pointer(kind, true, handled));
            assert_eq!(
                suppress_pointer(kind, false, handled),
                handled == Some(true)
            );
        }
    }
    for kind in [1, 2, 3, 4, 22, 25, 26] {
        assert!(suppress_pointer(kind, true, None));
    }
    for kind in 10..=12 {
        assert!(!suppress_pointer(kind, true, None));
        assert!(!suppress_pointer(kind, true, Some(false)));
    }
}

// Dropping a session event doesn't undo a cursor change that the window
// server has already made. Correct drift without injecting a new event.
pub fn hold_cursor() -> bool {
    PARKED.with(Cell::get).is_none_or(|p| {
        cursor() == p.anchor || unsafe { CGWarpMouseCursorPosition(ns(p.anchor)) == 0 }
    })
}

fn cancel_control() {
    if with_host(|h| h.app.stop()).is_none() {
        INTERRUPTED.set(true);
        super::wake();
    }
}

pub fn check_pending() -> bool {
    !INTERRUPTED.replace(false) && (!PIN_REQUEST.replace(false) || hold_cursor())
}

extern "C" fn event(_: Ref, kind: u32, e: Ref, _: *mut c_void) -> Ref {
    if kind >= u32::MAX - 1 {
        cancel_control();
        let tap = TAP.with(Cell::get);
        if !tap.is_null() && can_post() {
            unsafe { CGEventTapEnable(tap, true) }
        }
        return e;
    }
    if e.is_null() {
        return e;
    }
    let parked = PARKED.with(Cell::get);
    // Use the event we already have for deltas. Querying the WindowServer
    // synchronously here would stall forwarding on every sample. Check
    // drift after the callback, at most once per 8 ms, plus the idle timer.
    if let Some(p) = parked {
        if matches!(kind, 5..=7 | 27)
            && unsafe { position(e) } != p.anchor
            && !PIN_REQUEST.get()
            && LAST_PIN
                .get()
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(8))
        {
            LAST_PIN.set(Some(Instant::now()));
            PIN_REQUEST.set(true);
            super::wake();
        }
    }
    if unsafe { CGEventGetIntegerValueField(e, USER_DATA) } == TAG {
        // A previously posted move can still be queued when we park.
        // Do not let it move the pointer back over the old desktop.
        return if matches!(kind, 5..=7 | 27) && parked.is_some() {
            null()
        } else {
            e
        };
    }
    let suppress = with_host(|host| unsafe {
        let app = &mut host.app;
        let field = |k| CGEventGetIntegerValueField(e, k).clamp(-32767, 32767) as i16;
        if matches!(kind, 5..=7 | 27) {
            let (dx, dy) = (field(4), field(5));
            if app.engine.sending() {
                if dx != 0 || dy != 0 {
                    app.forward(Input::Move(dx, dy));
                }
                return true;
            }
            if dx != 0 || dy != 0 {
                let drag = kind != 5 || CGEventGetFlags(e) & 0x1e0000 != 0;
                let hidden = app.local_motion(
                    parked.map_or_else(|| position(e), |p| p.wake),
                    Point {
                        x: dx as i32,
                        y: dy as i32,
                    },
                    drag,
                );
                LOCATION.with(|l| l.set(None));
                // Motion measured at a parking point must never move a
                // local pointer while the peer grants or retains control.
                return hidden || parked.is_some();
            }
            return false;
        }
        if matches!(kind, 10..=12) {
            let key = field(9) as u16;
            if key == 53 {
                return app.escape(kind == 10);
            }
            if !app.engine.sending() || !app.engine.keys {
                return false;
            }
            let Some(scan) = keys::from_mac(key) else {
                return false;
            };
            let on = if kind == 12 {
                CGEventGetFlags(e) & modifier(key) != 0
            } else {
                kind == 10
            };
            return app.forward(Input::Press(Held::Key(scan), on));
        }
        let m = match kind {
            1..=4 | 25 | 26 => Input::Press(
                Held::Button(field(3).clamp(0, 4) as u8),
                matches!(kind, 1 | 3 | 25),
            ),
            22 => {
                let wheel = |px: i16, lines: i16| {
                    if px != 0 {
                        px.saturating_mul(3)
                    } else {
                        lines.saturating_mul(120)
                    }
                };
                Input::Scroll(
                    -wheel(field(97), field(12)).clamp(-32767, 32767),
                    wheel(field(96), field(11)),
                )
            }
            _ => return false,
        };
        app.pointer_action(m)
    });
    // Yield before the session delivers an unshared key, including when
    // keyboard sharing is off. Resume only on real pointer motion.
    if let Some(p) = PARKED.with(Cell::get) {
        if matches!(kind, 10..=12) && suppress != Some(true) {
            close_shield();
        } else if matches!(kind, 5..=7 | 27)
            && SHIELD.with_borrow(Option::is_none)
            && !show_shield(p.anchor)
        {
            cancel_control();
        }
    }
    if suppress_pointer(kind, parked.is_some(), suppress) {
        null()
    } else {
        e
    }
}

fn ns(p: Point) -> NSPoint {
    NSPoint::new(p.x as f64, p.y as f64)
}
// A background menu bar app may get success from CGDisplayHideCursor while
// another app still draws a cursor. Keep its tip at the outermost right edge
// without posting input, touching a hot corner, or taking keyboard focus.
fn parking_point(screens: &Screens, y: i32) -> Option<Point> {
    let display = screens.0.iter().max_by_key(|s| s.x + s.w)?;
    let margin = 32.min((display.h - 1) / 2);
    Some(Point {
        x: display.x + display.w - 1,
        y: y.clamp(display.y + margin, display.y + display.h - 1 - margin),
    })
}
#[test]
fn parking_avoids_seams_and_corners() {
    let s = Screens(vec![
        Screen {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1080,
        },
        Screen {
            x: 0,
            y: -200,
            w: 1440,
            h: 900,
        },
    ]);
    for (y, expected) in [(-900, -168), (370, 370), (1079, 667)] {
        assert_eq!(
            parking_point(&s, y),
            Some(Point {
                x: 1439,
                y: expected
            })
        );
    }
}
#[test]
#[ignore = "Moves the real Mac pointer briefly. Run on an idle, unlocked desktop."]
fn native_cursor_returns_after_parking() {
    let origin = cursor();
    let expected = parking_point(&screens(), origin.y).unwrap();
    let parked = apply(Effect::Park(origin));
    let at_edge = cursor();
    let drift = Point {
        x: expected.x - 12,
        ..expected
    };
    let pinned = unsafe { CGWarpMouseCursorPosition(ns(drift)) == 0 }
        && cursor() == drift
        && hold_cursor()
        && cursor() == expected;
    let takeover = apply(Effect::Park(origin));
    let wake = apply(Effect::Unpark);
    let after_wake = cursor();
    let parked_again = apply(Effect::Park(origin));
    let moved = apply(Effect::Warp(origin));
    let shown = apply(Effect::Unpark);
    let restored = cursor();
    // Measure both entry edges before doing any assertions so a failed
    // check cannot strand the user's cursor at the test location.
    let desktop = screens();
    let mut landed = true;
    for (side, height) in [
        (crate::engine::Side::Left, 16384),
        (crate::engine::Side::Right, 49151),
    ] {
        let expected = desktop.arrive(Some(crate::engine::Edge { side, height }));
        landed &= apply(Effect::Park(origin));
        landed &= apply(Effect::Warp(expected));
        landed &= apply(Effect::Unpark);
        landed &= cursor() == expected;
    }
    let returned = apply(Effect::Warp(origin)) && cursor() == origin;
    assert!(landed && returned && pinned);
    assert!(parked && takeover && wake && parked_again && moved && shown);
    assert!(!HIDDEN.with(Cell::get) && PARKED.with(Cell::get).is_none());
    assert!(at_edge == expected && after_wake == origin && restored == origin);
}
unsafe fn post(e: Ref) -> bool {
    if e.is_null() {
        return false;
    }
    CGEventSetIntegerValueField(e, USER_DATA, TAG);
    CGEventSetFlags(e, FLAGS.with(Cell::get));
    CGEventPost(SESSION, e);
    CFRelease(e);
    true
}
fn show_shield(edge: Point) -> bool {
    // The Core Graphics integration test runs outside AppKit's main thread.
    #[cfg(test)]
    if objc2::MainThreadMarker::new().is_none() {
        return true;
    }
    let Some(shield) = Surface::parking(edge.x, edge.y) else {
        return false;
    };
    SHIELD.with(|s| s.replace(Some(shield)));
    true
}
fn close_shield() {
    if let Some(shield) = SHIELD.with(RefCell::take) {
        shield.end_parking();
    }
}
pub fn apply(op: Effect) -> bool {
    unsafe {
        match op {
            Effect::Send(..) => unreachable!(),
            Effect::Park(p) => {
                // The second Park at takeover changes only the wake point.
                if let Some(mut state) = PARKED.with(Cell::get) {
                    state.wake = p;
                    PARKED.with(|v| v.set(Some(state)));
                    return true;
                }
                let Some(edge) = parking_point(&screens(), cursor().y) else {
                    return false;
                };
                if !HIDDEN.with(Cell::get) {
                    if CGDisplayHideCursor(CGMainDisplayID()) != 0 {
                        return false;
                    }
                    HIDDEN.with(|v| v.set(true));
                }
                if CGWarpMouseCursorPosition(ns(edge)) != 0 {
                    apply(Effect::Unpark);
                    return false;
                }
                PARKED.with(|v| {
                    v.set(Some(Parking {
                        anchor: edge,
                        wake: p,
                    }))
                });
                if !show_shield(edge) {
                    apply(Effect::Unpark);
                    return false;
                }
                LOCATION.with(|l| l.set(None));
                true
            }
            Effect::Unpark => {
                PIN_REQUEST.set(false);
                LAST_PIN.set(None);
                let restored = PARKED
                    .with(Cell::take)
                    .is_none_or(|p| CGWarpMouseCursorPosition(ns(p.wake)) == 0);
                close_shield();
                if HIDDEN.with(Cell::get) {
                    if CGDisplayShowCursor(CGMainDisplayID()) != 0 {
                        return false;
                    }
                    HIDDEN.with(|v| v.set(false));
                }
                restored
            }
            Effect::Warp(p) => {
                if CGWarpMouseCursorPosition(ns(p)) != 0 {
                    return false;
                }
                PARKED.with(|v| v.set(None));
                LOCATION.with(|l| l.set(Some(p)));
                true
            }
            Effect::Move(p) => {
                let old = LOCATION.with(|l| l.replace(Some(p)));
                let (t, b) = match BUTTONS.with(Cell::get).trailing_zeros() {
                    0 => (6, 0),
                    1 => (7, 1),
                    2..=4 => (27, 2),
                    _ => (5, 0),
                };
                let e = CGEventCreateMouseEvent(null(), t, ns(p), b);
                if !e.is_null() {
                    if let Some(o) = old {
                        CGEventSetIntegerValueField(e, 4, (p.x - o.x) as i64);
                        CGEventSetIntegerValueField(e, 5, (p.y - o.y) as i64)
                    }
                }
                post(e)
            }
            Effect::Press(Held::Key(scan), on) => {
                let Some(k) = keys::to_mac(scan) else {
                    return true;
                };
                let bit = modifier(k);
                FLAGS.with(|v| v.set(if on { v.get() | bit } else { v.get() & !bit }));
                post(CGEventCreateKeyboardEvent(null(), k, on))
            }
            Effect::Press(Held::Button(btn), down) => {
                let pos = LOCATION.with(Cell::get).unwrap_or_else(cursor);
                let t = match btn {
                    0 => 1,
                    1 => 3,
                    _ => 25,
                } + if down { 0 } else { 1 };
                let e = CGEventCreateMouseEvent(null(), t, ns(pos), btn as u32);
                if e.is_null() {
                    return false;
                }
                let count = LAST.with(|v| {
                    let prev = *v.borrow();
                    let n = prev
                        .filter(|(t, p, b, _)| {
                            *b == btn
                                && t.elapsed() < Duration::from_millis(450)
                                && p.x.abs_diff(pos.x) < 5
                                && p.y.abs_diff(pos.y) < 5
                        })
                        .map_or(1, |p| p.3 + down as i64);
                    if down {
                        *v.borrow_mut() = Some((Instant::now(), pos, btn, n))
                    }
                    n
                });
                CGEventSetIntegerValueField(e, 1, count);
                BUTTONS.with(|v| {
                    v.set(if down {
                        v.get() | (1 << btn)
                    } else {
                        v.get() & !(1 << btn)
                    })
                });
                post(e)
            }
            Effect::Scroll(x, y) => {
                let amount = |d: i16| (d as f64 / 3.).round() as i32;
                post(CGEventCreateScrollWheelEvent(
                    null(),
                    0,
                    2,
                    amount(y),
                    -amount(x),
                ))
            }
        }
    }
}
