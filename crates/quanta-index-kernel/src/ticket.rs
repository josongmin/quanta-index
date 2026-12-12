use std::sync::Arc;
use std::time::Duration;

use quanta_index_contract::{
    RepoId, RevisionId,
    index::{Digest, ObjectRef, ViewRef},
    native_protocol::{
        NativeDslScopeV1, NativeProtectedStructuralReadScopeV1, NativeProtectedTextReadScopeV1,
    },
    source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
};
use quanta_index_core::index::{
    CatalogReadAttempt, CatalogReadSettlementPort, CatalogView, IndexError, MemoryLease,
    NativeReadReleaseObservation, NativeReadSettlement, NativeReadSettlementScope,
    ProtectedTextObservation, ReadSessionLease, TicketRecord, WorkBudget,
    ports::{CatalogDiagnosticPort, CatalogReadPort},
};

// One original Catalog supplies both custody and observation. This is an
// object-safe view of that same owner, not a second reader or pin issuer.
pub(crate) trait TicketCatalog: CatalogReadPort + CatalogDiagnosticPort {}
impl<T: CatalogReadPort + CatalogDiagnosticPort> TicketCatalog for T {}

/// Request-local authority issued by one retained ticket's original Catalog.
/// Only its Registry owner may finalize and expose the private query result.
pub struct TicketReadAttempt<'a> {
    ticket: &'a ReadTicket,
    budget: &'a WorkBudget,
    authority: Box<dyn CatalogReadAttempt + 'a>,
}

impl TicketReadAttempt<'_> {
    pub(crate) fn require_owner(
        &self,
        ticket: &ReadTicket,
        budget: &WorkBudget,
    ) -> Result<(), IndexError> {
        if !std::ptr::eq(self.ticket, ticket)
            || self.authority.ticket() != ticket.record.lease
            || !self.budget.request().same_request_as(budget.request())
            || self.budget.request().deadline() != budget.request().deadline()
        {
            return Err(IndexError::InvalidInput(
                "read attempt belongs to another ticket or request".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn authority(&mut self) -> &mut dyn CatalogReadAttempt {
        self.authority.as_mut()
    }

    /// Consume the final durable observation before exposing success.
    pub fn finalize(self) -> Result<(), IndexError> {
        self.authority.finalize()?;
        self.budget.checkpoint()
    }

    /// Abandon request authority while retaining the caller's original pin.
    pub fn abort(self) {
        self.authority.abort();
    }
}

/// Exact immutable view lease. The catalog closes its read transaction before
/// returning this ticket; the lease protects roots until release.
///
/// Pin ownership: this ticket owns its durable pin until the issuing Catalog
/// confirms one release. An explicit `release`/`try_release` failure keeps the
/// ticket as owner, and dropping it retries once. If that final attempt also
/// fails, `Drop` transfers the exact pin to the issuing Catalog through
/// `abandon_ticket`; the Catalog's read-maintenance round then retries until
/// the pin is gone, so a transient Catalog fault never orphans the pin until
/// restart. Process death leaves the pin to dead-session recovery instead.
pub struct ReadTicket {
    record: TicketRecord,
    released: bool,
    catalog: Arc<dyn TicketCatalog>,
    session: Arc<dyn ReadSessionLease>,
    lease: Duration,
    diagnostics: Option<quanta_index_core::DiagnosticContextV1>,
    protected_text: Option<ProtectedTextReadV1>,
    protected_structural: Option<(
        NativeProtectedStructuralReadScopeV1,
        ObjectRef,
        ProtectedTextObservation,
    )>,
    public_unscoped: bool,
}

/// Original observation bound to this ticket's exact Catalog view and SourceCut.
pub struct ProtectedTextReadV1 {
    repository: RepoId,
    scope: Digest,
    observation: Arc<ProtectedTextObservation>,
}

impl ProtectedTextReadV1 {
    pub fn repository(&self) -> &RepoId {
        &self.repository
    }

    pub fn observation(&self) -> &Arc<ProtectedTextObservation> {
        &self.observation
    }

    pub fn scope(&self) -> Digest {
        self.scope
    }
}

impl ReadTicket {
    pub(crate) fn new(
        record: TicketRecord,
        catalog: Arc<dyn TicketCatalog>,
        session: Arc<dyn ReadSessionLease>,
        lease: Duration,
    ) -> Self {
        Self {
            record,
            released: false,
            catalog,
            session,
            lease,
            diagnostics: None,
            protected_text: None,
            protected_structural: None,
            public_unscoped: false,
        }
    }

    pub(crate) fn with_public_unscoped_policy(mut self, public_unscoped: bool) -> Self {
        self.public_unscoped = public_unscoped;
        self
    }

    /// Bind the externally authenticated Original observation to the pin just
    /// acquired from the same Catalog. Only the elected scope can use this pin.
    pub fn bind_protected_text_v1(
        mut self,
        scope: NativeProtectedTextReadScopeV1,
        selected: &CatalogView,
        observation: VerifiedSourceObservationManifestV1,
        memory: MemoryLease,
    ) -> Result<Self, IndexError> {
        self.require_protected_observation(
            scope.view,
            &scope.repository,
            &scope.revision,
            selected,
            &observation,
        )?;
        self.protected_text = Some(ProtectedTextReadV1 {
            scope: scope
                .repository_revision_digest()
                .map_err(|_| IndexError::DigestConflict)?,
            repository: scope.repository,
            observation: Arc::new(ProtectedTextObservation::new(observation, memory)),
        });
        Ok(self)
    }

    pub fn protected_text_v1(&self) -> Option<&ProtectedTextReadV1> {
        self.protected_text.as_ref()
    }

    pub fn bind_protected_structural_v1(
        mut self,
        scope: NativeProtectedStructuralReadScopeV1,
        projection: ObjectRef,
        selected: &CatalogView,
        observation: VerifiedSourceObservationManifestV1,
        memory: MemoryLease,
    ) -> Result<Self, IndexError> {
        self.require_protected_observation(
            selected.identity,
            &scope.scope.repository,
            &scope.scope.revision,
            selected,
            &observation,
        )?;
        self.protected_structural = Some((
            scope,
            projection,
            ProtectedTextObservation::new(observation, memory),
        ));
        Ok(self)
    }

    pub fn protected_structural_v1(
        &self,
    ) -> Option<(&NativeDslScopeV1, ObjectRef, &ProtectedTextObservation)> {
        self.protected_structural
            .as_ref()
            .map(|(scope, projection, observation)| (&scope.scope, *projection, observation))
    }

    pub fn protected_structural_open_v1(
        &self,
    ) -> Option<(&NativeProtectedStructuralReadScopeV1, &ProtectedTextObservation)> {
        self.protected_structural
            .as_ref()
            .map(|(scope, _, observation)| (scope, observation))
    }

    fn require_protected_observation(
        &self,
        view: ViewRef,
        repository: &RepoId,
        revision: &RevisionId,
        selected: &CatalogView,
        observation: &VerifiedSourceObservationManifestV1,
    ) -> Result<(), IndexError> {
        let binding = observation.binding_v1();
        if self.public_unscoped
            || self.protected_text.is_some()
            || self.protected_structural.is_some()
            || self.view() != selected
            || view != selected.identity
            || binding.repository != repository.as_str()
            || binding.revision != revision.as_str()
            || binding.source_cut
                != selected
                    .source
                    .input_context_digest()
                    .map_err(|_| IndexError::DigestConflict)?
                    .0
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }

    pub(crate) fn with_diagnostics(mut self, budget: &WorkBudget) -> Self {
        self.diagnostics = budget.request().diagnostic_context().cloned();
        self
    }

    #[must_use]
    pub fn view(&self) -> &CatalogView {
        &self.record.view
    }

    #[must_use]
    pub fn record(&self) -> &TicketRecord {
        &self.record
    }

    /// A borrowed query may use only the catalog and process read session
    /// which originally issued this ticket.
    pub(crate) fn belongs_to(
        &self,
        catalog: &Arc<dyn CatalogReadPort>,
        session: &Arc<dyn ReadSessionLease>,
    ) -> bool {
        std::ptr::addr_eq(Arc::as_ptr(&self.catalog), Arc::as_ptr(catalog))
            && Arc::ptr_eq(&self.session, session)
    }

    pub fn validate(&self) -> Result<(), IndexError> {
        if self.released {
            return Err(IndexError::SnapshotUnavailable);
        }
        let _scope = self
            .catalog
            .enter_diagnostic_scope(self.diagnostics.as_ref());
        if self.public_unscoped {
            return self.catalog.validate_public_unscoped_ticket(
                self.session.as_ref(),
                self.record.lease,
                None,
            );
        }
        self.catalog
            .validate_ticket(self.session.as_ref(), self.record.lease)
    }

    pub fn validate_for_request(&self, budget: &WorkBudget) -> Result<(), IndexError> {
        if self.released {
            return Err(IndexError::SnapshotUnavailable);
        }
        if self.public_unscoped {
            return self.catalog.validate_public_unscoped_ticket(
                self.session.as_ref(),
                self.record.lease,
                Some(budget),
            );
        }
        self.catalog
            .validate_ticket_for_request(self.session.as_ref(), self.record.lease, budget)
    }

    /// Start one explicit request authority without transferring the retained pin.
    /// The caller must finalize before exposing success; abort/drop keeps custody.
    pub fn begin_read_attempt<'a>(
        &'a self,
        budget: &'a WorkBudget,
    ) -> Result<TicketReadAttempt<'a>, IndexError> {
        if self.released {
            return Err(IndexError::SnapshotUnavailable);
        }
        let authority = if self.public_unscoped {
            self.catalog.begin_public_unscoped_read_attempt(
                self.session.as_ref(),
                self.record.lease,
                budget,
            )?
        } else {
            self.catalog
                .begin_read_attempt(self.session.as_ref(), self.record.lease, budget)?
        };
        Ok(TicketReadAttempt {
            ticket: self,
            budget,
            authority,
        })
    }

    pub fn renew(&mut self) -> Result<(), IndexError> {
        if self.released {
            return Err(IndexError::SnapshotUnavailable);
        }
        let _scope = self
            .catalog
            .enter_diagnostic_scope(self.diagnostics.as_ref());
        self.record.lease =
            self.catalog
                .renew_ticket(self.session.as_ref(), self.record.lease, self.lease)?;
        Ok(())
    }

    pub fn renew_for_request(&mut self, budget: &WorkBudget) -> Result<(), IndexError> {
        if self.released {
            return Err(IndexError::SnapshotUnavailable);
        }
        self.record.lease = self.catalog.renew_ticket_for_request(
            self.session.as_ref(),
            self.record.lease,
            self.lease,
            budget,
        )?;
        Ok(())
    }

    /// Release without consuming custody on failure. A retained read owner
    /// keeps this guard until Catalog confirms release, then may safely retry
    /// acknowledgement without deleting the same pin twice.
    pub fn try_release(&mut self) -> Result<(), IndexError> {
        if self.released {
            return Ok(());
        }
        {
            let _scope = self
                .catalog
                .enter_diagnostic_scope(self.diagnostics.as_ref());
            self.catalog
                .release_ticket(self.session.as_ref(), self.record.lease)?;
        }
        self.mark_released();
        Ok(())
    }

    /// Settle the original pin through its private catalog session. A failed
    /// settlement leaves this ticket retained for caller-owned reconciliation.
    pub(crate) fn release_held(
        &mut self,
        catalog: &dyn CatalogReadSettlementPort,
        scope: NativeReadSettlementScope,
        budget: &mut WorkBudget,
    ) -> Result<NativeReadReleaseObservation, IndexError> {
        if self.released {
            return Err(IndexError::SnapshotUnavailable);
        }
        let observation =
            catalog.release_held_ticket(self.session.as_ref(), self.record.lease, scope, budget)?;
        // The returned observation certifies a committed deletion. Record it
        // before any caller-side checkpoint can fail or be cancelled.
        self.mark_released();
        Ok(observation)
    }

    fn mark_released(&mut self) {
        self.released = true;
        // The terminal entry keeps the original lease and view for settlement.
        // Its successful release ends ownership of the protected query data.
        self.protected_text = None;
        self.protected_structural = None;
    }

    /// Settlement observation does not confer read authority. It remains
    /// available after release or expiry using the original private session.
    pub(crate) fn observe_settlement(
        &self,
        catalog: &dyn CatalogReadSettlementPort,
        scope: NativeReadSettlementScope,
        budget: &mut WorkBudget,
    ) -> Result<NativeReadSettlement, IndexError> {
        catalog.observe_read_settlement(self.session.as_ref(), scope, budget)
    }

    pub fn release(mut self) -> Result<(), IndexError> {
        self.try_release()
    }

    /// Finish the read before reporting cleanup or post-cleanup interruption.
    /// The result stays live through release, and its first failure wins.
    pub fn finish<R>(
        self,
        result: Result<R, IndexError>,
        budget: &WorkBudget,
    ) -> Result<R, IndexError> {
        let released = self.release();
        match (result, released) {
            (Err(primary), _) => Err(primary),
            (Ok(_), Err(cleanup)) => Err(cleanup),
            (Ok(value), Ok(())) => {
                budget.checkpoint()?;
                Ok(value)
            }
        }
    }
}

impl Drop for ReadTicket {
    fn drop(&mut self) {
        if self.try_release().is_err() {
            // No owner remains after drop: hand settlement custody to the
            // issuing Catalog. A refused transfer leaves only dead-session
            // recovery, which still settles the pin when this process exits.
            drop(
                self.catalog
                    .abandon_ticket(Arc::clone(&self.session), self.record.lease),
            );
        }
    }
}

#[cfg(test)]
mod tests;
