//! An open handle to another process, with the memory access patching needs.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::time::Duration;

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::Diagnostics::Debug::{
    FlushInstructionCache, IMAGE_FILE_DLL, IMAGE_FILE_EXECUTABLE_IMAGE, ReadProcessMemory, WriteProcessMemory,
};
use windows_sys::Win32::System::Memory::{
    MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, VirtualProtectEx, VirtualQueryEx,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE, QueryFullProcessImageNameW,
    TerminateProcess, WaitForInputIdle, WaitForSingleObject,
};

use crate::patch::{Memory, PatchError};

const SYNCHRONIZE: u32 = 0x0010_0000;
const ACCESS: u32 = PROCESS_VM_READ
    | PROCESS_VM_WRITE
    | PROCESS_VM_OPERATION
    | PROCESS_QUERY_INFORMATION
    | PROCESS_TERMINATE
    | SYNCHRONIZE;

pub struct RemoteProcess {
    handle: OwnedHandle,
    pid: u32,
}

impl RemoteProcess {
    pub fn open(pid: u32) -> io::Result<Self> {
        // SAFETY: OpenProcess has no preconditions; a null result is checked before use.
        let raw = unsafe { OpenProcess(ACCESS, 0, pid) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: `raw` is a valid process handle we own from here on.
        Ok(Self {
            handle: unsafe { OwnedHandle::from_raw_handle(raw) },
            pid,
        })
    }

    pub(super) fn from_owned(handle: OwnedHandle, pid: u32) -> Self {
        Self { handle, pid }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Base address of the executable image. A suspended process has no module list yet, so this walks
    /// the address space instead.
    pub fn image_base(&self) -> io::Result<u64> {
        let mut system: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: `system` is a valid out pointer.
        unsafe { GetSystemInfo(&mut system) };
        let mut address = system.lpMinimumApplicationAddress as u64;
        let maximum = system.lpMaximumApplicationAddress as u64;
        while address < maximum {
            let mut region: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: `region` is a valid out buffer of the size passed.
            let written = unsafe {
                VirtualQueryEx(
                    self.raw(),
                    address as *const c_void,
                    &mut region,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if written == 0 {
                break;
            }

            let base = region.BaseAddress as u64;
            if region.Type == MEM_IMAGE
                && region.BaseAddress == region.AllocationBase
                && region.Protect & PAGE_GUARD == 0
                && self.is_executable_image(base)
            {
                return Ok(base);
            }

            address = base + region.RegionSize as u64;
        }

        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no executable image in the process",
        ))
    }

    pub fn wait_for_input_idle(&self, timeout: Duration) -> bool {
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the handle is a valid process handle.
        unsafe { WaitForInputIdle(self.raw(), millis) == 0 }
    }

    pub fn has_exited(&self) -> bool {
        // SAFETY: the handle is a valid process handle opened with SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.raw(), 0) == WAIT_OBJECT_0 }
    }

    pub fn terminate(&self) {
        // SAFETY: the handle is a valid process handle opened with PROCESS_TERMINATE.
        unsafe { TerminateProcess(self.raw(), 1) };
    }

    pub fn executable(&self) -> io::Result<PathBuf> {
        image_name(self.raw())
    }

    fn raw(&self) -> *mut c_void {
        self.handle.as_raw_handle()
    }

    /// An `.exe`, not a DLL: both carry IMAGE_FILE_EXECUTABLE_IMAGE, only DLLs carry IMAGE_FILE_DLL.
    fn is_executable_image(&self, base: u64) -> bool {
        let Ok(dos) = self.read(base, 0x40) else {
            return false;
        };
        if &dos[0..2] != b"MZ" {
            return false;
        }

        let nt = base
            + u64::from(u32::from_le_bytes(
                dos[0x3C..0x40].try_into().expect("four bytes"),
            ));
        let Ok(headers) = self.read(nt, 24) else {
            return false;
        };
        let characteristics = u16::from_le_bytes([headers[22], headers[23]]);
        &headers[0..4] == b"PE\0\0"
            && characteristics & IMAGE_FILE_EXECUTABLE_IMAGE != 0
            && characteristics & IMAGE_FILE_DLL == 0
    }
}

impl Memory for RemoteProcess {
    fn read(&self, address: u64, len: usize) -> Result<Vec<u8>, PatchError> {
        let mut buffer = vec![0u8; len];
        let mut read = 0usize;
        // SAFETY: `buffer` has room for `len` bytes and `read` is a valid out pointer.
        let ok = unsafe {
            ReadProcessMemory(
                self.raw(),
                address as *const c_void,
                buffer.as_mut_ptr().cast(),
                len,
                &mut read,
            )
        };
        if ok == 0 || read != len {
            return Err(PatchError::Read { address });
        }

        Ok(buffer)
    }

    /// Client sections such as `.rdata` and `.text` are not writable, so protection is lifted for the
    /// write and restored after it.
    fn write(&self, address: u64, bytes: &[u8]) -> Result<(), PatchError> {
        let target = address as *mut c_void;
        let mut old = 0u32;
        // SAFETY: plain FFI calls on a valid handle with valid out pointers; the remote address is checked
        // by the system, not dereferenced here.
        unsafe {
            if VirtualProtectEx(self.raw(), target, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                return Err(PatchError::Write { address });
            }

            let mut written = 0usize;
            let ok = WriteProcessMemory(
                self.raw(),
                target,
                bytes.as_ptr().cast(),
                bytes.len(),
                &mut written,
            );
            let mut ignored = 0u32;
            VirtualProtectEx(self.raw(), target, bytes.len(), old, &mut ignored);
            FlushInstructionCache(self.raw(), target, bytes.len());
            if ok == 0 || written != bytes.len() {
                return Err(PatchError::Write { address });
            }
        }

        Ok(())
    }
}

/// Full path of a process's executable, with only the rights needed to ask for it.
pub(super) fn executable_of(pid: u32) -> io::Result<PathBuf> {
    // SAFETY: OpenProcess has no preconditions; a null result is checked before use.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `raw` is a valid handle we own from here on.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    image_name(handle.as_raw_handle())
}

fn image_name(handle: *mut c_void) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 32_768];
    let mut len = buffer.len() as u32;
    // SAFETY: `buffer` holds `len` UTF-16 units and `len` is a valid in/out pointer.
    let ok = unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize])))
}
