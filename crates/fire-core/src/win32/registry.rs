//! The two registry entries the app manages, both under the current user: the startup entry and the
//! `otserv://` URL protocol.

use std::io;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};

/// Startup entry names; the portable copy has its own.
const RUN_VALUE: &str = "Fire IP Changer";
const PORTABLE_RUN_VALUE: &str = "Fire IP Changer (portable)";

/// Commands written by other apps may be `REG_EXPAND_SZ`; they are read as written, without expanding.
const STRING_TYPES: u32 = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;

/// Where the entries live, relative to `HKEY_CURRENT_USER`. Tests point these at a scratch key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    pub run: String,
    pub run_value: String,
    pub classes: String,
}

impl Keys {
    pub fn real() -> Self {
        Self {
            run: r"Software\Microsoft\Windows\CurrentVersion\Run".to_owned(),
            run_value: RUN_VALUE.to_owned(),
            classes: r"Software\Classes".to_owned(),
        }
    }

    /// The same keys for a portable copy, which has its own startup entry.
    pub fn portable(self) -> Self {
        Self {
            run_value: PORTABLE_RUN_VALUE.to_owned(),
            ..self
        }
    }

    fn otserv(&self) -> String {
        format!(r"{}\otserv", self.classes)
    }

    fn otserv_command(&self) -> String {
        format!(r"{}\otserv\shell\open\command", self.classes)
    }
}

/// Who opens `otserv://` links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtservOwner {
    Nobody,
    Us,
    Other(PathBuf),
}

pub fn run_at_startup(keys: &Keys, exe: &Path) -> io::Result<bool> {
    Ok(read_string(&keys.run, &keys.run_value)?.is_some_and(|command| same_exe(&command, exe)))
}

pub fn set_run_at_startup(keys: &Keys, exe: &Path, on: bool) -> io::Result<()> {
    if on {
        write_string(
            &keys.run,
            &keys.run_value,
            &format!("\"{}\" --tray", exe.display()),
        )
    } else {
        delete_value(&keys.run, &keys.run_value)
    }
}

pub fn otserv_owner(keys: &Keys, exe: &Path) -> io::Result<OtservOwner> {
    Ok(match read_string(&keys.otserv_command(), "")? {
        None => OtservOwner::Nobody,
        Some(command) if same_exe(&command, exe) => OtservOwner::Us,
        Some(command) => OtservOwner::Other(command_exe(&command)),
    })
}

pub fn register_otserv(keys: &Keys, exe: &Path) -> io::Result<()> {
    write_string(&keys.otserv(), "", "URL:OTServ Protocol")?;
    write_string(&keys.otserv(), "URL Protocol", "")?;
    write_string(
        &keys.otserv_command(),
        "",
        &format!("\"{}\" --link \"%1\"", exe.display()),
    )
}

/// Removes the protocol if this app owns it.
pub fn unregister_otserv(keys: &Keys, exe: &Path) -> io::Result<()> {
    match otserv_owner(keys, exe)? {
        OtservOwner::Us => delete_tree(&keys.otserv()),
        OtservOwner::Nobody => Ok(()),
        OtservOwner::Other(_) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "otserv:// links belong to another app",
        )),
    }
}

/// Deletes `key` and everything under it.
pub fn delete_tree(key: &str) -> io::Result<()> {
    let key = wide(key);
    // SAFETY: `key` is NUL-terminated.
    status(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) }, true)
}

/// The executable a shell command starts: the quoted first token, or everything up to the first space.
fn command_exe(command: &str) -> PathBuf {
    let command = command.trim();
    let exe = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => command.split(' ').next().unwrap_or_default(),
    };
    PathBuf::from(exe)
}

fn same_exe(command: &str, exe: &Path) -> bool {
    command_exe(command)
        .to_string_lossy()
        .eq_ignore_ascii_case(&exe.to_string_lossy())
}

fn read_string(key: &str, value: &str) -> io::Result<Option<String>> {
    let (key, value) = (wide(key), wide(value));
    let mut size = 0u32;
    // SAFETY: strings are NUL-terminated; a null buffer asks for the size.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            STRING_TYPES,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }

    status(result, false)?;
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `buffer` holds `size` bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            STRING_TYPES,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status(result, false)?;
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Ok(Some(String::from_utf16_lossy(&buffer[..len])))
}

fn write_string(key: &str, value: &str, data: &str) -> io::Result<()> {
    let (key, value, data) = (wide(key), wide(value), wide(data));
    // SAFETY: strings are NUL-terminated and `data` is passed with its byte length including the NUL.
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    status(result, false)
}

fn delete_value(key: &str, value: &str) -> io::Result<()> {
    let (key, value) = (wide(key), wide(value));
    // SAFETY: strings are NUL-terminated.
    status(
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) },
        true,
    )
}

/// Turns a registry status code into a result; a missing key or value is fine when `missing_ok`.
fn status(code: u32, missing_ok: bool) -> io::Result<()> {
    match code {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if missing_ok => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch area under `Software\Fire IP Changer Tests`, deleted when dropped.
    struct Scratch {
        root: String,
        keys: Keys,
    }

    impl Scratch {
        fn new(name: &str) -> Self {
            let root = format!(r"Software\Fire IP Changer Tests\{name}");
            let keys = Keys {
                run: format!(r"{root}\Run"),
                run_value: RUN_VALUE.to_owned(),
                classes: format!(r"{root}\Classes"),
            };
            let _ = delete_tree(&root);
            Self { root, keys }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = delete_tree(&self.root);
            // The shared parent goes once the last test using it is done (RegDeleteKeyW refuses while
            // another test's key is still under it).
            let parent = wide(r"Software\Fire IP Changer Tests");
            // SAFETY: `parent` is NUL-terminated.
            unsafe {
                windows_sys::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, parent.as_ptr())
            };
        }
    }

    #[test]
    fn run_entry_round_trip() {
        let scratch = Scratch::new("run");
        let exe = Path::new(r"C:\Apps\Fire IP Changer\fire-ip-changer.exe");
        assert!(!run_at_startup(&scratch.keys, exe).unwrap());
        set_run_at_startup(&scratch.keys, exe, true).unwrap();
        assert!(run_at_startup(&scratch.keys, exe).unwrap());
        assert_eq!(
            read_string(&scratch.keys.run, &scratch.keys.run_value)
                .unwrap()
                .unwrap(),
            format!("\"{}\" --tray", exe.display())
        );
        set_run_at_startup(&scratch.keys, exe, false).unwrap();
        assert!(!run_at_startup(&scratch.keys, exe).unwrap());
        set_run_at_startup(&scratch.keys, exe, false).unwrap();
    }

    #[test]
    fn separate_portable_run_entry() {
        let scratch = Scratch::new("run-portable");
        let portable_keys = scratch.keys.clone().portable();
        let installed = Path::new(r"C:\Apps\Fire IP Changer\fire-ip-changer.exe");
        let portable = Path::new(r"E:\Fire\fire-ip-changer.exe");
        set_run_at_startup(&scratch.keys, installed, true).unwrap();
        set_run_at_startup(&portable_keys, portable, true).unwrap();
        assert!(run_at_startup(&scratch.keys, installed).unwrap());
        assert!(run_at_startup(&portable_keys, portable).unwrap());
        set_run_at_startup(&portable_keys, portable, false).unwrap();
        assert!(run_at_startup(&scratch.keys, installed).unwrap());
        assert!(!run_at_startup(&portable_keys, portable).unwrap());
    }

    #[test]
    fn expandable_commands_of_other_apps_are_recognized() {
        let scratch = Scratch::new("otserv-expand");
        let exe = Path::new(r"C:\Apps\fire-ip-changer.exe");
        let key = wide(&scratch.keys.otserv_command());
        let data = wide(r#""%ProgramFiles%\Other\changer.exe" "%1""#);
        // SAFETY: strings are NUL-terminated; the size includes the NUL.
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                wide("").as_ptr(),
                windows_sys::Win32::System::Registry::REG_EXPAND_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        assert_eq!(result, ERROR_SUCCESS);
        assert_eq!(
            otserv_owner(&scratch.keys, exe).unwrap(),
            OtservOwner::Other(PathBuf::from(r"%ProgramFiles%\Other\changer.exe"))
        );
    }

    #[test]
    fn otserv_owner_states() {
        let scratch = Scratch::new("otserv");
        let exe = Path::new(r"C:\Apps\fire-ip-changer.exe");
        let other = Path::new(r"D:\Tibia\ipchanger.exe");
        assert_eq!(otserv_owner(&scratch.keys, exe).unwrap(), OtservOwner::Nobody);
        register_otserv(&scratch.keys, exe).unwrap();
        assert_eq!(otserv_owner(&scratch.keys, exe).unwrap(), OtservOwner::Us);
        assert_eq!(
            read_string(&scratch.keys.otserv_command(), "").unwrap().unwrap(),
            format!("\"{}\" --link \"%1\"", exe.display())
        );

        write_string(
            &scratch.keys.otserv_command(),
            "",
            &format!("\"{}\" \"/otserv=%1\"", other.display()),
        )
        .unwrap();
        assert_eq!(
            otserv_owner(&scratch.keys, exe).unwrap(),
            OtservOwner::Other(other.to_path_buf())
        );
        assert!(unregister_otserv(&scratch.keys, exe).is_err());
        assert_eq!(
            otserv_owner(&scratch.keys, exe).unwrap(),
            OtservOwner::Other(other.to_path_buf())
        );

        register_otserv(&scratch.keys, exe).unwrap();
        unregister_otserv(&scratch.keys, exe).unwrap();
        assert_eq!(otserv_owner(&scratch.keys, exe).unwrap(), OtservOwner::Nobody);
    }
}
