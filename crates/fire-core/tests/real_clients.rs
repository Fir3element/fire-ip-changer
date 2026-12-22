//! Patching real Tibia clients. These tests start the clients, so they are ignored by default and need the
//! executables on the machine:
//!
//! ```text
//! $env:FIRE_TIBIA_860  = 'D:\path\to\8.60\Tibia.exe'
//! $env:FIRE_TIBIA_1098 = 'D:\path\to\10.98\Tibia.exe'
//! $env:FIRE_TIBIA_1310 = 'D:\path\to\13.10\bin\client.exe'
//! $env:FIRE_TIBIA_1533 = "$env:LOCALAPPDATA\Tibia\packages\Tibia\bin\client.exe"
//! cargo test -p fire-core --test real_clients -- --ignored --test-threads=1
//! ```
//!
//! A test whose variable is not set prints a note and passes. Every client started here is closed again.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use fire_core::apply::{apply_to, launch};
use fire_core::client::detect_version;
use fire_core::patch::classic::current_login_servers;

use fire_core::patch::keys::{CIPSOFT_HOSTNAMES, OT_RSA_DECIMAL, OT_RSA_HEX};
use fire_core::patch::pe::read_section;
use fire_core::patch::search::find;
use fire_core::settings::{ClientEntry, Options};
use fire_core::win32::RemoteProcess;

fn client(variable: &str, version: &str) -> Option<ClientEntry> {
    match std::env::var_os(variable) {
        Some(path) => Some(ClientEntry {
            version: version.into(),
            path: PathBuf::from(path),
        }),
        None => {
            eprintln!("{variable} is not set; skipping");
            None
        }
    }
}

/// Closes the client even when an assertion fails.
struct Running(RemoteProcess);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.terminate();
    }
}

fn section(process: &RemoteProcess, name: &'static str) -> Vec<u8> {
    let base = process.image_base().unwrap();
    read_section(process, base, name).unwrap().bytes
}

#[test]
#[ignore = "starts a real Tibia 8.60 client"]
fn launch_860_points_records() {
    let Some(client) = client("FIRE_TIBIA_860", "8.60") else {
        return;
    };
    assert_eq!(detect_version(&client.path).as_deref(), Some("8.60"));
    let appdata = tempfile::tempdir().unwrap();
    let outcome = launch(&client, "127.0.0.1:7172", &Options::default(), appdata.path()).unwrap();
    let process = Running(RemoteProcess::open(outcome.pid).unwrap());

    let data = section(&process.0, ".data");
    assert!(
        CIPSOFT_HOSTNAMES
            .iter()
            .all(|host| find(&data, host.as_bytes()).is_none())
    );
    let at = find(&data, b"127.0.0.1\0").expect("a patched record");
    assert_eq!(&data[at + 100..at + 102], 7172u16.to_le_bytes());
    assert!(find(&section(&process.0, ".rdata"), OT_RSA_DECIMAL.as_bytes()).is_some());
    assert_eq!(
        outcome.message,
        format!("Launched Tibia 8.60 (PID {}) on 127.0.0.1:7172.", outcome.pid)
    );

    // Apply again: CipSoft's hostnames are gone now, so the records are found through the title.
    apply_to(outcome.pid, &client, "10.0.0.5:7175").unwrap();
    let data = section(&process.0, ".data");
    let at = find(&data, b"10.0.0.5\0").expect("a re-pointed record");
    assert_eq!(&data[at + 100..at + 102], 7175u16.to_le_bytes());
    assert!(find(&data, b"127.0.0.1\0").is_none());
}

#[test]
#[ignore = "starts a real Tibia 10.98 client"]
fn apply_to_running_1098_points_vector() {
    let Some(client) = client("FIRE_TIBIA_1098", "10.98") else {
        return;
    };
    assert_eq!(detect_version(&client.path).as_deref(), Some("10.98"));
    let mut child = Command::new(&client.path)
        .current_dir(client.path.parent().unwrap())
        .spawn()
        .unwrap();
    let process = Running(RemoteProcess::open(child.id()).unwrap());
    assert!(process.0.wait_for_input_idle(Duration::from_secs(10)));

    apply_to(child.id(), &client, "10.0.0.5:7175").unwrap();
    let outcome = apply_to(child.id(), &client, "127.0.0.1:7172").unwrap();

    let base = process.0.image_base().unwrap();
    let servers = current_login_servers(&process.0, base).unwrap();
    assert!(!servers.is_empty());
    assert!(
        servers
            .iter()
            .all(|(host, port)| host == "127.0.0.1" && *port == 7172),
        "{servers:?}"
    );
    assert!(find(&section(&process.0, ".rdata"), OT_RSA_DECIMAL.as_bytes()).is_some());
    assert_eq!(
        outcome.message,
        format!("Tibia 10.98 (PID {}) now uses 127.0.0.1:7172.", child.id())
    );
    drop(process);
    child.wait().unwrap();
}

#[test]
#[ignore = "starts a real 32-bit Tibia 13.10 client"]
fn launch_1310_points_login_urls() {
    if let Some(client) = client("FIRE_TIBIA_1310", "13.10") {
        launch_points_login_urls(&client);
    }
}

#[test]
#[ignore = "starts a real Tibia 15.33 client"]
fn launch_1533_points_login_urls() {
    if let Some(client) = client("FIRE_TIBIA_1533", "15.33") {
        launch_points_login_urls(&client);
    }
}

fn launch_points_login_urls(client: &ClientEntry) {
    let url = "http://127.0.0.1:8080/login";
    let appdata = tempfile::tempdir().unwrap();
    let outcome = launch(client, url, &Options::default(), appdata.path()).unwrap();
    let process = Running(RemoteProcess::open(outcome.pid).unwrap());

    let rdata = section(&process.0, ".rdata");
    for key in ["loginWebService", "clientWebService"] {
        let needle = format!("{key}={url} ");
        assert!(
            find(&rdata, needle.as_bytes()).is_some(),
            "{key} not pointed at {url}"
        );
    }
    assert!(find(&rdata, OT_RSA_HEX.as_bytes()).is_some());
}
