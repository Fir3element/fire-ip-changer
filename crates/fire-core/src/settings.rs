//! The settings file: where it lives, how it is read and how it is written.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Format version written to every file. Bump it, and add a migration, when a change would make an older
/// app misread the file.
pub const SETTINGS_VERSION: u32 = 1;

const FILE_NAME: &str = "config.toml";
const APP_DIR_NAME: &str = "Fire IP Changer";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub servers: Vec<ServerEntry>,
    pub selected_version: Option<String>,
    pub clients: Vec<ClientEntry>,
    pub options: Options,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            servers: Vec::new(),
            selected_version: None,
            clients: Vec::new(),
            options: Options::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntry {
    pub address: String,
    // Defaults let a hand-added `[[servers]]` entry with only an address load, instead of sending the whole
    // file to the backup.
    #[serde(default)]
    pub favorite: bool,
    /// Unix time in seconds.
    #[serde(default)]
    pub last_used: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientEntry {
    pub version: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub run_at_startup: bool,
    pub separate_settings_folder: bool,
    pub force_graphics_engine: bool,
    pub graphics_engine: GraphicsEngine,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphicsEngine {
    #[default]
    DirectX9,
    OpenGl,
    DirectX5,
}

/// Where the settings live. A `config.toml` next to the executable makes the copy portable (a USB stick,
/// a folder inside the Tibia install); otherwise they go to the user's local, non-roaming profile, because
/// they hold paths that only exist on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Portable { dir: PathBuf },
    Local { dir: PathBuf },
}

impl Location {
    pub fn file(&self) -> PathBuf {
        self.dir().join(FILE_NAME)
    }

    fn dir(&self) -> &Path {
        match self {
            Location::Portable { dir } | Location::Local { dir } => dir,
        }
    }
}

pub fn locate(exe_dir: &Path, local_app_data: &Path) -> Location {
    if exe_dir.join(FILE_NAME).is_file() {
        Location::Portable {
            dir: exe_dir.to_path_buf(),
        }
    } else {
        Location::Local {
            dir: local_app_data.join(APP_DIR_NAME),
        }
    }
}

#[derive(Debug)]
pub struct Loaded {
    pub settings: Settings,
    /// Set when the file could not be read as settings and was moved aside so the app can start fresh.
    pub recovered_backup: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("Could not access the settings file: {0}")]
    Io(#[from] io::Error),
    #[error("Could not write the settings: {0}")]
    Encode(#[from] toml::ser::Error),
    #[error(
        "The settings file was written by a newer Fire IP Changer (format {0}). Update the app to use it."
    )]
    UnsupportedVersion(u32),
}

/// Reads the settings. A missing file means first run. Unreadable files are renamed to `config.toml.bak`;
/// files from a newer version are left alone.
pub fn load(file: &Path) -> Result<Loaded, SettingsError> {
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Loaded {
                settings: Settings::default(),
                recovered_backup: None,
            });
        }
        Err(e) => return Err(e.into()),
    };
    let Some(text) = String::from_utf8(bytes).ok() else {
        return recover(file);
    };
    match toml::from_str::<Header>(&text) {
        Ok(header) if header.version > SETTINGS_VERSION => {
            return Err(SettingsError::UnsupportedVersion(header.version));
        }
        Ok(_) => {}
        Err(_) => return recover(file),
    }

    match toml::from_str::<Settings>(&text) {
        Ok(settings) => Ok(Loaded {
            settings,
            recovered_backup: None,
        }),
        Err(_) => recover(file),
    }
}

/// Writes to a temporary file and renames it, so a crash can't truncate `config.toml`.
pub fn save(file: &Path, settings: &Settings) -> Result<(), SettingsError> {
    let text = toml::to_string_pretty(settings)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = sibling(file, ".tmp");
    let written = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, file));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(written?)
}

#[derive(Deserialize)]
struct Header {
    #[serde(default = "first_version")]
    version: u32,
}

fn first_version() -> u32 {
    1
}

fn recover(file: &Path) -> Result<Loaded, SettingsError> {
    let backup = sibling(file, ".bak");
    fs::rename(file, &backup)?;
    Ok(Loaded {
        settings: Settings::default(),
        recovered_backup: Some(backup),
    })
}

fn sibling(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn sample() -> Settings {
        let mut settings = Settings::default();
        settings.servers.push(ServerEntry {
            address: "192.0.2.10:7171".into(),
            favorite: true,
            last_used: 42,
        });
        settings.selected_version = Some("8.60".into());
        settings.clients.push(ClientEntry {
            version: "8.60".into(),
            path: r"D:\Tibia\8.60\Tibia.exe".into(),
        });
        settings.options.force_graphics_engine = true;
        settings.options.graphics_engine = GraphicsEngine::OpenGl;
        settings
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempdir().unwrap();
        let loaded = load(&dir.path().join("config.toml")).unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.settings.version, SETTINGS_VERSION);
        assert!(loaded.recovered_backup.is_none());
        assert!(!dir.path().join("config.toml").exists());
    }

    #[test]
    fn round_trips() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        save(&file, &sample()).unwrap();
        assert_eq!(load(&file).unwrap().settings, sample());
    }

    #[test]
    fn round_trips_under_non_ascii_directory() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("João Ñ").join("config.toml");
        save(&file, &sample()).unwrap();
        assert_eq!(load(&file).unwrap().settings, sample());
    }

    #[test]
    fn corrupt_file_is_backed_up() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "not = [valid").unwrap();
        let loaded = load(&file).unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.recovered_backup, Some(dir.path().join("config.toml.bak")));
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml.bak")).unwrap(),
            "not = [valid"
        );
        assert!(!file.exists());
    }

    #[test]
    fn wrong_types_are_backed_up_too() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "servers = \"x\"\n").unwrap();
        let loaded = load(&file).unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert!(loaded.recovered_backup.is_some());
    }

    #[test]
    fn older_backup_is_replaced() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(dir.path().join("config.toml.bak"), "old").unwrap();
        fs::write(&file, "new = [").unwrap();
        load(&file).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml.bak")).unwrap(),
            "new = ["
        );
    }

    #[test]
    fn file_without_version_loads_as_version_1() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "selected_version = \"8.60\"\n").unwrap();
        let loaded = load(&file).unwrap();
        assert_eq!(loaded.settings.version, 1);
        assert_eq!(loaded.settings.selected_version.as_deref(), Some("8.60"));
        assert!(loaded.recovered_backup.is_none());
    }

    #[test]
    fn partial_options_keep_defaults() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "[options]\nrun_at_startup = true\n").unwrap();
        let options = load(&file).unwrap().settings.options;
        assert!(options.run_at_startup);
        assert_eq!(options.graphics_engine, GraphicsEngine::DirectX9);
    }

    #[test]
    fn hand_written_server_without_flags_loads() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        let text = "[[servers]]\naddress = \"a:7171\"\n\n[[clients]]\nversion = \"8.60\"\npath = 'D:\\Tibia\\Tibia.exe'\n";
        fs::write(&file, text).unwrap();
        let loaded = load(&file).unwrap();
        assert!(loaded.recovered_backup.is_none());
        assert_eq!(
            loaded.settings.servers,
            [ServerEntry {
                address: "a:7171".into(),
                favorite: false,
                last_used: 0
            }]
        );
        assert_eq!(loaded.settings.clients.len(), 1);
    }

    #[test]
    fn newer_version_is_reported_and_left_untouched() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "version = 2\n").unwrap();
        assert!(matches!(load(&file), Err(SettingsError::UnsupportedVersion(2))));
        assert_eq!(fs::read_to_string(&file).unwrap(), "version = 2\n");
        assert!(!dir.path().join("config.toml.bak").exists());
    }

    #[test]
    fn save_into_unwritable_location_fails_cleanly() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("blocker"), "").unwrap();
        let result = save(&dir.path().join("blocker").join("config.toml"), &sample());
        assert!(matches!(result, Err(SettingsError::Io(_))));
    }

    #[test]
    fn save_over_read_only_file_fails_and_leaves_no_tmp() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(&file, "version = 1\n").unwrap();
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions.clone()).unwrap();

        let result = save(&file, &sample());

        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&file, permissions).unwrap();
        assert!(matches!(result, Err(SettingsError::Io(_))));
        assert!(!dir.path().join("config.toml.tmp").exists());
    }

    #[test]
    fn portable_when_config_sits_next_to_exe() {
        let exe_dir = tempdir().unwrap();
        let local_app_data = tempdir().unwrap();
        let local = locate(exe_dir.path(), local_app_data.path());
        assert_eq!(
            local,
            Location::Local {
                dir: local_app_data.path().join("Fire IP Changer")
            }
        );

        fs::write(exe_dir.path().join("config.toml"), "").unwrap();
        let portable = locate(exe_dir.path(), local_app_data.path());
        assert_eq!(
            portable,
            Location::Portable {
                dir: exe_dir.path().to_path_buf()
            }
        );
        assert_eq!(portable.file(), exe_dir.path().join("config.toml"));
    }
}
