//! Central continuation admission and minting.
//!
//! Public callers only see [`ContinuationTokenV2`]. Route-specific cursor
//! structs are serialized inside the authenticated envelope and exist only
//! after this module has verified signature, expiry, route, request identity,
//! full generation pin, order, cap, and auxiliary epochs.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use quanta_index_contract::{
    ContinuationTokenV2, CursorAuxEpochV2, CursorBindingV2, CursorEnvelopeV2, CursorRouteV2,
    GenerationPin, GenerationSelector, LqQuery, QueryConstraintSetV1, SearchPlaneErrorCodeV2,
    query::{QueryJsonDigestErrorV1, query_json_digest_with_work_v1},
};
use quanta_index_core::{CoreError, RequestBudgetV1};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

use super::cursor_key::CursorKeyStore;

const PLAN_DIGEST_DOMAIN: &[u8] = b"quanta-index-cursor-plan-v2\0";
const CONSTRAINT_DIGEST_DOMAIN: &[u8] = b"quanta-index-cursor-constraints-v2\0";

pub(super) trait CursorClockV2: Send + Sync {
    fn now_unix(&self) -> Result<u64, CoreError>;
}

#[derive(Debug, Default)]
pub(super) struct SystemCursorClockV2;

impl CursorClockV2 for SystemCursorClockV2 {
    fn now_unix(&self) -> Result<u64, CoreError> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .map_err(|error| {
                CoreError::Storage(format!("cursor clock is before Unix epoch: {error}"))
            })
    }
}

#[derive(Clone)]
pub(super) struct CursorAuthorityV2 {
    keys: Arc<CursorKeyStore>,
    clock: Arc<dyn CursorClockV2>,
}

impl CursorAuthorityV2 {
    #[cfg(test)]
    pub(super) fn with_clock_for_tests(mut self, clock: Arc<dyn CursorClockV2>) -> Self {
        self.clock = clock;
        self
    }

    pub(super) fn process_local() -> Result<Self, CoreError> {
        Ok(Self {
            keys: Arc::new(CursorKeyStore::ephemeral()?),
            clock: Arc::new(SystemCursorClockV2),
        })
    }

    pub(super) fn persistent(keys: CursorKeyStore) -> Self {
        Self {
            keys: Arc::new(keys),
            clock: Arc::new(SystemCursorClockV2),
        }
    }

    /// Authenticate and decode before any route acquires a read view.
    pub(super) fn open<T: DeserializeOwned>(
        &self,
        token: &ContinuationTokenV2,
    ) -> Result<OpenedCursorV2<T>, CoreError> {
        let envelope = self.keys.verify(token.as_str(), self.clock.now_unix()?)?;
        let boundary =
            serde_json::from_str(envelope.boundary()).map_err(|error| CoreError::Typed {
                code: SearchPlaneErrorCodeV2::CursorInvalid,
                message: format!("cursor boundary does not decode for its route: {error}"),
            })?;
        Ok(OpenedCursorV2 { envelope, boundary })
    }

    pub(super) fn require_context<T>(
        &self,
        opened: &OpenedCursorV2<T>,
        context: &CursorRequestContextV2<'_>,
        aux_epochs: Vec<CursorAuxEpochV2>,
    ) -> Result<(), CoreError> {
        self.require_binding(opened, &context.binding(aux_epochs)?)
    }

    pub(super) fn require_binding<T>(
        &self,
        opened: &OpenedCursorV2<T>,
        binding: &CursorBindingV2,
    ) -> Result<(), CoreError> {
        self.keys.require_binding(&opened.envelope, binding)
    }

    pub(super) fn mint<T: Serialize>(
        &self,
        boundary: &T,
        context: &CursorRequestContextV2<'_>,
        aux_epochs: Vec<CursorAuxEpochV2>,
    ) -> Result<ContinuationTokenV2, CoreError> {
        self.mint_binding(boundary, context.binding(aux_epochs)?)
    }

    pub(super) fn mint_binding<T: Serialize>(
        &self,
        boundary: &T,
        binding: CursorBindingV2,
    ) -> Result<ContinuationTokenV2, CoreError> {
        let boundary = serde_json::to_string(boundary).map_err(|error| {
            CoreError::InvalidContract(format!("cursor boundary does not encode: {error}"))
        })?;
        let (token, _envelope) =
            self.keys
                .mint(binding, &boundary, self.clock.now_unix()?, None)?;
        ContinuationTokenV2::new(token).map_err(|error| {
            CoreError::InvalidContract(format!("minted cursor token is invalid: {error}"))
        })
    }
}

pub(super) struct OpenedCursorV2<T> {
    envelope: CursorEnvelopeV2,
    pub(super) boundary: T,
}

impl<T> OpenedCursorV2<T> {
    pub(super) fn binding(&self) -> &CursorBindingV2 {
        self.envelope.binding()
    }
}

pub(super) struct CursorRequestContextV2<'a> {
    pub(super) route: CursorRouteV2,
    pub(super) pin: &'a GenerationPin,
    pub(super) query: &'a LqQuery,
    pub(super) constraints: &'a QueryConstraintSetV1,
    pub(super) order: &'a str,
    pub(super) cap: u32,
}

impl CursorRequestContextV2<'_> {
    fn binding(&self, aux_epochs: Vec<CursorAuxEpochV2>) -> Result<CursorBindingV2, CoreError> {
        let constraints_digest = digest_serialized(CONSTRAINT_DIGEST_DOMAIN, self.constraints)?;
        self.binding_with_constraints(constraints_digest, aux_epochs)
    }

    /// The Structural route funds the request scope once for both its read
    /// and any cursor it issues after evaluation.
    pub(super) fn structural_binding(
        &self,
        budget: &RequestBudgetV1,
    ) -> Result<CursorBindingV2, CoreError> {
        const STAGE: &str = "structural:scope-identity";
        const BYTES_PER_UNIT: usize = 1024;
        budget.charge_structural_work_v1(
            u64::try_from(self.constraints.language_any_of.len()).unwrap_or(u64::MAX),
            STAGE,
        )?;
        let mut funded = 0usize;
        let constraints_digest = query_json_digest_with_work_v1(
            CONSTRAINT_DIGEST_DOMAIN,
            self.constraints,
            &mut |bytes| {
                if bytes == 0 {
                    return budget.checkpoint(STAGE);
                }
                if let Some(remaining) = funded.checked_sub(bytes) {
                    funded = remaining;
                } else {
                    let unfunded = bytes.saturating_sub(funded);
                    let units = unfunded.div_ceil(BYTES_PER_UNIT);
                    budget.charge_structural_work_v1(
                        u64::try_from(units).unwrap_or(u64::MAX),
                        STAGE,
                    )?;
                    funded = units
                        .saturating_mul(BYTES_PER_UNIT)
                        .saturating_sub(unfunded);
                }
                Ok(())
            },
        )
        .map_err(|error| match error {
            QueryJsonDigestErrorV1::Encode(error) => constraint_encoding_error(error),
            QueryJsonDigestErrorV1::Work(cause) => cause,
        })?;
        self.binding_with_constraints(constraints_digest, Vec::new())
    }

    fn binding_with_constraints(
        &self,
        constraints_digest: [u8; 32],
        aux_epochs: Vec<CursorAuxEpochV2>,
    ) -> Result<CursorBindingV2, CoreError> {
        let query_digest = quanta_index_lq_norm::hasher::canonical_hash(self.query)
            .map_err(|error| CoreError::InvalidContract(format!("cursor query digest: {error}")))?;
        let plan_digest = plan_digest(
            self.route,
            self.pin,
            &query_digest,
            &constraints_digest,
            self.order,
            self.cap,
        );
        Ok(CursorBindingV2 {
            route: self.route,
            pin: self.pin.clone(),
            plan_digest,
            query_digest,
            constraints_digest,
            order: self.order.to_string(),
            cap: self.cap,
            aux_epochs,
        })
    }
}

/// A continuation never re-resolves an active selector. The token names the
/// full immutable read identity and the request must pin that exact identity.
pub(super) fn require_token_pin(
    generation: Option<&GenerationPin>,
    selector: Option<&GenerationSelector>,
    token_pin: &GenerationPin,
) -> Result<(), CoreError> {
    if selector.is_none() && generation == Some(token_pin) {
        return Ok(());
    }
    Err(CoreError::Typed {
        code: SearchPlaneErrorCodeV2::CursorContextMismatch,
        message: "a continuation request must pin the exact generation carried by the token"
            .to_string(),
    })
}

/// Logical empty plans never mint a continuation.
///
/// An authenticated token from a nonempty plan cannot be replayed into a newly
/// contradictory constraint set, even when language lowering has removed that
/// distinction from the AST.
pub(super) fn require_cursor_on_nonempty_plan(
    has_cursor: bool,
    force_empty: bool,
) -> Result<(), CoreError> {
    if has_cursor && force_empty {
        return Err(CoreError::Typed {
            code: SearchPlaneErrorCodeV2::CursorContextMismatch,
            message: "a continuation cannot belong to a logically empty request".into(),
        });
    }
    Ok(())
}

fn digest_serialized<T: Serialize>(domain: &[u8], value: &T) -> Result<[u8; 32], CoreError> {
    let bytes = serde_json::to_vec(value).map_err(constraint_encoding_error)?;
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(bytes);
    Ok(hasher.finalize().into())
}

fn constraint_encoding_error(error: serde_json::Error) -> CoreError {
    CoreError::InvalidContract(format!("cursor canonical value does not encode: {error}"))
}

fn plan_digest(
    route: CursorRouteV2,
    pin: &GenerationPin,
    query_digest: &[u8; 32],
    constraints_digest: &[u8; 32],
    order: &str,
    cap: u32,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(PLAN_DIGEST_DOMAIN);
    push_str(&mut hasher, route.as_str());
    push_str(&mut hasher, pin.repo_id.as_str());
    push_str(&mut hasher, pin.revision_id.as_str());
    hasher.update(pin.manifest_generation.get().to_be_bytes());
    hasher.update(query_digest);
    hasher.update(constraints_digest);
    push_str(&mut hasher, order);
    hasher.update(cap.to_be_bytes());
    hasher.finalize().into()
}

fn push_str(hasher: &mut Sha256, value: &str) {
    let len_bytes =
        u64::try_from(value.len()).map_or_else(|_| u64::MAX.to_be_bytes(), u64::to_be_bytes);
    hasher.update(len_bytes);
    hasher.update(value.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_contract::{LqSpan, ManifestGeneration, RepoId, RevisionId};

    #[test]
    fn the_boundary_epoch_must_agree_with_the_signed_envelope_epoch() {
        let authority = CursorAuthorityV2::process_local().expect("ephemeral authority");
        let pin = GenerationPin::new(
            RepoId::new("repo-a").expect("repo"),
            RevisionId::new("rev-a").expect("revision"),
            ManifestGeneration::new(3),
        );
        let query = LqQuery::empty(LqSpan::eof(0));
        let constraints = QueryConstraintSetV1::unconstrained();
        let context = CursorRequestContextV2 {
            route: CursorRouteV2::History,
            pin: &pin,
            query: &query,
            constraints: &constraints,
            order: "recency",
            cap: 2,
        };
        // A validly signed envelope can still be internally inconsistent.
        // Its epoch is not authoritative over the decoded boundary.
        let token = authority
            .mint(
                &1_u64,
                &context,
                vec![CursorAuxEpochV2 {
                    kind: quanta_index_contract::CursorAuxEpochKindV2::History,
                    epoch: 2,
                }],
            )
            .expect("signed inconsistent fixture");
        let opened = authority.open::<u64>(&token).expect("signed token");
        let result = authority.require_context(
            &opened,
            &context,
            vec![CursorAuxEpochV2 {
                kind: quanta_index_contract::CursorAuxEpochKindV2::History,
                epoch: opened.boundary,
            }],
        );
        assert!(matches!(
            result,
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::CursorContextMismatch,
                ..
            })
        ));
    }
}
