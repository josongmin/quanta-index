//! Bounded, attempt-local Lance staging. Persistent bytes are installed through
//! the managed object graph by the caller after this store is frozen.

use std::{
    collections::BTreeSet,
    fmt,
    future::Future,
    ops::Range,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};

use async_trait::async_trait;
use bytes::Bytes;
use futures::{StreamExt as _, TryStreamExt as _, stream::BoxStream};
use object_store::{
    CopyOptions, GetOptions, GetResult, GetResultPayload, ListResult, MultipartUpload, ObjectMeta,
    ObjectStore, ObjectStoreExt as _, PutMultipartOptions, PutOptions, PutPayload, PutResult,
    UploadPart, memory::InMemory, path::Path,
};
use quanta_index_core::{
    BudgetInterruptionV1, RequestBudgetV1,
    index::{IndexError, MemoryLease, MemoryLifetime, WorkBudget, WorkUsage},
};
use tokio::sync::RwLock;

mod read_scope;
mod selected;

use read_scope::AnnReadScope;

#[cfg(test)]
mod io_gate {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    use tokio::sync::{Notify, oneshot};

    /// One private-store operation held after physical I/O and before return.
    pub(in crate::native) struct TestIoGate {
        armed: AtomicBool,
        active: AtomicUsize,
        started: Mutex<Option<oneshot::Sender<()>>>,
        detached_work: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        release: Notify,
        retired: Notify,
    }

    struct ActiveIo<'a>(&'a TestIoGate);

    impl Drop for ActiveIo<'_> {
        fn drop(&mut self) {
            let _previous = self.0.active.fetch_sub(1, Ordering::SeqCst);
            self.0.retired.notify_one();
        }
    }

    impl TestIoGate {
        pub(in crate::native) fn new() -> (Arc<Self>, oneshot::Receiver<()>) {
            Self::with_work(None)
        }

        pub(in crate::native) fn with_detached_work(
            work: impl FnOnce() + Send + 'static,
        ) -> (Arc<Self>, oneshot::Receiver<()>) {
            Self::with_work(Some(Box::new(work)))
        }

        fn with_work(
            detached_work: Option<Box<dyn FnOnce() + Send>>,
        ) -> (Arc<Self>, oneshot::Receiver<()>) {
            let (started, receiver) = oneshot::channel();
            (
                Arc::new(Self {
                    armed: AtomicBool::new(true),
                    active: AtomicUsize::new(0),
                    started: Mutex::new(Some(started)),
                    detached_work: Mutex::new(detached_work),
                    release: Notify::new(),
                    retired: Notify::new(),
                }),
                receiver,
            )
        }

        pub(in crate::native) fn release(&self) {
            self.release.notify_one();
        }

        pub(in crate::native) fn active(&self) -> usize {
            self.active.load(Ordering::SeqCst)
        }

        pub(in crate::native) async fn wait_for_retirement(&self) {
            self.retired.notified().await;
        }

        pub(super) async fn wait_once(&self) {
            if !self.armed.swap(false, Ordering::AcqRel) {
                return;
            }
            let _previous = self.active.fetch_add(1, Ordering::SeqCst);
            let _active = ActiveIo(self);
            if let Some(work) = self
                .detached_work
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                drop(lance::request_work::spawn_blocking_work(work));
            }
            if let Some(started) = self
                .started
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                let _sent = started.send(());
            }
            self.release.notified().await;
        }
    }
}

#[cfg(test)]
pub(in crate::native) use io_gate::TestIoGate;

const MIB: u64 = 1024 * 1024;

/// All limits are cumulative for one region build, including failed attempts.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_field_names,
    reason = "the max prefix distinguishes policy caps from live usage counters"
)]
pub(super) struct AnnStoreLimits {
    pub max_write_bytes: u64,
    pub max_read_bytes: u64,
    pub max_ops: u64,
    pub max_files: u32,
    pub max_path_bytes: usize,
    pub max_part_bytes: u64,
}

impl Default for AnnStoreLimits {
    fn default() -> Self {
        Self {
            max_write_bytes: 32 * MIB,
            max_read_bytes: 64 * MIB,
            max_ops: 4096,
            max_files: 256,
            max_path_bytes: 256,
            max_part_bytes: 32 * MIB,
        }
    }
}

impl AnnStoreLimits {
    pub(super) fn hydration_work(self, file_count: usize) -> Result<WorkUsage, IndexError> {
        let writes = u64::try_from(file_count).map_err(|_error| IndexError::ResourceLimited)?;
        if writes > u64::from(self.max_files) {
            return Err(IndexError::ResourceLimited);
        }
        let reads = self
            .max_ops
            .checked_sub(writes)
            .ok_or(IndexError::ResourceLimited)?;
        self.prepaid_work(reads, writes)
    }

    fn prepaid_work(self, reads: u64, writes: u64) -> Result<WorkUsage, IndexError> {
        self.validate()?;
        let bytes = self
            .max_write_bytes
            .checked_add(self.max_read_bytes)
            .ok_or(IndexError::ResourceLimited)?;
        Ok(WorkUsage {
            reads,
            writes,
            bytes,
            mutations: writes,
        })
    }

    fn validate(self) -> Result<(), IndexError> {
        if self.max_write_bytes == 0
            || self.max_read_bytes == 0
            || self.max_ops == 0
            || self.max_files == 0
            || self.max_path_bytes == 0
            || self.max_path_bytes > 256
            || self.max_part_bytes == 0
            || self.max_part_bytes > 32 * MIB
            || self.max_write_bytes > 32 * MIB
            || self.max_read_bytes > 64 * MIB
            || self.max_ops > 4096
            || self.max_files > 256
        {
            return Err(IndexError::InvalidInput(
                "ANN staging exceeds bounded region policy".into(),
            ));
        }
        Ok(())
    }

    fn admitted_memory(self) -> Result<u64, IndexError> {
        // InMemory may hold multipart parts and a completed contiguous copy at
        // once. Include sorted path/operation metadata; returned Bytes shares
        // this one custody owner and cannot outlive its charge.
        let path_capacity = u64::try_from(self.max_path_bytes)
            .map_err(|_error| IndexError::ResourceLimited)?
            .checked_add(256)
            .ok_or(IndexError::ResourceLimited)?;
        let path_metadata = u64::from(self.max_files)
            .checked_mul(path_capacity)
            .ok_or(IndexError::ResourceLimited)?;
        let read_scope = u64::try_from(
            MemoryLease::shared_allocation_backing_layout(std::alloc::Layout::new::<
                OnceLock<AnnReadScope>,
            >())?
            .size(),
        )
        .map_err(|_error| IndexError::ResourceLimited)?;
        self.max_write_bytes
            .checked_mul(2)
            .and_then(|bytes| bytes.checked_add(path_metadata))
            .and_then(|bytes| bytes.checked_add(self.max_ops.checked_mul(256)?))
            .and_then(|bytes| bytes.checked_add(read_scope))
            .ok_or(IndexError::ResourceLimited)
    }
}

#[derive(Debug)]
struct Counters {
    write_bytes: u64,
    read_bytes: u64,
    ops: u64,
    paths: BTreeSet<Path>,
    active_uploads: u32,
    frozen: bool,
}

#[derive(Clone, Copy)]
enum ChargePhase {
    Complete,
    Operation(u64),
    Bytes,
}

impl ChargePhase {
    const fn ops(self) -> u64 {
        match self {
            Self::Complete => 1,
            Self::Operation(ops) => ops,
            Self::Bytes => 0,
        }
    }

    const fn claims_path(self) -> bool {
        matches!(self, Self::Complete | Self::Bytes)
    }
}

impl Counters {
    fn charge_delta(
        &mut self,
        limits: AnnStoreLimits,
        path: Option<&Path>,
        write_bytes: u64,
        read_bytes: u64,
        mutation: bool,
        phase: ChargePhase,
    ) -> object_store::Result<()> {
        if mutation && self.frozen {
            return Err(denied("ANN staging is frozen"));
        }
        let next_ops = self
            .ops
            .checked_add(phase.ops())
            .ok_or_else(|| denied("ANN op overflow"))?;
        let next_write = self
            .write_bytes
            .checked_add(write_bytes)
            .ok_or_else(|| denied("ANN write overflow"))?;
        let next_read = self
            .read_bytes
            .checked_add(read_bytes)
            .ok_or_else(|| denied("ANN read overflow"))?;
        if next_ops > limits.max_ops
            || next_write > limits.max_write_bytes
            || next_read > limits.max_read_bytes
        {
            return Err(denied("ANN cumulative work limit exceeded"));
        }
        if let Some(path) = path {
            validate_path(path, limits.max_path_bytes)?;
            let file_limit = usize::try_from(limits.max_files)
                .map_err(|_error| denied("ANN file count conversion overflow"))?;
            if phase.claims_path()
                && mutation
                && !self.paths.contains(path)
                && self.paths.len() >= file_limit
            {
                return Err(denied("ANN file count exceeded"));
            }
        }
        self.ops = next_ops;
        self.write_bytes = next_write;
        self.read_bytes = next_read;
        if phase.claims_path()
            && mutation
            && let Some(path) = path
        {
            let _inserted = self.paths.insert(path.clone());
        }
        Ok(())
    }
}

#[derive(Debug)]
struct AnnFailure {
    error: IndexError,
    context: &'static str,
}

impl fmt::Display for AnnFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.context, self.error)
    }
}

impl std::error::Error for AnnFailure {}

fn object_error(error: IndexError, context: &'static str) -> object_store::Error {
    object_store::Error::Generic {
        store: "AnnMemoryStore",
        source: Box::new(AnnFailure { error, context }),
    }
}

fn denied(message: &'static str) -> object_store::Error {
    object_error(IndexError::ResourceLimited, message)
}

pub(super) fn index_error(error: object_store::Error) -> IndexError {
    if let object_store::Error::Generic { store, source } = error {
        if let Some(failure) = source.downcast_ref::<AnnFailure>() {
            return failure.error.clone();
        }
        IndexError::Storage(format!("ANN store {store}: {source}"))
    } else {
        IndexError::Storage(format!("ANN store: {error}"))
    }
}

fn validate_path(path: &Path, max_bytes: usize) -> object_store::Result<()> {
    let value: &str = path.as_ref();
    if value.is_empty()
        || value.len() > max_bytes
        || value.starts_with('/')
        || value
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(object_error(
            IndexError::InvalidInput("ANN path is not bounded and normalized".into()),
            "ANN path",
        ));
    }
    Ok(())
}

fn checkpoint(request: &RequestBudgetV1) -> object_store::Result<()> {
    match request.interruption() {
        None => Ok(()),
        Some(BudgetInterruptionV1::Cancelled) => {
            Err(object_error(IndexError::Cancelled, "ANN request cancelled"))
        }
        Some(BudgetInterruptionV1::DeadlineExceeded { .. }) => Err(object_error(
            IndexError::ResourceLimited,
            "ANN request deadline expired",
        )),
    }
}

#[derive(Clone)]
struct Shared {
    counters: Arc<Mutex<Counters>>,
    mutation_gate: Arc<RwLock<()>>,
    request: RequestBudgetV1,
    limits: AnnStoreLimits,
    backing: Option<MemoryLease>,
    first_denial: Arc<Mutex<Option<IndexError>>>,
    read_scope: Arc<OnceLock<AnnReadScope>>,
    #[cfg(test)]
    test_read_gate: Arc<Mutex<Option<Arc<TestIoGate>>>>,
    #[cfg(test)]
    test_write_gate: Arc<Mutex<Option<(&'static str, Arc<TestIoGate>)>>>,
}

impl Shared {
    #[cfg(test)]
    async fn wait_for_test_write(&self, location: &Path) {
        let gate = self
            .test_write_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some((directory, gate)) = gate
            && location.parts().any(|part| part.as_ref() == directory)
        {
            gate.wait_once().await;
        }
    }

    fn charge(
        &self,
        path: Option<&Path>,
        write_bytes: u64,
        read_bytes: u64,
        mutation: bool,
    ) -> object_store::Result<()> {
        self.charge_delta(
            path,
            write_bytes,
            read_bytes,
            mutation,
            ChargePhase::Complete,
        )
    }

    fn charge_operation(&self, path: &Path, mutation: bool) -> object_store::Result<()> {
        self.charge_delta(Some(path), 0, 0, mutation, ChargePhase::Operation(1))
    }

    /// Complete a previously admitted operation without charging another op.
    fn charge_bytes(
        &self,
        path: Option<&Path>,
        write_bytes: u64,
        read_bytes: u64,
        mutation: bool,
    ) -> object_store::Result<()> {
        self.charge_delta(path, write_bytes, read_bytes, mutation, ChargePhase::Bytes)
    }

    fn charge_delta(
        &self,
        path: Option<&Path>,
        write_bytes: u64,
        read_bytes: u64,
        mutation: bool,
        phase: ChargePhase,
    ) -> object_store::Result<()> {
        self.checkpoint()?;
        self.counters()?
            .charge_delta(self.limits, path, write_bytes, read_bytes, mutation, phase)
            .map_err(|error| self.remember(error))
    }

    fn counters(&self) -> object_store::Result<MutexGuard<'_, Counters>> {
        self.counters
            .lock()
            .map_err(|_error| self.denied("ANN counters poisoned"))
    }

    fn checkpoint(&self) -> object_store::Result<()> {
        if self.read_scope.get().is_some_and(AnnReadScope::is_stopped) {
            // A query's own refusal is already recorded by its consumer.
            // Do not let this secondary error replace it during settlement.
            return Err(object_error(IndexError::Cancelled, "ANN read stopped"));
        }
        checkpoint(&self.request).map_err(|error| self.remember(error))
    }

    async fn run_read<T>(
        &self,
        work: impl Future<Output = object_store::Result<T>>,
    ) -> object_store::Result<T> {
        match self.read_scope.get() {
            Some(scope) => scope.run_read(work).await,
            None => work.await,
        }
    }

    fn check_path(&self, path: &Path) -> object_store::Result<()> {
        validate_path(path, self.limits.max_path_bytes).map_err(|error| self.remember(error))
    }

    fn denied(&self, message: &'static str) -> object_store::Error {
        self.remember(denied(message))
    }

    fn remember(&self, error: object_store::Error) -> object_store::Error {
        if let object_store::Error::Generic { source, .. } = &error
            && let Some(failure) = source.downcast_ref::<AnnFailure>()
        {
            let _first = self.record_failure(failure.error.clone());
        }
        error
    }

    fn record_failure(&self, error: IndexError) -> IndexError {
        self.first_denial
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert(error)
            .clone()
    }
}

#[derive(Clone)]
pub(super) struct AnnMemoryStore {
    inner: InMemory,
    shared: Shared,
}

impl fmt::Debug for AnnMemoryStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AnnMemoryStore")
            .finish_non_exhaustive()
    }
}

impl fmt::Display for AnnMemoryStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AnnMemoryStore")
    }
}

struct OwnedBytes {
    data: Bytes,
    _backing: Option<MemoryLease>,
}

impl AsRef<[u8]> for OwnedBytes {
    fn as_ref(&self) -> &[u8] {
        self.data.as_ref()
    }
}

fn owned_bytes(data: Bytes, backing: Option<MemoryLease>) -> Bytes {
    Bytes::from_owner(OwnedBytes {
        data,
        _backing: backing,
    })
}

pub(super) struct AnnFile {
    pub path: String,
    pub bytes: Bytes,
}

impl AnnMemoryStore {
    /// Prepay one original work envelope and retain backing through all Bytes.
    pub(super) fn new(
        limits: AnnStoreLimits,
        budget: &mut WorkBudget,
    ) -> Result<Arc<Self>, IndexError> {
        Self::admit(
            limits,
            limits.prepaid_work(limits.max_ops, limits.max_ops)?,
            budget,
        )
    }

    fn admit(
        limits: AnnStoreLimits,
        work: WorkUsage,
        budget: &mut WorkBudget,
    ) -> Result<Arc<Self>, IndexError> {
        budget.charge(work)?;
        let backing = budget.reserve_memory(limits.admitted_memory()?, MemoryLifetime::Retained)?;
        Ok(Arc::new(Self {
            inner: InMemory::new(),
            shared: Shared {
                counters: Arc::new(Mutex::new(Counters {
                    write_bytes: 0,
                    read_bytes: 0,
                    ops: 0,
                    paths: BTreeSet::new(),
                    active_uploads: 0,
                    frozen: false,
                })),
                mutation_gate: Arc::new(RwLock::new(())),
                request: budget.request().clone(),
                limits,
                backing,
                first_denial: Arc::new(Mutex::new(None)),
                read_scope: Arc::new(OnceLock::new()),
                #[cfg(test)]
                test_read_gate: Arc::new(Mutex::new(None)),
                #[cfg(test)]
                test_write_gate: Arc::new(Mutex::new(None)),
            },
        }))
    }

    #[cfg(test)]
    pub(in crate::native) fn arm_test_read_gate(&self, gate: Arc<TestIoGate>) {
        *self
            .shared
            .test_read_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(gate);
    }

    #[cfg(test)]
    pub(in crate::native) fn arm_test_write_gate(
        &self,
        directory: &'static str,
        gate: Arc<TestIoGate>,
    ) {
        *self
            .shared
            .test_write_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((directory, gate));
    }

    #[cfg(test)]
    async fn wait_for_test_read(&self) {
        let gate = self
            .shared
            .test_read_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(gate) = gate {
            gate.wait_once().await;
        }
    }

    /// Consume the first facade refusal when its serial vendor operation settles.
    pub(super) fn take_denial(&self) -> Option<IndexError> {
        self.shared
            .first_denial
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    pub(super) fn enable_read_scope(&self) {
        let _scope = self.shared.read_scope.get_or_init(AnnReadScope::new);
    }

    pub(super) fn stop_after_failure(&self, error: IndexError) -> IndexError {
        // Resolve before waking readers. Their cooperative stop errors are secondary.
        let first = self.shared.record_failure(error);
        self.stop_reads();
        first
    }

    pub(super) fn stop_reads(&self) {
        if let Some(scope) = self.shared.read_scope.get() {
            scope.stop();
        }
    }

    pub(super) fn reads_stopped(&self) -> bool {
        self.shared
            .read_scope
            .get()
            .is_some_and(AnnReadScope::is_stopped)
    }

    pub(super) async fn wait_for_stopped_reads(&self) {
        if let Some(scope) = self.shared.read_scope.get() {
            scope.wait_quiescent().await;
        }
    }

    /// Wait for in-flight mutations before sealing the file inventory.
    pub(super) async fn freeze(&self) -> Result<(), IndexError> {
        let _exclusive = self.shared.mutation_gate.write().await;
        checkpoint(&self.shared.request).map_err(index_error)?;
        let mut counters = self
            .shared
            .counters
            .lock()
            .map_err(|_error| IndexError::BackendViolation("ANN counters poisoned".into()))?;
        if counters.active_uploads != 0 {
            return Err(IndexError::BackendViolation(
                "ANN multipart upload has not settled".into(),
            ));
        }
        counters.frozen = true;
        drop(counters);
        Ok(())
    }

    /// Frozen, lexicographically sorted files; each payload retains the charge.
    pub(super) async fn snapshot(&self) -> Result<Vec<AnnFile>, IndexError> {
        {
            let counters =
                self.shared.counters.lock().map_err(|_error| {
                    IndexError::BackendViolation("ANN counters poisoned".into())
                })?;
            if !counters.frozen {
                return Err(IndexError::BackendViolation(
                    "ANN snapshot requires a frozen store".into(),
                ));
            }
        }
        let mut metadata: Vec<ObjectMeta> =
            self.list(None).try_collect().await.map_err(index_error)?;
        let file_limit = usize::try_from(self.shared.limits.max_files)
            .map_err(|_error| IndexError::ResourceLimited)?;
        if metadata.len() > file_limit {
            return Err(IndexError::BackendViolation(
                "ANN inventory exceeded cap".into(),
            ));
        }
        metadata.sort_by(|a, b| a.location.cmp(&b.location));
        let mut files = Vec::new();
        files
            .try_reserve_exact(metadata.len())
            .map_err(|_error| IndexError::ResourceLimited)?;
        for meta in metadata {
            checkpoint(&self.shared.request).map_err(index_error)?;
            let path = meta.location.to_string();
            let bytes = self
                .get(&meta.location)
                .await
                .map_err(index_error)?
                .bytes()
                .await
                .map_err(index_error)?;
            if u64::try_from(bytes.len()).map_err(|_error| IndexError::ResourceLimited)?
                != meta.size
            {
                return Err(IndexError::CorruptObject(
                    "ANN inventory length changed after freeze".into(),
                ));
            }
            files.push(AnnFile { path, bytes });
        }
        Ok(files)
    }
}

#[async_trait]
impl ObjectStore for AnnMemoryStore {
    async fn put_opts(
        &self,
        location: &Path,
        payload: PutPayload,
        opts: PutOptions,
    ) -> object_store::Result<PutResult> {
        let _mutation = self.shared.mutation_gate.read().await;
        let bytes = u64::try_from(payload.content_length())
            .map_err(|_error| self.shared.denied("ANN size"))?;
        self.shared.charge(Some(location), bytes, 0, true)?;
        let result = self.inner.put_opts(location, payload, opts).await?;
        #[cfg(test)]
        self.shared.wait_for_test_write(location).await;
        Ok(result)
    }

    async fn put_multipart_opts(
        &self,
        location: &Path,
        opts: PutMultipartOptions,
    ) -> object_store::Result<Box<dyn MultipartUpload>> {
        let _mutation = self.shared.mutation_gate.read().await;
        self.shared.charge(Some(location), 0, 0, true)?;
        let inner = self.inner.put_multipart_opts(location, opts).await?;
        let mut counters = self.shared.counters()?;
        counters.active_uploads = counters
            .active_uploads
            .checked_add(1)
            .ok_or_else(|| self.shared.denied("ANN upload count overflow"))?;
        drop(counters);
        Ok(Box::new(AnnUpload {
            inner: Some(inner),
            path: location.clone(),
            shared: self.shared.clone(),
        }))
    }

    async fn get_opts(
        &self,
        location: &Path,
        options: GetOptions,
    ) -> object_store::Result<GetResult> {
        self.shared.checkpoint()?;
        self.shared.check_path(location)?;
        self.shared.charge(Some(location), 0, 0, false)?;
        let head_only = options.head;
        self.shared
            .run_read(async {
                let mut result = self.inner.get_opts(location, options).await?;
                #[cfg(test)]
                self.wait_for_test_read().await;
                let read_bytes = if head_only {
                    0
                } else {
                    result
                        .range
                        .end
                        .checked_sub(result.range.start)
                        .ok_or_else(|| self.shared.denied("ANN read range invalid"))?
                };
                self.shared.charge_bytes(None, 0, read_bytes, false)?;
                if head_only {
                    result.range = 0..0;
                    result.payload = GetResultPayload::Stream(futures::stream::empty().boxed());
                    return Ok(result);
                }
                let GetResultPayload::Stream(stream) = result.payload else {
                    return Err(self.shared.remember(object_error(
                        IndexError::BackendViolation(
                            "ANN memory backend returned a file handle".into(),
                        ),
                        "ANN read",
                    )));
                };
                // InMemory's payload consists of already owned bytes. Keep
                // their backing charged after the read future settles.
                let backing = self.shared.backing.clone();
                result.payload = GetResultPayload::Stream(
                    stream
                        .map(move |item| item.map(|data| owned_bytes(data, backing.clone())))
                        .boxed(),
                );
                Ok(result)
            })
            .await
    }

    async fn get_ranges(
        &self,
        location: &Path,
        ranges: &[Range<u64>],
    ) -> object_store::Result<Vec<Bytes>> {
        let count =
            u64::try_from(ranges.len()).map_err(|_error| self.shared.denied("ANN range count"))?;
        if count > self.shared.limits.max_ops {
            self.shared.charge_operation(location, false)?;
            return Err(self.shared.denied("ANN range count exceeded"));
        }
        // Each range can produce an independently retained Bytes. Reserve its
        // prepaid operation metadata before InMemory allocates the result Vec.
        // Even an empty batch performs a lookup.
        self.shared.charge_delta(
            Some(location),
            0,
            0,
            false,
            ChargePhase::Operation(count.max(1)),
        )?;
        if ranges.iter().any(|range| range.end < range.start) {
            return Err(self.shared.denied("ANN range invalid"));
        }
        // InMemory returns shared slices and clips each request at EOF. Charge
        // all delivered slices (including overlaps) before exposing any of them.
        self.shared
            .run_read(async {
                let slices = self.inner.get_ranges(location, ranges).await?;
                #[cfg(test)]
                self.wait_for_test_read().await;
                let bytes = slices.iter().try_fold(0u64, |total, slice| {
                    let length = u64::try_from(slice.len())
                        .map_err(|_error| self.shared.denied("ANN range size"))?;
                    total
                        .checked_add(length)
                        .ok_or_else(|| self.shared.denied("ANN range bytes overflow"))
                })?;
                self.shared.charge_bytes(None, 0, bytes, false)?;
                let backing = self.shared.backing.clone();
                Ok(slices
                    .into_iter()
                    .map(|data| owned_bytes(data, backing.clone()))
                    .collect())
            })
            .await
    }

    fn delete_stream(
        &self,
        locations: BoxStream<'static, object_store::Result<Path>>,
    ) -> BoxStream<'static, object_store::Result<Path>> {
        if let Err(error) = self.shared.charge(None, 0, 0, true) {
            return futures::stream::once(async { Err(error) }).boxed();
        }
        let store = self.clone();
        locations
            .then(move |location| {
                let store = store.clone();
                async move {
                    let path = location?;
                    let _mutation = store.shared.mutation_gate.read().await;
                    store.shared.charge(Some(&path), 0, 0, true)?;
                    let one = futures::stream::once(async move { Ok(path) }).boxed();
                    let deleted = store.inner.delete_stream(one).try_next().await?;
                    deleted.ok_or_else(|| store.shared.denied("ANN delete did not settle"))
                }
            })
            .boxed()
    }

    fn list(&self, prefix: Option<&Path>) -> BoxStream<'static, object_store::Result<ObjectMeta>> {
        if let Err(error) = self.shared.charge(prefix, 0, 0, false) {
            return futures::stream::once(async { Err(error) }).boxed();
        }
        self.inner.list(prefix)
    }

    async fn list_with_delimiter(&self, prefix: Option<&Path>) -> object_store::Result<ListResult> {
        self.shared.charge(prefix, 0, 0, false)?;
        self.inner.list_with_delimiter(prefix).await
    }

    async fn copy_opts(
        &self,
        from: &Path,
        to: &Path,
        options: CopyOptions,
    ) -> object_store::Result<()> {
        self.shared.check_path(from)?;
        let _mutation = self.shared.mutation_gate.write().await;
        self.shared.charge_operation(to, true)?;
        let source = self.inner.head(from).await?;
        self.shared.charge_bytes(Some(to), source.size, 0, true)?;
        self.inner.copy_opts(from, to, options).await
    }
}

struct AnnUpload {
    inner: Option<Box<dyn MultipartUpload>>,
    path: Path,
    shared: Shared,
}

impl fmt::Debug for AnnUpload {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("AnnUpload").finish_non_exhaustive()
    }
}

impl Drop for AnnUpload {
    fn drop(&mut self) {
        let Some(upload) = self.inner.take() else {
            return;
        };
        drop(upload);
        if let Ok(mut counters) = self.shared.counters.lock() {
            counters.active_uploads = counters.active_uploads.saturating_sub(1);
        }
    }
}

#[async_trait]
impl MultipartUpload for AnnUpload {
    fn put_part(&mut self, data: PutPayload) -> UploadPart {
        let Some(upload) = &mut self.inner else {
            return Box::pin(std::future::ready(Err(self
                .shared
                .denied("ANN multipart upload already settled"))));
        };
        let bytes = match u64::try_from(data.content_length()) {
            Ok(bytes) if bytes <= self.shared.limits.max_part_bytes => bytes,
            _ => {
                return Box::pin(std::future::ready(Err(self
                    .shared
                    .denied("ANN multipart part exceeds limit"))));
            }
        };
        // InMemoryUpload retains the payload before returning its future.
        // The live upload prevents freeze until complete, abort, or drop.
        if let Err(error) = self.shared.charge(Some(&self.path), bytes, 0, true) {
            return Box::pin(std::future::ready(Err(error)));
        }
        let part = upload.put_part(data);
        let shared = self.shared.clone();
        Box::pin(async move {
            let _mutation = shared.mutation_gate.read().await;
            // A part future can be polled after its upload has been dropped.
            shared.charge_bytes(None, 0, 0, true)?;
            part.await
        })
    }

    async fn complete(&mut self) -> object_store::Result<PutResult> {
        let upload = self
            .inner
            .as_mut()
            .ok_or_else(|| self.shared.denied("ANN multipart upload already settled"))?;
        let _mutation = self.shared.mutation_gate.read().await;
        self.shared.charge(Some(&self.path), 0, 0, true)?;
        let result = upload.complete().await?;
        #[cfg(test)]
        self.shared.wait_for_test_write(&self.path).await;
        drop(self.inner.take());
        let mut counters = self.shared.counters()?;
        counters.active_uploads = counters.active_uploads.saturating_sub(1);
        drop(counters);
        Ok(result)
    }

    async fn abort(&mut self) -> object_store::Result<()> {
        let upload = self
            .inner
            .as_mut()
            .ok_or_else(|| self.shared.denied("ANN multipart upload already settled"))?;
        let _mutation = self.shared.mutation_gate.read().await;
        // InMemory's abort leaves its parts owned by the upload. Release those
        // bytes before the counter says the upload has settled.
        upload.abort().await?;
        drop(self.inner.take());
        let mut counters = self.shared.counters()?;
        counters.active_uploads = counters.active_uploads.saturating_sub(1);
        drop(counters);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant},
    };

    use quanta_index_core::index::{MemoryLeaseOwner, MemoryScope, MemoryScopePort, WorkLimits};

    struct MemoryCount(AtomicU64);

    impl MemoryLeaseOwner for MemoryCount {
        fn release(&self, bytes: u64) {
            let _previous = self.0.fetch_sub(bytes, Ordering::AcqRel);
        }
    }

    struct MemoryAdmission(Arc<MemoryCount>);

    impl MemoryScopePort for MemoryAdmission {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            let _previous = self.0.0.fetch_add(bytes, Ordering::AcqRel);
            Ok(MemoryLease::new(bytes, self.0.clone()))
        }
    }

    fn test_budget() -> Result<(WorkBudget, Arc<MemoryCount>), IndexError> {
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 1024,
                writes: 1024,
                bytes: 128 * MIB,
                mutations: 1024,
            },
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        let counter = Arc::new(MemoryCount(AtomicU64::new(0)));
        budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(MemoryAdmission(
            counter.clone(),
        )))));
        Ok((budget, counter))
    }

    fn tiny_limits() -> AnnStoreLimits {
        AnnStoreLimits {
            max_write_bytes: 7,
            max_read_bytes: 16,
            max_ops: 20,
            max_files: 2,
            max_path_bytes: 16,
            max_part_bytes: 4,
        }
    }

    fn test_runtime() -> Result<tokio::runtime::Runtime, IndexError> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| IndexError::Storage(format!("ANN test runtime: {error}")))
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "the fixture asserts the frozen store's operation counts and allocation custody"
    )]
    fn selected_files_share_single_chunk_and_prepay_only_their_puts() -> Result<(), IndexError> {
        use crate::native::ann_files::{LoadedAnnChunk, LoadedAnnFile};
        use quanta_index_core::index::{Digest, ObjectRef, RegisteredObject, StoredObject};

        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let limits = AnnStoreLimits {
                max_files: 3,
                ..tiny_limits()
            };
            let (mut budget, counter) = test_budget()?;
            // Exactly three private PUTs fit. Prepaying max_ops mutations
            // would reject before the first file is opened.
            budget.charge(WorkUsage {
                writes: 1021,
                mutations: 1021,
                ..WorkUsage::default()
            })?;
            let owned = StoredObject::new(
                RegisteredObject::unscoped(ObjectRef(Digest([1; 32])), 2, vec![]),
                b"ab".to_vec(),
                budget.reserve_memory(2, MemoryLifetime::Retained)?,
            );
            let chunk = || LoadedAnnChunk {
                length: 2,
                object: owned.clone(),
            };
            let files = [
                LoadedAnnFile {
                    path: "empty".into(),
                    length: 0,
                    chunks: vec![],
                },
                LoadedAnnFile {
                    path: "one".into(),
                    length: 2,
                    chunks: vec![chunk()],
                },
                LoadedAnnFile {
                    path: "two".into(),
                    length: 4,
                    chunks: vec![
                        chunk(),
                        LoadedAnnChunk {
                            length: 2,
                            object: StoredObject::new(
                                RegisteredObject::unscoped(ObjectRef(Digest([2; 32])), 2, vec![]),
                                b"cd".to_vec(),
                                budget.reserve_memory(2, MemoryLifetime::Retained)?,
                            ),
                        },
                    ],
                },
            ];
            let store = AnnMemoryStore::from_verified_files(&files, limits, &mut budget).await?;
            assert_eq!(budget.usage().writes, 1024);
            assert_eq!(budget.usage().mutations, 1024);
            assert_eq!(budget.usage().reads, 17);
            let single = store
                .get_range(&Path::from("one"), 0..2)
                .await
                .map_err(index_error)?;
            assert_eq!(single.as_ptr(), owned.payload.as_ptr());
            let multi = store
                .get_range(&Path::from("two"), 0..4)
                .await
                .map_err(index_error)?;
            assert_eq!(multi.as_ref(), b"abcd");
            assert_eq!(
                store
                    .head(&Path::from("empty"))
                    .await
                    .map_err(index_error)?
                    .size,
                0
            );
            let denied = store.put(&Path::from("one"), PutPayload::new()).await;
            assert!(matches!(
                denied.map_err(index_error),
                Err(IndexError::ResourceLimited)
            ));
            drop(multi);
            drop(store);
            drop(files);
            drop(owned);
            assert_eq!(single.as_ref(), b"ab");
            assert!(counter.0.load(Ordering::Acquire) >= 2);
            drop(single);
            assert_eq!(counter.0.load(Ordering::Acquire), 0);
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "fixed quota and grant-lifetime assertions are the test oracle"
    )]
    fn quota_freeze_and_exported_bytes_keep_original_grant() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, counter) = test_budget()?;
            let store = AnnMemoryStore::new(tiny_limits(), &mut budget)?;
            let _put = store
                .put(&Path::from("a"), PutPayload::from_static(b"abcd"))
                .await
                .map_err(|error| IndexError::Storage(error.to_string()))?;
            assert!(
                store
                    .put(&Path::from("b"), PutPayload::from_static(b"efgh"))
                    .await
                    .is_err()
            );
            let _put = store
                .put(&Path::from("b"), PutPayload::from_static(b"ef"))
                .await
                .map_err(|error| IndexError::Storage(error.to_string()))?;
            assert!(
                store
                    .put(&Path::from("c"), PutPayload::from_static(b"g"))
                    .await
                    .is_err()
            );
            assert!(
                store
                    .put(
                        &Path::from("abcdefghijklmnopq"),
                        PutPayload::from_static(b"g"),
                    )
                    .await
                    .is_err()
            );
            store.freeze().await?;
            assert!(
                store
                    .put(&Path::from("a"), PutPayload::from_static(b"x"))
                    .await
                    .is_err()
            );
            let files = store.snapshot().await?;
            let [first, second] = files.as_slice() else {
                return Err(IndexError::BackendViolation(
                    "expected two frozen files".into(),
                ));
            };
            assert_eq!(first.path, "a");
            assert_eq!(first.bytes.as_ref(), b"abcd");
            assert_eq!(second.path, "b");
            assert_eq!(second.bytes.as_ref(), b"ef");
            let retained = first.bytes.clone();
            drop(store);
            assert!(counter.0.load(Ordering::Acquire) > 0);
            drop(files);
            assert!(counter.0.load(Ordering::Acquire) > 0);
            drop(retained);
            assert_eq!(counter.0.load(Ordering::Acquire), 0);
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "fixed empty-store and cumulative-read assertions are the test oracle"
    )]
    fn empty_snapshot_and_cumulative_read_limit() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(tiny_limits(), &mut budget)?;
            store.freeze().await?;
            assert!(store.snapshot().await?.is_empty());

            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_read_bytes: 5,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            let _put = store
                .put(&Path::from("a"), PutPayload::from_static(b"abcd"))
                .await
                .map_err(index_error)?;
            assert_eq!(
                store
                    .get(&Path::from("a"))
                    .await
                    .map_err(index_error)?
                    .bytes()
                    .await
                    .map_err(index_error)?
                    .as_ref(),
                b"abcd"
            );
            let head = GetOptions {
                head: true,
                ..GetOptions::default()
            };
            assert!(
                store
                    .get_opts(&Path::from("a"), head)
                    .await
                    .map_err(index_error)?
                    .bytes()
                    .await
                    .map_err(index_error)?
                    .is_empty()
            );
            assert!(store.get(&Path::from("a")).await.is_err());
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "operation admission and actual returned-byte accounting are the test oracle"
    )]
    fn get_precharges_missing_and_counts_only_returned_range() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_read_bytes: 2,
                    max_ops: 10,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            let _written = store
                .put(&Path::from("a"), PutPayload::from_static(b"abcd"))
                .await
                .map_err(index_error)?;
            assert!(store.get(&Path::from("missing")).await.is_err());
            assert_eq!(store.shared.counters.lock().expect("counters").ops, 2);
            let result = store
                .get_opts(
                    &Path::from("a"),
                    GetOptions {
                        range: Some(object_store::GetRange::Bounded(2..100)),
                        ..GetOptions::default()
                    },
                )
                .await
                .map_err(index_error)?;
            assert_eq!(result.range, 2..4);
            assert_eq!(result.bytes().await.map_err(index_error)?.as_ref(), b"cd");
            assert_eq!(
                store.shared.counters.lock().expect("counters").read_bytes,
                2
            );
            assert!(
                store
                    .get_opts(
                        &Path::from("a"),
                        GetOptions {
                            range: Some(object_store::GetRange::Bounded(0..1)),
                            ..GetOptions::default()
                        },
                    )
                    .await
                    .is_err()
            );
            let counters = store.shared.counters.lock().expect("counters");
            assert_eq!((counters.ops, counters.read_bytes), (4, 2));
            drop(counters);
            assert!(matches!(
                store.take_denial(),
                Some(IndexError::ResourceLimited)
            ));
            drop(store);
            assert_eq!(counter.0.load(Ordering::Acquire), 0);
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "range results, cumulative work and retained data are the test oracle"
    )]
    fn multirange_charges_returned_slices_and_counts_failed_attempts() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_read_bytes: 4,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            let path = Path::from("a");
            let _written = store
                .put(&path, PutPayload::from_static(b"abcd"))
                .await
                .map_err(index_error)?;
            let one = 0..1;
            assert!(matches!(
                store
                    .get_ranges(&Path::from("missing"), std::slice::from_ref(&one))
                    .await,
                Err(object_store::Error::NotFound { .. })
            ));
            assert!(matches!(
                store.get_ranges(&path, &[0..1, 4..5]).await,
                Err(object_store::Error::Generic {
                    store: "InMemory",
                    ..
                })
            ));
            assert_eq!(
                store.shared.counters.lock().expect("counters").read_bytes,
                0
            );
            assert_eq!(store.take_denial(), None);
            assert!(
                store
                    .get_ranges(&path, &[])
                    .await
                    .map_err(index_error)?
                    .is_empty()
            );
            let slices = store
                .get_ranges(&path, &[2..100, 1..3])
                .await
                .map_err(index_error)?;
            assert_eq!(
                slices,
                [Bytes::from_static(b"cd"), Bytes::from_static(b"bc")]
            );
            assert!(matches!(
                store
                    .get_ranges(&path, std::slice::from_ref(&one))
                    .await
                    .map_err(index_error),
                Err(IndexError::ResourceLimited)
            ));
            let counters = store.shared.counters.lock().expect("counters");
            assert_eq!((counters.ops, counters.read_bytes), (8, 4));
            drop(counters);
            assert!(matches!(
                store.take_denial(),
                Some(IndexError::ResourceLimited)
            ));
            drop(store);
            assert!(counter.0.load(Ordering::Acquire) > 0);
            drop(slices);
            assert_eq!(counter.0.load(Ordering::Acquire), 0);
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "copy admission and mutation exclusion are the test oracle"
    )]
    fn copy_precharges_missing_and_excludes_concurrent_mutation() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_write_bytes: 12,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            let _written = store
                .put(&Path::from("a"), PutPayload::from_static(b"abcd"))
                .await
                .map_err(index_error)?;
            assert!(
                store
                    .copy(&Path::from("missing"), &Path::from("b"))
                    .await
                    .is_err()
            );
            assert_eq!(store.shared.counters.lock().expect("counters").ops, 2);

            let mutation = store.shared.mutation_gate.read().await;
            let from = Path::from("a");
            let to = Path::from("b");
            let mut copy = std::pin::pin!(store.copy(&from, &to));
            assert!(matches!(
                futures::poll!(copy.as_mut()),
                std::task::Poll::Pending
            ));
            drop(mutation);
            copy.await.map_err(index_error)?;
            assert_eq!(
                store
                    .get(&Path::from("b"))
                    .await
                    .map_err(index_error)?
                    .bytes()
                    .await
                    .map_err(index_error)?
                    .as_ref(),
                b"abcd"
            );
            let counters = store.shared.counters.lock().expect("counters");
            assert_eq!((counters.ops, counters.write_bytes), (4, 8));
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "failed copies may consume an operation but cannot claim a file slot"
    )]
    fn failed_copy_does_not_claim_destination_file_slot() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_write_bytes: 4,
                    max_files: 2,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            let _written = store
                .put(&Path::from("a"), PutPayload::from_static(b"abcd"))
                .await
                .map_err(index_error)?;
            assert!(
                store
                    .copy(&Path::from("missing"), &Path::from("b"))
                    .await
                    .is_err()
            );
            assert!(matches!(
                store
                    .copy(&Path::from("a"), &Path::from("b"))
                    .await
                    .map_err(index_error),
                Err(IndexError::ResourceLimited)
            ));
            {
                let counters = store.shared.counters.lock().expect("counters");
                assert_eq!((counters.ops, counters.write_bytes), (3, 4));
                assert!(!counters.paths.contains(&Path::from("b")));
            }
            let _written = store
                .put(&Path::from("c"), PutPayload::from_static(b""))
                .await
                .map_err(index_error)?;
            assert_eq!(
                store.shared.counters.lock().expect("counters").paths.len(),
                2
            );
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "the first typed destination refusal must survive copy validation"
    )]
    fn invalid_copy_destination_records_first_denial_without_operation() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(tiny_limits(), &mut budget)?;
            let _written = store
                .put(&Path::from("a"), PutPayload::from_static(b"x"))
                .await
                .map_err(index_error)?;
            let invalid = Path::from("abcdefghijklmnopq");
            assert!(matches!(
                store
                    .copy(&Path::from("a"), &invalid)
                    .await
                    .map_err(index_error),
                Err(IndexError::InvalidInput(_))
            ));
            assert!(matches!(
                store.take_denial(),
                Some(IndexError::InvalidInput(_))
            ));
            let counters = store.shared.counters.lock().expect("counters");
            assert_eq!(
                (counters.ops, counters.write_bytes, counters.paths.len()),
                (1, 1, 1)
            );
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "exhausted operation cap must precede backend lookup"
    )]
    fn exhausted_operation_refuses_before_missing_lookup() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_ops: 1,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            assert!(store.get(&Path::from("missing")).await.is_err());
            assert!(matches!(
                store
                    .get(&Path::from("still-missing"))
                    .await
                    .map_err(index_error),
                Err(IndexError::ResourceLimited)
            ));
            assert_eq!(store.shared.counters.lock().expect("counters").ops, 1);
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "retained range views must spend the same prepaid slots across batches"
    )]
    fn multirange_bounds_retained_views_across_batches() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, counter) = test_budget()?;
            let store = AnnMemoryStore::new(
                AnnStoreLimits {
                    max_ops: 5,
                    ..tiny_limits()
                },
                &mut budget,
            )?;
            let path = Path::from("a");
            let _written = store
                .put(&path, PutPayload::from_static(b"x"))
                .await
                .map_err(index_error)?;
            let ranges = [0..1, 0..1];
            let first = store
                .get_ranges(&path, &ranges)
                .await
                .map_err(index_error)?;
            let second = store
                .get_ranges(&path, &ranges)
                .await
                .map_err(index_error)?;
            assert!(matches!(
                store.get_ranges(&path, &ranges).await.map_err(index_error),
                Err(IndexError::ResourceLimited)
            ));
            let counters = store.shared.counters.lock().expect("counters");
            assert_eq!((counters.ops, counters.read_bytes), (5, 4));
            drop(counters);
            drop(store);
            drop(first);
            assert!(counter.0.load(Ordering::Acquire) > 0);
            assert_eq!(second, [Bytes::from_static(b"x"), Bytes::from_static(b"x")]);
            drop(second);
            assert_eq!(counter.0.load(Ordering::Acquire), 0);
            Ok(())
        })
    }

    struct ObservedPart(Arc<[u8]>);

    impl AsRef<[u8]> for ObservedPart {
        fn as_ref(&self) -> &[u8] {
            &self.0
        }
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "multipart admission and completed contents are observable store contracts"
    )]
    fn multipart_charges_on_submission_before_retaining_parts() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let store = AnnMemoryStore::new(tiny_limits(), &mut budget)?;
            let path = Path::from("parts");
            let mut upload = store.put_multipart(&path).await.map_err(index_error)?;

            // Submit seven bytes without polling. The eighth byte must never
            // reach the backend, even if its future is polled first.
            let backing: Arc<[u8]> = Arc::from(&b"abc"[..]);
            let first = upload.put_part(Bytes::from_owner(ObservedPart(backing.clone())).into());
            let second = upload.put_part(PutPayload::from_static(b"defg"));
            let overflow = upload.put_part(PutPayload::from_static(b"h"));
            assert_eq!(
                overflow.await.map_err(index_error),
                Err(IndexError::ResourceLimited)
            );
            assert_eq!(store.take_denial(), Some(IndexError::ResourceLimited));
            drop(upload.put_part(PutPayload::from_static(b"i")));
            second.await.map_err(index_error)?;
            first.await.map_err(index_error)?;
            assert_eq!(Arc::strong_count(&backing), 2);
            let _completed = upload.complete().await.map_err(index_error)?;
            assert_eq!(Arc::strong_count(&backing), 1);
            let contents = store
                .get(&path)
                .await
                .map_err(index_error)?
                .bytes()
                .await
                .map_err(index_error)?;
            assert_eq!(contents.as_ref(), b"abcdefg");
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "fixed cancellation and multipart-settlement assertions are the test oracle"
    )]
    fn cancellation_and_unsettled_multipart_refuse_freeze() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let cancel = budget.request().cancel_handle();
            let store = AnnMemoryStore::new(tiny_limits(), &mut budget)?;
            let mut upload = store
                .put_multipart(&Path::from("a"))
                .await
                .map_err(|error| IndexError::Storage(error.to_string()))?;
            assert!(store.freeze().await.is_err());
            let delayed_part = upload.put_part(PutPayload::from_static(b"x"));
            drop(upload);
            store.freeze().await?;
            assert!(delayed_part.await.is_err());
            cancel.cancel();
            assert!(store.get(&Path::from("a")).await.is_err());
            Ok(())
        })
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "retirement without publishing an object is the multipart cancellation oracle"
    )]
    fn cancelled_multipart_can_retire_its_admitted_backing() -> Result<(), IndexError> {
        let runtime = test_runtime()?;
        crate::run_blocking(&runtime, async {
            let (mut budget, _counter) = test_budget()?;
            let cancel = budget.request().cancel_handle();
            let store = AnnMemoryStore::new(tiny_limits(), &mut budget)?;
            let path = Path::from("a");
            let mut upload = store.put_multipart(&path).await.map_err(index_error)?;
            let backing: Arc<[u8]> = Arc::from(&b"x"[..]);
            let part = upload.put_part(Bytes::from_owner(ObservedPart(backing.clone())).into());
            assert_eq!(Arc::strong_count(&backing), 2);
            cancel.cancel();
            upload.abort().await.map_err(index_error)?;
            assert_eq!(Arc::strong_count(&backing), 1);
            assert!(part.await.is_err());
            assert_eq!(
                store.shared.counters().map_err(index_error)?.active_uploads,
                0
            );
            assert!(matches!(
                store.inner.get(&path).await,
                Err(object_store::Error::NotFound { .. })
            ));
            Ok(())
        })
    }
}
