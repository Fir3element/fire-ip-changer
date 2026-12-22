use std::io;

use crate::address::{ClientFamily, parse_server};
use crate::client::family_of;
use crate::session::Session;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    None,
    Success,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub kind: StatusKind,
    pub text: String,
}

impl Status {
    pub fn none() -> Self {
        Self {
            kind: StatusKind::None,
            text: String::new(),
        }
    }

    pub fn success(text: impl Into<String>) -> Self {
        Self {
            kind: StatusKind::Success,
            text: text.into(),
        }
    }

    pub fn warning(text: impl Into<String>) -> Self {
        Self {
            kind: StatusKind::Warning,
            text: text.into(),
        }
    }

    pub fn info(text: impl Into<String>) -> Self {
        Self {
            kind: StatusKind::Info,
            text: text.into(),
        }
    }
}

/// Explains what Enter will do for the selected version, or why Apply is unavailable.
pub fn main_status(session: &Session, version: Option<&str>, running: usize) -> Status {
    let Some(client) = version.and_then(|v| session.client(v)) else {
        return Status::info("Add a Tibia client to get started.");
    };
    let version = &client.version;
    match family_of(&client.path) {
        Err(error) => Status::warning(client_problem(version, &error)),
        Ok(ClientFamily::Modern) => {
            Status::info("Tibia 11+ can only change server at launch. Press Enter to launch.")
        }
        Ok(ClientFamily::Classic) if running == 0 => {
            Status::info(format!("No Tibia {version} open. Press Enter to launch one."))
        }
        Ok(ClientFamily::Classic) if running == 1 => {
            Status::info(format!("Tibia {version} is open. Press Enter to apply."))
        }
        Ok(ClientFamily::Classic) => Status::info(format!(
            "{running} Tibia {version} clients open. Enter applies to the last one used."
        )),
    }
}

/// Why `server` cannot be used with `version`'s client, if it cannot. An unusable executable comes first:
/// without it there is no telling which kind of address the client needs.
pub fn server_problem(session: &Session, version: &str, server: &str) -> Option<String> {
    let family = match session.client(version).map(|client| family_of(&client.path)) {
        Some(Ok(family)) => family,
        Some(Err(error)) => return Some(client_problem(version, &error)),
        None => ClientFamily::Classic,
    };
    parse_server(server, family).err().map(|error| error.to_string())
}

/// What to say when `version`'s executable could not be read.
fn client_problem(version: &str, error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::NotFound {
        format!("The Tibia {version} executable was not found. Edit the client in Settings.")
    } else {
        format!("The file chosen for Tibia {version} is not a Tibia client. Edit the client in Settings.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fake_exe;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn statuses() {
        let (exe_dir, local, roaming) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        let mut session = Session::open(exe_dir.path(), local.path(), roaming.path().to_path_buf());
        assert_eq!(
            main_status(&session, None, 0),
            Status::info("Add a Tibia client to get started.")
        );

        let classic = fake_exe(roaming.path(), "Tibia.exe", 0x014C);
        let modern = fake_exe(roaming.path(), "client.exe", 0x8664);
        session.add_client("8.60", &classic).unwrap();
        session.add_client("15.33", &modern).unwrap();
        assert_eq!(
            main_status(&session, Some("8.60"), 0),
            Status::info("No Tibia 8.60 open. Press Enter to launch one.")
        );
        assert_eq!(
            main_status(&session, Some("8.60"), 1),
            Status::info("Tibia 8.60 is open. Press Enter to apply.")
        );
        assert_eq!(
            main_status(&session, Some("8.60"), 2),
            Status::info("2 Tibia 8.60 clients open. Enter applies to the last one used.")
        );
        assert_eq!(
            main_status(&session, Some("15.33"), 0),
            Status::info("Tibia 11+ can only change server at launch. Press Enter to launch.")
        );

        fs::remove_file(&classic).unwrap();
        assert_eq!(
            main_status(&session, Some("8.60"), 0),
            Status::warning("The Tibia 8.60 executable was not found. Edit the client in Settings.")
        );
    }

    #[test]
    fn server_problems() {
        let (exe_dir, local, roaming) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        let mut session = Session::open(exe_dir.path(), local.path(), roaming.path().to_path_buf());
        let modern = fake_exe(roaming.path(), "client.exe", 0x8664);
        session.add_client("15.33", &modern).unwrap();
        let url = "http://127.0.0.1:8080/login.php";
        assert_eq!(server_problem(&session, "15.33", url), None);
        assert_eq!(
            server_problem(&session, "15.33", "127.0.0.1").as_deref(),
            Some("Tibia 11+ needs the login URL, e.g. http://host/login.php.")
        );

        // The address cannot be judged without the client, so the client's own problem is the one to show.
        fs::write(&modern, "not a program").unwrap();
        assert_eq!(
            server_problem(&session, "15.33", url).as_deref(),
            Some("The file chosen for Tibia 15.33 is not a Tibia client. Edit the client in Settings.")
        );
        fs::remove_file(&modern).unwrap();
        for server in [url, "127.0.0.1", ""] {
            assert_eq!(
                server_problem(&session, "15.33", server).as_deref(),
                Some("The Tibia 15.33 executable was not found. Edit the client in Settings."),
                "{server:?}"
            );
        }
    }
}
