use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};

/// `(major, minor, build)` of the file version, or `None` when the file has no version resource.
pub fn file_version(exe: &Path) -> Option<(u16, u16, u16)> {
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `path` is NUL-terminated; the handle out parameter may be null.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }

    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` has `size` bytes.
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }

    let root: Vec<u16> = "\\".encode_utf16().chain(std::iter::once(0)).collect();
    let mut info: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `data` holds the version block filled above; `info` will point inside it.
    if unsafe { VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) } == 0
        || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
    {
        return None;
    }

    // SAFETY: VerQueryValueW returned a pointer to a VS_FIXEDFILEINFO inside `data`, which is alive here.
    let fixed = unsafe { std::ptr::read_unaligned(info.cast::<VS_FIXEDFILEINFO>()) };
    let major = (fixed.dwFileVersionMS >> 16) as u16;
    let minor = (fixed.dwFileVersionMS & 0xFFFF) as u16;
    let build = (fixed.dwFileVersionLS >> 16) as u16;
    (major, minor, build)
        .ne(&(0, 0, 0))
        .then_some((major, minor, build))
}
