use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::ClientFamily;
use crate::settings::{GraphicsEngine, Options};

const MACHINE_I386: u16 = 0x014C;
const MACHINE_AMD64: u16 = 0x8664;

/// 32-bit = classic, 64-bit = Tibia 11+. The file name and the typed version are not trusted.
pub fn family_of(exe: &Path) -> io::Result<ClientFamily> {
    let mut header = [0u8; 0x400];
    let len = File::open(exe)?.read(&mut header)?;
    let header = &header[..len];
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "not a Windows program");
    if header.len() < 0x40 || &header[0..2] != b"MZ" {
        return Err(invalid());
    }

    let nt = u32::from_le_bytes(header[0x3C..0x40].try_into().expect("four bytes")) as usize;
    let machine = header
        .get(nt..nt + 6)
        .filter(|nt| &nt[0..4] == b"PE\0\0")
        .ok_or_else(invalid)?;
    match u16::from_le_bytes([machine[4], machine[5]]) {
        MACHINE_I386 => Ok(ClientFamily::Classic),
        MACHINE_AMD64 => Ok(ClientFamily::Modern),
        _ => Err(invalid()),
    }
}

/// Command-line arguments for a new classic client: `engine N` forces a renderer, and `path "<folder>"`
/// keeps that version's settings in its own folder under `%APPDATA%\Tibia`, which is created here.
pub fn launch_arguments(options: &Options, version: &str, appdata: &Path) -> String {
    let mut arguments = Vec::new();
    if options.force_graphics_engine {
        arguments.push(format!("engine {}", engine_number(options.graphics_engine)));
    }
    if options.separate_settings_folder {
        let folder = settings_folder(appdata, version);
        // A missing folder only means the client starts with default settings, so launching goes on.
        let _ = fs::create_dir_all(&folder);
        arguments.push(format!("path \"{}\"", folder.display()));
    }

    arguments.join(" ")
}

/// What a client's executable says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInfo {
    pub family: ClientFamily,
    /// Read from the version resource; Tibia 11+ executables have none.
    pub version: Option<String>,
}

impl ClientInfo {
    /// The line shown under the version box of the client dialog.
    pub fn hint(&self) -> String {
        let version = self
            .version
            .as_ref()
            .map(|v| format!("{v} · "))
            .unwrap_or_default();
        match self.family {
            ClientFamily::Classic => format!("Detected: {version}Tibia 10.x or older (32-bit)"),
            ClientFamily::Modern => format!("Detected: {version}Tibia 11+ (64-bit), launch only"),
        }
    }
}

pub fn inspect(exe: &Path) -> io::Result<ClientInfo> {
    let family = family_of(exe)?;
    let version = match family {
        ClientFamily::Classic => detect_version(exe),
        ClientFamily::Modern => None,
    };
    Ok(ClientInfo { family, version })
}

/// Classic clients carry their version in the file version: 8.6.0 is 8.60 and 10.9.8 is 10.98.
pub fn detect_version(exe: &Path) -> Option<String> {
    crate::win32::file_version(exe).map(format_version)
}

pub fn format_version((major, minor, build): (u16, u16, u16)) -> String {
    format!("{major}.{minor}{build}")
}

/// Orders versions by their numeric parts, so 10.98 comes after 8.60.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parts = |v: &str| -> Vec<u32> {
        v.trim()
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    parts(a).cmp(&parts(b))
}

fn settings_folder(appdata: &Path, version: &str) -> PathBuf {
    appdata.join("Tibia").join(version)
}

/// The client's own numbering of its renderers.
fn engine_number(engine: GraphicsEngine) -> u8 {
    match engine {
        GraphicsEngine::DirectX5 => 0,
        GraphicsEngine::OpenGl => 1,
        GraphicsEngine::DirectX9 => 2,
    }
}

/// Just enough of a PE file for `family_of`: 0x014C is a classic client, 0x8664 Tibia 11+.
#[cfg(test)]
pub(crate) fn fake_exe(dir: &Path, name: &str, machine: u16) -> PathBuf {
    let mut bytes = vec![0u8; 0x100];
    bytes[0..2].copy_from_slice(b"MZ");
    bytes[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
    bytes[0x44..0x46].copy_from_slice(&machine.to_le_bytes());
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::GraphicsEngine;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn family_of_32_bit_pe_is_classic() {
        let dir = tempdir().unwrap();
        assert_eq!(
            family_of(&fake_exe(dir.path(), "Tibia.exe", 0x014C)).unwrap(),
            ClientFamily::Classic
        );
    }

    #[test]
    fn family_of_64_bit_pe_is_modern() {
        let dir = tempdir().unwrap();
        assert_eq!(
            family_of(&fake_exe(dir.path(), "client.exe", 0x8664)).unwrap(),
            ClientFamily::Modern
        );
    }

    #[test]
    fn family_of_text_file_is_invalid_data() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        fs::write(&path, "not a program").unwrap();
        assert_eq!(family_of(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            family_of(&fake_exe(dir.path(), "arm.exe", 0xAA64))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn launch_arguments_default_to_none() {
        let dir = tempdir().unwrap();
        assert_eq!(launch_arguments(&Options::default(), "8.60", dir.path()), "");
    }

    #[test]
    fn launch_arguments_force_the_engine() {
        let dir = tempdir().unwrap();
        let options = Options {
            force_graphics_engine: true,
            graphics_engine: GraphicsEngine::OpenGl,
            ..Options::default()
        };
        assert_eq!(launch_arguments(&options, "8.60", dir.path()), "engine 1");
    }

    #[test]
    fn launch_arguments_with_separate_settings_folder() {
        let dir = tempdir().unwrap();
        let options = Options {
            force_graphics_engine: true,
            separate_settings_folder: true,
            ..Options::default()
        };
        let folder = dir.path().join("Tibia").join("8.60");
        assert_eq!(
            launch_arguments(&options, "8.60", dir.path()),
            format!("engine 2 path \"{}\"", folder.display())
        );
        assert!(folder.is_dir());
    }

    #[test]
    fn compare_versions_orders_numerically() {
        use std::cmp::Ordering::*;
        assert_eq!(compare_versions("15.33", "10.98"), Greater);
        assert_eq!(compare_versions("10.98", "8.60"), Greater);
        assert_eq!(compare_versions("8.60", "8.60"), Equal);
        assert_eq!(compare_versions("7.72", "7.8"), Greater);
    }

    #[test]
    fn version_resources_are_formatted_like_tibia_versions() {
        assert_eq!(format_version((8, 6, 0)), "8.60");
        assert_eq!(format_version((10, 9, 8)), "10.98");
    }

    #[test]
    fn hints_name_the_family() {
        let classic = ClientInfo {
            family: ClientFamily::Classic,
            version: Some("8.60".into()),
        };
        assert_eq!(classic.hint(), "Detected: 8.60 · Tibia 10.x or older (32-bit)");
        let modern = ClientInfo {
            family: ClientFamily::Modern,
            version: None,
        };
        assert_eq!(modern.hint(), "Detected: Tibia 11+ (64-bit), launch only");
    }

    #[test]
    fn inspecting_a_classic_pe_without_version_resource() {
        let dir = tempdir().unwrap();
        let info = inspect(&fake_exe(dir.path(), "Tibia.exe", 0x014C)).unwrap();
        assert_eq!(
            info,
            ClientInfo {
                family: ClientFamily::Classic,
                version: None
            }
        );
    }
}
