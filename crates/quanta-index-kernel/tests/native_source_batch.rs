//! Bounded source intake against the real object store and ingress catalog.
use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use quanta_index_catalog::SqliteCatalog;
use quanta_index_core::index::{
    CollectionId, Digest, IndexError, ObjectRef, OperationKey, ProducerId, SlotId, SourceInput,
    SourceRecord, SourceTextAdmission, StreamId, TenantId, WorkBudget, WorkLimits, WorkspaceKey,
    WorktreeId, ports::ImmutableObjectPort,
};
use quanta_index_kernel::{AdapterRegistry, Kernel, KernelServices};
use quanta_index_storage::FileObjectStore;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

macro_rules! check {
    ($condition:expr) => {{
        if $condition {
            Ok::<(), Box<dyn Error>>(())
        } else {
            Err(format!("source batch check failed: {}", stringify!($condition)).into())
        }
    }};
}

macro_rules! check_eq {
    ($actual:expr, $expected:expr) => {{
        let actual = &$actual;
        let expected = &$expected;
        if actual == expected {
            Ok::<(), Box<dyn Error>>(())
        } else {
            Err(format!(
                "source batch {} == {}: actual={actual:?}, expected={expected:?}",
                stringify!($actual),
                stringify!($expected)
            )
            .into())
        }
    }};
}

macro_rules! check_ne {
    ($actual:expr, $expected:expr) => {{
        let actual = &$actual;
        let expected = &$expected;
        if actual != expected {
            Ok::<(), Box<dyn Error>>(())
        } else {
            Err(format!(
                "source batch {} != {}: both={actual:?}",
                stringify!($actual),
                stringify!($expected)
            )
            .into())
        }
    }};
}

fn budget(bytes: u64) -> TestResult<WorkBudget> {
    Ok(WorkBudget::new(
        WorkLimits {
            reads: 100_000,
            writes: 100_000,
            bytes,
            mutations: 100_000,
        },
        Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or("source batch test deadline overflow")?,
    ))
}

fn workspace() -> WorkspaceKey {
    WorkspaceKey {
        tenant: TenantId([1; 16]),
        collection: CollectionId([2; 16]),
        worktree: WorktreeId([3; 16]),
        slot: SlotId([4; 16]),
    }
}

fn operation() -> OperationKey {
    OperationKey {
        workspace: workspace(),
        epoch: 1,
        producer: ProducerId([5; 16]),
        stream: StreamId([6; 16]),
        stream_epoch: 1,
        sequence: 1,
    }
}

fn read_record(objects: &FileObjectStore, reference: ObjectRef) -> TestResult<SourceRecord> {
    Ok(serde_json::from_slice(
        &objects
            .get(reference, &mut budget(16 * 1024 * 1024)?)?
            .payload,
    )?)
}

struct DenyMemory;

impl quanta_index_core::index::MemoryScopePort for DenyMemory {
    fn reserve(
        &self,
        _bytes: u64,
        _lifetime: quanta_index_core::index::MemoryLifetime,
    ) -> Result<quanta_index_core::index::MemoryLease, IndexError> {
        Err(IndexError::ResourceLimited)
    }
}

#[derive(Default)]
struct LiveMemory {
    bytes: AtomicU64,
    peak: AtomicU64,
    invalid_refund: AtomicBool,
}

impl quanta_index_core::index::MemoryLeaseOwner for LiveMemory {
    fn release(&self, bytes: u64) {
        if self
            .bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |live| {
                live.checked_sub(bytes)
            })
            .is_err()
        {
            self.invalid_refund.store(true, Ordering::Relaxed);
        }
    }
}

struct SourceMemory(Arc<LiveMemory>);

struct DenyRetainedMemory(Arc<LiveMemory>);

struct CappedTemporaryMemory(Arc<LiveMemory>, u64);

impl quanta_index_core::index::MemoryScopePort for CappedTemporaryMemory {
    fn reserve(
        &self,
        bytes: u64,
        lifetime: quanta_index_core::index::MemoryLifetime,
    ) -> Result<quanta_index_core::index::MemoryLease, IndexError> {
        if lifetime == quanta_index_core::index::MemoryLifetime::Temporary && bytes > self.1 {
            return Err(IndexError::ResourceLimited);
        }
        quanta_index_core::index::MemoryScopePort::reserve(
            &SourceMemory(self.0.clone()),
            bytes,
            lifetime,
        )
    }
}

impl quanta_index_core::index::MemoryScopePort for DenyRetainedMemory {
    fn reserve(
        &self,
        bytes: u64,
        lifetime: quanta_index_core::index::MemoryLifetime,
    ) -> Result<quanta_index_core::index::MemoryLease, IndexError> {
        if lifetime == quanta_index_core::index::MemoryLifetime::Retained {
            return Err(IndexError::ResourceLimited);
        }
        quanta_index_core::index::MemoryScopePort::reserve(
            &SourceMemory(self.0.clone()),
            bytes,
            lifetime,
        )
    }
}

impl quanta_index_core::index::MemoryScopePort for SourceMemory {
    fn reserve(
        &self,
        bytes: u64,
        _lifetime: quanta_index_core::index::MemoryLifetime,
    ) -> Result<quanta_index_core::index::MemoryLease, IndexError> {
        let prior = self
            .0
            .bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |live| {
                live.checked_add(bytes)
            })
            .map_err(|_live| IndexError::ResourceLimited)?;
        let _previous_peak = self.0.peak.fetch_max(
            prior
                .checked_add(bytes)
                .ok_or(IndexError::ResourceLimited)?,
            Ordering::Relaxed,
        );
        Ok(quanta_index_core::index::MemoryLease::new(
            bytes,
            self.0.clone(),
        ))
    }
}

#[test]
fn batch_preserves_single_identity_order_and_deduplicates_content() -> TestResult {
    let directory = tempfile::tempdir()?;
    let objects = Arc::new(FileObjectStore::open(directory.path().join("objects"))?);
    let catalog = Arc::new(SqliteCatalog::open(
        directory.path(),
        Duration::from_millis(100),
    )?);
    let kernel = Kernel::new(
        KernelServices::new(
            objects.clone(),
            objects.clone(),
            catalog,
            Arc::new(quanta_index_storage::FileScratchSpace::open_standalone(
                directory.path().join("scratch"),
                16 * 1024 * 1024 * 1024,
            )?),
            Duration::from_secs(30),
        )?,
        AdapterRegistry::new(),
    );
    let _genesis = kernel.create_workspace(workspace(), 1, &mut budget(16 * 1024 * 1024)?)?;
    let ingress = kernel.begin_input(operation())?;
    let inputs = vec![
        SourceInput {
            path: "a.rs".into(),
            bytes: b"shared source".to_vec(),
            text: quanta_index_core::index::SourceTextAdmission::Excluded,
            language: None,
        },
        SourceInput {
            path: "b.rs".into(),
            bytes: b"shared source".to_vec(),
            text: quanta_index_core::index::SourceTextAdmission::Excluded,
            language: None,
        },
        SourceInput {
            path: "a.rs".into(),
            bytes: b"shared source".to_vec(),
            text: quanta_index_core::index::SourceTextAdmission::Excluded,
            language: None,
        },
    ];
    let denied = SourceInput {
        path: "memory-denied.rs".into(),
        bytes: b"never-installed-without-source-preparation-admission".to_vec(),
        text: SourceTextAdmission::Excluded,
        language: None,
    };
    let denied_ref = objects
        .identify(&denied.bytes, &[], &mut budget(16 * 1024 * 1024)?)?
        .reference;
    for scalar in [false, true] {
        let mut denied_budget = budget(16 * 1024 * 1024)?;
        denied_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
            Arc::new(DenyMemory),
        )));
        if scalar {
            check!(matches!(
                kernel.stage_source(ingress, &denied.path, &denied.bytes, &mut denied_budget),
                Err(IndexError::ResourceLimited)
            ))?;
        } else {
            check!(matches!(
                kernel.stage_sources(ingress, vec![denied.clone()], &mut denied_budget),
                Err(IndexError::ResourceLimited)
            ))?;
        }
        check!(matches!(
            objects.get(denied_ref, &mut budget(16 * 1024 * 1024)?),
            Err(IndexError::CorruptObject(_))
        ))?;
    }

    let future_memory = Arc::new(LiveMemory::default());
    let mut future_budget = budget(16 * 1024 * 1024)?;
    future_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(Arc::new(
        DenyRetainedMemory(future_memory.clone()),
    ))));
    check!(matches!(
        kernel.stage_sources(ingress, vec![denied.clone()], &mut future_budget),
        Err(IndexError::ResourceLimited)
    ))?;
    check!(future_memory.peak.load(Ordering::Relaxed) > 0)?;
    check_eq!(future_memory.bytes.load(Ordering::Relaxed), 0)?;
    check!(!future_memory.invalid_refund.load(Ordering::Relaxed))?;
    check!(matches!(
        objects.get(denied_ref, &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::CorruptObject(_))
    ))?;

    // A tiny logical source with a large caller-owned backing must not enter
    // the install packet on a grant that only covers its logical length.
    let capped_memory = Arc::new(LiveMemory::default());
    let mut capped_budget = budget(16 * 1024 * 1024)?;
    capped_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(Arc::new(
        CappedTemporaryMemory(capped_memory.clone(), 1024 * 1024),
    ))));
    let mut wide_bytes = Vec::with_capacity(2 * 1024 * 1024);
    wide_bytes.extend_from_slice(&denied.bytes);
    let wide = SourceInput {
        path: denied.path.clone(),
        bytes: wide_bytes,
        text: denied.text,
        language: None,
    };
    check!(matches!(
        kernel.stage_sources(ingress, vec![wide], &mut capped_budget),
        Err(IndexError::ResourceLimited)
    ))?;
    check_eq!(capped_memory.bytes.load(Ordering::Relaxed), 0)?;
    check!(!capped_memory.invalid_refund.load(Ordering::Relaxed))?;
    check!(matches!(
        objects.get(denied_ref, &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::CorruptObject(_))
    ))?;

    let empty = SourceInput {
        path: "empty.rs".into(),
        bytes: Vec::new(),
        text: SourceTextAdmission::Utf8 {
            policy: Digest([30; 32]),
        },
        language: None,
    };
    let empty_memory = Arc::new(LiveMemory::default());
    let mut empty_budget = budget(16 * 1024 * 1024)?;
    empty_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(Arc::new(
        SourceMemory(empty_memory.clone()),
    ))));
    let empty_refs = kernel.stage_sources(ingress, vec![empty.clone()], &mut empty_budget)?;
    let empty_ref = *empty_refs.first().ok_or("empty source reference missing")?;
    check_eq!(
        kernel.stage_source_text(
            ingress,
            &empty.path,
            &empty.bytes,
            empty.text,
            &mut empty_budget
        )?,
        empty_ref
    )?;
    check_eq!(
        empty_memory.bytes.load(Ordering::Relaxed),
        u64::try_from(std::mem::size_of::<ObjectRef>())?
    )?;
    let mut empty_iter = empty_refs.into_iter();
    check_eq!(empty_iter.next(), Some(empty_ref))?;
    check!(empty_iter.next().is_none())?;
    // Consuming values does not free the owning iterator's backing.
    check!(empty_memory.bytes.load(Ordering::Relaxed) > 0)?;
    drop(empty_iter);
    check_eq!(empty_memory.bytes.load(Ordering::Relaxed), 0)?;
    check!(empty_memory.peak.load(Ordering::Relaxed) > 0)?;
    check!(!empty_memory.invalid_refund.load(Ordering::Relaxed))?;
    let empty_record = read_record(&objects, empty_ref)?;
    check_eq!(empty_record.byte_len, 0)?;
    check_eq!(empty_record.text, empty.text)?;
    check!(
        objects
            .get(empty_record.bytes, &mut budget(16 * 1024 * 1024)?)?
            .payload
            .is_empty()
    )?;

    let references =
        kernel.stage_sources(ingress, inputs.clone(), &mut budget(64 * 1024 * 1024)?)?;
    check_eq!(references.len(), inputs.len())?;
    let first_ref = *references.first().ok_or("missing first staged source")?;
    let second_ref = *references.get(1).ok_or("missing second staged source")?;
    let third_ref = *references.get(2).ok_or("missing third staged source")?;
    check_ne!(first_ref, second_ref)?;
    check_eq!(first_ref, third_ref)?;
    let first = read_record(&objects, first_ref)?;
    let second = read_record(&objects, second_ref)?;
    check_eq!(first.path, "a.rs")?;
    check_eq!(second.path, "b.rs")?;
    check_eq!(first.bytes, second.bytes)?;
    check_eq!(first.text, SourceTextAdmission::Excluded)?;
    check!(first.language.is_none())?;
    let empty_language =
        quanta_index_contract::lex::LanguageCode::new("rust").expect("canonical fixture language");
    let repository = quanta_index_contract::RepoId::new("corp-a")?;
    let language_refs = kernel.stage_repository_sources(
        ingress,
        &repository,
        vec![SourceInput {
            path: "empty-language.rs".into(),
            bytes: Vec::new(),
            text: SourceTextAdmission::Excluded,
            language: Some(empty_language.clone()),
        }],
        &mut budget(16 * 1024 * 1024)?,
    )?;
    let language_ref = *language_refs.first().ok_or("missing language source")?;
    let language_record = read_record(&objects, language_ref)?;
    check_eq!(language_record.language, Some(empty_language))?;
    check_eq!(language_record.source_repo_id, Some(repository.clone()))?;
    check_eq!(language_record.byte_len, 0)?;
    // Staging the same empty body with a new language must create a distinct
    // source-record identity without rewriting the earlier stored record.
    let delta_language = quanta_index_contract::lex::LanguageCode::new("python")
        .expect("canonical fixture language");
    let delta_refs = kernel.stage_repository_sources(
        ingress,
        &repository,
        vec![SourceInput {
            path: "empty-language.rs".into(),
            bytes: Vec::new(),
            text: SourceTextAdmission::Excluded,
            language: Some(delta_language.clone()),
        }],
        &mut budget(16 * 1024 * 1024)?,
    )?;
    let delta_ref = *delta_refs.first().ok_or("missing Delta language source")?;
    check_ne!(language_ref, delta_ref)?;
    check_eq!(
        read_record(&objects, delta_ref)?.language,
        Some(delta_language)
    )?;
    let unchanged_language_record = read_record(&objects, language_ref)?;
    check_eq!(
        unchanged_language_record
            .language
            .as_ref()
            .map(|code| code.as_str()),
        Some("rust")
    )?;
    let body = objects.get(first.bytes, &mut budget(16 * 1024 * 1024)?)?;
    check_eq!(body.payload.as_slice(), b"shared source")?;
    for (input, reference) in inputs.iter().zip(references.iter()) {
        check_eq!(
            kernel.stage_source(
                ingress,
                &input.path,
                &input.bytes,
                &mut budget(16 * 1024 * 1024)?,
            )?,
            *reference
        )?;
    }

    let absent = b"preflight-invalid-unique";
    let absent_ref = objects
        .identify(absent, &[], &mut budget(16 * 1024 * 1024)?)?
        .reference;
    let invalid = [
        SourceInput {
            path: "valid.rs".into(),
            bytes: absent.to_vec(),
            text: quanta_index_core::index::SourceTextAdmission::Excluded,
            language: None,
        },
        SourceInput {
            path: "../escape.rs".into(),
            bytes: b"bad".to_vec(),
            text: quanta_index_core::index::SourceTextAdmission::Excluded,
            language: None,
        },
    ];
    check!(matches!(
        kernel.stage_sources(ingress, invalid.to_vec(), &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::InvalidInput(_))
    ))?;
    check!(matches!(
        objects.get(absent_ref, &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::CorruptObject(_))
    ))?;

    let admitted_policy = Digest([24; 32]);
    let admitted = SourceInput {
        path: "admitted.rs".into(),
        bytes: "caf\u{e9}".as_bytes().to_vec(),
        text: SourceTextAdmission::Utf8 {
            policy: admitted_policy,
        },
        language: None,
    };
    let admitted_refs = kernel.stage_sources(
        ingress,
        vec![admitted.clone()],
        &mut budget(16 * 1024 * 1024)?,
    )?;
    check_eq!(admitted_refs.len(), 1)?;
    let admitted_ref = *admitted_refs.first().ok_or("missing admitted source")?;
    check_eq!(read_record(&objects, admitted_ref)?.text, admitted.text)?;

    // The expected record wire is assembled from its public fields, without
    // calling the shared borrowed Source identity encoder used by stage/ACK.
    let annotated = SourceInput {
        path: "src/quote\"é.rs".into(),
        bytes: "café\n".as_bytes().to_vec(),
        text: admitted.text,
        language: Some(quanta_index_contract::lex::LanguageCode::new("rust")?),
    };
    let annotated_body =
        quanta_index_contract::index::native_immutable_object_ref_v1(&annotated.bytes, &[])
            .ok_or("annotated source body exceeded immutable wire bound")?;
    let annotated_wire = format!(
        "{{\"path\":{},\"bytes\":{},\"byte_len\":{},\"text\":{},\"source_repo_id\":{},\"language\":{}}}",
        serde_json::to_string(&annotated.path)?,
        serde_json::to_string(&annotated_body)?,
        annotated.bytes.len(),
        serde_json::to_string(&annotated.text)?,
        serde_json::to_string(&repository)?,
        serde_json::to_string(&annotated.language)?,
    );
    let annotated_expected = quanta_index_contract::index::native_immutable_object_ref_v1(
        annotated_wire.as_bytes(),
        &[annotated_body],
    )
    .ok_or("annotated Source record exceeded immutable wire bound")?;
    let annotated_refs = kernel.stage_repository_sources(
        ingress,
        &repository,
        vec![annotated.clone()],
        &mut budget(16 * 1024 * 1024)?,
    )?;
    let annotated_actual = *annotated_refs
        .first()
        .ok_or("annotated Source record absent")?;
    check_eq!(annotated_actual, annotated_expected)?;
    let stored_record = objects.get(annotated_actual, &mut budget(16 * 1024 * 1024)?)?;
    let stored_body = objects.get(annotated_body, &mut budget(16 * 1024 * 1024)?)?;
    check_eq!(stored_record.payload.as_slice(), annotated_wire.as_bytes())?;
    check_eq!(stored_body.payload.as_slice(), annotated.bytes.as_slice())?;

    let unique_body = b"admitted-preflight-unique";
    let unique_ref = objects
        .identify(unique_body, &[], &mut budget(16 * 1024 * 1024)?)?
        .reference;
    let mixed = [
        SourceInput {
            path: "first.rs".into(),
            bytes: unique_body.to_vec(),
            text: SourceTextAdmission::Excluded,
            language: None,
        },
        SourceInput {
            path: "invalid.rs".into(),
            bytes: vec![0xff],
            text: SourceTextAdmission::Utf8 {
                policy: admitted_policy,
            },
            language: None,
        },
    ];
    check!(matches!(
        kernel.stage_sources(ingress, mixed.into(), &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::InvalidInput(_))
    ))?;
    check!(matches!(
        objects.get(unique_ref, &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::CorruptObject(_))
    ))?;
    check!(matches!(
        kernel.stage_source_text(
            ingress,
            "invalid-single.rs",
            &[0xff],
            admitted.text,
            &mut budget(16 * 1024 * 1024)?,
        ),
        Err(IndexError::InvalidInput(_))
    ))?;
    check!(matches!(
        kernel.stage_sources(ingress, invalid[..1].to_vec(), &mut budget(0)?),
        Err(IndexError::ResourceLimited)
    ))?;
    check!(matches!(
        objects.get(absent_ref, &mut budget(16 * 1024 * 1024)?),
        Err(IndexError::CorruptObject(_))
    ))?;
    Ok(())
}

#[test]
fn source_utf8_preflight_charges_before_scan_and_preserves_chunk_boundaries() -> TestResult {
    let directory = tempfile::tempdir()?;
    let objects = Arc::new(FileObjectStore::open(directory.path().join("objects"))?);
    let catalog = Arc::new(SqliteCatalog::open(
        directory.path(),
        Duration::from_millis(100),
    )?);
    let kernel = Kernel::new(
        KernelServices::new(
            objects.clone(),
            objects.clone(),
            catalog,
            Arc::new(quanta_index_storage::FileScratchSpace::open_standalone(
                directory.path().join("scratch"),
                16 * 1024 * 1024 * 1024,
            )?),
            Duration::from_secs(30),
        )?,
        AdapterRegistry::new(),
    );
    let _genesis = kernel.create_workspace(workspace(), 1, &mut budget(64 * 1024 * 1024)?)?;
    let ingress = kernel.begin_input(operation())?;
    let repository = quanta_index_contract::RepoId::new("source-utf8-budget")?;
    let text = SourceTextAdmission::Utf8 {
        policy: Digest([61; 32]),
    };
    let mut valid = vec![b'a'; 64 * 1024 - 1];
    valid.extend_from_slice("é".as_bytes());
    valid.extend_from_slice(b" after-boundary");
    let single = kernel.stage_source_text(
        ingress,
        "cross-boundary.rs",
        &valid,
        text,
        &mut budget(64 * 1024 * 1024)?,
    )?;
    let single_record = read_record(&objects, single)?;
    check_eq!(single_record.text, text)?;
    let mut measured = budget(64 * 1024 * 1024)?;
    let _body = objects.get(single_record.bytes, &mut measured)?;
    let body_len = u64::try_from(valid.len())?;
    let validation_bytes = measured
        .usage()
        .bytes
        .checked_add(body_len)
        .ok_or("UTF-8 budget limit overflow")?;
    let mut constrained = budget(validation_bytes - 1)?;
    check!(matches!(
        quanta_index_core::index::ports::visit_utf8_leaf(
            objects.as_ref(),
            single_record.bytes,
            body_len,
            &mut constrained,
            &mut |_text, _budget| Ok(()),
        ),
        Err(IndexError::ResourceLimited)
    ))?;
    let mut exact = budget(validation_bytes)?;
    let mut visited_original_bytes = false;
    quanta_index_core::index::ports::visit_utf8_leaf(
        objects.as_ref(),
        single_record.bytes,
        body_len,
        &mut exact,
        &mut |text, _budget| {
            visited_original_bytes = text.as_bytes() == valid.as_slice();
            Ok(())
        },
    )?;
    check!(visited_original_bytes)?;
    check_eq!(exact.usage().bytes, validation_bytes)?;
    let staged = kernel.stage_repository_sources(
        ingress,
        &repository,
        vec![SourceInput {
            path: "repo-cross-boundary.rs".into(),
            bytes: valid,
            text,
            language: None,
        }],
        &mut budget(64 * 1024 * 1024)?,
    )?;
    let record = read_record(&objects, *staged.first().ok_or("repository source absent")?)?;
    check_eq!(record.source_repo_id, Some(repository.clone()))?;

    let mut invalid = vec![b'a'; 2 * 64 * 1024];
    invalid.push(0xff);
    let invalid_ref = objects
        .identify(&invalid, &[], &mut budget(64 * 1024 * 1024)?)?
        .reference;
    let input = SourceInput {
        path: "late-invalid.rs".into(),
        bytes: invalid.clone(),
        text,
        language: None,
    };
    for route in 0..3 {
        let mut denied = budget(0)?;
        let result = match route {
            0 => kernel
                .stage_source_text(ingress, &input.path, &input.bytes, text, &mut denied)
                .map(|_| ()),
            1 => kernel
                .stage_sources(ingress, vec![input.clone()], &mut denied)
                .map(|_| ()),
            _ => kernel
                .stage_repository_sources(ingress, &repository, vec![input.clone()], &mut denied)
                .map(|_| ()),
        };
        check!(matches!(result, Err(IndexError::ResourceLimited)))?;
        check_eq!(denied.usage().bytes, 0)?;
    }
    for route in 0..3 {
        let mut funded = budget(64 * 1024 * 1024)?;
        let result = match route {
            0 => kernel
                .stage_source_text(ingress, &input.path, &input.bytes, text, &mut funded)
                .map(|_| ()),
            1 => kernel
                .stage_sources(ingress, vec![input.clone()], &mut funded)
                .map(|_| ()),
            _ => kernel
                .stage_repository_sources(ingress, &repository, vec![input.clone()], &mut funded)
                .map(|_| ()),
        };
        check!(matches!(result, Err(IndexError::InvalidInput(_))))?;
    }
    check!(matches!(
        objects.get(invalid_ref, &mut budget(64 * 1024 * 1024)?),
        Err(IndexError::CorruptObject(_))
    ))?;
    Ok(())
}
