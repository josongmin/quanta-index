//! Original installation custody for protected Text reads.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{index::Digest, native_protocol::NativeProtectedTextReadScopeV1};

pub const MAX_PROTECTED_TEXT_GRANT_BYTES_V1: usize = 16 * 1024;

/// The Original owner publishes this grant in its authenticated installation
/// directory, with the manifest digest taken from its retained observation.
/// Publish the complete observation before making the approved grant visible.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeProtectedTextGrantV1 {
    pub q_config_sha256: Digest,
    pub installation_scope: Digest,
    pub query_uid: u32,
    pub scope: NativeProtectedTextReadScopeV1,
    pub source_cut: Digest,
    pub observation_digest: Digest,
    pub observation_policy: Digest,
}

pub fn native_protected_text_grant_name_v1(
    uid: u32,
    scope: &NativeProtectedTextReadScopeV1,
) -> Result<String, serde_json::Error> {
    let mut digest = Sha256::new();
    digest.update(b"quanta-index/original-protected-text-grant/v1\0");
    serde_json::to_writer(&mut digest, &(uid, scope))?;
    Ok(format!("text-read-v1-{:x}.json", digest.finalize()))
}

pub fn native_protected_text_observation_name_v1(observation: Digest) -> String {
    use std::fmt::Write as _;
    let mut name = String::from("text-observation-v1-");
    for byte in observation.0 {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".bin");
    name
}
