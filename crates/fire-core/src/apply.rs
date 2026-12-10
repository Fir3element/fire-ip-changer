//! What the Launch and Apply buttons do: start or re-point a client and say what happened.

use std::io;
use std::path::Path;
use std::time::Duration;

use crate::address::{AddressError, ClientFamily, ServerAddress, parse_server};
use crate::client::{family_of, launch_arguments};
use crate::patch::{PatchError, classic, modern};
use crate::settings::{ClientEntry, Options};
use crate::win32::{RemoteProcess, client_windows, launch_suspended, set_title};

/// Classic clients fill their login records while starting up, so patching waits until the client is
/// ready for input. Ten seconds covers a cold start on slow disks.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);

/// What happened, worded for the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub pid: u32,
    pub message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error("The Tibia {version} executable was not found. Edit the client in Settings.")]
    ClientNotFound { version: String },
    #[error("The file chosen for Tibia {version} is not a Tibia client. Edit the client in Settings.")]
    NotATibiaClient { version: String },
    #[error("That Tibia {version} client is no longer running.")]
    ClientExited { version: String },
    #[error("Tibia 11+ can only change server at launch.")]
    ModernNeedsLaunch,
    #[error(
        "Could not open that Tibia client ({0}). If it runs as administrator, run Fire IP Changer as administrator too."
    )]
    Open(io::Error),
    #[error("Could not start Tibia: {0}")]
    Launch(io::Error),
    #[error(transparent)]
    Address(#[from] AddressError),
    #[error(transparent)]
    Patch(#[from] PatchError),
}

/// A classic client found running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningClient {
    pub pid: u32,
    /// The registered version whose executable it runs, if any.
    pub version: Option<String>,
    /// The server it points at, when Fire IP Changer set its title.
    pub server: Option<String>,
}

/// Starts a new client of `client`'s version, already pointed at `server`.
pub fn launch(
    client: &ClientEntry,
    server: &str,
    options: &Options,
    appdata: &Path,
) -> Result<Outcome, ApplyError> {
    let version = client.version.as_str();
    let family = family_of(&client.path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => ApplyError::ClientNotFound {
            version: version.to_owned(),
        },
        io::ErrorKind::InvalidData => ApplyError::NotATibiaClient {
            version: version.to_owned(),
        },
        _ => ApplyError::Launch(error),
    })?;
    match parse_server(server, family)? {
        ServerAddress::Classic { host, port } => {
            let arguments = launch_arguments(options, version, appdata);
            let suspended =
                launch_suspended(&client.path, &arguments).map_err(|e| launch_error(e, version))?;
            if let Ok(base) = suspended.process.image_base() {
                classic::disable_single_instance(&suspended.process, base);
            }
            let process = suspended.resume();
            process.wait_for_input_idle(STARTUP_TIMEOUT);
            let result = point_classic(&process, &host, port, None);
            or_terminate(
                &process,
                result.map_err(|error| exited_or(error, process.has_exited(), version)),
            )?;
            Ok(Outcome {
                pid: process.pid(),
                message: classic_launched(version, process.pid(), &host, port),
            })
        }
        ServerAddress::Modern { login_url } => {
            let suspended = launch_suspended(&client.path, "").map_err(|e| launch_error(e, version))?;
            or_terminate(&suspended.process, point_modern(&suspended.process, &login_url))?;
            let process = suspended.resume();
            Ok(Outcome {
                pid: process.pid(),
                message: modern_launched(version, process.pid(), &login_url),
            })
        }
    }
}

/// Points the running classic client `pid`, which must be running `client`'s executable, at `server`.
pub fn apply_to(pid: u32, client: &ClientEntry, server: &str) -> Result<Outcome, ApplyError> {
    let version = client.version.as_str();
    let exited = || ApplyError::ClientExited {
        version: version.to_owned(),
    };
    let process = RemoteProcess::open(pid).map_err(|error| match error.raw_os_error() {
        // ERROR_INVALID_PARAMETER: no process has that id any more.
        Some(87) => exited(),
        _ => ApplyError::Open(error),
    })?;
    if process.has_exited() {
        return Err(exited());
    }

    // A process id can be reused once a client closes; only patch the program the user registered.
    let exe = process.executable().map_err(ApplyError::Open)?;
    if !same_path(&exe, &client.path) {
        return Err(exited());
    }

    match family_of(&exe) {
        Ok(ClientFamily::Classic) => {}
        Ok(ClientFamily::Modern) => return Err(ApplyError::ModernNeedsLaunch),
        Err(_) => {
            return Err(ApplyError::NotATibiaClient {
                version: version.to_owned(),
            });
        }
    }

    let ServerAddress::Classic { host, port } = parse_server(server, ClientFamily::Classic)? else {
        unreachable!("a classic parse yields a classic address");
    };
    let previous = client_windows()
        .into_iter()
        .find(|window| window.pid == pid)
        .and_then(|window| server_from_title(&window.title))
        .and_then(|server| match parse_server(&server, ClientFamily::Classic) {
            Ok(ServerAddress::Classic { host, port }) => Some((host, port)),
            _ => None,
        });
    process.wait_for_input_idle(STARTUP_TIMEOUT);
    let previous = previous.as_ref().map(|(host, port)| (host.as_str(), *port));
    point_classic(&process, &host, port, previous)
        .map_err(|error| exited_or(error, process.has_exited(), version))?;
    Ok(Outcome {
        pid,
        message: classic_applied(version, pid, &host, port),
    })
}

/// Running classic clients, the one used last first.
pub fn running_clients(registered: &[ClientEntry]) -> Vec<RunningClient> {
    client_windows()
        .into_iter()
        .map(|window| RunningClient {
            pid: window.pid,
            version: version_for_executable(registered, &window.executable),
            server: server_from_title(&window.title),
        })
        .collect()
}

fn point_classic(
    process: &RemoteProcess,
    host: &str,
    port: u16,
    previous: Option<(&str, u16)>,
) -> Result<(), ApplyError> {
    let base = process.image_base().map_err(|_| PatchError::NotAnImage)?;
    classic::point_client(process, base, host, port, previous)?;
    set_title(process.pid(), &format!("{TITLE_PREFIX}{host}:{port}"));
    Ok(())
}

fn point_modern(process: &RemoteProcess, login_url: &str) -> Result<(), ApplyError> {
    let base = process.image_base().map_err(|_| PatchError::NotAnImage)?;
    modern::patch_login_urls(process, base, login_url)?;
    modern::patch_rsa_key(process, base)?;
    Ok(())
}

/// A client that was started but could not be patched would connect to CipSoft; close it instead.
fn or_terminate(process: &RemoteProcess, result: Result<(), ApplyError>) -> Result<(), ApplyError> {
    if result.is_err() {
        process.terminate();
    }
    result
}

/// Memory access fails once the client has closed; say that rather than "could not access memory".
fn exited_or(error: ApplyError, exited: bool, version: &str) -> ApplyError {
    match error {
        ApplyError::Patch(PatchError::Read { .. } | PatchError::Write { .. }) if exited => {
            ApplyError::ClientExited {
                version: version.to_owned(),
            }
        }
        other => other,
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    let normalize = |path: &Path| path.to_string_lossy().replace('/', "\\").to_lowercase();
    normalize(a) == normalize(b)
}

fn launch_error(error: io::Error, version: &str) -> ApplyError {
    if error.kind() == io::ErrorKind::NotFound {
        ApplyError::ClientNotFound {
            version: version.to_owned(),
        }
    } else {
        ApplyError::Launch(error)
    }
}

const TITLE_PREFIX: &str = "Tibia - ";

fn server_from_title(title: &str) -> Option<String> {
    title
        .strip_prefix(TITLE_PREFIX)
        .filter(|server| !server.is_empty())
        .map(str::to_owned)
}

fn version_for_executable(registered: &[ClientEntry], exe: &Path) -> Option<String> {
    registered
        .iter()
        .find(|client| same_path(&client.path, exe))
        .map(|client| client.version.clone())
}

fn classic_applied(version: &str, pid: u32, host: &str, port: u16) -> String {
    format!("Tibia {version} (PID {pid}) now uses {host}:{port}.")
}

fn classic_launched(version: &str, pid: u32, host: &str, port: u16) -> String {
    format!("Launched Tibia {version} (PID {pid}) on {host}:{port}.")
}

fn modern_launched(version: &str, pid: u32, login_url: &str) -> String {
    format!("Launched Tibia {version} (PID {pid}) with {login_url}.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entry(version: &str, path: &str) -> ClientEntry {
        ClientEntry {
            version: version.into(),
            path: PathBuf::from(path),
        }
    }

    #[test]
    fn server_from_title_reads_what_the_app_wrote() {
        assert_eq!(
            server_from_title("Tibia - 192.0.2.10:7171").as_deref(),
            Some("192.0.2.10:7171")
        );
        assert_eq!(server_from_title("Tibia"), None);
        assert_eq!(server_from_title("Tibia - "), None);
    }

    #[test]
    fn version_for_executable_ignores_case_and_separators() {
        let registered = [
            entry("8.60", r"D:\Tibia\8.60\Tibia.exe"),
            entry("10.98", r"D:\Tibia\10.98\Tibia.exe"),
        ];
        assert_eq!(
            version_for_executable(&registered, Path::new("d:/tibia/10.98/TIBIA.EXE")).as_deref(),
            Some("10.98")
        );
        assert_eq!(
            version_for_executable(&registered, Path::new(r"C:\Other\Tibia.exe")),
            None
        );
    }

    #[test]
    fn messages() {
        assert_eq!(
            ApplyError::ClientNotFound {
                version: "8.60".into()
            }
            .to_string(),
            "The Tibia 8.60 executable was not found. Edit the client in Settings."
        );
        assert_eq!(
            ApplyError::ClientExited {
                version: "8.60".into()
            }
            .to_string(),
            "That Tibia 8.60 client is no longer running."
        );
        assert_eq!(
            ApplyError::ModernNeedsLaunch.to_string(),
            "Tibia 11+ can only change server at launch."
        );
        assert_eq!(
            classic_applied("8.60", 4812, "192.0.2.10", 7171),
            "Tibia 8.60 (PID 4812) now uses 192.0.2.10:7171."
        );
        assert_eq!(
            classic_launched("8.60", 4812, "192.0.2.10", 7171),
            "Launched Tibia 8.60 (PID 4812) on 192.0.2.10:7171."
        );
        assert_eq!(
            modern_launched("15.33", 9020, "http://127.0.0.1:8080/login"),
            "Launched Tibia 15.33 (PID 9020) with http://127.0.0.1:8080/login."
        );
    }

    #[test]
    fn launching_a_missing_client_names_its_version() {
        let missing = std::env::temp_dir()
            .join("fire-ip-changer-missing")
            .join("Tibia.exe");
        let client = ClientEntry {
            version: "7.72".into(),
            path: missing,
        };
        let error = launch(&client, "127.0.0.1", &Options::default(), &std::env::temp_dir()).unwrap_err();
        assert!(
            matches!(&error, ApplyError::ClientNotFound { version } if version == "7.72"),
            "{error:?}"
        );
    }

    #[test]
    fn applying_to_a_finished_process_reports_it_exited() {
        let comspec = PathBuf::from(std::env::var_os("ComSpec").unwrap());
        let mut child = std::process::Command::new(&comspec)
            .args(["/c", "exit", "0"])
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        drop(child);
        let client = ClientEntry {
            version: "8.60".into(),
            path: comspec,
        };
        let error = apply_to(pid, &client, "127.0.0.1").unwrap_err();
        assert!(
            matches!(&error, ApplyError::ClientExited { version } if version == "8.60"),
            "{error:?}"
        );
    }

    #[test]
    fn apply_to_other_program() {
        let client = entry("8.60", r"D:\Tibia\8.60\Tibia.exe");
        let error = apply_to(std::process::id(), &client, "127.0.0.1").unwrap_err();
        assert!(matches!(error, ApplyError::ClientExited { .. }), "{error:?}");
    }

    #[test]
    fn applying_to_a_64_bit_process_needs_launch() {
        let client = ClientEntry {
            version: "15.33".into(),
            path: std::env::current_exe().unwrap(),
        };
        let error = apply_to(std::process::id(), &client, "http://127.0.0.1/login").unwrap_err();
        assert!(matches!(error, ApplyError::ModernNeedsLaunch), "{error:?}");
    }

    #[test]
    fn closed_client_memory_error() {
        let read = || ApplyError::Patch(PatchError::Read { address: 0 });
        assert!(matches!(
            exited_or(read(), true, "8.60"),
            ApplyError::ClientExited { .. }
        ));
        assert!(matches!(exited_or(read(), false, "8.60"), ApplyError::Patch(_)));
        let too_long = ApplyError::Patch(PatchError::HostTooLong { max: 5 });
        assert!(matches!(exited_or(too_long, true, "8.60"), ApplyError::Patch(_)));
    }
}
