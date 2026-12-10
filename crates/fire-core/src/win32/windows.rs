use std::path::PathBuf;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, SetWindowTextW,
};

use super::process::executable_of;

/// Window classes of the classic clients (and CipSoft's test client).
const CLIENT_CLASSES: [&str; 2] = ["TibiaClient", "TibiaTestClient"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientWindow {
    pub pid: u32,
    pub title: String,
    pub executable: PathBuf,
}

/// Visible client windows in Z order, so the one the user looked at last comes first.
pub fn client_windows() -> Vec<ClientWindow> {
    client_handles()
        .into_iter()
        .filter_map(|hwnd| {
            let pid = window_pid(hwnd);
            let executable = executable_of(pid).ok()?;
            Some(ClientWindow {
                pid,
                title: window_text(hwnd),
                executable,
            })
        })
        .collect()
}

/// Sets the title of `pid`'s client window, so the user can see which server it points at.
pub fn set_title(pid: u32, title: &str) {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    for hwnd in client_handles()
        .into_iter()
        .filter(|hwnd| window_pid(*hwnd) == pid)
    {
        // SAFETY: `hwnd` came from EnumWindows and `wide` is NUL-terminated.
        unsafe { SetWindowTextW(hwnd, wide.as_ptr()) };
    }
}

fn client_handles() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, context: LPARAM) -> i32 {
        // SAFETY: `context` is the address of the Vec passed to EnumWindows below, alive for the call.
        let handles = unsafe { &mut *(context as *mut Vec<HWND>) };
        handles.push(hwnd);
        1
    }

    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `handles`, which outlives the call.
    unsafe { EnumWindows(Some(collect), &mut handles as *mut Vec<HWND> as LPARAM) };
    handles
        .into_iter()
        .filter(|hwnd| is_client_window(*hwnd))
        .collect()
}

fn is_client_window(hwnd: HWND) -> bool {
    // SAFETY: `hwnd` came from EnumWindows; these calls only query it.
    let visible_and_unowned = unsafe { IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() };
    if !visible_and_unowned {
        return false;
    }

    let mut class = [0u16; 64];
    // SAFETY: `class` has room for the length passed.
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
    CLIENT_CLASSES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&class))
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn window_text(hwnd: HWND) -> String {
    // SAFETY: `hwnd` came from EnumWindows; the buffer has room for the length passed.
    unsafe {
        let len = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied])
    }
}
