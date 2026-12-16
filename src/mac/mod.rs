mod ffi;
mod input;
pub mod login;
mod surface;
pub mod text;
use crate::{
    app::{Action, App, Command, InputStatus},
    config::Settings,
    name_field::Edit,
    ui::{self, anim, Panel},
};
use ffi::*;
pub use input::{apply, check_input};
use objc2::{
    class, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, NSObject},
    sel, MainThreadMarker, MainThreadOnly,
};
use objc2_foundation::{NSRect, NSString};
use std::{
    cell::RefCell,
    ffi::c_void,
    ptr::{self, null},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use surface::{Ev, Kind, Surface};
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}
extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}
static POSTED: AtomicBool = AtomicBool::new(false);

pub fn wake() {
    extern "C" fn pump(_: *mut c_void) {
        POSTED.store(false, Ordering::Release);
        with_host(|h| h.tick());
    }
    if !POSTED.swap(true, Ordering::AcqRel) {
        unsafe {
            dispatch_async_f(
                ptr::addr_of!(_dispatch_main_q).cast(),
                ptr::null_mut(),
                pump,
            )
        }
    }
}
pub fn name() -> String {
    unsafe {
        let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
        let s: Retained<NSString> = msg_send![&*info, hostName];
        s.to_string().trim_end_matches(".local").to_string()
    }
}
pub fn error(message: &str) {
    unsafe {
        let alert: Retained<AnyObject> = msg_send![class!(NSAlert), new];
        let _: () = msg_send![&*alert,setMessageText:&*NSString::from_str(message)];
        let _: isize = msg_send![&*alert, runModal];
    }
}
pub fn activate_existing() {}
fn main_height() -> f64 {
    unsafe { CGDisplayBounds(CGMainDisplayID()).size.height }
}
fn reduce_motion() -> bool {
    unsafe {
        let ws: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![&*ws, accessibilityDisplayShouldReduceMotion]
    }
}
struct Host {
    app: App,
    item: Retained<AnyObject>,
    target: Retained<Target>,
    fly: Option<Fly>,
    pulse: Option<Pulse>,
    filament: Option<Pulse>,
    tap: Option<input::Tap>,
    lost: Option<Instant>,
    last_check: Option<Instant>,
    frames: Option<Retained<AnyObject>>,
    check_timer: Retained<AnyObject>,
    connected: bool,
    tip: String,
    status: ui::status::Status,
}
struct Pulse {
    surface: Surface,
    fx: ui::ripple::Ripple,
    animation: ui::ripple::Animation,
}
impl Pulse {
    fn new(animation: ui::ripple::Animation, kind: Kind) -> Option<Self> {
        if reduce_motion() {
            return None;
        }
        use ui::ripple::Ripple;
        let fx = animation.surface(Ripple::mac(animation.cue));
        let (x, y) = fx.origin(fx.w / 2, fx.h / 2);
        let surface = Surface::new_styled(
            kind,
            [x as f64, y as f64, (fx.w / 2) as f64, (fx.h / 2) as f64],
            2.,
            surface::LEVEL_FLOAT,
            false,
            false,
            surface::NONACTIVATING,
        )?;
        unsafe {
            let _: () = msg_send![&*surface.win,setIgnoresMouseEvents:true];
        }
        surface.show(false);
        Some(Self {
            surface,
            fx,
            animation,
        })
    }
    fn frame(&mut self, engine: &crate::engine::Engine) -> bool {
        if self.animation.restful_frame_pending(engine) {
            return true;
        }
        let previous = self.fx.origin(self.fx.w / 2, self.fx.h / 2);
        if !self
            .animation
            .frame(&mut self.fx, &mut self.surface.buf, engine)
        {
            return false;
        }
        if previous != self.fx.origin(self.fx.w / 2, self.fx.h / 2) {
            let (w, h) = (self.fx.w / 2, self.fx.h / 2);
            let (x, y) = self.fx.origin(w, h);
            self.surface.resize(x as f64, y as f64, w as f64, h as f64);
        }
        self.surface.invalidate(None);
        true
    }
}
impl Drop for Pulse {
    fn drop(&mut self) {
        self.surface.close()
    }
}
struct Fly {
    surface: Surface,
    panel: Panel,
    x: f64,
    left: f64,
    right: f64,
    y: f64,
}
thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
fn with_host<T>(f: impl FnOnce(&mut Host) -> T) -> Option<T> {
    HOST.with(|h| h.try_borrow_mut().ok()?.as_mut().map(f))
}
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SkyGlideDelegate"]
    struct Target;
    impl Target{
        #[unsafe(method(statusClicked:))]
        fn clicked(&self,_:Option<&AnyObject>){
            with_host(|h|{
                if h.fly.is_some(){h.close()}
                else if h.lost.take().is_none_or(|t|t.elapsed()>Duration::from_millis(260)){h.show()}
            });
        }
        #[unsafe(method(check:))]
        fn check(&self,_:Option<&AnyObject>){
            with_host(|h| {
                crate::update::rollback::started();
                if !input::hold_cursor() {
                    h.app.stop();
                }
                h.tick();
            });
        }
        #[unsafe(method(frame:))]
        fn frame(&self,_:Option<&AnyObject>){with_host(|h|h.paint());}
        #[unsafe(method(applicationWillTerminate:))]
        fn terminating(&self,_:Option<&AnyObject>){with_host(|h|h.app.stop());}
    }
);
fn schedule(t: &Target, secs: f64, action: objc2::runtime::Sel) -> Retained<AnyObject> {
    unsafe {
        let timer: Retained<AnyObject> = msg_send![class!(NSTimer),timerWithTimeInterval:secs,target:t,selector:action,userInfo:null::<AnyObject>(),repeats:true];
        let run: Retained<AnyObject> = msg_send![class!(NSRunLoop), mainRunLoop];
        let _: () =
            msg_send![&*run,addTimer:&*timer,forMode:objc2_foundation::NSRunLoopCommonModes];
        timer
    }
}
impl Host {
    fn badge(&mut self, changed: bool) {
        let tip = self.app.tip();
        if !changed && self.tip == tip {
            return;
        }
        self.tip = tip;
        unsafe {
            let b: Retained<AnyObject> = msg_send![&*self.item, button];
            let _: () = msg_send![&*b,setToolTip:&*NSString::from_str(&self.tip)];
            let mut pix = tiny_skia::Pixmap::new(54, 54).unwrap();
            self.status.paint(&mut pix.as_mut());
            if let Some(img) = surface::image(pix.data(), 54, 54, 3.) {
                let _: () = msg_send![&*img,setTemplate:false];
                let _: () = msg_send![&*b,setImage:&*img];
            }
        }
    }
    fn tick(&mut self) {
        if !input::check_pending() {
            self.app.stop();
        }
        self.refresh_input();
        if !self.app.open && self.fly.is_some() {
            self.close();
        }
        self.app.tick(|| {
            if self.fly.as_ref().is_some_and(|f| f.panel.pressed.is_some()) {
                return false;
            }
            if let Some(f) = self.fly.take() {
                f.surface.close();
            }
            true
        });
        let connected = self.app.needs_input();
        if connected != self.connected {
            self.connected = connected;
            unsafe {
                let _: () = msg_send![&*self.check_timer, invalidate];
            }
            self.check_timer = schedule(
                &self.target,
                if connected { 0.075 } else { 0.5 },
                sel!(check:),
            );
        }
        let changed = self.status.update(&self.app, || !reduce_motion());
        if let Some(animation) = ui::ripple::Animation::next(
            &mut self.app.engine,
            self.pulse.as_ref().map(|p| &p.animation),
        ) {
            let companion = animation.companion();
            self.pulse = Pulse::new(animation, Kind::Ripple);
            self.filament = companion.and_then(|a| Pulse::new(a, Kind::Filament));
            self.paint();
        }
        if changed || self.app.dirty {
            self.badge(changed)
        }
        if self.app.dirty {
            if let Some(f) = &mut self.fly {
                f.panel.sync(&self.app);
                self.paint()
            }
            self.app.dirty = false;
        }
    }
    fn refresh_input(&mut self) {
        if self.app.needs_input() {
            if self
                .last_check
                .is_none_or(|p| p.elapsed() >= Duration::from_millis(950))
            {
                self.last_check = Some(Instant::now());
                let screens = input::screens();
                if screens.0 != self.app.engine.screens.0 {
                    self.app.stop();
                    self.app.engine.screens = screens
                }
                let posting = input::can_post();
                if !posting || !self.tap.as_ref().is_some_and(input::Tap::active) {
                    if self.app.input == InputStatus::Ready {
                        self.app.set_input(InputStatus::Idle);
                    }
                    self.tap = None;
                    if posting {
                        self.tap = input::Tap::new().filter(input::Tap::active);
                    }
                }
                self.app
                    .set_input(input::status(posting, self.tap.is_some()));
            }
        } else if self.last_check.is_some() || self.app.input != InputStatus::Idle {
            self.app.set_input(InputStatus::Idle);
            self.tap = None;
            self.last_check = None
        }
    }
    fn paint(&mut self) {
        for slot in [&mut self.pulse, &mut self.filament] {
            if slot.as_mut().is_some_and(|p| !p.frame(&self.app.engine)) {
                *slot = None;
            }
        }
        let mut animating = self.pulse.is_some() || self.filament.is_some();
        if let Some(f) = &mut self.fly {
            let (w, h) = f.panel.size();
            if (w, h) != (f.surface.w, f.surface.h) {
                let scale = f.surface.scale;
                f.x = (f.right - w as f64 / scale).max(f.left);
                f.surface
                    .resize(f.x, f.y, w as f64 / scale, h as f64 / scale)
            }
            // Solid theme fill. SkyGlide has no screen-recording permission.
            f.panel.paint(&mut f.surface.buf, None);
            f.surface.invalidate(None);
            animating |= f.panel.animating();
        }
        if animating && self.frames.is_none() {
            self.frames = Some(schedule(&self.target, 1. / 60., sel!(frame:)))
        }
        if !animating {
            if let Some(t) = self.frames.take() {
                unsafe {
                    let _: () = msg_send![&*t, invalidate];
                }
            }
        }
    }
    fn show(&mut self) {
        anim::set_reduced(reduce_motion());
        self.app.show();
        // Refresh before building the panel after a trip to System Settings.
        self.last_check = None;
        self.refresh_input();
        let (x, y, k, left) = unsafe {
            let button: Retained<AnyObject> = msg_send![&*self.item, button];
            let win: Option<Retained<AnyObject>> = msg_send![&*button, window];
            let mut x = input::cursor().x as f64;
            let mut y = 28.;
            let mut k = 2.;
            if let Some(win) = win {
                let r: NSRect = msg_send![&*win, frame];
                x = r.origin.x + r.size.width / 2.;
                y = main_height() - r.origin.y;
                k = msg_send![&*win, backingScaleFactor];
            }
            let d = self
                .app
                .engine
                .screens
                .0
                .iter()
                .find(|r| {
                    x >= r.x as f64
                        && x < (r.x + r.w) as f64
                        && y >= r.y as f64
                        && y < (r.y + r.h) as f64
                })
                .unwrap_or(&self.app.engine.screens.0[0]);
            let width = ui::panel_width(&self.app) as f64;
            let x = (x - width / 2.)
                .min((d.x + d.w) as f64 - width - 8.)
                .max(d.x as f64 + 8.);
            (
                x - ui::M as f64,
                y + 6. - ui::M as f64,
                k,
                d.x as f64 + 8. - ui::M as f64,
            )
        };
        let panel = Panel::new(&self.app, k as f32);
        let (w, h) = panel.size();
        let Some(surface) = Surface::new(
            Kind::Panel,
            [x, y, w as f64 / k, h as f64 / k],
            k,
            surface::LEVEL_FLOAT,
            true,
            false,
        ) else {
            self.app.close();
            return;
        };
        self.fly = Some(Fly {
            panel,
            surface,
            left,
            right: x + w as f64 / k,
            x,
            y,
        });
        self.paint();
        if let Some(f) = &self.fly {
            f.surface.appear(true);
            f.surface.invalidate(None)
        }
    }
    fn close(&mut self) {
        self.app.close();
        if let Some(f) = self.fly.take() {
            f.surface.close()
        }
        self.paint()
    }
    fn click(&mut self, a: Action) {
        match self.app.click(a, input::cursor()) {
            Command::Permissions { permission, prompt } => {
                self.close();
                if self.app.needs_input() {
                    input::request(permission, prompt);
                    self.last_check = None;
                    self.tick();
                }
            }
            Command::Close => self.close(),
            Command::Quit => unsafe {
                self.close();
                let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![&*app,terminate:null::<AnyObject>()];
            },
            _ => self.tick(),
        }
    }
}
fn dispatch(kind: Kind, e: Ev) {
    if kind == Kind::Parking {
        return;
    }
    with_host(|h| {
        if matches!(kind, Kind::Ripple | Kind::Filament) {
            let slot = if kind == Kind::Ripple {
                &h.pulse
            } else {
                &h.filament
            };
            if let (Some(pulse), Ev::Draw(rect)) = (slot, e) {
                pulse.surface.blit(rect)
            }
            return;
        }
        let Some(f) = h.fly.as_mut() else { return };
        match e {
            Ev::Draw(r) => f.surface.blit(r),
            Ev::MouseMove(x, y) => {
                if f.panel.motion(x, y) {
                    h.paint()
                }
            }
            Ev::MouseDown(x, y) => {
                if !f.panel.inside(x, y) {
                    h.close()
                } else if f.panel.name_click(&mut h.app, x, y) {
                    h.tick()
                } else {
                    f.panel.down(x, y)
                }
            }
            Ev::RightDown(x, y) => {
                f.panel.right_down(x, y);
            }
            // Control-click starts as a secondary click but ends with mouseUp.
            Ev::RightUp(x, y) | Ev::MouseUp(x, y)
                if matches!(f.panel.pressed, Some(Action::TogglePause(_))) =>
            {
                if let Some(a) = f.panel.right_up(x, y) {
                    h.click(a)
                }
            }
            Ev::MouseUp(x, y) => {
                if let Some(a) = f.panel.up(x, y) {
                    h.click(a)
                } else {
                    h.paint()
                }
            }
            Ev::Exited => {
                if f.panel.point(None) {
                    h.paint()
                }
            }
            Ev::ResignKey => {
                h.lost = Some(Instant::now());
                h.close()
            }
            Ev::Key(k) if h.app.editing_name() => {
                let edit = match k.code {
                    53 => {
                        h.click(Action::Cancel);
                        return;
                    }
                    36 | 76 => {
                        h.click(Action::SaveName);
                        return;
                    }
                    0 if k.cmd => Edit::All,
                    115 => Edit::Start,
                    119 => Edit::End,
                    123 if k.cmd => Edit::Start,
                    124 if k.cmd => Edit::End,
                    123 => Edit::Left,
                    124 => Edit::Right,
                    51 => Edit::Backspace,
                    117 => Edit::Delete,
                    _ if !k.cmd && !k.ctrl => Edit::Type(&k.chars),
                    _ => return,
                };
                h.app.edit_name(edit, k.shift);
                h.tick();
            }
            Ev::Key(k) => match k.code {
                53 if f.panel.cancel_drag() => h.paint(),
                125 | 126 if k.shift => {
                    if let Some(a) = f.panel.vertical(k.code == 126) {
                        h.click(a)
                    }
                }
                123 | 124 => {
                    if let Some(a) = f.panel.reorder(k.code == 124) {
                        h.click(a)
                    }
                }
                53 => {
                    if let Some(a) = f.panel.escape(&h.app) {
                        h.click(a)
                    } else {
                        h.close()
                    }
                }
                48 | 125 | 126 => {
                    f.panel.step(k.shift || k.code == 126);
                    h.paint()
                }
                36 | 49 => {
                    if let Some(a) = f.panel.hover {
                        h.click(a)
                    }
                }
                _ => {}
            },
            _ => {}
        }
    });
}
pub fn run(cfg: Settings) -> std::io::Result<()> {
    let mtm = MainThreadMarker::new().expect("AppKit must run on the main thread");
    unsafe {
        let ns: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![&*ns,setActivationPolicy:1isize];
        let t: Allocated<Target> = Target::alloc(mtm);
        let target: Retained<Target> = msg_send![t, init];
        let _: () = msg_send![&*ns,setDelegate:&*target];
        let bar: Retained<AnyObject> = msg_send![class!(NSStatusBar), systemStatusBar];
        let item: Retained<AnyObject> = msg_send![&*bar,statusItemWithLength:-2.0f64];
        let button: Retained<AnyObject> = msg_send![&*item, button];
        let _: () = msg_send![&*button,setTarget:&*target];
        let _: () = msg_send![&*button,setAction:sel!(statusClicked:)];
        let _: isize = msg_send![&*button,sendActionOn:(1usize<<2)|(1<<4)];
        let first = (cfg.row.len() == 1 && !login::enabled())
            || std::env::args_os()
                .nth(1)
                .is_some_and(|s| s == "--after-update");
        let app = App::new(cfg, input::screens(), true);
        let check_timer = schedule(&target, 0.5, sel!(check:));
        let mut h = Host {
            app,
            item,
            target,
            fly: None,
            pulse: None,
            filament: None,
            tap: None,
            lost: None,
            last_check: None,
            frames: None,
            check_timer,
            connected: false,
            tip: String::new(),
            status: Default::default(),
        };
        h.badge(true);
        HOST.with(|host| *host.borrow_mut() = Some(h));
        let _: () = msg_send![&*ns, finishLaunching];
        if first {
            with_host(|h| h.show());
        }
        let _: () = msg_send![&*ns, run];
        with_host(|h| {
            let _: () = msg_send![&*h.check_timer, invalidate];
        });
    }
    Ok(())
}
