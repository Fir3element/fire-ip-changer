//! Starting a client suspended, so it can be patched before any of its code runs.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;

use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CreateProcessW, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW,
};

use super::process::RemoteProcess;

/// A client that has been created but has not run yet.
pub struct Suspended {
    pub process: RemoteProcess,
    thread: OwnedHandle,
}

impl Suspended {
    pub fn resume(self) -> RemoteProcess {
        // SAFETY: the thread handle is valid and owned by `self`.
        unsafe { ResumeThread(self.thread.as_raw_handle()) };
        self.process
    }
}

/// Starts `exe` suspended, in its own folder (clients load their data files from the working directory).
pub fn launch_suspended(exe: &Path, arguments: &str) -> io::Result<Suspended> {
    if !exe.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} was not found", exe.display()),
        ));
    }

    let application = wide(exe.as_os_str());
    let command = format!("\"{}\" {}", exe.display(), arguments);
    let mut command_line = wide(OsStr::new(command.trim_end()));
    let directory = exe.parent().map(|dir| wide(dir.as_os_str()));
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: every string is NUL-terminated UTF-16 that outlives the call; `command_line` is mutable as
    // CreateProcessW requires; the out structures are valid.
    let ok = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_SUSPENDED,
            std::ptr::null(),
            directory.as_ref().map_or(std::ptr::null(), |dir| dir.as_ptr()),
            &startup,
            &mut info,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: CreateProcessW succeeded, so both handles are valid and now owned here.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(info.hProcess),
            OwnedHandle::from_raw_handle(info.hThread),
        )
    };
    Ok(Suspended {
        process: RemoteProcess::from_owned(process, info.dwProcessId),
        thread,
    })
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}
