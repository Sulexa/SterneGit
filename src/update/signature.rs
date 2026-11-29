use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};

pub(crate) const KEY_BYTES: usize = 32;
pub(crate) const SIGNATURE_SUFFIX: &str = ".sig";
pub(crate) const RELEASE_KEY: [u8; KEY_BYTES] = [
    0xdb, 0x73, 0xb3, 0x99, 0xa7, 0x4b, 0x33, 0x4c, 0x9f, 0x23, 0x9d, 0x64, 0xb1, 0xb0, 0x41, 0xd8, 0xd7, 0xa5, 0x31, 0x46,
    0x76, 0xf7, 0x12, 0xff, 0x53, 0xad, 0xfb, 0xe7, 0xa3, 0x4d, 0x1a, 0x6a,
];

pub(crate) fn signed_by(key: &[u8; KEY_BYTES], feed: &[u8], signature: &[u8]) -> bool {
    let Some(raw) = std::str::from_utf8(signature).ok().and_then(|text| STANDARD.decode(text.trim()).ok()) else {
        return false;
    };
    let (Ok(key), Ok(signature)) = (VerifyingKey::from_bytes(key), Signature::from_slice(&raw)) else {
        return false;
    };
    key.verify_strict(feed, &signature).is_ok()
}

#[cfg(test)]
pub(crate) mod fixtures {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use ed25519_dalek::{Signer as _, SigningKey};

    use super::KEY_BYTES;

    const SEED: [u8; KEY_BYTES] = [7; KEY_BYTES];

    pub(crate) fn test_key() -> [u8; KEY_BYTES] {
        SigningKey::from_bytes(&SEED).verifying_key().to_bytes()
    }

    pub(crate) fn signature_of(feed: &[u8]) -> String {
        STANDARD.encode(SigningKey::from_bytes(&SEED).sign(feed).to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RELEASE_KEY,
        fixtures::{signature_of, test_key},
        signed_by,
    };

    #[test]
    fn only_the_exact_feed_signed_with_the_trusted_key_passes() {
        let feed = br#"{"version":"9.0.0"}"#;
        let signature = signature_of(feed);
        assert!(signed_by(&test_key(), feed, signature.as_bytes()));
        assert!(signed_by(&test_key(), feed, format!("{signature}\n").as_bytes()));
        assert!(!signed_by(&test_key(), br#"{"version":"9.0.1"}"#, signature.as_bytes()));
        assert!(!signed_by(&RELEASE_KEY, feed, signature.as_bytes()));
        for strange in ["", "not base64", "AAAA"] {
            assert!(!signed_by(&test_key(), feed, strange.as_bytes()), "{strange}");
        }
    }
}
