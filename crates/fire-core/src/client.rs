use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::ClientFamily;
use crate::settings::{GraphicsEngine, Options};

const MACHINE_I386: u16 = 0x014C;
const MACHINE_AMD64: u16 = 0x8664;

/// 64-bit clients are Tibia 11+. 32-bit ones are too when they use Qt, which CipSoft adopted with Tibia 11
/// and shipped in 32-bit builds as late as 13.x; the rest are classic. The file name and the typed version
/// are not trusted.
pub fn family_of(exe: &Path) -> io::Result<ClientFamily> {
    let mut header = [0u8; 0x400];
    let mut file = File::open(exe)?;
    let len = file.read(&mut header)?;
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
        MACHINE_I386 if imports_qt(&mut file, header, nt) => Ok(ClientFamily::Modern),
        MACHINE_I386 => Ok(ClientFamily::Classic),
        MACHINE_AMD64 => Ok(ClientFamily::Modern),
        _ => Err(invalid()),
    }
}

/// Whether a 32-bit executable imports a Qt DLL. Only the import table is read, because this runs on every
/// change in the main window and clients are large. An unreadable table counts as no Qt.
fn imports_qt(file: &mut File, header: &[u8], nt: usize) -> bool {
    const DESCRIPTOR_SIZE: usize = 20;
    const MAX_TABLE_SIZE: usize = 0x1000;

    let word = |offset: usize| -> Option<usize> {
        let bytes = header.get(offset..offset + 2)?;
        Some(usize::from(u16::from_le_bytes(bytes.try_into().ok()?)))
    };
    let dword = |offset: usize| dword_at(header, offset);
    let file_offset = |rva: u32| -> Option<u64> {
        let sections = nt + 24 + word(nt + 20)?;
        (0..word(nt + 6)?).find_map(|index| {
            let section = sections + index * 40;
            let (address, size, raw) = (dword(section + 12)?, dword(section + 16)?, dword(section + 20)?);
            let within = rva.checked_sub(address).filter(|offset| *offset < size)?;
            Some(u64::from(raw) + u64::from(within))
        })
    };
    let mut read_at = |rva: u32, len: usize| -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(file_offset(rva)?)).ok()?;
        file.take(len as u64).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };

    let table = dword(nt + 24 + 104)
        .zip(dword(nt + 24 + 108))
        .and_then(|(rva, size)| read_at(rva, (size as usize).min(MAX_TABLE_SIZE)))
        .unwrap_or_default();
    table
        .as_chunks::<DESCRIPTOR_SIZE>()
        .0
        .iter()
        .map_while(|descriptor| dword_at(descriptor, 12).filter(|name| *name != 0))
        .any(|name| read_at(name, 2).is_some_and(|start| start.eq_ignore_ascii_case(b"Qt")))
}

fn dword_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let bytes = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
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
            ClientFamily::Modern => format!("Detected: {version}Tibia 11+, launch only"),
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

/// Just enough of a PE file for `family_of`: 0x014C is a classic client, 0x8664 Tibia 11+. For a 32-bit
/// Tibia 11+ client see [`fake_importing_exe`].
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

/// A 32-bit PE file whose import table names `dlls`.
#[cfg(test)]
pub(crate) fn fake_importing_exe(dir: &Path, name: &str, dlls: &[&str]) -> PathBuf {
    const OPTIONAL_HEADER: usize = 0x40 + 24;
    const OPTIONAL_HEADER_SIZE: usize = 0xE0;
    const SECTION: usize = OPTIONAL_HEADER + OPTIONAL_HEADER_SIZE;
    const RAW: usize = 0x400;
    const RVA: usize = 0x2000;

    let path = fake_exe(dir, name, MACHINE_I386);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.resize(RAW, 0);
    let names_at = (dlls.len() + 1) * 20;
    let mut section = vec![0u8; names_at];
    for (index, dll) in dlls.iter().enumerate() {
        let name_rva = (RVA + section.len()) as u32;
        section[index * 20 + 12..index * 20 + 16].copy_from_slice(&name_rva.to_le_bytes());
        section.extend_from_slice(dll.as_bytes());
        section.push(0);
    }

    let mut put = |offset: usize, value: usize| {
        bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
    };
    put(OPTIONAL_HEADER + 104, RVA);
    put(OPTIONAL_HEADER + 108, names_at);
    put(SECTION + 8, section.len());
    put(SECTION + 12, RVA);
    put(SECTION + 16, section.len());
    put(SECTION + 20, RAW);
    bytes[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x54..0x56].copy_from_slice(&(OPTIONAL_HEADER_SIZE as u16).to_le_bytes());
    bytes.extend(section);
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
    fn family_of_32_bit_qt_client_is_modern() {
        let dir = tempdir().unwrap();
        let exe = fake_importing_exe(
            dir.path(),
            "client.exe",
            &["KERNEL32.dll", "Qt5Core.dll", "USER32.dll"],
        );
        assert_eq!(family_of(&exe).unwrap(), ClientFamily::Modern);
    }

    #[test]
    fn family_of_32_bit_client_without_qt_is_classic() {
        let dir = tempdir().unwrap();
        let exe = fake_importing_exe(dir.path(), "Tibia.exe", &["KERNEL32.dll", "DDRAW.dll"]);
        assert_eq!(family_of(&exe).unwrap(), ClientFamily::Classic);
    }

    #[test]
    fn family_of_32_bit_pe_with_a_broken_import_table_is_classic() {
        let dir = tempdir().unwrap();
        let exe = fake_importing_exe(dir.path(), "Tibia.exe", &["Qt5Core.dll"]);
        let bytes = fs::read(&exe).unwrap();
        fs::write(&exe, &bytes[..0x400]).unwrap();
        assert_eq!(family_of(&exe).unwrap(), ClientFamily::Classic);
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
        assert_eq!(modern.hint(), "Detected: Tibia 11+, launch only");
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
