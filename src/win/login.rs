//! Per-user login preference. Only the explicit Settings switch writes it.
use crate::wide;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "SkyGlide";
const FAIL: &str = "Could not change Start at login.";

fn command() -> Option<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let exe = std::env::current_exe().ok()?;
    let v: Vec<u16> = std::iter::once(34)
        .chain(exe.as_os_str().encode_wide())
        .chain(wide("\" --login"))
        .collect();
    (v.len() <= 260).then_some(v)
}

pub fn enabled() -> bool {
    let Some(expected) = command() else {
        return false;
    };
    let mut data = [0u16; 260];
    let mut size = std::mem::size_of_val(&data) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide(NAME).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    code == 0 && data.get(..size as usize / 2) == Some(expected.as_slice())
}

pub fn set(on: bool) -> Result<(), &'static str> {
    let key = wide(RUN);
    let name = wide(NAME);
    let result = if on {
        let value = command().ok_or("Path too long for Start at login.")?;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        }
    } else if enabled() {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    } else {
        return Ok(());
    };
    if result == 0 && enabled() == on {
        Ok(())
    } else {
        Err(FAIL)
    }
}

#[test]
fn login_command_is_quoted_and_points_to_this_copy() {
    let value = String::from_utf16(&command().unwrap()).unwrap();
    assert_eq!(
        value,
        format!(
            "\"{}\" --login\0",
            std::env::current_exe().unwrap().display()
        )
    );
}
