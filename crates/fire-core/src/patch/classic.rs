//! Classic clients (up to 10.x, 32-bit): RSA key, login servers and the single-instance check.

use super::keys::{
    CIPSOFT_HOSTNAMES, CIPSOFT_RSA_KEYS, JUMP_SHORT, LOGIN_VECTOR_1011, LOGIN_VECTOR_1050, LoginVector,
    OT_RSA_DECIMAL, RECORD_HOST_SIZE, SINGLE_INSTANCE_CHECKS, VECTOR_BEGIN_OPERAND, VECTOR_END_OPERAND,
};
use super::pe::{read_section, u32_at};
use super::search::{find, find_pattern};
use super::{Memory, PatchError};

/// MSVC's `std::string` keeps up to 15 characters inline; longer text lives in a heap buffer.
const INLINE_CAPACITY: u32 = 15;

/// Replaces CipSoft's RSA key with the OpenTibia one, so the client can talk to an OT server. A client
/// that already carries the OpenTibia key (patched before, or shipped that way by a server) is left as is.
pub fn patch_rsa_key(memory: &dyn Memory, image_base: u64) -> Result<(), PatchError> {
    let rdata = read_section(memory, image_base, ".rdata")?;
    if find(&rdata.bytes, OT_RSA_DECIMAL.as_bytes()).is_some() {
        return Ok(());
    }

    let offset = CIPSOFT_RSA_KEYS
        .iter()
        .find_map(|key| find(&rdata.bytes, key.as_bytes()))
        .ok_or(PatchError::UnsupportedClient)?;
    // Both keys are 309 digits, so the terminating NUL after the old key stays in place.
    memory.write(rdata.address + offset as u64, OT_RSA_DECIMAL.as_bytes())
}

/// Points a classic client at `host:port`: login servers are located and checked first, so a host that
/// does not fit leaves the client untouched, then the RSA key and the servers are written.
///
/// `previous` is the server the client was last pointed at (Fire IP Changer writes it in the window
/// title). Clients before 10.11 are found by CipSoft's hostnames, which the first patch overwrites, so a
/// second patch needs it.
pub fn point_client(
    memory: &dyn Memory,
    image_base: u64,
    host: &str,
    port: u16,
    previous: Option<(&str, u16)>,
) -> Result<(), PatchError> {
    let targets = locate_login_servers(memory, image_base, host, previous)?;
    patch_rsa_key(memory, image_base)?;
    targets.write(memory, host, port)
}

/// Points every login server of the client at `host:port`. Nothing is written unless the host fits in
/// every slot. See [`point_client`] for `previous`.
#[cfg(test)]
fn point_login_servers(
    memory: &dyn Memory,
    image_base: u64,
    host: &str,
    port: u16,
    previous: Option<(&str, u16)>,
) -> Result<(), PatchError> {
    locate_login_servers(memory, image_base, host, previous)?.write(memory, host, port)
}

/// Where a client keeps its login servers, already checked against the host about to be written.
enum Targets {
    Records(Vec<u64>),
    Vector(&'static LoginVector, Vec<Slot>),
}

impl Targets {
    fn write(self, memory: &dyn Memory, host: &str, port: u16) -> Result<(), PatchError> {
        match self {
            Targets::Records(records) => {
                for record in records {
                    memory.write(record, &with_nul(host))?;
                    memory.write(record + RECORD_HOST_SIZE as u64, &port.to_le_bytes())?;
                }
            }
            Targets::Vector(layout, slots) => {
                for slot in slots {
                    memory.write(slot.text, &with_nul(host))?;
                    memory.write(slot.entry + 20, &(host.len() as u32).to_le_bytes())?;
                    memory.write(slot.entry + layout.port_offset, &port.to_le_bytes())?;
                }
            }
        }

        Ok(())
    }
}

fn locate_login_servers(
    memory: &dyn Memory,
    image_base: u64,
    host: &str,
    previous: Option<(&str, u16)>,
) -> Result<Targets, PatchError> {
    if host.is_empty() || !host.is_ascii() || host.contains('\0') {
        return Err(PatchError::NonAsciiHost);
    }

    let data = read_section(memory, image_base, ".data")?;
    let mut records: Vec<u64> = CIPSOFT_HOSTNAMES
        .iter()
        .filter_map(|hostname| find(&data.bytes, hostname.as_bytes()))
        .map(|offset| data.address + offset as u64)
        .collect();
    if records.is_empty()
        && let Some((previous_host, previous_port)) = previous
    {
        records = previous_records(&data.bytes, previous_host, previous_port)
            .into_iter()
            .map(|offset| data.address + offset as u64)
            .collect();
    }

    if !records.is_empty() {
        let max = RECORD_HOST_SIZE - 1;
        if host.len() > max {
            return Err(PatchError::HostTooLong { max });
        }

        return Ok(Targets::Records(records));
    }

    let (layout, slots) = login_vector(memory, image_base)?;
    let max = slots.iter().map(|slot| slot.capacity).min().unwrap_or(0);
    if host.len() > max {
        return Err(PatchError::HostTooLong { max });
    }

    Ok(Targets::Vector(layout, slots))
}

/// Records written by an earlier patch: `host\0` at the start of a record whose port matches.
fn previous_records(data: &[u8], host: &str, port: u16) -> Vec<usize> {
    let needle = with_nul(host);
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = find(&data[from..], &needle).map(|offset| from + offset) {
        let port_at = offset + RECORD_HOST_SIZE;
        let starts_record = offset == 0 || data[offset - 1] == 0;
        if starts_record && data.get(port_at..port_at + 2) == Some(&port.to_le_bytes()[..]) {
            found.push(offset);
        }
        from = offset + 1;
    }

    found
}

/// The login servers a 10.11+ client currently uses, as `(host, port)`. Clients that keep their servers
/// in `.data` records are not covered (their records are only recognizable before they are patched).
pub fn current_login_servers(memory: &dyn Memory, image_base: u64) -> Result<Vec<(String, u16)>, PatchError> {
    let (layout, slots) = login_vector(memory, image_base)?;
    slots
        .iter()
        .map(|slot| {
            let size = read_u32(memory, slot.entry + 20)? as usize;
            let host = String::from_utf8_lossy(&memory.read(slot.text, size)?).into_owned();
            let port = memory.read(slot.entry + layout.port_offset, 2)?;
            Ok((host, u16::from_le_bytes([port[0], port[1]])))
        })
        .collect()
}

/// Lets a second client start by turning the guard of its single-instance check into a plain jump.
/// Returns whether a known check was found.
pub fn disable_single_instance(memory: &dyn Memory, image_base: u64) -> bool {
    let Ok(text) = read_section(memory, image_base, ".text") else {
        return false;
    };
    SINGLE_INSTANCE_CHECKS.iter().any(|check| {
        find_pattern(&text.bytes, check.signature.bytes, check.signature.mask).is_some_and(|found| {
            memory
                .write(text.address + found as u64 + check.offset, &[JUMP_SHORT])
                .is_ok()
        })
    })
}

struct Slot {
    entry: u64,
    text: u64,
    capacity: usize,
}

/// Finds the login-server vector of a 10.11+ client through the code that walks it, and reads where each
/// entry's `std::string` keeps its text.
fn login_vector(
    memory: &dyn Memory,
    image_base: u64,
) -> Result<(&'static LoginVector, Vec<Slot>), PatchError> {
    let text = read_section(memory, image_base, ".text")?;
    let (layout, found) = [&LOGIN_VECTOR_1011, &LOGIN_VECTOR_1050]
        .into_iter()
        .find_map(|layout| {
            find_pattern(&text.bytes, layout.signature.bytes, layout.signature.mask)
                .map(|found| (layout, found))
        })
        .ok_or(PatchError::UnsupportedClient)?;
    let end_pointer = u64::from(u32_at(&text.bytes, found + VECTOR_END_OPERAND));
    let begin_pointer = u64::from(u32_at(&text.bytes, found + VECTOR_BEGIN_OPERAND));
    let begin = u64::from(read_u32(memory, begin_pointer)?);
    let end = u64::from(read_u32(memory, end_pointer)?);
    if end <= begin || (end - begin) % layout.entry_size != 0 {
        return Err(PatchError::UnsupportedClient);
    }

    let mut slots = Vec::new();
    for entry in (begin..end).step_by(layout.entry_size as usize) {
        let bytes = memory.read(entry, layout.entry_size as usize)?;
        let capacity = u32_at(&bytes, 24);
        let text = if capacity > INLINE_CAPACITY {
            u64::from(u32_at(&bytes, 4))
        } else {
            entry + 4
        };
        slots.push(Slot {
            entry,
            text,
            capacity: capacity as usize,
        });
    }

    Ok((layout, slots))
}

fn read_u32(memory: &dyn Memory, address: u64) -> Result<u32, PatchError> {
    Ok(u32_at(&memory.read(address, 4)?, 0))
}

fn with_nul(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::fake::{FakeImage, FakeMemory};
    use crate::patch::keys::{
        CIPSOFT_RSA_KEYS, LOGIN_VECTOR_1011, LOGIN_VECTOR_1050, LoginVector, OT_RSA_DECIMAL,
    };

    const BASE: u64 = 0x0040_0000;
    const GLOBALS: u64 = 0x0050_0000;
    const ENTRIES: u64 = 0x0060_0000;
    const HEAP: u64 = 0x0070_0000;

    fn record(hostname: &str, port: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; 112];
        bytes[..hostname.len()].copy_from_slice(hostname.as_bytes());
        bytes[100..102].copy_from_slice(&port.to_le_bytes());
        bytes
    }

    fn data_with_records() -> Vec<u8> {
        let mut data = vec![0u8; 0x10];
        data.extend(record("login01.tibia.com", 7171));
        data.extend(record("tibia01.cipsoft.com", 7171));
        data
    }

    /// `.text` holding `layout`'s signature at 0x20, with the vector end/begin operands pointing at
    /// `GLOBALS + 4` and `GLOBALS`.
    fn text_with_vector(layout: &LoginVector) -> Vec<u8> {
        let mut code = layout.signature.bytes.to_vec();
        code[19..23].copy_from_slice(&((GLOBALS + 4) as u32).to_le_bytes());
        code[27..31].copy_from_slice(&(GLOBALS as u32).to_le_bytes());
        let mut text = vec![0x90u8; 0x20];
        text.extend(code);
        text.extend([0x90u8; 0x20]);
        text
    }

    fn globals(count: u64, entry_size: u64) -> Vec<u8> {
        let mut bytes = (ENTRIES as u32).to_le_bytes().to_vec();
        bytes.extend(((ENTRIES + count * entry_size) as u32).to_le_bytes());
        bytes
    }

    /// One MSVC x86 `std::string` entry: text pointer (or inline text) at +4, size at +20, capacity at +24.
    fn entry(
        entry_size: usize,
        port_offset: usize,
        text: &[u8],
        heap: Option<u64>,
        capacity: u32,
    ) -> Vec<u8> {
        let mut bytes = vec![0u8; entry_size];
        match heap {
            Some(address) => bytes[4..8].copy_from_slice(&(address as u32).to_le_bytes()),
            None => bytes[4..4 + text.len()].copy_from_slice(text),
        }
        bytes[20..24].copy_from_slice(&(text.len() as u32).to_le_bytes());
        bytes[24..28].copy_from_slice(&capacity.to_le_bytes());
        bytes[port_offset..port_offset + 2].copy_from_slice(&7171u16.to_le_bytes());
        bytes
    }

    fn heap_string(text: &str) -> Vec<u8> {
        let mut bytes = vec![0u8; 32];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        bytes
    }

    fn vector_1050(second_capacity: u32) -> FakeMemory {
        let mut entries = entry(48, 40, b"login01.tibia.com", Some(HEAP), 31);
        entries.extend(entry(
            48,
            40,
            b"login02.tibia.com",
            Some(HEAP + 0x100),
            second_capacity,
        ));
        FakeImage::new(BASE)
            .section(".text", text_with_vector(&LOGIN_VECTOR_1050))
            .section(".data", vec![0; 0x40])
            .region(GLOBALS, globals(2, 48))
            .region(ENTRIES, entries)
            .region(HEAP, heap_string("login01.tibia.com"))
            .region(HEAP + 0x100, heap_string("login02.tibia.com"))
            .build()
    }

    fn u16_at(memory: &FakeMemory, address: u64) -> u16 {
        u16::from_le_bytes(memory.bytes_at(address, 2).try_into().unwrap())
    }

    #[test]
    fn replaces_the_cipsoft_key() {
        let mut rdata = b"junk\0".to_vec();
        rdata.extend(CIPSOFT_RSA_KEYS[1].as_bytes());
        rdata.extend(b"\0tail");
        let memory = FakeImage::new(BASE).section(".rdata", rdata).build();
        patch_rsa_key(&memory, BASE).unwrap();
        let at = memory.section_address(".rdata") + 5;
        assert_eq!(memory.bytes_at(at, 309), OT_RSA_DECIMAL.as_bytes());
        assert_eq!(memory.bytes_at(at + 309, 5), b"\0tail");
    }

    #[test]
    fn unknown_key_is_unsupported() {
        let memory = FakeImage::new(BASE).section(".rdata", vec![b'7'; 400]).build();
        assert_eq!(patch_rsa_key(&memory, BASE), Err(PatchError::UnsupportedClient));
    }

    #[test]
    fn points_data_records() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".data", data_with_records())
            .build();
        point_login_servers(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        let data = memory.section_address(".data");
        for record in [data + 0x10, data + 0x10 + 112] {
            assert_eq!(memory.bytes_at(record, 11), b"192.0.2.10\0");
            assert_eq!(u16_at(&memory, record + 100), 7172);
        }
    }

    #[test]
    fn record_host_too_long() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".data", data_with_records())
            .build();
        let data = memory.section_address(".data");
        let before = memory.bytes_at(data, 0x10 + 224);
        assert_eq!(
            point_login_servers(&memory, BASE, &"a".repeat(100), 7171, None),
            Err(PatchError::HostTooLong { max: 99 })
        );
        assert_eq!(memory.bytes_at(data, 0x10 + 224), before);
    }

    #[test]
    fn non_ascii_host_is_rejected() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".data", data_with_records())
            .build();
        let data = memory.section_address(".data");
        let before = memory.bytes_at(data, 0x10 + 224);
        assert_eq!(
            point_login_servers(&memory, BASE, "café.example", 7171, None),
            Err(PatchError::NonAsciiHost)
        );
        assert_eq!(memory.bytes_at(data, 0x10 + 224), before);
    }

    #[test]
    fn points_login_vector_1050() {
        let memory = vector_1050(31);
        point_login_servers(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        for (index, buffer) in [HEAP, HEAP + 0x100].into_iter().enumerate() {
            let entry = ENTRIES + index as u64 * 48;
            assert_eq!(memory.bytes_at(buffer, 11), b"192.0.2.10\0");
            assert_eq!(memory.bytes_at(entry + 20, 4), 10u32.to_le_bytes());
            assert_eq!(u16_at(&memory, entry + 40), 7172);
        }
    }

    #[test]
    fn vector_checks_every_capacity_before_writing() {
        let memory = vector_1050(5);
        assert_eq!(
            point_login_servers(&memory, BASE, "localhost", 7171, None),
            Err(PatchError::HostTooLong { max: 5 })
        );
        assert_eq!(memory.bytes_at(HEAP, 18), b"login01.tibia.com\0");
    }

    #[test]
    fn points_login_vector_1011_inline_string() {
        let memory = FakeImage::new(BASE)
            .section(".text", text_with_vector(&LOGIN_VECTOR_1011))
            .section(".data", vec![0; 0x40])
            .region(GLOBALS, globals(1, 56))
            .region(ENTRIES, entry(56, 48, b"short.host", None, 15))
            .build();
        point_login_servers(&memory, BASE, "10.0.0.1", 7172, None).unwrap();
        assert_eq!(memory.bytes_at(ENTRIES + 4, 9), b"10.0.0.1\0");
        assert_eq!(memory.bytes_at(ENTRIES + 20, 4), 8u32.to_le_bytes());
        assert_eq!(u16_at(&memory, ENTRIES + 48), 7172);
    }

    #[test]
    fn nothing_recognizable_is_unsupported() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 64])
            .section(".data", vec![0; 64])
            .build();
        assert_eq!(
            point_login_servers(&memory, BASE, "host", 7171, None),
            Err(PatchError::UnsupportedClient)
        );
    }

    #[test]
    fn disables_single_instance() {
        let check = &crate::patch::keys::SINGLE_INSTANCE_CHECKS[1];
        let mut text = vec![0x90u8; 0x20];
        text.extend(check.signature.bytes);
        let memory = FakeImage::new(BASE).section(".text", text).build();
        assert!(disable_single_instance(&memory, BASE));
        let at = memory.section_address(".text") + 0x20 + check.offset;
        assert_eq!(memory.bytes_at(at, 1), [0xEB]);
    }

    #[test]
    fn no_signature_leaves_text_unchanged() {
        let memory = FakeImage::new(BASE).section(".text", vec![0x90; 64]).build();
        assert!(!disable_single_instance(&memory, BASE));
        assert_eq!(
            memory.bytes_at(memory.section_address(".text"), 64),
            vec![0x90; 64]
        );
    }

    #[test]
    fn reads_back_the_login_servers() {
        let memory = vector_1050(31);
        assert_eq!(
            current_login_servers(&memory, BASE).unwrap(),
            [
                ("login01.tibia.com".to_string(), 7171),
                ("login02.tibia.com".to_string(), 7171)
            ]
        );
        point_login_servers(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        assert!(
            current_login_servers(&memory, BASE)
                .unwrap()
                .iter()
                .all(|(h, p)| h == "192.0.2.10" && *p == 7172)
        );

        let records = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".data", data_with_records())
            .build();
        point_login_servers(&records, BASE, "10.0.0.1", 7172, None).unwrap();
        assert_eq!(
            current_login_servers(&records, BASE),
            Err(PatchError::UnsupportedClient)
        );
    }

    fn rdata_with_cipsoft_key() -> Vec<u8> {
        let mut rdata = b"\0".to_vec();
        rdata.extend(CIPSOFT_RSA_KEYS[0].as_bytes());
        rdata.push(0);
        rdata
    }

    #[test]
    fn already_patched_key_is_accepted() {
        let mut rdata = b"\0".to_vec();
        rdata.extend(OT_RSA_DECIMAL.as_bytes());
        rdata.push(0);
        let memory = FakeImage::new(BASE).section(".rdata", rdata.clone()).build();
        assert_eq!(patch_rsa_key(&memory, BASE), Ok(()));
        assert_eq!(
            memory.bytes_at(memory.section_address(".rdata"), rdata.len()),
            rdata
        );
    }

    #[test]
    fn records_can_be_pointed_again_from_the_previous_server() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".data", data_with_records())
            .build();
        point_login_servers(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        point_login_servers(&memory, BASE, "10.0.0.5", 7175, Some(("192.0.2.10", 7172))).unwrap();
        let data = memory.section_address(".data");
        for record in [data + 0x10, data + 0x10 + 112] {
            assert_eq!(memory.bytes_at(record, 9), b"10.0.0.5\0");
            assert_eq!(u16_at(&memory, record + 100), 7175);
        }
    }

    #[test]
    fn patched_records_without_the_previous_server_are_unsupported() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".data", data_with_records())
            .build();
        point_login_servers(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        assert_eq!(
            point_login_servers(&memory, BASE, "10.0.0.5", 7175, Some(("other.host", 7172))),
            Err(PatchError::UnsupportedClient)
        );
    }

    #[test]
    fn vector_can_be_pointed_twice() {
        let memory = vector_1050(31);
        point_login_servers(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        point_login_servers(&memory, BASE, "10.0.0.5", 7175, None).unwrap();
        assert!(
            current_login_servers(&memory, BASE)
                .unwrap()
                .iter()
                .all(|(h, p)| h == "10.0.0.5" && *p == 7175)
        );
    }

    #[test]
    fn point_client_validates_before_writing_the_key() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".rdata", rdata_with_cipsoft_key())
            .section(".data", data_with_records())
            .build();
        assert_eq!(
            point_client(&memory, BASE, &"a".repeat(100), 7171, None),
            Err(PatchError::HostTooLong { max: 99 })
        );
        let rdata = memory.section_address(".rdata");
        assert_eq!(memory.bytes_at(rdata + 1, 309), CIPSOFT_RSA_KEYS[0].as_bytes());
    }

    #[test]
    fn point_client_patches_key_and_servers() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0; 16])
            .section(".rdata", rdata_with_cipsoft_key())
            .section(".data", data_with_records())
            .build();
        point_client(&memory, BASE, "192.0.2.10", 7172, None).unwrap();
        assert_eq!(
            memory.bytes_at(memory.section_address(".rdata") + 1, 309),
            OT_RSA_DECIMAL.as_bytes()
        );
        assert_eq!(
            memory.bytes_at(memory.section_address(".data") + 0x10, 11),
            b"192.0.2.10\0"
        );
    }
}
