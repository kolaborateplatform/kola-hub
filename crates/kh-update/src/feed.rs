//! The signed list of the newest build. Nothing in it is believed until the signature checks out.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;
use std::collections::BTreeMap;

use crate::Error;

/// Names the product inside the signed text, so a signature made for something else is refused.
const PRODUCT: &str = "kola-hub";
/// Longest notes shown to a person.
const MAX_NOTES_CHARS: usize = 1_000;
/// Largest download accepted.
const MAX_DOWNLOAD_BYTES: u64 = 200 << 20;
const SHA256_HEX_CHARS: usize = 64;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
struct Payload {
    product: String,
    version: String,
    #[serde(default)]
    notes: String,
    files: BTreeMap<String, FileEntry>,
}

#[derive(Deserialize)]
struct FileEntry {
    url: String,
    sha256: String,
    size: u64,
}

/// A version written as three numbers, which is the only form releases use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version([u32; 3]);

impl Version {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            let part = parts.next()?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *number = part.parse().ok()?;
        }
        parts.next().is_none().then_some(Self(numbers))
    }
}

/// The newest build for this kind of computer.
pub(crate) struct Release {
    pub(crate) version: Version,
    pub(crate) version_text: String,
    pub(crate) notes: String,
    pub(crate) url: String,
    pub(crate) sha256: String,
    pub(crate) size: u64,
}

/// The last part of a download address as a plain file name. `None` for anything that could leave the
/// folder it is joined to.
pub(crate) fn file_name(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let last = path.rsplit('/').next()?;
    let mut raw = Vec::new();
    let mut bytes = last.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let pair = [bytes.next()?, bytes.next()?];
            raw.push(u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?);
        } else {
            raw.push(b);
        }
    }
    let name = String::from_utf8(raw).ok()?;
    let bad = name.is_empty()
        || name.starts_with('.')
        || name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || c.is_control());
    (!bad).then_some(name)
}

/// Checks the signature, then the contents. `None` means the list has nothing for `platform`.
pub(crate) fn open(
    bytes: &[u8],
    public_key: &[u8],
    platform: &str,
) -> Result<Option<Release>, Error> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| Error::Rejected)?;
    let signature = STANDARD
        .decode(&envelope.signature)
        .map_err(|_| Error::Rejected)?;
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(envelope.payload.as_bytes(), &signature)
        .map_err(|_| Error::Rejected)?;
    let mut payload: Payload =
        serde_json::from_str(&envelope.payload).map_err(|_| Error::Rejected)?;
    if payload.product != PRODUCT {
        return Err(Error::Rejected);
    }
    let version = Version::parse(&payload.version).ok_or(Error::Rejected)?;
    let Some(file) = payload.files.remove(platform) else {
        return Ok(None);
    };
    let hash_ok =
        file.sha256.len() == SHA256_HEX_CHARS && file.sha256.bytes().all(|b| b.is_ascii_hexdigit());
    if !hash_ok || file.size == 0 || file.size > MAX_DOWNLOAD_BYTES {
        return Err(Error::Rejected);
    }
    Ok(Some(Release {
        version,
        version_text: payload.version,
        notes: payload.notes.chars().take(MAX_NOTES_CHARS).collect(),
        url: file.url,
        sha256: file.sha256.to_ascii_lowercase(),
        size: file.size,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_order_by_number_and_odd_forms_are_refused() {
        let v = |t| Version::parse(t).expect("version");
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        for bad in [
            "1.0",
            "1.0.0.0",
            "v1.0.0",
            "1.0.0-beta",
            "1..0",
            "+1.0.0",
            "",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }
}
