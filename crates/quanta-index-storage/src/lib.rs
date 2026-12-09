//! Durable immutable objects and bounded persistent maps for the native index.
//!
//! This crate stores candidates. The catalog remains the sole authority for
//! publication, reachability, tickets, and physical reclamation.

mod map;
mod object;
mod scratch;

#[cfg(any(test, feature = "raw-source-pack-experiment"))]
pub use object::RawSourcePack;
pub use object::{
    FileObjectReader, FileObjectStore, ManagedObjectIo, ObjectIoObservation, ObjectIoSnapshot,
    SourceBodyRecoveryTargetV1, SourceRecoveryFullFileV1,
};
#[cfg(feature = "raw-source-pack-experiment")]
pub use object::{RawSourcePackObjects, RawSourcePackObservation, RawSourcePackSet};
pub use scratch::FileScratchSpace;
