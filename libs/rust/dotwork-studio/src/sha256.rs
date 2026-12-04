//! Content hashes for the project store: SHA-256 from the `sha2` crate, written as `sha256:<64 lower
//! case hex digits>`, the same form dotwork-export's `content_hash` writes, so a blob id, a file
//! revision and a `.dotwork` asset hash of the same bytes are the same string.

use sha2::{Digest, Sha256};

/// The prefix every hash carries, so a later algorithm can sit beside it.
pub const HASH_PREFIX: &str = "sha256:";

/// The 64 lower-case hex digits of the bytes' SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// `sha256:<hex>` of the bytes.
pub fn content_hash(bytes: &[u8]) -> String {
    format!("{HASH_PREFIX}{}", sha256_hex(bytes))
}

/// The hex digits of a `sha256:` hash, or `None` when the text isn't exactly one (prefix, then 64
/// lower-case hex digits).
pub fn hash_hex(hash: &str) -> Option<&str> {
    let hex = hash.strip_prefix(HASH_PREFIX)?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(hex)
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_vectors_in_the_export_form() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(content_hash(b"abc"), "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hash_hex(&content_hash(b"abc")), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(hash_hex("sha256:ABC"), None);
        assert_eq!(hash_hex(&content_hash(b"x").to_uppercase()), None);
        assert_eq!(hash_hex("sha256:../../etc/passwd"), None);
    }
}
