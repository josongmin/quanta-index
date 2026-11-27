//! Immutable, document-partitioned Native Text.
pub(super) mod build;
pub(super) mod build_v2;
mod compact_v2;
pub(super) mod read;
mod retired;
#[cfg(test)]
pub(super) use retired::fixtures as retired_test_fixtures;
mod spill;
pub(super) mod wire;
pub(super) mod wire_v2;
