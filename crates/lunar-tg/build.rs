use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;

fn main() {
    // TDLib: download the prebuilt libtdjson matching tdlib-rs and link it.
    tdlib_rs::build::build(None);
    // For the app's build script (rpath), through `links = "lunar_tdjson"`.
    println!("cargo:lib_dir={}/tdlib/lib", std::env::var("OUT_DIR").unwrap());

    embed_api_keys();
}

/// Writes `$OUT_DIR/api_keys.rs` for `src/keys.rs`: the api_id / api_hash from the
/// build environment or the workspace's `api.env`, XOR-masked with a random key.
fn embed_api_keys() {
    // api.env sits at the top of the workspace (it is gitignored there).
    let api_env = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../api.env");
    println!("cargo:rerun-if-changed={}", api_env.display());
    println!("cargo:rerun-if-env-changed=LUNAR_API_ID");
    println!("cargo:rerun-if-env-changed=LUNAR_API_HASH");

    let file = std::fs::read_to_string(&api_env).unwrap_or_default();
    let lookup = |name: &str| -> Option<String> {
        std::env::var(name).ok().or_else(|| {
            file.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(key, _)| key.trim() == name)
                .map(|(_, value)| value.trim().trim_matches('"').to_owned())
        })
    };

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("api_keys.rs");
    let code = match (lookup("LUNAR_API_ID"), lookup("LUNAR_API_HASH")) {
        (Some(id), Some(hash)) if !id.is_empty() && !hash.is_empty() => {
            let mask: Vec<u8> = (0..32)
                .map(|i| {
                    let mut hasher = RandomState::new().build_hasher();
                    hasher.write_usize(i);
                    // Never 0, so no byte is stored as itself.
                    (hasher.finish() as u8) | 1
                })
                .collect();
            let masked = |value: &str| -> Vec<u8> {
                value.bytes().zip(mask.iter().cycle()).map(|(b, m)| b ^ m).collect()
            };
            format!(
                "static EMBEDDED: Option<(&[u8], &[u8], &[u8])> = Some((&{:?}, &{:?}, &{:?}));\n",
                masked(&id),
                masked(&hash),
                mask
            )
        }
        _ => {
            println!("cargo:warning=api.env not found: the build has no API keys, set LUNAR_API_ID/LUNAR_API_HASH at run time");
            "static EMBEDDED: Option<(&[u8], &[u8], &[u8])> = None;\n".to_owned()
        }
    };
    std::fs::write(out, code).unwrap();
}
