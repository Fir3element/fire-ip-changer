use super::{Memory, PatchError};

const SECTION_HEADER_SIZE: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Where the section starts in the client's address space.
    pub address: u64,
    pub bytes: Vec<u8>,
}

/// Reads the section named exactly `name` (".text" does not match ".textbss").
pub fn read_section(memory: &dyn Memory, image_base: u64, name: &'static str) -> Result<Section, PatchError> {
    let dos = memory.read(image_base, 0x40)?;
    if &dos[0..2] != b"MZ" {
        return Err(PatchError::NotAnImage);
    }

    let nt = image_base + u64::from(u32_at(&dos, 0x3C));
    let headers = memory.read(nt, 24)?;
    if &headers[0..4] != b"PE\0\0" {
        return Err(PatchError::NotAnImage);
    }

    let section_count = usize::from(u16_at(&headers, 6));
    let optional_header_size = u64::from(u16_at(&headers, 20));
    let table = memory.read(
        nt + 24 + optional_header_size,
        section_count * SECTION_HEADER_SIZE,
    )?;

    let mut wanted = [0u8; 8];
    wanted[..name.len()].copy_from_slice(name.as_bytes());
    let (entries, _) = table.as_chunks::<SECTION_HEADER_SIZE>();
    let entry = entries
        .iter()
        .find(|entry| entry[..8] == wanted)
        .ok_or(PatchError::MissingSection(name))?;
    let address = image_base + u64::from(u32_at(entry, 12));
    let bytes = memory.read(address, u32_at(entry, 8) as usize)?;
    Ok(Section { address, bytes })
}

pub(crate) fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

pub(crate) fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("four bytes"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::fake::FakeImage;

    const BASE: u64 = 0x0040_0000;

    #[test]
    fn reads_named_section() {
        let memory = FakeImage::new(BASE)
            .section(".text", vec![0xCC; 16])
            .section(".rdata", b"hello".to_vec())
            .build();
        let section = read_section(&memory, BASE, ".rdata").unwrap();
        assert_eq!(section.address, BASE + 0x2000);
        assert_eq!(section.address, memory.section_address(".rdata"));
        assert_eq!(section.bytes, b"hello");
    }

    #[test]
    fn text_does_not_match_textbss() {
        let memory = FakeImage::new(BASE)
            .section(".textbss", vec![1; 4])
            .section(".text", vec![2; 4])
            .build();
        assert_eq!(read_section(&memory, BASE, ".text").unwrap().bytes, [2; 4]);
    }

    #[test]
    fn missing_section_is_an_error() {
        let memory = FakeImage::new(BASE).section(".text", vec![0; 4]).build();
        assert_eq!(
            read_section(&memory, BASE, ".data"),
            Err(PatchError::MissingSection(".data"))
        );
    }

    #[test]
    fn garbage_is_not_an_image() {
        let memory = FakeImage::new(BASE).build();
        memory.write(BASE, b"ZZ").unwrap();
        assert_eq!(read_section(&memory, BASE, ".text"), Err(PatchError::NotAnImage));
    }
}
