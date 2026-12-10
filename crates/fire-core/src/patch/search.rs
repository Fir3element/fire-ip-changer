/// Offset of the first occurrence of `needle`.
pub fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }

    haystack.windows(needle.len()).position(|window| window == needle)
}

/// Offset of the first match of `pattern`, where `?` in `mask` marks a byte that may be anything (an
/// address or an immediate that changes between builds).
pub fn find_pattern(haystack: &[u8], pattern: &[u8], mask: &[u8]) -> Option<usize> {
    debug_assert_eq!(pattern.len(), mask.len());
    if pattern.is_empty() {
        return None;
    }

    haystack.windows(pattern.len()).position(|window| {
        window
            .iter()
            .zip(pattern)
            .zip(mask)
            .all(|((byte, expected), m)| *m == b'?' || byte == expected)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_first_occurrence() {
        assert_eq!(find(b"xxabcabc", b"abc"), Some(2));
    }

    #[test]
    fn finds_match_after_partial_prefix() {
        assert_eq!(find(b"aab", b"ab"), Some(1));
    }

    #[test]
    fn finds_match_at_end() {
        assert_eq!(find(b"xyzab", b"ab"), Some(3));
    }

    #[test]
    fn missing_needle_is_none() {
        assert_eq!(find(b"abc", b"abd"), None);
        assert_eq!(find(b"ab", b"abc"), None);
    }

    #[test]
    fn empty_needle_is_none() {
        assert_eq!(find(b"abc", b""), None);
    }

    #[test]
    fn pattern_wildcards() {
        assert_eq!(
            find_pattern(b"\x09\x01\x02\x03", b"\x01\x00\x03", b"x?x"),
            Some(1)
        );
        assert_eq!(find_pattern(b"\x01\x02\x04", b"\x01\x00\x03", b"x?x"), None);
    }
}
