//! Tibia 11 and newer (64-bit): login web service URLs and the RSA key, patched before the client runs.
//!
//! Both live in `.rdata` as text: the service URLs in a `key=value` block, one per line, and the RSA
//! modulus as 256 uppercase hex digits between NUL bytes.

use super::keys::OT_RSA_HEX;
use super::pe::read_section;
use super::search::find;
use super::{Memory, PatchError};

/// The services a login goes through; both must point at the OT server's login service.
pub const LOGIN_URL_KEYS: [&str; 2] = ["loginWebService", "clientWebService"];

const HEX_KEY_DIGITS: usize = 256;

/// Points the client's login services at `url`. The client's file layout cannot grow, so the URL must fit
/// in the space of the original value; the rest is filled with spaces.
pub fn patch_login_urls(memory: &dyn Memory, image_base: u64, url: &str) -> Result<(), PatchError> {
    if !url.is_ascii() {
        return Err(PatchError::NonAsciiHost);
    }

    let rdata = read_section(memory, image_base, ".rdata")?;
    let values = LOGIN_URL_KEYS
        .iter()
        .map(|key| find_value(&rdata.bytes, key).ok_or(PatchError::UnsupportedClient))
        .collect::<Result<Vec<_>, _>>()?;
    let max = values.iter().map(|(_, len)| *len).min().unwrap_or(0);
    if url.len() > max {
        return Err(PatchError::UrlTooLong { max });
    }

    for (offset, len) in values {
        let mut value = url.as_bytes().to_vec();
        value.resize(len, b' ');
        memory.write(rdata.address + offset as u64, &value)?;
    }

    Ok(())
}

/// Replaces CipSoft's RSA modulus with the OpenTibia one.
pub fn patch_rsa_key(memory: &dyn Memory, image_base: u64) -> Result<(), PatchError> {
    let rdata = read_section(memory, image_base, ".rdata")?;
    let offset = find_hex_key(&rdata.bytes).ok_or(PatchError::UnsupportedClient)?;
    memory.write(rdata.address + offset as u64, OT_RSA_HEX.as_bytes())
}

/// Offset and length of the value of `key=` where the key starts a line.
fn find_value(block: &[u8], key: &str) -> Option<(usize, usize)> {
    let needle = format!("{key}=");
    let mut from = 0;
    while let Some(found) = find(&block[from..], needle.as_bytes()).map(|offset| from + offset) {
        let starts_line = found == 0 || matches!(block[found - 1], b'\n' | b'\r' | b'\0');
        if starts_line {
            let start = found + needle.len();
            let len = block[start..]
                .iter()
                .position(|b| matches!(b, b'\n' | b'\r' | b'\0'))?;
            return Some((start, len));
        }

        from = found + 1;
    }

    None
}

/// Offset of the first run of exactly 256 uppercase hex digits enclosed in NUL bytes.
fn find_hex_key(bytes: &[u8]) -> Option<usize> {
    let is_hex = |b: &u8| b.is_ascii_digit() || (b'A'..=b'F').contains(b);
    bytes
        .windows(HEX_KEY_DIGITS + 2)
        .position(|window| {
            window[0] == 0 && window[HEX_KEY_DIGITS + 1] == 0 && window[1..=HEX_KEY_DIGITS].iter().all(is_hex)
        })
        .map(|offset| offset + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::fake::FakeImage;
    use crate::patch::keys::{OT_RSA_DECIMAL, OT_RSA_HEX};

    const BASE: u64 = 0x1_4000_0000;
    const LOGIN: &str = "https://www.tibia.com/clientservices/loginservice.php";
    const CLIENT: &str = "https://www.tibia.com/clientservices/clientservices.php";

    fn url_block() -> Vec<u8> {
        format!(
            "\0tibiaPageUrl=https://www.tibia.com\nloginWebService={LOGIN}\nclientWebService={CLIENT}\n\0"
        )
        .into_bytes()
    }

    /// Decimal string to uppercase hex, by repeated division (test-only; the app never converts keys).
    fn decimal_to_hex(decimal: &str) -> String {
        let mut digits: Vec<u32> = decimal.bytes().map(|b| u32::from(b - b'0')).collect();
        let mut hex = Vec::new();
        while digits.iter().any(|&d| d != 0) {
            let mut remainder = 0;
            for digit in &mut digits {
                let value = remainder * 10 + *digit;
                *digit = value / 16;
                remainder = value % 16;
            }
            hex.push(char::from_digit(remainder, 16).unwrap().to_ascii_uppercase());
        }
        hex.iter().rev().collect()
    }

    #[test]
    fn ot_hex_is_the_same_key_as_the_decimal() {
        assert_eq!(OT_RSA_HEX.len(), 256);
        assert_eq!(decimal_to_hex(OT_RSA_DECIMAL), OT_RSA_HEX);
    }

    #[test]
    fn replaces_both_login_urls_with_padding() {
        let memory = FakeImage::new(BASE).section(".rdata", url_block()).build();
        let url = "http://127.0.0.1:8080/login";
        patch_login_urls(&memory, BASE, url).unwrap();
        let rdata = memory.section_address(".rdata");
        let text = String::from_utf8(memory.bytes_at(rdata, url_block().len())).unwrap();
        assert!(text.contains(&format!(
            "\nloginWebService={url}{}\n",
            " ".repeat(LOGIN.len() - url.len())
        )));
        assert!(text.contains(&format!(
            "\nclientWebService={url}{}\n",
            " ".repeat(CLIENT.len() - url.len())
        )));
        assert!(text.starts_with("\0tibiaPageUrl=https://www.tibia.com\n"));
    }

    #[test]
    fn url_too_long_is_rejected_and_nothing_written() {
        let memory = FakeImage::new(BASE).section(".rdata", url_block()).build();
        let url = format!("http://{}/login", "a".repeat(60));
        assert_eq!(
            patch_login_urls(&memory, BASE, &url),
            Err(PatchError::UrlTooLong { max: LOGIN.len() })
        );
        let rdata = memory.section_address(".rdata");
        assert_eq!(memory.bytes_at(rdata, url_block().len()), url_block());
    }

    #[test]
    fn key_must_start_a_line() {
        let block = format!("\0xloginWebService={LOGIN}\nclientWebService={CLIENT}\n\0").into_bytes();
        let memory = FakeImage::new(BASE).section(".rdata", block).build();
        assert_eq!(
            patch_login_urls(&memory, BASE, "http://h/l"),
            Err(PatchError::UnsupportedClient)
        );
    }

    #[test]
    fn missing_url_block_is_unsupported() {
        let memory = FakeImage::new(BASE).section(".rdata", vec![0; 64]).build();
        assert_eq!(
            patch_login_urls(&memory, BASE, "http://h/l"),
            Err(PatchError::UnsupportedClient)
        );
    }

    #[test]
    fn replaces_the_hex_key() {
        let cipsoft = "BC27F992A96B8E2A43F4DFBE1CEF8FD5".repeat(8);
        let rdata = format!("abc\0{cipsoft}\0def").into_bytes();
        let memory = FakeImage::new(BASE).section(".rdata", rdata).build();
        patch_rsa_key(&memory, BASE).unwrap();
        let at = memory.section_address(".rdata") + 4;
        assert_eq!(
            memory.bytes_at(at - 1, 258),
            format!("\0{OT_RSA_HEX}\0").into_bytes()
        );
    }

    #[test]
    fn no_hex_key_is_unsupported() {
        let short = format!("\0{}\0", "A".repeat(255)).into_bytes();
        let lowercase = format!("\0{}\0", "a".repeat(256)).into_bytes();
        for rdata in [short, lowercase] {
            let memory = FakeImage::new(BASE).section(".rdata", rdata).build();
            assert_eq!(patch_rsa_key(&memory, BASE), Err(PatchError::UnsupportedClient));
        }
    }
}
