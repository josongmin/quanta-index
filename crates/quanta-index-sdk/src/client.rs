use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use quanta_index_contract::{
    BorrowedAuxiliaryIngestIpcRequestEnvelopeV1, BorrowedAuxiliaryIngestIpcRequestV1,
    DiagnosticAttemptFieldV1, GenerationPin, GenerationSelector, SearchPlaneControlIpcRequest,
    SearchPlaneControlIpcRequestEnvelope, SearchPlaneControlIpcResponse,
    SearchPlaneIngestIpcRequest, SearchPlaneIngestIpcRequestEnvelope, SearchPlaneIngestIpcResponse,
    SearchPlaneQueryIpcRequest, SearchPlaneQueryIpcRequestEnvelope, SearchPlaneQueryIpcResponse,
};

use crate::DiagnosticAttemptSourceV1;

use crate::binding::{
    ControlCallBinding, IngestCallBinding, QueryCallBinding, bind_control_response,
    bind_ingest_response, bind_query_response,
};
use crate::{
    ClientProfile, ConnectOptions, GenerationNamespace, HistoryNamespace, LexicalNamespace,
    ObservabilityNamespace, QuarantineNamespace, QueryTransport, RuntimeNamespace, SdkError,
    SearchCorpusNamespace, SearchNamespace, SemanticNamespace, StructuralNamespace,
    SymbolNamespace, UdsControlTransport, UdsIngestTransport, UdsQueryTransport,
};
use crate::{ControlTransport, IngestTransport};

// Transports have exactly the client's lifetime. Only the complete client is
// shared; no independent header or retain is needed for a transport dispatch.
enum ClientTransports {
    Native {
        query: crate::native_uds::NativeUdsClient,
        selection: quanta_index_contract::index::ViewSelection,
        profile: ClientProfile,
        io_policy: quanta_index_ipc::ClientIoPolicy,
        text_instance: Option<quanta_index_contract::index::IndexInstanceId>,
        view_sessions: crate::native_code_search::NativeViewSessions,
    },
    Uds {
        query: UdsQueryTransport,
        control: Option<UdsControlTransport>,
        ingest: Option<UdsIngestTransport>,
    },
    #[cfg(test)]
    Injected {
        query: Arc<dyn QueryTransport>,
        control: Arc<dyn ControlTransport>,
        ingest: Arc<dyn IngestTransport>,
    },
}

impl ClientTransports {
    fn query(
        &self,
        capability: impl FnOnce() -> crate::LegacyQueryCapabilityV1,
    ) -> Result<&dyn QueryTransport, SdkError> {
        match self {
            Self::Native { .. } => Err(SdkError::UnsupportedNativeQuery {
                capability: capability(),
            }),
            Self::Uds { query, .. } => Ok(query),
            #[cfg(test)]
            Self::Injected { query, .. } => Ok(query.as_ref()),
        }
    }

    fn control(&self) -> Option<&dyn ControlTransport> {
        match self {
            Self::Native { .. } => None,
            Self::Uds { control, .. } => control
                .as_ref()
                .map(|transport| -> &dyn ControlTransport { transport }),
            #[cfg(test)]
            Self::Injected { control, .. } => Some(control.as_ref()),
        }
    }

    fn ingest(&self) -> Option<&dyn IngestTransport> {
        match self {
            Self::Native { .. } => None,
            Self::Uds { ingest, .. } => ingest
                .as_ref()
                .map(|transport| -> &dyn IngestTransport { transport }),
            #[cfg(test)]
            Self::Injected { ingest, .. } => Some(ingest.as_ref()),
        }
    }
}

/// The canonical nonshared SDK payload.
///
/// Native hosts birth their existing
/// typed shared owner directly around this value. It contains no Source,
/// admission, funding bank, callback, or independently shared transport.
/// Construction stays with the SDK; this type has no infallible Clone.
pub struct QuantaIndexClientPayloadV1 {
    transports: ClientTransports,
    next_request_id: AtomicU64,
    diagnostic_attempt_source: Option<Arc<dyn DiagnosticAttemptSourceV1>>,
}

pub use crate::client_observation::{
    ClientLexicalQueryObservationV1, ClientQueryRpcKindV1, ClientQueryRpcObservationV1,
};

impl ClientQueryRpcKindV1 {
    fn from_request(request: &SearchPlaneQueryIpcRequest) -> Result<Self, SdkError> {
        match request {
            SearchPlaneQueryIpcRequest::ResolveActiveGeneration(_) => {
                Ok(Self::ResolveActiveGeneration)
            }
            SearchPlaneQueryIpcRequest::ResolveLexicalGeneration(_) => {
                Ok(Self::ResolveLexicalGeneration)
            }
            SearchPlaneQueryIpcRequest::Text(_) => Ok(Self::Text),
            SearchPlaneQueryIpcRequest::Symbol(_)
            | SearchPlaneQueryIpcRequest::Semantic(_)
            | SearchPlaneQueryIpcRequest::SemanticWorkBoundedV1(_)
            | SearchPlaneQueryIpcRequest::Hybrid(_)
            | SearchPlaneQueryIpcRequest::HybridFileV1(_)
            | SearchPlaneQueryIpcRequest::HybridSeed(_)
            | SearchPlaneQueryIpcRequest::GoTestTraceFileV1(_)
            | SearchPlaneQueryIpcRequest::History(_)
            | SearchPlaneQueryIpcRequest::RuntimeMetadata(_)
            | SearchPlaneQueryIpcRequest::Structural(_)
            | SearchPlaneQueryIpcRequest::Explain(_)
            | SearchPlaneQueryIpcRequest::ClusterMembershipRead(_) => Err(SdkError::Protocol(
                "lexical client observation reached a non-lexical RPC".to_string(),
            )),
        }
    }
}

#[derive(Clone)]
pub struct QuantaIndex {
    inner: Arc<QuantaIndexClientPayloadV1>,
}

impl std::ops::Deref for QuantaIndex {
    type Target = QuantaIndexClientPayloadV1;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl QuantaIndex {
    /// Explicit compatibility rail for existing Legacy producers and benchmarks.
    pub fn connect_legacy(options: ConnectOptions) -> Result<Self, SdkError> {
        if options.native_selection.is_some() {
            return Err(SdkError::Usage(
                "Legacy connect cannot accept Native selection".into(),
            ));
        }
        Ok(Self::from_resolved(
            options.resolve_legacy_profile(ClientProfile::Full)?,
        ))
    }

    pub fn connect_legacy_query_only(options: ConnectOptions) -> Result<Self, SdkError> {
        if options.native_selection.is_some() {
            return Err(SdkError::Usage(
                "Legacy connect cannot accept Native selection".into(),
            ));
        }
        Ok(Self::from_resolved(
            options.resolve_legacy_profile(ClientProfile::QueryOnly)?,
        ))
    }

    pub fn connect(options: ConnectOptions) -> Result<Self, SdkError> {
        let resolved = options.resolve()?;
        Ok(Self::from_resolved(resolved))
    }

    /// Bind the ordinary lexical builders to one exact protected Text scope.
    /// Every page uses the same server-authorized repository and revision.
    pub fn connect_protected_text(
        options: ConnectOptions,
        scope: quanta_index_contract::native_protocol::NativeProtectedTextReadScopeV1,
    ) -> Result<Self, SdkError> {
        let resolved = options.resolve_profile(ClientProfile::QueryOnly)?;
        let selection = quanta_index_contract::index::ViewSelection::Exact(scope.view);
        if resolved.native_selection != Some(selection) {
            return Err(SdkError::Usage(
                "protected Text requires its exact Native selection".into(),
            ));
        }
        Ok(Self {
            inner: Arc::new(
                QuantaIndexClientPayloadV1::from_native_socket_with_text_scope(
                    resolved.query_socket,
                    selection,
                    resolved.profile,
                    resolved.io_policy,
                    resolved.native_text_instance,
                    Some(scope),
                ),
            ),
        })
    }

    /// Settle this Native client's read leases before a short-lived caller
    /// exits. The client must have no other handles or in-flight queries.
    /// A failed release remains available for the normal drop-time retry.
    pub fn close_native_read_sessions(&mut self) -> Result<(), SdkError> {
        let inner = Arc::get_mut(&mut self.inner).ok_or_else(|| {
            SdkError::Usage("Native read sessions require exclusive client ownership".into())
        })?;
        match &mut inner.transports {
            ClientTransports::Native { view_sessions, .. } => view_sessions.release_now(),
            _ => Err(SdkError::Usage(
                "Native read sessions require a Native connection".into(),
            )),
        }
    }

    /// Connect with an explicit source of one local diagnostic span per IPC send.
    /// Arbitrary socket options do not prove peer bundle compatibility, so
    /// this constructor leaves the wire attempt field absent.
    pub fn connect_with_diagnostic_attempts(
        options: ConnectOptions,
        source: Arc<dyn DiagnosticAttemptSourceV1>,
    ) -> Result<Self, SdkError> {
        let resolved = options.resolve()?;
        Ok(Self {
            inner: Arc::new(
                QuantaIndexClientPayloadV1::from_resolved(resolved)
                    .with_diagnostic_attempt_source(source),
            ),
        })
    }

    /// Connect a query-only client (S21-07): no control or ingest
    /// transport is configured or required. Calling a control or ingest
    /// method on the result fails with a typed
    /// [`SdkError::PlaneUnavailable`] instead of fabricating a transport.
    pub fn connect_query_only(options: ConnectOptions) -> Result<Self, SdkError> {
        let resolved = options.resolve_profile(ClientProfile::QueryOnly)?;
        Ok(Self::from_resolved(resolved))
    }

    /// Query-only equivalent of [`Self::connect_with_diagnostic_attempts`].
    pub fn connect_query_only_with_diagnostic_attempts(
        options: ConnectOptions,
        source: Arc<dyn DiagnosticAttemptSourceV1>,
    ) -> Result<Self, SdkError> {
        let resolved = options.resolve_profile(ClientProfile::QueryOnly)?;
        Ok(Self {
            inner: Arc::new(
                QuantaIndexClientPayloadV1::from_resolved(resolved)
                    .with_diagnostic_attempt_source(source),
            ),
        })
    }

    #[must_use]
    pub fn lexical(&self) -> LexicalNamespace<'_> {
        self.inner.lexical()
    }

    #[must_use]
    pub fn search_corpus(&self) -> SearchCorpusNamespace<'_> {
        self.inner.search_corpus()
    }

    #[must_use]
    pub fn symbol(&self) -> SymbolNamespace<'_> {
        self.inner.symbol()
    }

    #[must_use]
    pub fn semantic(&self) -> SemanticNamespace<'_> {
        self.inner.semantic()
    }

    #[must_use]
    pub fn search(&self) -> SearchNamespace<'_> {
        self.inner.search()
    }

    #[must_use]
    pub fn history(&self) -> HistoryNamespace<'_> {
        self.inner.history()
    }

    #[must_use]
    pub fn runtime(&self) -> RuntimeNamespace<'_> {
        self.inner.runtime()
    }

    #[must_use]
    pub fn structural(&self) -> StructuralNamespace<'_> {
        self.inner.structural()
    }

    #[must_use]
    pub fn generations(&self) -> GenerationNamespace<'_> {
        self.inner.generations()
    }

    #[must_use]
    pub fn observability(&self) -> ObservabilityNamespace<'_> {
        self.inner.observability()
    }

    #[must_use]
    pub fn quarantine(&self) -> QuarantineNamespace<'_> {
        self.inner.quarantine()
    }

    #[must_use]
    pub fn reader(&self) -> ReaderClient<'_> {
        self.inner.reader()
    }

    #[must_use]
    pub fn producer(&self) -> ProducerClient<'_> {
        self.inner.producer()
    }

    #[must_use]
    pub fn control(&self) -> ControlClient<'_> {
        self.inner.control()
    }

    fn from_resolved(resolved: crate::config::ResolvedConnectOptions) -> Self {
        Self {
            inner: Arc::new(QuantaIndexClientPayloadV1::from_resolved(resolved)),
        }
    }

    #[cfg(test)]
    pub(super) fn from_transports(
        query: Arc<dyn QueryTransport>,
        control: Arc<dyn ControlTransport>,
        ingest: Arc<dyn IngestTransport>,
    ) -> Self {
        Self {
            inner: Arc::new(QuantaIndexClientPayloadV1::from_transports(
                query, control, ingest,
            )),
        }
    }

    #[cfg(test)]
    pub(super) fn test_seed_next_request_id(&self, first: u64) {
        self.inner.test_seed_next_request_id(first);
    }

    #[cfg(test)]
    pub(super) fn test_next_request_id(&self) -> u64 {
        self.inner.test_next_request_id()
    }

    #[cfg(test)]
    pub(super) fn dispatch_query(
        &self,
        request: SearchPlaneQueryIpcRequest,
    ) -> Result<SearchPlaneQueryIpcResponse, SdkError> {
        self.inner.dispatch_query(request)
    }
}

impl QuantaIndexClientPayloadV1 {
    fn with_diagnostic_attempt_source(
        mut self,
        source: Arc<dyn DiagnosticAttemptSourceV1>,
    ) -> Self {
        match &mut self.transports {
            ClientTransports::Native { query, .. } => query.set_diagnostic_attempt_source(source),
            _ => self.diagnostic_attempt_source = Some(source),
        }
        self
    }

    #[must_use]
    pub fn lexical(&self) -> LexicalNamespace<'_> {
        LexicalNamespace::new(self)
    }

    #[must_use]
    pub fn search_corpus(&self) -> SearchCorpusNamespace<'_> {
        SearchCorpusNamespace::new(self)
    }

    #[must_use]
    pub fn symbol(&self) -> SymbolNamespace<'_> {
        SymbolNamespace::new(self)
    }

    #[must_use]
    pub fn semantic(&self) -> SemanticNamespace<'_> {
        SemanticNamespace::new(self)
    }

    #[must_use]
    pub fn search(&self) -> SearchNamespace<'_> {
        SearchNamespace::new(self)
    }

    #[must_use]
    pub fn history(&self) -> HistoryNamespace<'_> {
        HistoryNamespace::new(self)
    }

    #[must_use]
    pub fn runtime(&self) -> RuntimeNamespace<'_> {
        RuntimeNamespace::new(self)
    }

    #[must_use]
    pub fn structural(&self) -> StructuralNamespace<'_> {
        StructuralNamespace::new(self)
    }

    #[must_use]
    pub fn generations(&self) -> GenerationNamespace<'_> {
        GenerationNamespace::new(self)
    }

    #[must_use]
    pub fn observability(&self) -> ObservabilityNamespace<'_> {
        ObservabilityNamespace::new(self)
    }

    #[must_use]
    pub fn quarantine(&self) -> QuarantineNamespace<'_> {
        QuarantineNamespace::new(self)
    }

    #[must_use]
    pub fn reader(&self) -> ReaderClient<'_> {
        ReaderClient::new(self)
    }

    #[must_use]
    pub fn producer(&self) -> ProducerClient<'_> {
        ProducerClient::new(self)
    }

    #[must_use]
    pub fn control(&self) -> ControlClient<'_> {
        ControlClient::new(self)
    }

    /// Test-only generic namespace entry point used by SDK-local
    /// namespace conformance tests.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn ns<N>(&self) -> crate::namespace::NamespaceHandle<'_, N>
    where
        N: ?Sized,
    {
        crate::namespace::NamespaceHandle::new(self)
    }

    /// The Native route of the default `.text()` code search and of text
    /// matches, if connected to a Native endpoint.
    pub(crate) fn native_text_route(
        &self,
    ) -> Option<crate::native_code_search::NativeTextRoute<'_>> {
        match &self.transports {
            ClientTransports::Native {
                query,
                selection,
                io_policy,
                text_instance,
                view_sessions,
                ..
            } => Some(crate::native_code_search::NativeTextRoute {
                client: query,
                selection: *selection,
                io_policy: *io_policy,
                text_instance: *text_instance,
                sessions: view_sessions,
            }),
            ClientTransports::Uds { .. } => None,
            #[cfg(test)]
            ClientTransports::Injected { .. } => None,
        }
    }

    /// Check the query contract before an SDK builder validates Legacy-specific inputs.
    pub(super) fn admit_legacy_query_v1(
        &self,
        capability: crate::LegacyQueryCapabilityV1,
    ) -> Result<(), SdkError> {
        self.transports.query(|| capability).map(|_| ())
    }

    pub(super) fn dispatch_query(
        &self,
        payload: SearchPlaneQueryIpcRequest,
    ) -> Result<SearchPlaneQueryIpcResponse, SdkError> {
        self.dispatch_query_inner(payload, None)
    }

    pub(super) fn dispatch_query_observed(
        &self,
        payload: SearchPlaneQueryIpcRequest,
        observation: &mut ClientLexicalQueryObservationV1,
    ) -> Result<SearchPlaneQueryIpcResponse, SdkError> {
        self.dispatch_query_inner(payload, Some(&mut observation.rpcs))
    }

    fn dispatch_query_inner(
        &self,
        payload: SearchPlaneQueryIpcRequest,
        mut observation: Option<&mut Vec<ClientQueryRpcObservationV1>>,
    ) -> Result<SearchPlaneQueryIpcResponse, SdkError> {
        // Refuse by canonical request kind before Legacy selector resolution or I/O.
        let _transport = self
            .transports
            .query(|| crate::LegacyQueryCapabilityV1::from_request(&payload))?;
        Self::validate_query_selection(&payload)?;
        let mut binding = QueryCallBinding::from_request(&payload);
        if let Some(pin) =
            self.resolve_lexical_query_generation(&payload, &binding, observation.as_deref_mut())?
        {
            binding = binding.with_resolved_lexical_generation(pin);
        }
        self.dispatch_bound_query(payload, &binding, observation)
    }

    fn dispatch_bound_query(
        &self,
        payload: SearchPlaneQueryIpcRequest,
        binding: &QueryCallBinding,
        observation: Option<&mut Vec<ClientQueryRpcObservationV1>>,
    ) -> Result<SearchPlaneQueryIpcResponse, SdkError> {
        let request_id = self.next_request_id();
        let observed_kind = observation
            .as_ref()
            .map(|_| ClientQueryRpcKindV1::from_request(&payload))
            .transpose()?;
        let transport = self
            .transports
            .query(|| crate::LegacyQueryCapabilityV1::from_request(&payload))?;
        let envelope = SearchPlaneQueryIpcRequestEnvelope {
            request_id,
            payload,
            diagnostic_attempt: DiagnosticAttemptFieldV1::Absent,
        };
        let response = if let Some(trace) = observation {
            let (response, ipc) = transport
                .send_observed_traced(envelope, self.diagnostic_attempt_source.as_deref())?;
            let kind = observed_kind.ok_or_else(|| {
                SdkError::Protocol("observed query RPC kind disappeared".to_string())
            })?;
            trace.push(ClientQueryRpcObservationV1 {
                kind,
                request_id,
                ipc,
            });
            response
        } else {
            transport.send_traced(envelope, self.diagnostic_attempt_source.as_deref())?
        };
        if response.request_id != request_id {
            return Err(SdkError::Protocol(format!(
                "query response request_id {} != request {}",
                response.request_id, request_id
            )));
        }
        bind_query_response(binding, &response.payload)?;
        match response.payload {
            SearchPlaneQueryIpcResponse::Error(error) => Err(SdkError::Remote {
                code: error.code,
                message: error.message,
                repair: error.repair,
            }),
            payload @ (SearchPlaneQueryIpcResponse::ActiveGenerationSnapshot(_)
            | SearchPlaneQueryIpcResponse::ResolvedLexicalGeneration(_)
            | SearchPlaneQueryIpcResponse::Text(_)
            | SearchPlaneQueryIpcResponse::Symbol(_)
            | SearchPlaneQueryIpcResponse::Semantic(_)
            | SearchPlaneQueryIpcResponse::SemanticWorkBoundedV1(_)
            | SearchPlaneQueryIpcResponse::Hybrid(_)
            | SearchPlaneQueryIpcResponse::HybridFileV1(_)
            | SearchPlaneQueryIpcResponse::HybridSeed(_)
            | SearchPlaneQueryIpcResponse::GoTestTraceFileV1(_)
            | SearchPlaneQueryIpcResponse::History(_)
            | SearchPlaneQueryIpcResponse::Structural(_)
            | SearchPlaneQueryIpcResponse::Explain(_)
            | SearchPlaneQueryIpcResponse::ClusterMembershipRead(_)
            | SearchPlaneQueryIpcResponse::RuntimeMetadata(_)) => Ok(payload),
        }
    }

    fn resolve_lexical_query_generation(
        &self,
        request: &SearchPlaneQueryIpcRequest,
        binding: &QueryCallBinding,
        observation: Option<&mut Vec<ClientQueryRpcObservationV1>>,
    ) -> Result<Option<GenerationPin>, SdkError> {
        let SearchPlaneQueryIpcRequest::Text(query) = request else {
            return Ok(None);
        };
        let Some(resolution_binding) = binding.lexical_resolution() else {
            return Ok(None);
        };
        let response = self.dispatch_bound_query(
            SearchPlaneQueryIpcRequest::ResolveLexicalGeneration(query.clone()),
            &resolution_binding,
            observation,
        )?;
        let SearchPlaneQueryIpcResponse::ResolvedLexicalGeneration(pin) = response else {
            return Err(SdkError::Protocol(
                "lexical plan resolution did not return a generation pin".to_string(),
            ));
        };
        Ok(Some(pin))
    }

    fn validate_query_selection(request: &SearchPlaneQueryIpcRequest) -> Result<(), SdkError> {
        match request {
            SearchPlaneQueryIpcRequest::SemanticWorkBoundedV1(query)
                if query.query.generation.is_none()
                    || query.query.generation_selector.is_some() =>
            {
                Err(SdkError::Protocol(
                    "work-bounded semantic query requires an exact generation".to_string(),
                ))
            }
            SearchPlaneQueryIpcRequest::Structural(query)
                if matches!(
                    query.text_query.generation_selector,
                    Some(
                        GenerationSelector::Active { .. }
                            | GenerationSelector::ResolvedActive { .. }
                    )
                ) =>
            {
                Err(SdkError::Protocol(
                    "structural active generation is unsupported".to_string(),
                ))
            }
            SearchPlaneQueryIpcRequest::ResolveActiveGeneration(_)
            | SearchPlaneQueryIpcRequest::ResolveLexicalGeneration(_)
            | SearchPlaneQueryIpcRequest::Text(_)
            | SearchPlaneQueryIpcRequest::Symbol(_)
            | SearchPlaneQueryIpcRequest::Semantic(_)
            | SearchPlaneQueryIpcRequest::SemanticWorkBoundedV1(_)
            | SearchPlaneQueryIpcRequest::Hybrid(_)
            | SearchPlaneQueryIpcRequest::HybridFileV1(_)
            | SearchPlaneQueryIpcRequest::HybridSeed(_)
            | SearchPlaneQueryIpcRequest::GoTestTraceFileV1(_)
            | SearchPlaneQueryIpcRequest::History(_)
            | SearchPlaneQueryIpcRequest::RuntimeMetadata(_)
            | SearchPlaneQueryIpcRequest::Structural(_)
            | SearchPlaneQueryIpcRequest::Explain(_)
            | SearchPlaneQueryIpcRequest::ClusterMembershipRead(_) => Ok(()),
        }
    }

    pub(super) fn dispatch_control(
        &self,
        payload: SearchPlaneControlIpcRequest,
    ) -> Result<SearchPlaneControlIpcResponse, SdkError> {
        let binding = ControlCallBinding::from_request(&payload);
        let control_transport = self
            .transports
            .control()
            .ok_or(SdkError::PlaneUnavailable { plane: "control" })?;
        let request_id = self.next_request_id();
        let envelope = SearchPlaneControlIpcRequestEnvelope {
            request_id,
            payload,
            diagnostic_attempt: DiagnosticAttemptFieldV1::Absent,
        };
        let response =
            control_transport.send_traced(envelope, self.diagnostic_attempt_source.as_deref())?;
        if response.request_id != request_id {
            return Err(SdkError::Protocol(format!(
                "control response request_id {} != request {}",
                response.request_id, request_id
            )));
        }
        bind_control_response(&binding, &response.payload)?;
        match response.payload {
            SearchPlaneControlIpcResponse::Error(error) => Err(SdkError::Remote {
                code: error.code,
                message: error.message,
                repair: error.repair,
            }),
            payload @ (SearchPlaneControlIpcResponse::SearchCorpusGenerationReservationV1(_)
            | SearchPlaneControlIpcResponse::SearchCorpusActivationCasAck(_)
            | SearchPlaneControlIpcResponse::SearchCorpusRollbackCasAck(_)
            | SearchPlaneControlIpcResponse::CurrentGenerationSnapshot(_)
            | SearchPlaneControlIpcResponse::GenerationStatusReport(_)
            | SearchPlaneControlIpcResponse::SearchCorpusActiveHeadObservation(_)
            | SearchPlaneControlIpcResponse::MetricsSnapshot(_)
            | SearchPlaneControlIpcResponse::QuarantineInventory(_)
            | SearchPlaneControlIpcResponse::QuarantineDiscardAck(_)
            | SearchPlaneControlIpcResponse::ProcessReadinessReport(_)
            | SearchPlaneControlIpcResponse::ProcessRequestEventsV1(_)) => Ok(payload),
        }
    }

    /// QI-SDK-01: typed ingest dispatch. Returns the non-Error response
    /// variant on success; converts `SearchPlaneIngestIpcResponse::Error`
    /// into a typed [`SdkError::Remote`].
    pub(super) fn dispatch_ingest(
        &self,
        payload: SearchPlaneIngestIpcRequest,
    ) -> Result<SearchPlaneIngestIpcResponse, SdkError> {
        let binding = IngestCallBinding::from_request(&payload)?;
        let ingest_transport = self
            .transports
            .ingest()
            .ok_or(SdkError::PlaneUnavailable { plane: "ingest" })?;
        let request_id = self.next_request_id();
        let envelope = SearchPlaneIngestIpcRequestEnvelope {
            request_id,
            payload,
            diagnostic_attempt: DiagnosticAttemptFieldV1::Absent,
        };
        let response =
            ingest_transport.send_traced(envelope, self.diagnostic_attempt_source.as_deref())?;
        Self::complete_ingest_v1(&binding, request_id, response)
    }

    pub(super) fn dispatch_borrowed_auxiliary_ingest_v1(
        &self,
        payload: BorrowedAuxiliaryIngestIpcRequestV1<'_>,
    ) -> Result<SearchPlaneIngestIpcResponse, SdkError> {
        let binding = IngestCallBinding::from_borrowed_auxiliary_v1(&payload);
        let ingest_transport = self
            .transports
            .ingest()
            .ok_or(SdkError::PlaneUnavailable { plane: "ingest" })?;
        let request_id = self.next_request_id();
        let envelope = BorrowedAuxiliaryIngestIpcRequestEnvelopeV1 {
            request_id,
            payload,
            diagnostic_attempt: DiagnosticAttemptFieldV1::Absent,
        };
        let response = ingest_transport.send_borrowed_auxiliary_traced_v1(
            envelope,
            self.diagnostic_attempt_source.as_deref(),
        )?;
        Self::complete_ingest_v1(&binding, request_id, response)
    }

    pub(super) fn dispatch_borrowed_auxiliary_ingest_admitted_v1(
        &self,
        payload: BorrowedAuxiliaryIngestIpcRequestV1<'_>,
        budget: &quanta_index_ipc::RequestBudgetV1,
        memory: &quanta_index_ipc::MemoryScope,
        work: &mut dyn FnMut(usize) -> Result<(), quanta_index_ipc::IpcError>,
    ) -> Result<(u64, quanta_index_ipc::AdmittedClientResponseBody), SdkError> {
        let ingest_transport = self
            .transports
            .ingest()
            .ok_or(SdkError::PlaneUnavailable { plane: "ingest" })?;
        let request_id = self.next_request_id();
        let envelope = BorrowedAuxiliaryIngestIpcRequestEnvelopeV1 {
            request_id,
            payload,
            diagnostic_attempt: DiagnosticAttemptFieldV1::Absent,
        };
        let body = ingest_transport.send_borrowed_auxiliary_admitted_v1(
            envelope,
            self.diagnostic_attempt_source.as_deref(),
            budget,
            memory,
            work,
        )?;
        Ok((request_id, body))
    }

    fn complete_ingest_v1(
        binding: &IngestCallBinding,
        request_id: u64,
        response: quanta_index_contract::SearchPlaneIngestIpcResponseEnvelope,
    ) -> Result<SearchPlaneIngestIpcResponse, SdkError> {
        if response.request_id != request_id {
            return Err(SdkError::Protocol(format!(
                "ingest response request_id {} != request {}",
                response.request_id, request_id
            )));
        }
        bind_ingest_response(binding, &response.payload)?;
        binding.validate_observation(request_id, &response.payload)?;
        match response.payload {
            SearchPlaneIngestIpcResponse::Error(error) => Err(SdkError::Remote {
                code: error.code,
                message: error.message,
                repair: error.repair,
            }),
            payload @ (SearchPlaneIngestIpcResponse::SearchCorpusReceipt(_)
            | SearchPlaneIngestIpcResponse::SourcePublicationUploadAck(_)

            | quanta_index_contract::SearchPlaneIngestIpcResponse::HistoryReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::RepoCommitRecencyReceipt(
                _,
            )
            | quanta_index_contract::SearchPlaneIngestIpcResponse::RepoTopicReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::FileOwnershipReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::FileContributorReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::RepoMetaReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::DirtyReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::RuntimeCatalogReceipt(_)
            | quanta_index_contract::SearchPlaneIngestIpcResponse::StructuralReceipt(
                _,
            )
            | quanta_index_contract::SearchPlaneIngestIpcResponse::RepoDescriptionReceipt(
                _,
            )) => Ok(payload),
        }
    }

    pub(super) fn selection_to_fields(
        selection: GenerationSelector,
    ) -> (Option<GenerationPin>, Option<GenerationSelector>) {
        match selection {
            GenerationSelector::Pinned(pin) => (Some(pin), None),
            active @ (GenerationSelector::Active { .. }
            | GenerationSelector::ResolvedActive { .. }) => (None, Some(active)),
        }
    }

    pub(super) const fn query_response_kind(
        response: &SearchPlaneQueryIpcResponse,
    ) -> &'static str {
        match response {
            SearchPlaneQueryIpcResponse::ActiveGenerationSnapshot(_) => {
                "active_generation_snapshot"
            }
            SearchPlaneQueryIpcResponse::ResolvedLexicalGeneration(_) => {
                "resolved_lexical_generation"
            }
            SearchPlaneQueryIpcResponse::Text(_) => "text",
            SearchPlaneQueryIpcResponse::Symbol(_) => "symbol",
            SearchPlaneQueryIpcResponse::Semantic(_) => "semantic",
            SearchPlaneQueryIpcResponse::SemanticWorkBoundedV1(_) => "semantic_work_bounded_v1",
            SearchPlaneQueryIpcResponse::Hybrid(_) => "hybrid",
            SearchPlaneQueryIpcResponse::HybridFileV1(_) => "hybrid_file_v1",
            SearchPlaneQueryIpcResponse::HybridSeed(_) => "hybrid_seed",
            SearchPlaneQueryIpcResponse::GoTestTraceFileV1(_) => "go_test_trace_file_v1",
            SearchPlaneQueryIpcResponse::History(_) => "history",
            SearchPlaneQueryIpcResponse::Structural(_) => "structural",
            SearchPlaneQueryIpcResponse::Explain(_) => "explain",
            SearchPlaneQueryIpcResponse::ClusterMembershipRead(_) => {
                "cluster_membership_batch_read"
            }
            SearchPlaneQueryIpcResponse::Error(_) => "error",
            SearchPlaneQueryIpcResponse::RuntimeMetadata(_) => "runtime_metadata",
        }
    }

    pub(super) const fn control_response_kind(
        response: &SearchPlaneControlIpcResponse,
    ) -> &'static str {
        match response {
            SearchPlaneControlIpcResponse::SearchCorpusGenerationReservationV1(_) => {
                "search_corpus_generation_reservation_v1"
            }
            SearchPlaneControlIpcResponse::SearchCorpusActivationCasAck(_) => {
                "search_corpus_activation_cas_ack"
            }
            SearchPlaneControlIpcResponse::SearchCorpusRollbackCasAck(_) => {
                "search_corpus_rollback_cas_ack"
            }
            SearchPlaneControlIpcResponse::CurrentGenerationSnapshot(_) => {
                "current_generation_snapshot"
            }
            SearchPlaneControlIpcResponse::GenerationStatusReport(_) => "generation_status_report",
            SearchPlaneControlIpcResponse::SearchCorpusActiveHeadObservation(_) => {
                "search_corpus_active_head_observation"
            }
            SearchPlaneControlIpcResponse::MetricsSnapshot(_) => "metrics_snapshot",
            SearchPlaneControlIpcResponse::QuarantineInventory(_) => "quarantine_inventory",
            SearchPlaneControlIpcResponse::QuarantineDiscardAck(_) => "quarantine_discard_ack",
            SearchPlaneControlIpcResponse::ProcessReadinessReport(_) => "process_readiness_report",
            SearchPlaneControlIpcResponse::ProcessRequestEventsV1(_) => "process_request_events_v1",
            SearchPlaneControlIpcResponse::Error(_) => "error",
        }
    }

    pub(super) const fn ingest_response_kind(
        response: &SearchPlaneIngestIpcResponse,
    ) -> &'static str {
        match response {
            SearchPlaneIngestIpcResponse::SourcePublicationUploadAck(_) => {
                "source_publication_upload_ack"
            }
            SearchPlaneIngestIpcResponse::SearchCorpusReceipt(_) => "search_corpus_receipt",
            SearchPlaneIngestIpcResponse::HistoryReceipt(_) => "history_receipt",
            SearchPlaneIngestIpcResponse::RepoCommitRecencyReceipt(_) => {
                "repo_commit_recency_receipt"
            }
            SearchPlaneIngestIpcResponse::RepoTopicReceipt(_) => "repo_topic_receipt",
            SearchPlaneIngestIpcResponse::FileOwnershipReceipt(_) => "file_ownership_receipt",
            SearchPlaneIngestIpcResponse::FileContributorReceipt(_) => "file_contributor_receipt",
            SearchPlaneIngestIpcResponse::RepoMetaReceipt(_) => "repo_meta_receipt",
            SearchPlaneIngestIpcResponse::RepoDescriptionReceipt(_) => "repo_description_receipt",
            SearchPlaneIngestIpcResponse::DirtyReceipt(_) => "dirty_receipt",
            SearchPlaneIngestIpcResponse::RuntimeCatalogReceipt(_) => "runtime_catalog_receipt",
            SearchPlaneIngestIpcResponse::StructuralReceipt(_) => "structural_receipt",
            SearchPlaneIngestIpcResponse::Error(_) => "error",
        }
    }

    pub(crate) fn from_resolved(resolved: crate::config::ResolvedConnectOptions) -> Self {
        if let Some(selection) = resolved.native_selection {
            return Self::from_native_socket_v1(
                resolved.query_socket,
                selection,
                resolved.profile,
                resolved.io_policy,
                resolved.native_text_instance,
            );
        }
        Self::from_socket_paths_v1(
            resolved.query_socket,
            resolved.control_socket,
            resolved.ingest_socket,
            resolved.io_policy,
        )
    }

    pub(crate) fn from_native_socket_v1(
        socket: std::path::PathBuf,
        selection: quanta_index_contract::index::ViewSelection,
        profile: ClientProfile,
        io_policy: quanta_index_ipc::ClientIoPolicy,
        text_instance: Option<quanta_index_contract::index::IndexInstanceId>,
    ) -> Self {
        Self::from_native_socket_with_text_scope(
            socket,
            selection,
            profile,
            io_policy,
            text_instance,
            None,
        )
    }

    fn from_native_socket_with_text_scope(
        socket: std::path::PathBuf,
        selection: quanta_index_contract::index::ViewSelection,
        profile: ClientProfile,
        io_policy: quanta_index_ipc::ClientIoPolicy,
        text_instance: Option<quanta_index_contract::index::IndexInstanceId>,
        scope: Option<quanta_index_contract::native_protocol::NativeProtectedTextReadScopeV1>,
    ) -> Self {
        let client = crate::native_uds::NativeUdsClient::new(socket.clone());
        let view_sessions =
            crate::native_code_search::NativeViewSessions::with_scope(client, io_policy, scope);
        Self {
            transports: ClientTransports::Native {
                view_sessions,
                query: crate::native_uds::NativeUdsClient::new(socket),
                selection,
                profile,
                io_policy,
                text_instance,
            },
            next_request_id: AtomicU64::new(1),
            diagnostic_attempt_source: None,
        }
    }

    pub(crate) fn from_socket_paths_v1(
        query: std::path::PathBuf,
        control: Option<std::path::PathBuf>,
        ingest: Option<std::path::PathBuf>,
        io_policy: quanta_index_ipc::ClientIoPolicy,
    ) -> Self {
        Self {
            transports: ClientTransports::Uds {
                query: UdsQueryTransport::new(query, io_policy),
                control: control.map(|path| UdsControlTransport::new(path, io_policy)),
                ingest: ingest.map(|path| UdsIngestTransport::new(path, io_policy)),
            },
            next_request_id: AtomicU64::new(1),
            diagnostic_attempt_source: None,
        }
    }

    #[cfg(test)]
    pub(super) fn from_transports(
        query: Arc<dyn QueryTransport>,
        control: Arc<dyn ControlTransport>,
        ingest: Arc<dyn IngestTransport>,
    ) -> Self {
        Self {
            transports: ClientTransports::Injected {
                query,
                control,
                ingest,
            },
            next_request_id: AtomicU64::new(1),
            diagnostic_attempt_source: None,
        }
    }

    fn next_request_id(&self) -> u64 {
        // W10-R2: the allocator never emits 0 — not at start (the
        // counter seeds at 1) and not at wrap (fetch_add past u64::MAX
        // yields 0 exactly once, skipped here). The server refuses 0
        // anyway, so skipping is belt and braces, never load-bearing.
        loop {
            let id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
            if id != 0 {
                return id;
            }
        }
    }

    #[cfg(test)]
    pub(super) fn test_seed_next_request_id(&self, first: u64) {
        self.next_request_id.store(first, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(super) fn test_next_request_id(&self) -> u64 {
        self.next_request_id()
    }
}

#[derive(Clone, Copy)]
pub struct ReaderClient<'a> {
    client: &'a QuantaIndexClientPayloadV1,
}

impl<'a> ReaderClient<'a> {
    /// Native result contracts use one caller-owned budget and explicit lease.
    pub fn native(&self) -> Result<crate::NativeQueryReader<'a>, SdkError> {
        match &self.client.transports {
            ClientTransports::Native {
                query,
                selection,
                io_policy,
                ..
            } => Ok(crate::NativeQueryReader {
                client: query,
                selection: *selection,
                io_policy: *io_policy,
            }),
            _ => Err(SdkError::Usage(
                "Native reader requires a Native connection".into(),
            )),
        }
    }

    const fn new(client: &'a QuantaIndexClientPayloadV1) -> Self {
        Self { client }
    }

    #[must_use]
    pub fn lexical(&self) -> crate::LexicalQueryBuilder<'a> {
        self.client.lexical().query()
    }

    pub fn lexical_request(
        &self,
        request: quanta_index_contract::TextQueryRequest,
    ) -> Result<quanta_index_contract::TextQueryResponse, SdkError> {
        self.client.lexical().query_request(request)
    }

    #[must_use]
    pub fn symbol(&self) -> crate::SymbolQueryBuilder<'a> {
        self.client.symbol().query()
    }

    pub fn symbol_request(
        &self,
        request: quanta_index_contract::SymbolQueryRequest,
    ) -> Result<quanta_index_contract::SymbolQueryResponse, SdkError> {
        self.client.symbol().query_request(request)
    }

    #[must_use]
    pub fn semantic(&self) -> crate::SemanticQueryBuilder<'a> {
        self.client.semantic().query()
    }

    pub fn semantic_request(
        &self,
        request: quanta_index_contract::SemanticQueryRequest,
    ) -> Result<quanta_index_contract::SemanticQueryResponse, SdkError> {
        self.client.semantic().query_request(request)
    }

    #[must_use]
    pub fn hybrid_seed(&self) -> crate::HybridSeedQueryBuilder<'a> {
        self.client.search().hybrid_seed()
    }

    pub fn hybrid_seed_request(
        &self,
        request: quanta_index_contract::HybridSeedQueryRequest,
    ) -> Result<quanta_index_contract::HybridSeedQueryResponse, SdkError> {
        self.client.search().hybrid_seed_request(request)
    }

    pub fn explain(
        &self,
        generation: quanta_index_contract::GenerationPin,
        candidate: quanta_index_contract::LexicalCandidate,
    ) -> Result<quanta_index_contract::SearchPlaneExplainQueryResponse, SdkError> {
        self.client.search().explain(generation, candidate)
    }

    #[must_use]
    pub fn history(&self) -> crate::HistoryQueryBuilder<'a> {
        self.client.history().query()
    }

    pub fn history_request(
        &self,
        request: quanta_index_contract::HistoryQueryRequest,
    ) -> Result<quanta_index_contract::SearchPlaneHistoryQueryResponse, SdkError> {
        self.client.history().query_request(request)
    }

    #[must_use]
    pub fn runtime(&self) -> crate::RuntimeQueryBuilder<'a> {
        self.client.runtime().query()
    }

    pub fn runtime_request(
        &self,
        request: quanta_index_contract::RuntimeMetadataQueryRequest,
    ) -> Result<quanta_index_contract::SearchPlaneRuntimeMetadataQueryResponse, SdkError> {
        self.client.runtime().query_request(request)
    }

    #[must_use]
    pub fn structural(&self) -> crate::StructuralQueryBuilder<'a> {
        self.client.structural().query()
    }

    pub fn structural_request(
        &self,
        request: quanta_index_contract::StructuralQueryRequest,
    ) -> Result<quanta_index_contract::SearchPlaneStructuralQueryResponse, SdkError> {
        self.client.structural().query_request(request)
    }
}

#[derive(Clone, Copy)]
pub struct ProducerClient<'a> {
    client: &'a QuantaIndexClientPayloadV1,
}

impl<'a> ProducerClient<'a> {
    /// Full clients may borrow the existing Native publication sender. QueryOnly
    /// never receives this capability, even when all planes share one endpoint.
    pub fn native(&self) -> Result<&'a crate::native_uds::NativeUdsClient, SdkError> {
        match &self.client.transports {
            ClientTransports::Native {
                query,
                profile: ClientProfile::Full,
                ..
            } => Ok(query),
            ClientTransports::Native {
                profile: ClientProfile::QueryOnly,
                ..
            } => Err(SdkError::PlaneUnavailable {
                plane: "native-write",
            }),
            _ => Err(SdkError::Usage(
                "Native producer requires a Native connection".into(),
            )),
        }
    }

    const fn new(client: &'a QuantaIndexClientPayloadV1) -> Self {
        Self { client }
    }

    pub fn publish_search_corpus<const SEALED: bool>(
        &self,
        batch: &crate::SearchCorpusBatch<SEALED>,
    ) -> Result<crate::BatchReceipt, SdkError> {
        self.client.search_corpus().publish(batch)
    }

    pub fn publish_search_corpus_outcome<const SEALED: bool>(
        &self,
        batch: &crate::SearchCorpusBatch<SEALED>,
    ) -> Result<quanta_index_contract::SearchCorpusPublishOutcome, SdkError> {
        self.client.search_corpus().publish_outcome(batch)
    }

    pub fn activate_published_search_corpus(
        &self,
        evidence: &crate::PublishedBatchEvidence,
        expected_active: Option<quanta_index_contract::SearchCorpusActiveHeadV1>,
    ) -> Result<quanta_index_contract::SearchPlaneSearchCorpusActivationCasAck, SdkError> {
        self.client
            .search_corpus()
            .activate_published(evidence, expected_active)
    }

    /// Publish with this call's transient server observation. Missing
    /// observations are protocol errors, never fabricated measurements.
    pub fn publish_search_corpus_observed<const SEALED: bool>(
        &self,
        batch: &crate::SearchCorpusBatch<SEALED>,
    ) -> Result<quanta_index_contract::SearchCorpusPublishOutcome, SdkError> {
        crate::lexical::dispatch_search_corpus_publish_observed_v1(self.client, batch)
    }

    pub fn publish_search_corpus_and_activate(
        &self,
        batch: &crate::SearchCorpusBatch,
        expected_active: Option<quanta_index_contract::SearchCorpusActiveHeadV1>,
    ) -> Result<
        (
            crate::BatchReceipt,
            quanta_index_contract::SearchPlaneSearchCorpusActivationCasAck,
        ),
        SdkError,
    > {
        self.client
            .search_corpus()
            .publish_and_activate(batch, expected_active)
    }

    pub fn publish_history(
        &self,
        batch: &crate::HistoryBatch,
    ) -> Result<crate::BatchReceipt, SdkError> {
        self.client.history().publish(batch)
    }

    pub fn publish_dirty(
        &self,
        batch: &crate::DirtyBatch,
    ) -> Result<crate::BatchReceipt, SdkError> {
        self.client.runtime().publish_dirty(batch)
    }

    pub fn publish_runtime_catalog(
        &self,
        batch: quanta_index_contract::RuntimeCatalogIngestBatch,
    ) -> Result<crate::BatchReceipt, SdkError> {
        self.client.runtime().publish_catalog(batch)
    }

    pub fn publish_structural<const SEALED: bool>(
        &self,
        batch: &crate::StructuralBatch<SEALED>,
    ) -> Result<crate::BatchReceipt, SdkError> {
        self.client.structural().publish(batch)
    }
}

#[derive(Clone, Copy)]
pub struct ControlClient<'a> {
    client: &'a QuantaIndexClientPayloadV1,
}

impl<'a> ControlClient<'a> {
    const fn new(client: &'a QuantaIndexClientPayloadV1) -> Self {
        Self { client }
    }

    pub fn rollback(
        &self,
        request: quanta_index_contract::SearchPlaneRollbackSearchCorpusGenerationCasRequest,
    ) -> Result<quanta_index_contract::SearchPlaneSearchCorpusRollbackCasAck, SdkError> {
        self.client.generations().rollback(request)
    }

    pub fn current(
        &self,
        repo_id: quanta_index_contract::RepoId,
        revision_id: quanta_index_contract::RevisionId,
        track: quanta_index_contract::SearchPlaneTrackKind,
    ) -> Result<quanta_index_contract::GenerationSnapshot, SdkError> {
        self.client
            .generations()
            .current(repo_id, revision_id, track)
    }

    pub fn status(
        &self,
        repo_id: quanta_index_contract::RepoId,
        revision_id: quanta_index_contract::RevisionId,
    ) -> Result<quanta_index_contract::GenerationStatusReport, SdkError> {
        self.client.generations().status(repo_id, revision_id)
    }

    /// The daemon's metrics snapshot (QI-BB-015).
    pub fn metrics_snapshot(&self) -> Result<quanta_index_contract::MetricsSnapshotV1, SdkError> {
        self.client.observability().metrics_snapshot()
    }

    /// Process-wide readiness, separate from per-repository generation status.
    pub fn process_readiness(&self) -> Result<quanta_index_contract::ProcessReadinessV1, SdkError> {
        self.client.observability().process_readiness()
    }

    /// Read a bounded request-event window; requires daemon-side Admin capability.
    pub fn request_events(
        &self,
        plane: quanta_index_contract::ProcessRequestEventPlaneV1,
        limit: u16,
    ) -> Result<quanta_index_contract::ProcessRequestEventsV1, SdkError> {
        self.client.observability().request_events(plane, limit)
    }

    /// What the daemon quarantines right now (QI-BB-026).
    pub fn quarantine_inventory(
        &self,
    ) -> Result<quanta_index_contract::QuarantineInventoryV1, SdkError> {
        self.client.quarantine().inventory()
    }

    /// Discard one quarantined entry as it was listed (QI-BB-026).
    pub fn discard_quarantined(
        &self,
        target: &quanta_index_contract::QuarantineTargetV1,
    ) -> Result<quanta_index_contract::QuarantineDiscardAck, SdkError> {
        self.client.quarantine().discard(target)
    }
}
