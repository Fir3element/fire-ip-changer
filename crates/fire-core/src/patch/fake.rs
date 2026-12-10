use std::cell::RefCell;

use super::{Memory, PatchError};

const SECTION_ALIGNMENT: u64 = 0x1000;
const E_LFANEW: usize = 0x80;

pub struct FakeImage {
    base: u64,
    sections: Vec<(String, Vec<u8>)>,
    regions: Vec<(u64, Vec<u8>)>,
}

impl FakeImage {
    pub fn new(base: u64) -> Self {
        Self {
            base,
            sections: Vec::new(),
            regions: Vec::new(),
        }
    }

    pub fn section(mut self, name: &str, bytes: Vec<u8>) -> Self {
        self.sections.push((name.to_owned(), bytes));
        self
    }

    /// Memory outside the image, such as heap buffers a vector entry points to.
    pub fn region(mut self, address: u64, bytes: Vec<u8>) -> Self {
        self.regions.push((address, bytes));
        self
    }

    pub fn build(self) -> FakeMemory {
        let mut headers = vec![0u8; SECTION_ALIGNMENT as usize];
        headers[0..2].copy_from_slice(b"MZ");
        headers[0x3C..0x40].copy_from_slice(&(E_LFANEW as u32).to_le_bytes());
        headers[E_LFANEW..E_LFANEW + 4].copy_from_slice(b"PE\0\0");
        let file_header = E_LFANEW + 4;
        headers[file_header..file_header + 2].copy_from_slice(&0x014Cu16.to_le_bytes());
        headers[file_header + 2..file_header + 4]
            .copy_from_slice(&(self.sections.len() as u16).to_le_bytes());
        headers[file_header + 18..file_header + 20].copy_from_slice(&0x0002u16.to_le_bytes());

        let mut regions = vec![(self.base, headers)];
        let mut names = Vec::new();
        let mut rva = SECTION_ALIGNMENT;
        for (index, (name, bytes)) in self.sections.into_iter().enumerate() {
            let entry = file_header + 20 + index * 40;
            let header = &mut regions[0].1;
            let mut raw_name = [0u8; 8];
            raw_name[..name.len()].copy_from_slice(name.as_bytes());
            header[entry..entry + 8].copy_from_slice(&raw_name);
            header[entry + 8..entry + 12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
            header[entry + 12..entry + 16].copy_from_slice(&(rva as u32).to_le_bytes());
            names.push((name, self.base + rva));
            let size = (bytes.len() as u64).div_ceil(SECTION_ALIGNMENT).max(1) * SECTION_ALIGNMENT;
            regions.push((self.base + rva, bytes));
            rva += size;
        }

        regions.extend(self.regions);
        FakeMemory {
            regions: RefCell::new(regions),
            sections: names,
        }
    }
}

pub struct FakeMemory {
    regions: RefCell<Vec<(u64, Vec<u8>)>>,
    sections: Vec<(String, u64)>,
}

impl FakeMemory {
    pub fn bytes_at(&self, address: u64, len: usize) -> Vec<u8> {
        self.read(address, len).expect("address inside a region")
    }

    pub fn section_address(&self, name: &str) -> u64 {
        self.sections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| *a)
            .expect("known section")
    }

    fn locate(&self, address: u64, len: usize) -> Option<(usize, usize)> {
        self.regions
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(index, (start, bytes))| {
                let offset = address.checked_sub(*start)? as usize;
                (offset + len <= bytes.len()).then_some((index, offset))
            })
    }
}

impl Memory for FakeMemory {
    fn read(&self, address: u64, len: usize) -> Result<Vec<u8>, PatchError> {
        let (index, offset) = self.locate(address, len).ok_or(PatchError::Read { address })?;
        Ok(self.regions.borrow()[index].1[offset..offset + len].to_vec())
    }

    fn write(&self, address: u64, bytes: &[u8]) -> Result<(), PatchError> {
        let (index, offset) = self
            .locate(address, bytes.len())
            .ok_or(PatchError::Write { address })?;
        self.regions.borrow_mut()[index].1[offset..offset + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_outside_the_image_are_readable_and_bounded() {
        let memory = FakeImage::new(0x0040_0000)
            .region(0x0100_0000, b"heap".to_vec())
            .build();
        assert_eq!(memory.bytes_at(0x0100_0000, 4), b"heap");
        assert_eq!(
            memory.read(0x0100_0002, 4),
            Err(PatchError::Read { address: 0x0100_0002 })
        );
    }
}
