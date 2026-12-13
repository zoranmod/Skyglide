//! The user's Login Items switch, following Skyshot's SMAppService integration.
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

fn service() -> Option<Retained<AnyObject>> {
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}
fn status(s: &AnyObject) -> isize {
    unsafe { msg_send![s, status] }
}
pub fn enabled() -> bool {
    service().is_some_and(|s| status(&s) == 1)
}
pub fn set(on: bool) -> Result<(), &'static str> {
    let s = service().ok_or("Open SkyGlide from Applications.")?;
    if on
        && !std::env::current_exe().is_ok_and(|p| {
            p.starts_with("/Applications")
                || std::env::var_os("HOME").is_some_and(|h| {
                    p.starts_with(std::path::PathBuf::from(h).join("Applications"))
                })
        })
    {
        return Err("Move SkyGlide to Applications first.");
    }
    let err = std::ptr::null_mut::<*mut AnyObject>();
    let ok: bool = unsafe {
        if on {
            msg_send![&*s, registerAndReturnError:err]
        } else {
            msg_send![&*s, unregisterAndReturnError:err]
        }
    };
    let state = status(&s);
    if on && state == 2 {
        unsafe {
            let _: () = msg_send![class!(SMAppService), openSystemSettingsLoginItems];
        }
        return Err("Allow SkyGlide in Login Items.");
    }
    if ok || (state == 1) == on {
        Ok(())
    } else {
        Err("Could not change Start at login.")
    }
}
