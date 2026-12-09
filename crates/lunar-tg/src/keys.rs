//! Telegram API credentials.
//!
//! `build.rs` bakes the values from `api.env` (or the build environment) into the
//! binary, XOR-masked with a random per-build key so they are not readable with
//! `strings`. This is obfuscation, not secrecy: the key ships in the same binary.
//! `LUNAR_API_ID` / `LUNAR_API_HASH` at run time take precedence.

// Defines `EMBEDDED: Option<(&[u8], &[u8], &[u8])>`: masked id, masked hash, mask.
include!(concat!(env!("OUT_DIR"), "/api_keys.rs"));

pub fn api_credentials() -> Option<(i32, String)> {
    let from_env = std::env::var("LUNAR_API_ID")
        .ok()
        .and_then(|id| id.trim().parse().ok())
        .zip(std::env::var("LUNAR_API_HASH").ok());
    from_env.or_else(embedded)
}

fn embedded() -> Option<(i32, String)> {
    let (id, hash, mask) = EMBEDDED?;
    // black_box keeps the optimizer from folding the plain values into the binary.
    let mask = std::hint::black_box(mask);
    let unmask = |bytes: &[u8]| -> String {
        let plain: Vec<u8> = bytes.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m).collect();
        String::from_utf8(plain).unwrap_or_default()
    };
    Some((unmask(id).parse().ok()?, unmask(hash)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_keys_unmask() {
        // Builds without api.env have nothing to check.
        if super::EMBEDDED.is_none() {
            return;
        }
        let (id, hash) = super::embedded().expect("embedded keys decode");
        assert!(id > 0);
        assert_eq!(hash.len(), 32);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
