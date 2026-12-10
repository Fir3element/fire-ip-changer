//! The app's working state: the loaded settings, saved after every change.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::address::is_server_address;
use crate::client::{compare_versions, family_of};
use crate::servers;
use crate::settings::{self, ClientEntry, Location, Options, Settings};

pub struct Session {
    location: Location,
    settings: Settings,
    appdata: PathBuf,
    notice: Option<String>,
    /// Set when the file on disk must not be overwritten (written by a newer version, or unreadable).
    read_only: bool,
    /// No settings file existed when the app started.
    first_run: bool,
}

impl Session {
    /// Loads the settings for an executable in `exe_dir`. A bad file becomes a status line notice.
    pub fn open(exe_dir: &Path, local_app_data: &Path, appdata: PathBuf) -> Session {
        let location = settings::locate(exe_dir, local_app_data);
        let first_run = !location.file().exists();
        let (settings, notice, read_only) = match settings::load(&location.file()) {
            Ok(loaded) => {
                let notice = loaded.recovered_backup.map(|backup| {
                    format!(
                        "Your settings could not be read, so they were moved to {} and Fire IP Changer started fresh.",
                        backup.display()
                    )
                });
                (loaded.settings, notice, false)
            }
            Err(error) => (
                Settings::default(),
                Some(format!("{error} Changes will not be saved.")),
                true,
            ),
        };
        let mut session = Session {
            location,
            settings,
            appdata,
            notice,
            read_only,
            first_run,
        };
        session.normalize();
        session
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// No settings file existed at startup.
    pub fn is_first_run(&self) -> bool {
        self.first_run
    }

    pub fn is_portable(&self) -> bool {
        matches!(self.location, Location::Portable { .. })
    }

    /// `%APPDATA%`, where classic clients keep per-version settings folders.
    pub fn appdata(&self) -> &Path {
        &self.appdata
    }

    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn client(&self, version: &str) -> Option<&ClientEntry> {
        self.settings
            .clients
            .iter()
            .find(|client| client.version == version)
    }

    pub fn record_server_use(&mut self, address: &str) {
        servers::record_use(&mut self.settings.servers, address, now());
        self.save();
    }

    /// Text that is not a server is not starred, but a hand-written favorite can still be unstarred.
    pub fn toggle_favorite(&mut self, address: &str) -> bool {
        let starred = self
            .settings
            .servers
            .iter()
            .any(|s| s.favorite && s.address == address.trim());
        if !starred && !is_server_address(address) {
            return false;
        }

        let favorite = servers::toggle_favorite(&mut self.settings.servers, address, now());
        self.save();
        favorite
    }

    pub fn remove_server(&mut self, address: &str) {
        servers::remove(&mut self.settings.servers, address);
        self.save();
    }

    /// Ignored for a version that is not in the client list.
    pub fn select_version(&mut self, version: &str) {
        if self.client(version).is_some() {
            self.settings.selected_version = Some(version.to_owned());
            self.save();
        }
    }

    pub fn add_client(&mut self, version: &str, path: &Path) -> Result<(), String> {
        let version = version.trim();
        if version.is_empty() {
            return Err("Enter the client version.".to_owned());
        }

        if self.client(version).is_some() {
            return Err(format!("Tibia {version} is already in the list."));
        }

        check_client(path)?;
        self.settings.clients.push(ClientEntry {
            version: version.to_owned(),
            path: path.to_path_buf(),
        });
        self.normalize();
        self.save();
        Ok(())
    }

    pub fn update_client(&mut self, version: &str, path: &Path) -> Result<(), String> {
        check_client(path)?;
        let client = self
            .settings
            .clients
            .iter_mut()
            .find(|client| client.version == version)
            .ok_or_else(|| format!("Tibia {version} is not in the list."))?;
        client.path = path.to_path_buf();
        self.save();
        Ok(())
    }

    pub fn remove_client(&mut self, version: &str) {
        self.settings.clients.retain(|client| client.version != version);
        self.normalize();
        self.save();
    }

    pub fn set_options(&mut self, options: Options) {
        self.settings.options = options;
        self.save();
    }

    /// Clients newest first, and a selected version that always names one of them.
    fn normalize(&mut self) {
        self.settings
            .clients
            .sort_by(|a, b| compare_versions(&b.version, &a.version));
        let selected_exists = self
            .settings
            .selected_version
            .as_deref()
            .is_some_and(|v| self.client(v).is_some());
        if !selected_exists {
            self.settings.selected_version =
                self.settings.clients.first().map(|client| client.version.clone());
        }
    }

    fn save(&mut self) {
        if self.read_only {
            return;
        }

        if let Err(error) = settings::save(&self.location.file(), &self.settings) {
            self.notice = Some(error.to_string());
        }
    }
}

fn check_client(path: &Path) -> Result<(), String> {
    family_of(path)
        .map(|_| ())
        .map_err(|_| "That file is not a Tibia client.".to_owned())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fake_exe;
    use std::fs;
    use tempfile::{TempDir, tempdir};

    struct Dirs {
        exe: TempDir,
        local: TempDir,
        roaming: TempDir,
    }

    fn dirs() -> Dirs {
        Dirs {
            exe: tempdir().unwrap(),
            local: tempdir().unwrap(),
            roaming: tempdir().unwrap(),
        }
    }

    fn open(dirs: &Dirs) -> Session {
        Session::open(
            dirs.exe.path(),
            dirs.local.path(),
            dirs.roaming.path().to_path_buf(),
        )
    }

    #[test]
    fn opens_with_defaults_when_missing() {
        let dirs = dirs();
        let mut session = open(&dirs);
        assert_eq!(session.settings(), &Settings::default());
        assert!(!session.is_portable());
        assert_eq!(session.take_notice(), None);
    }

    #[test]
    fn changes_survive_reopening() {
        let dirs = dirs();
        let exe = fake_exe(dirs.roaming.path(), "Tibia.exe", 0x014C);
        let mut session = open(&dirs);
        session.add_client("8.60", &exe).unwrap();
        session.record_server_use("192.0.2.10:7171");
        assert!(session.toggle_favorite("192.0.2.10:7171"));
        drop(session);
        let session = open(&dirs);
        assert_eq!(session.settings().clients.len(), 1);
        assert_eq!(session.settings().selected_version.as_deref(), Some("8.60"));
        assert!(session.settings().servers[0].favorite);
    }

    #[test]
    fn star_ignores_text_that_is_not_a_server() {
        let dirs = dirs();
        let mut session = open(&dirs);
        for text in ["", "   ", "not a server", "host:99999"] {
            assert!(!session.toggle_favorite(text), "{text:?}");
        }
        assert!(session.settings().servers.is_empty());
        assert!(session.toggle_favorite("192.0.2.10"));
        assert!(session.toggle_favorite("http://game.example/login.php"));
    }

    #[test]
    fn star_still_removes_a_hand_written_favorite() {
        let dirs = dirs();
        fs::write(
            dirs.exe.path().join("config.toml"),
            "[[servers]]\naddress = \"not a server\"\nfavorite = true\nlast_used = 1\n",
        )
        .unwrap();
        let mut session = open(&dirs);
        assert!(!session.toggle_favorite("not a server"));
        assert!(!session.settings().servers[0].favorite);
    }

    #[test]
    fn star_ignores_bad_recent() {
        let dirs = dirs();
        fs::write(
            dirs.exe.path().join("config.toml"),
            "[[servers]]\naddress = \"not a server\"\nfavorite = false\nlast_used = 1\n",
        )
        .unwrap();
        let mut session = open(&dirs);
        assert!(!session.toggle_favorite("not a server"));
        assert!(!session.settings().servers[0].favorite);
    }

    #[test]
    fn star_matches_addresses_without_surrounding_spaces() {
        let dirs = dirs();
        let mut session = open(&dirs);
        assert!(session.toggle_favorite("  192.0.2.10  "));
        assert!(!session.toggle_favorite("192.0.2.10 "));
        assert_eq!(session.settings().servers.len(), 1);
        assert_eq!(session.settings().servers[0].address, "192.0.2.10");
    }

    #[test]
    fn save_failure_becomes_a_notice() {
        let dirs = dirs();
        let file = dirs.exe.path().join("config.toml");
        fs::write(&file, "version = 1\n").unwrap();
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions.clone()).unwrap();

        let mut session = open(&dirs);
        assert!(session.is_portable());
        session.record_server_use("host");
        let notice = session.take_notice();

        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&file, permissions).unwrap();
        assert!(notice.unwrap().starts_with("Could not access the settings file"));
    }

    #[test]
    fn newer_settings_are_never_overwritten() {
        let dirs = dirs();
        let file = dirs.local.path().join("Fire IP Changer").join("config.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "version = 9\n").unwrap();
        let mut session = open(&dirs);
        assert!(session.take_notice().unwrap().contains("newer Fire IP Changer"));
        assert!(!session.is_first_run());
        session.record_server_use("host");
        assert_eq!(fs::read_to_string(&file).unwrap(), "version = 9\n");
    }

    #[test]
    fn recovered_file_is_announced() {
        let dirs = dirs();
        let file = dirs.local.path().join("Fire IP Changer").join("config.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "not = [toml").unwrap();
        let mut session = open(&dirs);
        assert!(session.take_notice().unwrap().contains("config.toml.bak"));
    }

    #[test]
    fn add_client_rejects_duplicates_and_non_clients() {
        let dirs = dirs();
        let exe = fake_exe(dirs.roaming.path(), "Tibia.exe", 0x014C);
        let text = dirs.roaming.path().join("notes.txt");
        fs::write(&text, "hello").unwrap();
        let mut session = open(&dirs);
        assert_eq!(
            session.add_client(" ", &exe),
            Err("Enter the client version.".to_string())
        );
        assert_eq!(
            session.add_client("8.60", &text),
            Err("That file is not a Tibia client.".to_string())
        );
        session.add_client("8.60", &exe).unwrap();
        assert_eq!(
            session.add_client("8.60", &exe),
            Err("Tibia 8.60 is already in the list.".to_string())
        );
    }

    #[test]
    fn clients_sorted_newest_first() {
        let dirs = dirs();
        let exe = fake_exe(dirs.roaming.path(), "Tibia.exe", 0x014C);
        let mut session = open(&dirs);
        for version in ["8.60", "15.33", "7.72", "10.98"] {
            session.add_client(version, &exe).unwrap();
        }
        let versions: Vec<_> = session
            .settings()
            .clients
            .iter()
            .map(|c| c.version.as_str())
            .collect();
        assert_eq!(versions, ["15.33", "10.98", "8.60", "7.72"]);
        assert_eq!(session.client("10.98").unwrap().path, exe);
    }

    #[test]
    fn removing_selected_client_moves_selection() {
        let dirs = dirs();
        let exe = fake_exe(dirs.roaming.path(), "Tibia.exe", 0x014C);
        let mut session = open(&dirs);
        session.add_client("8.60", &exe).unwrap();
        session.add_client("10.98", &exe).unwrap();
        session.select_version("8.60");
        session.remove_client("8.60");
        assert_eq!(session.settings().selected_version.as_deref(), Some("10.98"));
        session.remove_client("10.98");
        assert_eq!(session.settings().selected_version, None);
    }

    #[test]
    fn first_run_is_only_when_no_file_existed() {
        let dirs = dirs();
        let mut session = open(&dirs);
        assert!(session.is_first_run());
        session.record_server_use("host");
        drop(session);
        assert!(!open(&dirs).is_first_run());
    }

    #[test]
    fn selecting_an_unknown_version_is_ignored() {
        let dirs = dirs();
        let exe = fake_exe(dirs.roaming.path(), "Tibia.exe", 0x014C);
        let mut session = open(&dirs);
        session.add_client("8.60", &exe).unwrap();
        session.select_version("9.99");
        assert_eq!(session.settings().selected_version.as_deref(), Some("8.60"));
    }
}
