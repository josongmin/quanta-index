//! Offline admission of the exact Original receipt body and roster by the installed Q image.

use std::io::Read;

use quanta_index_contract::{
    native_independent_source_recovery_v1::{
        IndependentFullOriginalReceiptV1, MAX_INDEPENDENT_FULL_ORIGINAL_BODY_BYTES_V1,
    },
    source_observation_manifest_v1::MAX_WIRE_BYTES_V1,
};

pub(super) fn verify(mut input: impl Read) -> Result<(), String> {
    let mut prefix = [0_u8; 4];
    input
        .read_exact(&mut prefix)
        .map_err(|error| error.to_string())?;
    let size = usize::try_from(u32::from_be_bytes(prefix)).map_err(|error| error.to_string())?;
    if !(1..=MAX_INDEPENDENT_FULL_ORIGINAL_BODY_BYTES_V1).contains(&size) {
        return Err("Original receipt body exceeds its wire bound or is empty".into());
    }
    let mut body = vec![0; size];
    input
        .read_exact(&mut body)
        .map_err(|error| error.to_string())?;
    let receipt: IndependentFullOriginalReceiptV1 =
        serde_json::from_slice(&body).map_err(|error| error.to_string())?;
    let mut roster = Vec::new();
    let _read = input
        .take(MAX_WIRE_BYTES_V1 as u64 + 1)
        .read_to_end(&mut roster)
        .map_err(|error| error.to_string())?;
    let _verified = receipt
        .reopen_roster_v1(&roster)
        .map_err(|error| error.to_string())?;
    Ok(())
}
