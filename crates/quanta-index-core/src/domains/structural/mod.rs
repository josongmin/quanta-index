//! LXE-09 structural domain — defines the parse-tree-backed structural query
//! surface and Option B fail-closed semantics. Re-export facade only; no
//! inline items per module-discipline lint.

mod inbound;
mod outbound;
mod policy;
mod service;
mod types;

pub use inbound::{StructuralQueryRequest, StructuralQueryResponse};
pub use outbound::{StructuralError, StructuralProducerPort, StructuralReadiness};
pub use policy::StructuralPolicy;
pub use service::{StructuralService, map_structural_budget_error, structural_checkpoint};
pub use types::{StructuralExecutableFilter, StructuralMatchBinding, StructuralMatchCandidate};
