//! Win32 calls: processes, windows, registry.

mod launch;
mod process;
pub mod registry;
mod version;
mod windows;

pub use launch::{Suspended, launch_suspended};
pub use process::RemoteProcess;
pub use version::file_version;
pub use windows::{ClientWindow, client_windows, set_title};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Memory;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    static READ_ONLY: [u8; 8] = *b"original";

    fn wait_for_exit(process: &RemoteProcess) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if process.has_exited() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn opens_own_process_and_reads_its_image() {
        let process = RemoteProcess::open(std::process::id()).unwrap();
        let base = process.image_base().unwrap();
        assert_eq!(process.read(base, 2).unwrap(), b"MZ");
        assert_eq!(process.executable().unwrap(), std::env::current_exe().unwrap());
    }

    #[test]
    fn write_changes_a_read_only_page() {
        let process = RemoteProcess::open(std::process::id()).unwrap();
        let address = READ_ONLY.as_ptr() as u64;
        process.write(address, b"patched!").unwrap();
        assert_eq!(process.read(address, 8).unwrap(), b"patched!");
    }

    #[test]
    fn launch_suspended_and_resume() {
        let cmd = PathBuf::from(std::env::var_os("ComSpec").unwrap());
        let suspended = launch_suspended(&cmd, "/c exit 0").unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(!suspended.process.has_exited());
        let process = suspended.resume();
        assert!(wait_for_exit(&process));
    }

    #[test]
    fn launch_missing_exe_fails() {
        let missing = std::env::temp_dir()
            .join("fire-ip-changer-missing")
            .join("Tibia.exe");
        let error = launch_suspended(&missing, "").err().unwrap();
        assert!(matches!(error.kind(), std::io::ErrorKind::NotFound), "{error:?}");
    }

    #[test]
    fn no_tibia_window_belongs_to_this_process() {
        assert!(
            client_windows()
                .iter()
                .all(|window| window.pid != std::process::id())
        );
    }
}
