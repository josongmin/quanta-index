//! Exact on-disk corpus through the product Native UDS SDK.
//! This is an independent diagnostic rail; synthetic scale tier artifacts retain their contract.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use nix::dir::Dir;
use nix::fcntl::{AtFlags, OFlag, open, openat};
use nix::sys::stat::{Mode, SFlag, fstatat};
use quanta_index_contract::index::{
    CatalogView, CoverageStatus, Digest, GroupActivation, IndexInstanceId, IndexKind, IndexProfile,
    InputDomain, InstanceSpec, ObjectRef, OperationStatus, OwnerMutation, PublicationGroupId,
    SchemaId, SourceEvent, SourceInput, SourceTextAdmission, SourceTransition, StorageFormatId,
    SubmitOutcome, UpdateKind, UpdateRequest, ViewRef, ViewSelection,
};
use quanta_index_contract::native_protocol::{
    MAX_NATIVE_SOURCE_OWNER_LOOKUP, NativeFilePathEntry, NativeIndexRequest, NativeIndexResponse,
    NativeLiteralPage, NativePathPage, NativeTextResult,
};
use quanta_index_contract::{
    LqExpr, LqLeaf, QueryConstraintSetV1, SemanticQueryRequest, TextQueryRequest, TextQuerySyntax,
    parse_native_content_query,
};
use quanta_index_core::RequestBudgetV1;
use quanta_index_embed::{LOCAL_CODE_DIMENSION, LOCAL_CODE_MODEL_ID, LOCAL_CODE_MODEL_REVISION};
use quanta_index_lexical::native::TextRecipe;
use quanta_index_lq_text_normalizer::{CaseMode, TokenCursor, case_chars, query_tokens};
use quanta_index_sdk::native_uds::{
    BorrowedSourceInput, MAX_NATIVE_STAGE_SOURCES_INPUTS, MAX_NATIVE_STAGE_SOURCES_WEIGHTED_BYTES,
    NativeUdsClient, NativeUdsError,
};
use quanta_index_searchd::DiagnosticCaptureLimitsV1;
use quanta_index_semantic::native::{
    EmbeddingInputPolicy, EmbeddingRecipe, Utf8ChunkPolicy, VectorNormalization,
    validate_semantic_recipe_instance,
};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tempfile::TempDir;

use super::workload::{FIXED_FOREGROUND_WORK_LIMITS, NativeForegroundWorkload, NativeWorkloadMode};
use super::{
    NativeDaemon, NativeExecutable, native_config, operation, owner, text_spec, workspace,
};

const SDK_TIMEOUT: Duration = Duration::from_secs(60);
const STAGE_TIMEOUT: Duration = Duration::from_secs(60);
const CORPUS_PATH_PAGE_LIMIT: u32 = 2;
const MAX_SEMANTIC_CONFIG_BYTES: u64 = 64 * 1024;
const CORPUS_TEXT_ADMISSION_POLICY: Digest = Digest([31; 32]);

/// Explicit benchmark binding for a configured Native local-code owner.
/// The daemon owns embedding execution and validates this spec at Reconfigure.
pub struct NativeSemanticCorpusInput<'a> {
    pub config_path: &'a Path,
    pub config_sha256: &'a str,
    pub socket_path: &'a Path,
    pub instance: [u8; 16],
    pub kind: [u8; 16],
    pub group: [u8; 16],
    pub schema: [u8; 16],
    pub format: [u8; 16],
    pub max_source_bytes: u64,
    pub source_universe_sha256: &'a str,
    pub source_binding_sha256: &'a str,
    pub wait_seconds: u64,
}

struct AdmittedSemanticCorpus {
    config: PathBuf,
    config_bytes: Vec<u8>,
    socket: PathBuf,
    state_root: PathBuf,
    config_sha256: String,
    instance: InstanceSpec,
    source_universe_sha256: String,
    source_binding_sha256: String,
    wait_seconds: u64,
    max_source_bytes: u64,
    input_kind: &'static str,
    max_utf8_bytes: Option<u32>,
    max_vectors: u32,
}

impl AdmittedSemanticCorpus {
    fn verify_config(&self) -> Result<()> {
        anyhow::ensure!(
            read_semantic_config(&self.config)? == self.config_bytes,
            "Native Semantic config changed during benchmark execution"
        );
        Ok(())
    }

    fn write_boot_config(&self, path: &Path) -> Result<()> {
        self.verify_config()?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(&self.config_bytes)?;
        Ok(())
    }
}

fn read_semantic_config(path: &Path) -> Result<Vec<u8>> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags((OFlag::O_NONBLOCK | OFlag::O_NOFOLLOW).bits())
        .open(path)
        .context("open Native Semantic config")?;
    let metadata = file.metadata()?;
    anyhow::ensure!(
        metadata.is_file() && metadata.len() <= MAX_SEMANTIC_CONFIG_BYTES,
        "Native Semantic config must be an absolute regular file <=64KiB"
    );
    let mut bytes = Vec::new();
    let _read = file
        .take(MAX_SEMANTIC_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)?;
    anyhow::ensure!(
        u64::try_from(bytes.len())? <= MAX_SEMANTIC_CONFIG_BYTES,
        "Native Semantic config exceeds 64KiB"
    );
    Ok(bytes)
}

fn lower_sha256(raw: &str, name: &str) -> Result<()> {
    anyhow::ensure!(
        raw.len() == 64
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
        "{name} must be 64 lowercase hex digits"
    );
    Ok(())
}

fn source_bytes_digest(files: &[SourceInput]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"qidx.native.corpus.source.bytes.v1\n");
    for file in files {
        hash.update((file.path.len() as u64).to_be_bytes());
        hash.update(file.path.as_bytes());
        hash.update((file.bytes.len() as u64).to_be_bytes());
        hash.update(&file.bytes);
    }
    format!("{:x}", hash.finalize())
}

/// Mirror only the public recipe composition at the Native product boundary.
/// The daemon still parses and validates its own complete Semantic config.
fn semantic_recipe_from_config(
    input: Option<&Value>,
    max_source_bytes: u64,
) -> Result<(EmbeddingRecipe, &'static str)> {
    let (input_kind, chunks, max_vectors) = match input {
        None => ("source_utf8", None, 1),
        Some(value) => {
            let fields = value
                .as_object()
                .context("Native Semantic input must be an object")?;
            match fields.get("kind").and_then(Value::as_str) {
                Some("source_utf8") if fields.len() == 1 => ("source_utf8", None, 1),
                Some("file_local_chunks") if fields.len() == 3 => {
                    let max_utf8_bytes = fields
                        .get("max_utf8_bytes")
                        .and_then(Value::as_u64)
                        .context("file_local_chunks requires max_utf8_bytes as u32")?;
                    let max_vectors = fields
                        .get("max_vectors")
                        .and_then(Value::as_u64)
                        .context("file_local_chunks requires max_vectors as u32")?;
                    let policy = Utf8ChunkPolicy {
                        max_utf8_bytes: u32::try_from(max_utf8_bytes)?,
                    };
                    policy.validate()?;
                    (
                        "file_local_chunks",
                        Some(policy),
                        u32::try_from(max_vectors)?,
                    )
                }
                _ => anyhow::bail!(
                    "Native Semantic corpus input must be source_utf8 or exact file_local_chunks"
                ),
            }
        }
    };
    let recipe = EmbeddingRecipe::from_text_model(
        LOCAL_CODE_MODEL_ID,
        LOCAL_CODE_MODEL_REVISION,
        u32::try_from(LOCAL_CODE_DIMENSION)?,
        VectorNormalization::L2Unit,
        EmbeddingInputPolicy::SourceUtf8,
        chunks,
        max_vectors,
        max_source_bytes,
    )?;
    Ok((recipe, input_kind))
}

impl NativeSemanticCorpusInput<'_> {
    fn preflight(&self, text_layout: NativeCorpusTextLayout) -> Result<AdmittedSemanticCorpus> {
        lower_sha256(self.config_sha256, "native config SHA-256")?;
        lower_sha256(self.source_universe_sha256, "source universe SHA-256")?;
        lower_sha256(self.source_binding_sha256, "source binding SHA-256")?;
        anyhow::ensure!(
            self.config_path.is_absolute() && self.socket_path.is_absolute(),
            "Native Semantic config and socket paths must be absolute"
        );
        anyhow::ensure!(
            (1..=3600).contains(&self.wait_seconds),
            "Semantic coverage wait must be 1..=3600 seconds"
        );
        let bytes = read_semantic_config(self.config_path)?;
        anyhow::ensure!(
            digest(&bytes) == self.config_sha256,
            "Native Semantic config SHA-256 differs"
        );
        let config: Value = serde_json::from_slice(&bytes)?;
        anyhow::ensure!(
            config
                .pointer("/semantic/provider/kind")
                .and_then(Value::as_str)
                == Some("local_code")
                && config.pointer("/owned_work").is_some_and(Value::is_object)
                && config
                    .pointer("/read_sessions")
                    .is_some_and(Value::is_object)
                && config
                    .pointer("/semantic/provider/egress/source_content_consent")
                    .and_then(Value::as_bool)
                    == Some(true),
            "Native Semantic requires a configured local-code provider and owned-work pump"
        );
        let selected_scope = json!({"workspace": workspace(), "epoch": 1});
        for path in ["/semantic/scopes", "/owned_work/scopes"] {
            anyhow::ensure!(
                config
                    .pointer(path)
                    .and_then(Value::as_array)
                    .is_some_and(|scopes| scopes.iter().any(|scope| scope == &selected_scope)),
                "Native Semantic provider/pump lacks the selected workspace scope"
            );
        }
        let root = config
            .pointer("/state_root")
            .and_then(Value::as_str)
            .context("Native Semantic config lacks state_root")?;
        let socket = config
            .pointer("/socket_path")
            .and_then(Value::as_str)
            .context("Native Semantic config lacks socket_path")?;
        let state_root = PathBuf::from(root);
        anyhow::ensure!(
            state_root.is_absolute() && socket == self.socket_path.to_string_lossy(),
            "Native Semantic config state root or socket differs from selected caller"
        );
        anyhow::ensure!(
            !state_root.exists() && !self.socket_path.exists(),
            "Native Semantic benchmark requires a fresh state root and socket"
        );
        let limits = config
            .pointer("/work_limits")
            .context("Native work limits absent")?;
        anyhow::ensure!(
            limits.get("reads").and_then(Value::as_u64) == Some(1_000_000)
                && limits.get("writes").and_then(Value::as_u64) == Some(1_000_000)
                && limits.get("bytes").and_then(Value::as_u64) == Some(536_870_912)
                && limits.get("mutations").and_then(Value::as_u64) == Some(1_000_000)
                && config
                    .pointer("/resources/physical/inventory/max_files")
                    .and_then(Value::as_u64)
                    == Some(30_000),
            "Native Semantic benchmark work/file caps differ from the declared SDK60 contract"
        );
        for class in ["capacity", "interactive", "enrichment"] {
            anyhow::ensure!(
                config
                    .pointer(&format!("/resources/execution/{class}/provider_units"))
                    .and_then(Value::as_u64)
                    .is_some_and(|units| units > 0),
                "Native Semantic {class} provider budget is absent"
            );
        }
        anyhow::ensure!(
            config
                .pointer("/semantic/max_source_bytes")
                .and_then(Value::as_u64)
                == Some(self.max_source_bytes),
            "Native Semantic max_source_bytes differs from selected recipe"
        );
        for (name, expected) in [
            ("kind", self.kind),
            ("schema", self.schema),
            ("format", self.format),
        ] {
            anyhow::ensure!(
                config.pointer(&format!("/semantic/descriptor/{name}")) == Some(&json!(expected)),
                "Native Semantic descriptor {name} differs from selected profile"
            );
        }
        let (recipe, input_kind) =
            semantic_recipe_from_config(config.pointer("/semantic/input"), self.max_source_bytes)?;
        let instance = InstanceSpec {
            instance: IndexInstanceId(self.instance),
            kind: IndexKind(self.kind),
            group: PublicationGroupId(self.group),
            activation: GroupActivation::AsyncCoverage,
            input_domain: InputDomain::SourceLocal,
            schema: SchemaId(self.schema),
            policy: recipe.fingerprint(),
            format: StorageFormatId(self.format),
        };
        validate_semantic_recipe_instance(&recipe, &instance)?;
        anyhow::ensure!(
            instance.instance != text_spec().instance
                && instance.instance != file_spec().instance
                && instance.instance != literal_spec().instance
                && instance.group != text_spec().group
                && instance.group != file_spec().group
                && instance.group != literal_spec().group,
            "Native Semantic instance/group collides with a Core instance"
        );
        text_layout.verify_external_config(&config)?;
        Ok(AdmittedSemanticCorpus {
            config: self.config_path.to_path_buf(),
            config_bytes: bytes,
            socket: self.socket_path.to_path_buf(),
            state_root,
            config_sha256: self.config_sha256.to_owned(),
            instance,
            source_universe_sha256: self.source_universe_sha256.to_owned(),
            source_binding_sha256: self.source_binding_sha256.to_owned(),
            wait_seconds: self.wait_seconds,
            max_source_bytes: self.max_source_bytes,
            input_kind,
            max_utf8_bytes: recipe.chunk_policy.map(|policy| policy.max_utf8_bytes),
            max_vectors: recipe.max_vectors,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeCorpusTextLayout {
    TreeV1,
    SegmentedFullV1,
    SegmentedLayeredV2,
}

impl NativeCorpusTextLayout {
    pub(super) fn config_name(self) -> &'static str {
        match self {
            Self::TreeV1 => "tree-v1",
            Self::SegmentedFullV1 => "segmented-full-v1",
            Self::SegmentedLayeredV2 => "segmented-layered-v2",
        }
    }

    pub(super) fn text_instance(self) -> InstanceSpec {
        let mut instance = text_spec();
        match self {
            Self::TreeV1 => {}
            Self::SegmentedFullV1 => {
                instance.policy =
                    TextRecipe::segmented_full(CORPUS_TEXT_ADMISSION_POLICY).output_policy();
                instance.format = StorageFormatId([76; 16]);
            }
            Self::SegmentedLayeredV2 => {
                instance.policy =
                    TextRecipe::segmented_layered(CORPUS_TEXT_ADMISSION_POLICY).output_policy();
                instance.format = StorageFormatId([77; 16]);
            }
        }
        instance
    }

    pub(super) fn configure(self, config: &mut Value) {
        if self != Self::TreeV1 {
            config["text"]["layout"] = json!(self.config_name());
            config["text"]["descriptor"]["format"] = json!(self.text_instance().format.0);
        }
    }

    fn verify_external_config(self, config: &Value) -> Result<()> {
        let layout = config
            .pointer("/text/layout")
            .map_or(Some("tree-v1"), Value::as_str);
        anyhow::ensure!(
            layout == Some(self.config_name()),
            "Native Text layout differs from selected corpus profile"
        );
        let text = self.text_instance();
        anyhow::ensure!(
            config.pointer("/text/descriptor")
                == Some(&json!({
                    "kind": text.kind.0,
                    "schema": text.schema.0,
                    "format": text.format.0,
                })),
            "Native Text descriptor differs from selected corpus profile"
        );
        anyhow::ensure!(
            config.pointer("/text/admission_policy")
                == Some(&json!(CORPUS_TEXT_ADMISSION_POLICY.0)),
            "Native Text admission policy differs from selected corpus profile"
        );
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct NativeCorpusInput<'a> {
    pub source_root: &'a Path,
    pub manifest: &'a Path,
    pub manifest_sha256: &'a str,
    pub repository_commit: &'a str,
    pub query_path: &'a str,
    pub query_token: &'a str,
    pub daemon_bin: &'a Path,
    pub output_root: &'a Path,
    /// None keeps the original Off rail; Some enables bounded daemon Record capture.
    pub trace_max_output_bytes: Option<u64>,
    /// Select the Text layout for the original SDK corpus run.
    pub text_layout: NativeCorpusTextLayout,
}

struct Manifest {
    repository_commit: String,
    files: Vec<ManifestFile>,
}

struct ManifestFile {
    path: String,
    file_sha256: String,
}

quanta_index_contract::native_serde_struct!(Manifest {
    repository_commit: String,
    files: Vec<ManifestFile>,
});
quanta_index_contract::native_serde_struct!(ManifestFile {
    path: String,
    file_sha256: String,
});

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn trace_sha256(path: &Path, cap: u64) -> Result<String> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags((OFlag::O_NONBLOCK | OFlag::O_NOFOLLOW).bits())
        .open(path)?;
    let metadata = file.metadata()?;
    anyhow::ensure!(metadata.is_file(), "Native trace is not a regular file");
    let length = metadata.len();
    anyhow::ensure!(
        length > 0 && length <= cap,
        "Native trace length is out of range"
    );
    let mut hash = Sha256::new();
    let mut buffer = [0; 16 * 1024];
    let mut remaining = length;
    while remaining > 0 {
        let read = file.read(&mut buffer)?;
        anyhow::ensure!(read > 0, "Native trace ended before its recorded length");
        remaining = remaining
            .checked_sub(u64::try_from(read)?)
            .context("Native trace grew during readback")?;
        hash.update(
            buffer
                .get(..read)
                .context("Native trace read exceeds buffer")?,
        );
    }
    anyhow::ensure!(
        file.read(&mut buffer)? == 0,
        "Native trace grew during readback"
    );
    Ok(format!("{:x}", hash.finalize()))
}

fn safe_path(path: &str) -> Result<()> {
    anyhow::ensure!(!path.is_empty(), "empty corpus path");
    anyhow::ensure!(
        Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_))),
        "unsafe corpus path: {path}"
    );
    Ok(())
}

const CORPUS_FILE_FLAGS: OFlag = OFlag::O_RDONLY
    .union(OFlag::O_NOFOLLOW)
    .union(OFlag::O_NONBLOCK)
    .union(OFlag::O_CLOEXEC);
const CORPUS_DIRECTORY_FLAGS: OFlag = CORPUS_FILE_FLAGS.union(OFlag::O_DIRECTORY);

fn actual_paths(root: &fs::File) -> Result<BTreeSet<String>> {
    fn visit(directory: &fs::File, prefix: &Path, found: &mut BTreeSet<String>) -> Result<()> {
        for entry in Dir::openat(directory, ".", CORPUS_DIRECTORY_FLAGS, Mode::empty())? {
            let entry = entry?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            let path = prefix.join(name.to_str().context("non UTF-8 corpus path")?);
            let stat = fstatat(directory, name, AtFlags::AT_SYMLINK_NOFOLLOW)?;
            match SFlag::from_bits_truncate(stat.st_mode) {
                SFlag::S_IFDIR => {
                    let child = fs::File::from(openat(
                        directory,
                        name,
                        CORPUS_DIRECTORY_FLAGS,
                        Mode::empty(),
                    )?);
                    visit(&child, &path, found)?;
                }
                SFlag::S_IFREG => {
                    let relative = path.to_str().context("non UTF-8 corpus path")?;
                    let _inserted = found.insert(relative.to_owned());
                }
                _ => anyhow::bail!("non-regular corpus entry: {}", path.display()),
            }
        }
        Ok(())
    }
    let mut found = BTreeSet::new();
    visit(root, Path::new(""), &mut found)?;
    Ok(found)
}

fn read_corpus_bytes(mut file: fs::File) -> Result<Vec<u8>> {
    anyhow::ensure!(
        file.metadata()?.is_file(),
        "corpus input is not a regular file"
    );
    let mut bytes = Vec::new();
    let _size = file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn read_corpus_source(root: &fs::File, relative: &Path) -> Result<Vec<u8>> {
    let name = relative.file_name().context("missing corpus file name")?;
    let mut parent = None;
    for component in relative
        .parent()
        .context("missing corpus parent")?
        .components()
    {
        anyhow::ensure!(
            matches!(component, Component::Normal(_)),
            "unsafe corpus directory component"
        );
        let next = openat(
            parent.as_ref().unwrap_or(root),
            component.as_os_str(),
            CORPUS_DIRECTORY_FLAGS,
            Mode::empty(),
        )?;
        parent = Some(fs::File::from(next));
    }
    let file = openat(
        parent.as_ref().unwrap_or(root),
        name,
        CORPUS_FILE_FLAGS,
        Mode::empty(),
    )?;
    read_corpus_bytes(fs::File::from(file))
}

fn bound_corpus(
    input: &NativeCorpusInput<'_>,
    mut read_source: impl FnMut(&fs::File, &Path) -> Result<Vec<u8>>,
) -> Result<(Vec<SourceInput>, u64, String)> {
    anyhow::ensure!(
        input.source_root.is_absolute() && input.manifest.is_absolute(),
        "corpus inputs must be absolute"
    );
    anyhow::ensure!(
        input.manifest_sha256.len() == 64
            && input.manifest_sha256.bytes().all(|b| b.is_ascii_hexdigit()),
        "manifest SHA-256 must be 64 hex digits"
    );
    let manifest_file = open(input.manifest, CORPUS_FILE_FLAGS, Mode::empty())
        .context("open exact corpus manifest")?;
    let raw = read_corpus_bytes(fs::File::from(manifest_file))?;
    anyhow::ensure!(
        digest(&raw) == input.manifest_sha256.to_ascii_lowercase(),
        "manifest SHA-256 mismatch"
    );
    let manifest: Manifest = serde_json::from_slice(&raw)?;
    anyhow::ensure!(
        manifest.repository_commit == input.repository_commit,
        "repository commit mismatch"
    );
    anyhow::ensure!(!manifest.files.is_empty(), "empty manifest");
    let mut seen = BTreeSet::new();
    let mut files = Vec::with_capacity(manifest.files.len());
    let mut bytes = 0_u64;
    let mut literal_occurrences = 0_usize;
    let mut literal_bound = false;
    let mut text_occurrences = 0_usize;
    let mut text_bound = false;
    safe_path(input.query_path)?;
    anyhow::ensure!(
        !input.query_token.is_empty()
            && input
                .query_token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
        "query token must be nonempty ASCII word"
    );
    let text_query = parse_native_content_query(input.query_token)?;
    anyhow::ensure!(
        matches!(&text_query.expr, LqExpr::Leaf(LqLeaf::Keyword(word)) if word == input.query_token),
        "query token must be a single Native Text keyword"
    );
    let text_case = text_query.options.case_mode();
    let text_terms = query_tokens(input.query_token, text_case)?;
    let [text_term] = text_terms.as_slice() else {
        anyhow::bail!("query token must lower to a single Native Text term");
    };
    for file in &manifest.files {
        safe_path(&file.path)?;
        anyhow::ensure!(
            seen.insert(file.path.clone()),
            "duplicate manifest path: {}",
            file.path
        );
    }
    let root = fs::File::from(open(
        input.source_root,
        CORPUS_DIRECTORY_FLAGS,
        Mode::empty(),
    )?);
    for file in manifest.files {
        let content = read_source(&root, Path::new(&file.path))
            .with_context(|| format!("read pinned source {}", file.path))?;
        anyhow::ensure!(
            digest(&content) == file.file_sha256.to_ascii_lowercase(),
            "source SHA-256 mismatch: {}",
            file.path
        );
        bytes = bytes
            .checked_add(u64::try_from(content.len())?)
            .context("corpus bytes overflow")?;
        if content
            .windows(input.query_token.len())
            .any(|window| window == input.query_token.as_bytes())
        {
            literal_occurrences = literal_occurrences
                .checked_add(1)
                .context("corpus Literal occurrence count overflow")?;
            literal_bound = file.path == input.query_path;
        }
        let body = std::str::from_utf8(&content)
            .with_context(|| format!("pinned Text source is not UTF-8: {}", file.path))?;
        if corpus_contains_text_term(body, &text_term.text, text_case) {
            text_occurrences = text_occurrences
                .checked_add(1)
                .context("corpus Text occurrence count overflow")?;
            text_bound = file.path == input.query_path;
        }
        files.push(SourceInput {
            path: file.path,
            bytes: content,
            text: SourceTextAdmission::Utf8 {
                policy: CORPUS_TEXT_ADMISSION_POLICY,
            },
            language: None,
        });
    }
    anyhow::ensure!(
        actual_paths(&root)? == seen,
        "source tree differs from manifest file set"
    );
    anyhow::ensure!(
        literal_occurrences == 1 && literal_bound,
        "query token must occur in exactly the declared source file"
    );
    anyhow::ensure!(
        text_occurrences == 1 && text_bound,
        "query token must match Native Text in exactly the declared source file"
    );
    Ok((files, bytes, digest(&raw)))
}

fn corpus_contains_text_term(body: &str, term: &str, case: CaseMode) -> bool {
    let mut words = TokenCursor::new(body);
    while let Some(word) = words.next_run() {
        if word.is_indexable() && case_chars(word.text, case).eq(term.chars()) {
            return true;
        }
    }
    false
}

fn literal_spec() -> InstanceSpec {
    InstanceSpec {
        instance: IndexInstanceId([7; 16]),
        kind: IndexKind([8; 16]),
        group: PublicationGroupId([9; 16]),
        activation: GroupActivation::CoreRequired,
        input_domain: InputDomain::SourceLocal,
        schema: SchemaId([10; 16]),
        policy: Digest([11; 32]),
        format: StorageFormatId([12; 16]),
    }
}

fn file_spec() -> InstanceSpec {
    InstanceSpec {
        instance: IndexInstanceId([17; 16]),
        kind: IndexKind([18; 16]),
        group: PublicationGroupId([9; 16]),
        activation: GroupActivation::CoreRequired,
        input_domain: InputDomain::SourceLocal,
        schema: SchemaId([10; 16]),
        policy: Digest([21; 32]),
        format: StorageFormatId([19; 16]),
    }
}

fn publish(client: &NativeUdsClient, request: UpdateRequest) -> Result<ViewRef> {
    let key = request.operation;
    let budget = RequestBudgetV1::for_duration(SDK_TIMEOUT);
    let outcome = client.submit(request, &budget);
    match outcome {
        Ok(SubmitOutcome::Terminal(OperationStatus::Published(view))) => return Ok(view),
        Ok(SubmitOutcome::Terminal(OperationStatus::Refused(reason))) => {
            anyhow::bail!("Native publication refused: {reason:?}")
        }
        Ok(SubmitOutcome::Accepted(attempt)) if attempt.operation == key => {}
        Ok(SubmitOutcome::Unknown(observed)) | Err(NativeUdsError::Unknown(observed))
            if observed == key => {}
        Err(error) => return Err(error.into()),
        other => anyhow::bail!("Native submit returned invalid outcome: {other:?}"),
    }
    loop {
        budget.checkpoint("native_corpus_publication_status")?;
        match client.status(key, &budget)? {
            OperationStatus::Published(view) => return Ok(view),
            OperationStatus::Refused(reason) => {
                anyhow::bail!("Native publication refused: {reason:?}")
            }
            OperationStatus::Pending(attempt) if attempt.operation == key => {
                thread::sleep(Duration::from_millis(50));
            }
            other @ (OperationStatus::Pending(_) | OperationStatus::Unknown) => {
                anyhow::bail!("Native publication status invalid: {other:?}");
            }
        }
    }
}

fn verify_corpus_literal(
    literal: &NativeLiteralPage,
    view: ViewRef,
    expected: &NativeFilePathEntry,
) -> Result<()> {
    anyhow::ensure!(
        literal.view == view
            && !literal.has_more
            && matches!(literal.hits.as_slice(), [hit] if
                hit.owner == expected.owner
                    && hit.record.path == expected.path
                    && hit.record.bytes == expected.bytes
                    && hit.record.byte_len == expected.byte_len),
        "literal query did not return the pinned source"
    );
    Ok(())
}

fn verify_corpus_text(
    text: &NativeTextResult,
    view: ViewRef,
    expected: &NativeFilePathEntry,
) -> Result<()> {
    anyhow::ensure!(
        text.view == view
            && text.exhaustive
            && text.matched == 1
            && matches!(text.hits.as_slice(), [hit] if
                hit.path == expected.path
                    && hit.owner == expected.owner
                    && hit.source == expected.source),
        "text query did not return exactly one hit for the pinned source"
    );
    Ok(())
}

fn query(
    client: &NativeUdsClient,
    view: ViewRef,
    token: &str,
    expected: &NativeFilePathEntry,
    files: &[SourceInput],
    staged_refs: &[ObjectRef],
) -> Result<Value> {
    let budget = RequestBudgetV1::for_duration(SDK_TIMEOUT);
    let started = Instant::now();
    let paths = client.query_paths(
        ViewSelection::Exact(view),
        file_spec().instance,
        &expected.path,
        None,
        CORPUS_PATH_PAGE_LIMIT,
        &budget,
    )?;
    let file_map_ms = started.elapsed().as_secs_f64() * 1000.0;
    verify_corpus_path_prefix(&paths, view, expected, files, staged_refs)?;
    let started = Instant::now();
    let literal = client.search_literal(
        ViewSelection::Exact(view),
        literal_spec().instance,
        token.as_bytes(),
        None,
        2,
        &budget,
    )?;
    let literal_ms = started.elapsed().as_secs_f64() * 1000.0;
    verify_corpus_literal(&literal, view, expected)?;
    let started = Instant::now();
    let text = client.search_text(
        ViewSelection::Exact(view),
        text_spec().instance,
        TextQueryRequest {
            syntax: TextQuerySyntax::Native,
            query_text: token.to_owned(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            top_k: 8,
            cursor: None,
        },
        &budget,
    )?;
    let text_ms = started.elapsed().as_secs_f64() * 1000.0;
    verify_corpus_text(&text, view, expected)?;
    Ok(
        json!({"file_map_ms":file_map_ms,"literal_ms":literal_ms,"text_ms":text_ms,"literal_hits":literal.hits.len(),"text_matched":text.matched}),
    )
}

fn corpus_body_ref(bytes: &[u8]) -> Result<(ObjectRef, u64)> {
    let length = u32::try_from(bytes.len())?;
    let mut body = Sha256::new();
    body.update(b"quanta-index-immutable-object-v1\0QIOBJ001");
    body.update(length.to_be_bytes());
    body.update(0_u32.to_be_bytes());
    body.update(bytes);
    Ok((ObjectRef(Digest(body.finalize().into())), u64::from(length)))
}

fn verify_corpus_file(
    entry: &NativeFilePathEntry,
    input: &SourceInput,
    ordinal: usize,
    staged_ref: ObjectRef,
) -> Result<()> {
    // Compute the childless object reference from the independently pinned input bytes.
    let (bytes, byte_len) = corpus_body_ref(&input.bytes)?;
    anyhow::ensure!(
        entry.path == input.path
            && entry.owner == owner(ordinal)?
            && entry.source == staged_ref
            && entry.bytes == bytes
            && entry.byte_len == byte_len,
        "Native FileMap witness differs from pinned source {}",
        input.path
    );
    Ok(())
}

fn verify_corpus_path_prefix(
    paths: &NativePathPage,
    view: ViewRef,
    expected: &NativeFilePathEntry,
    files: &[SourceInput],
    staged_refs: &[ObjectRef],
) -> Result<()> {
    anyhow::ensure!(
        files.len() == staged_refs.len(),
        "Native staged source count differs"
    );
    let mut matching: Vec<_> = files
        .iter()
        .zip(staged_refs)
        .enumerate()
        .filter(|(_, (file, _))| file.path.starts_with(&expected.path))
        .collect();
    matching.sort_unstable_by(|(_, (left, _)), (_, (right, _))| left.path.cmp(&right.path));
    let page_limit = usize::try_from(CORPUS_PATH_PAGE_LIMIT)?;
    anyhow::ensure!(
        paths.view == view
            && paths.entries.first() == Some(expected)
            && paths.entries.len() == matching.len().min(page_limit)
            && paths.has_more == (matching.len() > page_limit),
        "Native corpus FileMap prefix page differs from pinned source set"
    );
    for (entry, (ordinal, (file, staged_ref))) in paths.entries.iter().zip(matching) {
        verify_corpus_file(entry, file, ordinal, *staged_ref)?;
    }
    Ok(())
}

fn verify_corpus_inventory(
    client: &NativeUdsClient,
    view: &CatalogView,
    files: &[SourceInput],
    staged_refs: &[ObjectRef],
) -> Result<()> {
    anyhow::ensure!(
        files.len() == staged_refs.len(),
        "Native staged source count differs"
    );
    let budget = RequestBudgetV1::for_duration(SDK_TIMEOUT);
    let selection = ViewSelection::Exact(view.identity);
    let mut expected: Vec<_> = files.iter().zip(staged_refs).enumerate().collect();
    expected.sort_unstable_by(|(_, (left, _)), (_, (right, _))| left.path.cmp(&right.path));
    let mut expected = expected.into_iter();
    let mut after = None;
    loop {
        let page = client.query_paths(
            selection,
            file_spec().instance,
            "",
            after.as_deref(),
            128,
            &budget,
        )?;
        anyhow::ensure!(
            page.view == view.identity && (!page.has_more || !page.entries.is_empty()),
            "Native corpus FileMap view or continuation differs"
        );
        for entry in page.entries {
            let (ordinal, (file, staged_ref)) = expected
                .next()
                .context("Native FileMap has an extra source")?;
            verify_corpus_file(&entry, file, ordinal, *staged_ref)?;
            after = Some(entry.path);
        }
        if !page.has_more {
            break;
        }
    }
    anyhow::ensure!(
        expected.next().is_none(),
        "Native FileMap is missing a pinned source"
    );

    // FileMap already proved the complete path set. Resolve its owners from
    // the same immutable SourceCut, including a retained coverage view.
    for (index, expected) in staged_refs
        .chunks(MAX_NATIVE_SOURCE_OWNER_LOOKUP)
        .enumerate()
    {
        let first = index * MAX_NATIVE_SOURCE_OWNER_LOOKUP;
        let owners = (first..first + expected.len())
            .map(owner)
            .collect::<Result<Vec<_>>>()?;
        let page = client.lookup_source_owners(selection, owners, &budget)?;
        anyhow::ensure!(
            page.view == view.identity
                && page.source == view.source
                && page.rows.as_slice().len() == expected.len(),
            "Native owner map differs from the published SourceCut"
        );
        for (ordinal, (row, staged_ref)) in page.rows.as_slice().iter().zip(expected).enumerate() {
            anyhow::ensure!(
                row.owner == owner(first + ordinal)? && row.source == Some(*staged_ref),
                "Native owner map differs from staged source reference"
            );
        }
    }
    Ok(())
}

/// Wait for the product-owned AsyncCoverage member, not merely the Source ACK.
/// Each SDK request is bounded by both the original SDK and coverage deadlines.
fn wait_semantic_covered_view(
    client: &NativeUdsClient,
    published: &CatalogView,
    semantic: &AdmittedSemanticCorpus,
    query_text: &str,
) -> Result<(ViewRef, Value)> {
    let source_view = published.identity;
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(semantic.wait_seconds))
        .context("Native Semantic coverage deadline overflow")?;
    let mut inspected_view = None;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        anyhow::ensure!(
            !remaining.is_zero(),
            "Native Semantic coverage did not complete before the declared wait deadline; Source ACK={source_view:?}"
        );
        let budget = || RequestBudgetV1::for_duration(SDK_TIMEOUT).capped_at(deadline);
        let view = client.read_view(
            ViewSelection::Latest {
                workspace: workspace(),
                epoch: 1,
            },
            &budget(),
        )?;
        anyhow::ensure!(
            view.source == published.source && view.profile == published.profile,
            "Native Semantic coverage moved to a foreign SourceCut or profile"
        );
        if inspected_view == Some(view.identity) {
            thread::sleep(
                Duration::from_secs(1).min(deadline.saturating_duration_since(Instant::now())),
            );
            continue;
        }
        inspected_view = Some(view.identity);
        let result = client.search_semantic(
            ViewSelection::Exact(view.identity),
            semantic.instance.instance,
            SemanticQueryRequest {
                query_text: query_text.to_owned(),
                constraints: QueryConstraintSetV1::unconstrained(),
                generation: None,
                generation_selector: None,
                lexical_scope: None,
                top_k: 1,
            },
            &budget(),
        )?;
        anyhow::ensure!(
            result.view == view.identity
                && result.instance == semantic.instance.instance
                && result.coverage.desired.root == published.source.owners
                && result.coverage.desired.policy == semantic.instance.policy,
            "Native Semantic response differs from the published SourceCut or recipe"
        );
        if matches!(result.coverage.status, CoverageStatus::Complete)
            && result.coverage.covered == Some(result.coverage.desired)
            && result.coverage.searchable.is_some()
            && !result.hits.is_empty()
        {
            return Ok((
                view.identity,
                json!({
                    "coverage": result.coverage,
                    "traversal": result.traversal,
                    "semantic_hits": result.hits.len(),
                    "source_view": source_view,
                    "covered_view": view.identity,
                }),
            ));
        }
        thread::sleep(
            Duration::from_secs(1).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}

/// Strict corpus admission is outside the SDK clock. Submit-to-Published is capped at 60 seconds.
pub fn measure_native_corpus(input: &NativeCorpusInput<'_>) -> Result<Value> {
    measure_native_corpus_inner(input, None)
}

/// Benchmark-only opt-in. Reuses the exact source admission, SDK mutation and
/// publication body above. A real configured provider owns all vector work.
pub fn measure_native_corpus_with_semantic(
    input: &NativeCorpusInput<'_>,
    semantic: &NativeSemanticCorpusInput<'_>,
) -> Result<Value> {
    measure_native_corpus_inner(input, Some(semantic))
}

fn measure_native_corpus_inner(
    input: &NativeCorpusInput<'_>,
    semantic: Option<&NativeSemanticCorpusInput<'_>>,
) -> Result<Value> {
    anyhow::ensure!(
        input.text_layout != NativeCorpusTextLayout::SegmentedFullV1 || semantic.is_none(),
        "the Text segment FULL candidate requires an isolated Core profile"
    );
    let text_instance = input.text_layout.text_instance();
    // A missing or altered operator config refuses before output/state creation.
    let semantic = semantic
        .map(|semantic| semantic.preflight(input.text_layout))
        .transpose()?;
    if let Some(bytes) = input.trace_max_output_bytes {
        let _limits = DiagnosticCaptureLimitsV1::default()
            .with_max_output_bytes(bytes)
            .context("Native corpus Record capture limit outside supported range")?;
    }
    anyhow::ensure!(
        input.output_root.is_absolute() && !input.output_root.exists(),
        "output root must be a new absolute path"
    );
    let checkout = fs::canonicalize(".")?;
    let output_parent = fs::canonicalize(
        input
            .output_root
            .parent()
            .context("output root has no parent")?,
    )?;
    anyhow::ensure!(
        !output_parent.starts_with(&checkout),
        "output root must be outside checkout"
    );
    let setup_start = Instant::now();
    let (files, source_bytes, manifest_digest) = bound_corpus(input, read_corpus_source)?;
    if let Some(semantic) = &semantic {
        anyhow::ensure!(
            files.len() <= 30_000
                && files.iter().all(|file| u64::try_from(file.bytes.len())
                    .is_ok_and(|size| size <= semantic.max_source_bytes)),
            "Native Semantic source exceeds the 30k-file or configured per-owner input bound"
        );
    }
    let source_bytes_sha256 = source_bytes_digest(&files);
    let (needle_ordinal, needle) = files
        .iter()
        .enumerate()
        .find(|(_, file)| file.path == input.query_path)
        .context("manifest query source is absent")?;
    let (needle_bytes, needle_len) = corpus_body_ref(&needle.bytes)?;
    let input_binding_ms = setup_start.elapsed().as_secs_f64() * 1000.0;
    fs::create_dir(input.output_root)?;
    writeln!(
        std::io::stderr().lock(),
        "native_corpus input_bound files={} bytes={} elapsed_ms={input_binding_ms:.1}",
        files.len(),
        source_bytes
    )?;
    let executable = NativeExecutable::capture(input.daemon_bin)?;
    let temp = TempDir::new()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    // Both boots consume the admitted bytes even if the operator path changes.
    let config = temp.path().join("native.json");
    let (root, socket) = if let Some(semantic) = &semantic {
        semantic.write_boot_config(&config)?;
        (semantic.state_root.clone(), semantic.socket.clone())
    } else {
        let root = temp.path().join("state");
        let socket = temp.path().join("native.sock");
        let workload = NativeForegroundWorkload {
            limits: FIXED_FOREGROUND_WORK_LIMITS,
            mode: NativeWorkloadMode::Fixed,
        };
        let mut configured = native_config(&root, &socket, workload);
        input.text_layout.configure(&mut configured);
        *configured
            .pointer_mut("/resources/physical/inventory/max_files")
            .context("Native config inventory file limit absent")? = json!(30_000);
        fs::write(&config, serde_json::to_vec(&configured)?)?;
        (root, socket)
    };
    let first_trace = input
        .trace_max_output_bytes
        .map(|_| input.output_root.join("first.trace.jsonl"));
    let reopen_trace = input
        .trace_max_output_bytes
        .map(|_| input.output_root.join("reopen.trace.jsonl"));
    let daemon_start = Instant::now();
    let first = NativeDaemon::start(
        &executable,
        &config,
        &socket,
        first_trace.as_deref(),
        input.trace_max_output_bytes.unwrap_or(0),
        &input.output_root.join("first.stderr"),
    )?;
    if let Some(path) = &first_trace {
        writeln!(
            std::io::stderr().lock(),
            "native_corpus first Record trace={}",
            path.display()
        )?;
    }
    let daemon_boot_ms = daemon_start.elapsed().as_secs_f64() * 1000.0;
    let client = NativeUdsClient::new(socket.clone());
    let setup = Instant::now();
    let created = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &RequestBudgetV1::for_duration(SDK_TIMEOUT),
    )?;
    let NativeIndexResponse::Created(genesis) = created else {
        anyhow::bail!("Native workspace create returned {created:?}")
    };
    let ingress = client.begin_input(operation(1), &RequestBudgetV1::for_duration(SDK_TIMEOUT))?;
    let (text_policy, text_format) = (text_instance.policy, text_instance.format);
    let mut instances = vec![literal_spec(), file_spec(), text_instance];
    if let Some(semantic) = &semantic {
        instances.push(semantic.instance.clone());
    }
    let profile = client.stage_profile(
        ingress,
        IndexProfile { instances },
        &RequestBudgetV1::for_duration(SDK_TIMEOUT),
    )?;
    let configured_view = publish(
        &client,
        UpdateRequest {
            operation: operation(1),
            expected_view: genesis,
            kind: UpdateKind::Reconfigure { profile },
        },
    )?;
    let workspace_setup_ms = setup.elapsed().as_secs_f64() * 1000.0;
    writeln!(
        std::io::stderr().lock(),
        "native_corpus profile_published elapsed_ms={workspace_setup_ms:.1}"
    )?;
    let ingest_start = Instant::now();
    let ingress = client.begin_input(operation(2), &RequestBudgetV1::for_duration(SDK_TIMEOUT))?;
    let staged_at = Instant::now();
    let mut refs = Vec::with_capacity(files.len());
    let mut offset = 0;
    while offset < files.len() {
        let mut weight = 0_usize;
        let mut end = offset;
        while end < files.len()
            && end
                .checked_sub(offset)
                .context("Native source batch range regressed")?
                < MAX_NATIVE_STAGE_SOURCES_INPUTS
        {
            let source = files.get(end).context("Native source batch index absent")?;
            let next = source
                .path
                .len()
                .checked_add(source.bytes.len())
                .and_then(|size| size.checked_add(256))
                .context("Native source wire weight overflow")?;
            anyhow::ensure!(
                next <= MAX_NATIVE_STAGE_SOURCES_WEIGHTED_BYTES,
                "source exceeds Native StageSources frame: {}",
                source.path
            );
            let next_weight = weight
                .checked_add(next)
                .context("Native source batch weight overflow")?;
            if next_weight > MAX_NATIVE_STAGE_SOURCES_WEIGHTED_BYTES {
                break;
            }
            weight = next_weight;
            end = end
                .checked_add(1)
                .context("Native source batch index overflow")?;
        }
        let page = files
            .get(offset..end)
            .context("Native source batch range absent")?
            .iter()
            .map(|file| BorrowedSourceInput {
                path: &file.path,
                bytes: &file.bytes,
                text: file.text,
                language: None,
            })
            .collect::<Vec<_>>();
        let staged = client.stage_sources_borrowed(
            ingress,
            &page,
            &RequestBudgetV1::for_duration(STAGE_TIMEOUT),
        )?;
        anyhow::ensure!(
            staged.len() == page.len(),
            "Native stage_sources omitted refs"
        );
        refs.extend(staged);
        offset = end;
    }
    let stage_ms = staged_at.elapsed().as_secs_f64() * 1000.0;
    let needle_source = NativeFilePathEntry {
        owner: owner(needle_ordinal)?,
        path: needle.path.clone(),
        source: *refs
            .get(needle_ordinal)
            .context("manifest query Source reference is absent")?,
        bytes: needle_bytes,
        byte_len: needle_len,
    };
    writeln!(
        std::io::stderr().lock(),
        "native_corpus sources_staged count={} elapsed_ms={stage_ms:.1}",
        refs.len()
    )?;
    let prior = client.read_view(
        ViewSelection::Exact(configured_view),
        &RequestBudgetV1::for_duration(SDK_TIMEOUT),
    )?;
    let mutations = refs
        .iter()
        .enumerate()
        .map(|(index, reference)| {
            Ok(OwnerMutation {
                owner: owner(index)?,
                expected: None,
                next: Some(*reference),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mutation_start = Instant::now();
    let owners = client.stage_mutations(
        ingress,
        mutations,
        &RequestBudgetV1::for_duration(SDK_TIMEOUT),
    )?;
    let mut transition = SourceTransition {
        expected_source: prior.source,
        owners,
        events: Vec::with_capacity(1),
    };
    transition.events.push(SourceEvent {
        producer: ingress.operation.producer,
        stream: ingress.operation.stream,
        stream_epoch: ingress.operation.stream_epoch,
        predecessor: 0,
        sequence: 1,
        payload: transition.owner_digest()?,
    });
    let mutation_stage_ms = mutation_start.elapsed().as_secs_f64() * 1000.0;
    let submit_at = Instant::now();
    writeln!(
        std::io::stderr().lock(),
        "native_corpus full_submit_started"
    )?;
    let full_view = match publish(
        &client,
        UpdateRequest {
            operation: operation(2),
            expected_view: configured_view,
            kind: UpdateKind::SourceAdvance(transition),
        },
    ) {
        Ok(view) => view,
        Err(error) => {
            // A refused Submit is still a completed SDK outcome. Drain the daemon so
            // its Record footer is written before retaining the original error.
            let mut no_sampler = None;
            return Err(match first.stop(&mut no_sampler) {
                Ok(()) => error,
                Err(drain_error) => error.context(format!(
                    "Native trace drain failed after publication refusal: {drain_error:#}"
                )),
            });
        }
    };
    let submit_to_published_ms = submit_at.elapsed().as_secs_f64() * 1000.0;
    writeln!(
        std::io::stderr().lock(),
        "native_corpus full_published elapsed_ms={submit_to_published_ms:.1}"
    )?;
    let published = match client.read_view(
        ViewSelection::Exact(full_view),
        &RequestBudgetV1::for_duration(SDK_TIMEOUT),
    ) {
        Ok(view) => view,
        Err(cause) => {
            let mut no_sampler = None;
            return Err(match first.stop(&mut no_sampler) {
                Ok(()) => cause.into(),
                Err(drain) => anyhow::Error::from(cause).context(format!(
                    "Native daemon drain after FULL readback refusal: {drain:#}"
                )),
            });
        }
    };
    if let Some(semantic) = &semantic {
        fs::write(
            input.output_root.join("source-ack.json"),
            serde_json::to_vec_pretty(&json!({
                "source_view": full_view,
                "source_cut": published.source,
                "profile_ref": published.profile,
                "manifest_sha256": &manifest_digest,
                "source_bytes_sha256": &source_bytes_sha256,
                "source_universe_sha256": &semantic.source_universe_sha256,
                "source_binding_sha256": &semantic.source_binding_sha256,
                "config_sha256": &semantic.config_sha256,
                "semantic_input_kind": semantic.input_kind,
                "semantic_max_utf8_bytes": semantic.max_utf8_bytes,
                "semantic_max_vectors": semantic.max_vectors,
                "semantic_policy": semantic.instance.policy,
                "status": "SOURCE_PUBLISHED_SEMANTIC_NOT_YET_VERIFIED",
            }))?,
        )?;
    }
    let search = match query(
        &client,
        full_view,
        input.query_token,
        &needle_source,
        &files,
        &refs,
    ) {
        Ok(search) => search,
        Err(cause) if semantic.is_some() => {
            let mut no_sampler = None;
            return Err(match first.stop(&mut no_sampler) {
                Ok(()) => cause,
                Err(drain) => {
                    cause.context(format!("Native daemon drain after Text refusal: {drain:#}"))
                }
            });
        }
        Err(cause) => return Err(cause),
    };
    let stage_to_searchable_ms = ingest_start.elapsed().as_secs_f64() * 1000.0;
    let mut no_sampler = None;
    let verified = (|| -> Result<_> {
        let covered = semantic
            .as_ref()
            .map(|semantic| {
                wait_semantic_covered_view(&client, &published, semantic, input.query_token)
            })
            .transpose()?;
        let inventory_view = if let Some((view, _)) = &covered {
            let selected = client.read_view(
                ViewSelection::Exact(*view),
                &RequestBudgetV1::for_duration(SDK_TIMEOUT),
            )?;
            anyhow::ensure!(
                selected.source == published.source && selected.profile == published.profile,
                "Native inventory moved to a foreign SourceCut or profile"
            );
            selected
        } else {
            published.clone()
        };
        verify_corpus_inventory(&client, &inventory_view, &files, &refs)?;
        Ok((covered, inventory_view.identity))
    })();
    let (covered, inventory_view) = match verified {
        Ok(value) => value,
        Err(cause) => {
            return Err(match first.stop(&mut no_sampler) {
                Ok(()) => cause,
                Err(drain) => cause.context(format!(
                    "Native daemon drain after inventory or coverage refusal: {drain:#}"
                )),
            });
        }
    };
    first.stop(&mut no_sampler)?;
    if let Some(semantic) = &semantic {
        semantic.verify_config()?;
    }
    let reopen_at = Instant::now();
    let reopened = NativeDaemon::start(
        &executable,
        &config,
        &socket,
        reopen_trace.as_deref(),
        input.trace_max_output_bytes.unwrap_or(0),
        &input.output_root.join("reopen.stderr"),
    )?;
    if let Some(path) = &reopen_trace {
        writeln!(
            std::io::stderr().lock(),
            "native_corpus reopen Record trace={}",
            path.display()
        )?;
    }
    let reopen_ms = reopen_at.elapsed().as_secs_f64() * 1000.0;
    let capture_view = covered.as_ref().map_or(full_view, |(view, _)| *view);
    let replay = (|| -> Result<_> {
        let client = NativeUdsClient::new(socket);
        let latest = client.read_view(
            ViewSelection::Latest {
                workspace: workspace(),
                epoch: 1,
            },
            &RequestBudgetV1::for_duration(SDK_TIMEOUT),
        )?;
        let reopened = if semantic.is_none() {
            anyhow::ensure!(
                latest == published,
                "reopened Native head or SourceCut differs from full ACK"
            );
            latest
        } else {
            let selected = client.read_view(
                ViewSelection::Exact(capture_view),
                &RequestBudgetV1::for_duration(SDK_TIMEOUT),
            )?;
            anyhow::ensure!(
                selected.source == published.source
                    && selected.profile == published.profile
                    && latest.source == published.source,
                "reopened Native covered view lost the published SourceCut/profile"
            );
            selected
        };
        let reopen_search = query(
            &client,
            capture_view,
            input.query_token,
            &needle_source,
            &files,
            &refs,
        )?;
        verify_corpus_inventory(&client, &reopened, &files, &refs)?;
        let reopen_semantic = semantic
            .as_ref()
            .map(|semantic| {
                let result = client.search_semantic(
                    ViewSelection::Exact(capture_view),
                    semantic.instance.instance,
                    SemanticQueryRequest {
                        query_text: input.query_token.to_owned(),
                        constraints: QueryConstraintSetV1::unconstrained(),
                        generation: None,
                        generation_selector: None,
                        lexical_scope: None,
                        top_k: 1,
                    },
                    &RequestBudgetV1::for_duration(SDK_TIMEOUT),
                )?;
                anyhow::ensure!(
                    matches!(result.coverage.status, CoverageStatus::Complete)
                        && result.coverage.covered == Some(result.coverage.desired)
                        && result.view == capture_view
                        && !result.hits.is_empty(),
                    "reopened Native Semantic coverage is not complete"
                );
                Ok::<Value, anyhow::Error>(json!({
                    "coverage": result.coverage,
                    "semantic_hits": result.hits.len(),
                }))
            })
            .transpose()?;
        let capture_catalog = semantic
            .as_ref()
            .map(|_| {
                client
                    .read_view(
                        ViewSelection::Exact(capture_view),
                        &RequestBudgetV1::for_duration(SDK_TIMEOUT),
                    )
                    .map_err(anyhow::Error::from)
            })
            .transpose()?;
        Ok((reopen_search, reopen_semantic, capture_catalog))
    })();
    let stopped = reopened.stop(&mut no_sampler);
    let (reopen_search, reopen_semantic, capture_catalog) = match (replay, stopped) {
        (Ok(value), Ok(())) => value,
        (Err(cause), Ok(())) => return Err(cause),
        (Ok(_), Err(drain)) => return Err(drain),
        (Err(cause), Err(drain)) => {
            return Err(cause.context(format!(
                "Native daemon drain after reopen refusal: {drain:#}"
            )));
        }
    };
    if let Some(semantic) = &semantic {
        semantic.verify_config()?;
    }
    let record_trace = input
        .trace_max_output_bytes
        .map(|cap| -> Result<Value> {
            let first = first_trace
                .as_deref()
                .context("first Native Record trace is missing")?;
            let reopen = reopen_trace
                .as_deref()
                .context("reopened Native Record trace is missing")?;
            Ok(json!({
                "max_output_bytes": cap,
                "first": first,
                "first_sha256": trace_sha256(first, cap)?,
                "reopen": reopen,
                "reopen_sha256": trace_sha256(reopen, cap)?,
                "verification": "NOT_RUN",
            }))
        })
        .transpose()?;
    let mut result = json!({
        "status":"VERIFIED", "scope":"Native SDK FileMap, literal and text Core index; no Semantic or Hybrid claim",
        "repository_commit":input.repository_commit,"manifest_sha256":manifest_digest,
        "source_root":input.source_root,"file_count":files.len(),"source_bytes":source_bytes,
        "daemon_sha256":executable.sha256(),"inventory_max_files":30_000,
        "input_binding_ms":input_binding_ms,"daemon_boot_ms":daemon_boot_ms,"workspace_setup_ms":workspace_setup_ms,
        "stage_sources_ms":stage_ms,"mutation_stage_ms":mutation_stage_ms,"submit_to_published_ms":submit_to_published_ms,
        "stage_to_searchable_ms":stage_to_searchable_ms,"search":search,
        "reopen_ms":reopen_ms,"reopen_search":reopen_search,
        "published_inventory": {"file_count": files.len(), "view": inventory_view, "source_cut": published.source},
        "source_bytes_sha256": source_bytes_sha256,
        "semantic_hybrid_status":"NOT_RUN",
        "record_trace":record_trace,
    });
    if input.text_layout != NativeCorpusTextLayout::TreeV1 {
        result["text_layout"] = json!(input.text_layout.config_name());
        result["text_policy"] = json!(text_policy);
        result["text_format"] = json!(text_format);
    }
    if let Some(semantic) = &semantic {
        let (covered_view, first_semantic) =
            covered.context("Native Semantic coverage result absent")?;
        result["scope"] = json!(
            "Native SDK source/Text/File and actual configured Semantic coverage; Hybrid ranking remains a separate capture"
        );
        result["semantic_hybrid_status"] = json!("SEMANTIC_COVERED_HYBRID_NOT_RUN");
        result["source_full_view"] = json!(full_view);
        result["capture_view"] = json!(covered_view);
        result["semantic_instance"] = json!(semantic.instance.instance);
        result["text_instance"] = json!(text_spec().instance);
        result["file_instance"] = json!(file_spec().instance);
        result["semantic_policy"] = json!(semantic.instance.policy);
        result["semantic_input_kind"] = json!(semantic.input_kind);
        result["semantic_max_utf8_bytes"] = json!(semantic.max_utf8_bytes);
        result["semantic_max_vectors"] = json!(semantic.max_vectors);
        result["capture_catalog"] =
            json!(capture_catalog.context("Native capture CatalogView absent")?);
        result["semantic_coverage"] = first_semantic;
        result["reopen_semantic"] = reopen_semantic.context("reopened Semantic result absent")?;
        result["source_universe_sha256"] = json!(semantic.source_universe_sha256);
        result["source_binding_sha256"] = json!(semantic.source_binding_sha256);
        result["source_binding_status"] =
            json!("PROVIDED_DIGESTS_REQUIRE_INDEPENDENT_EVALUATOR_VALIDATION");
        result["native_config_sha256"] = json!(semantic.config_sha256);
        result["native_config_path"] = json!(semantic.config);
        result["native_socket"] = json!(semantic.socket);
        result["native_state_root"] = json!(root);
    }
    fs::write(
        input.output_root.join("result.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpus_manifest_preserves_closed_fields() -> Result<()> {
        let manifest: Manifest = serde_json::from_str(
            r#"{"repository_commit":"rev","files":[{"path":"a.rs","file_sha256":"digest"}]}"#,
        )?;
        assert_eq!(manifest.repository_commit, "rev");
        assert_eq!(manifest.files[0].path, "a.rs");
        assert_eq!(manifest.files[0].file_sha256, "digest");
        for input in [
            r#"{"repository_commit":"rev","files":[],"unknown":true}"#,
            r#"{"repository_commit":"rev","files":[],"files":[]}"#,
            r#"{"repository_commit":"rev","files":[{"path":"a.rs","file_sha256":"d","extra":0}]}"#,
            r#"{"repository_commit":"rev","files":[{"path":"a.rs"}]}"#,
        ] {
            assert!(serde_json::from_str::<Manifest>(input).is_err(), "{input}");
        }
        Ok(())
    }

    #[test]
    fn text_layout_selectors_bind_distinct_policy_and_format() -> Result<()> {
        let tree = NativeCorpusTextLayout::TreeV1.text_instance();
        let full = NativeCorpusTextLayout::SegmentedFullV1.text_instance();
        let layered = NativeCorpusTextLayout::SegmentedLayeredV2.text_instance();
        assert_eq!(tree.format, StorageFormatId([75; 16]));
        assert_eq!(full.format, StorageFormatId([76; 16]));
        assert_eq!(layered.format, StorageFormatId([77; 16]));
        assert_ne!(tree.policy, full.policy);
        assert_ne!(tree.policy, layered.policy);
        assert_ne!(full.policy, layered.policy);
        assert_eq!(
            NativeCorpusTextLayout::SegmentedLayeredV2.config_name(),
            "segmented-layered-v2"
        );
        let workload = NativeForegroundWorkload {
            limits: FIXED_FOREGROUND_WORK_LIMITS,
            mode: NativeWorkloadMode::Fixed,
        };
        let tree_config = native_config(Path::new("/state"), Path::new("/index.sock"), workload);
        let mut layered_config = tree_config.clone();
        NativeCorpusTextLayout::SegmentedLayeredV2.configure(&mut layered_config);
        NativeCorpusTextLayout::SegmentedLayeredV2.verify_external_config(&layered_config)?;
        assert!(
            NativeCorpusTextLayout::SegmentedLayeredV2
                .verify_external_config(&tree_config)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn native_corpus_file_witness_rejects_wrong_owner_ref_or_body() -> Result<()> {
        let source = SourceInput {
            path: "a.go".into(),
            bytes: b"abc".to_vec(),
            text: SourceTextAdmission::Utf8 {
                policy: Digest([31; 32]),
            },
            language: None,
        };
        let reference = ObjectRef(Digest([11; 32]));
        let body = ObjectRef(Digest([
            0xe5, 0x32, 0xac, 0x9d, 0x7d, 0xb7, 0x75, 0x92, 0xe8, 0xa1, 0x9c, 0x2a, 0xa4, 0x18,
            0xf2, 0x79, 0x55, 0x65, 0xd5, 0x15, 0x99, 0x14, 0x45, 0xfb, 0xd5, 0x0f, 0x40, 0x1b,
            0x30, 0x0d, 0x2c, 0x24,
        ]));
        let entry = NativeFilePathEntry {
            owner: owner(0)?,
            path: source.path.clone(),
            source: reference,
            bytes: body,
            byte_len: 3,
        };
        verify_corpus_file(&entry, &source, 0, reference)?;
        for changed in [
            NativeFilePathEntry {
                owner: owner(1)?,
                ..entry.clone()
            },
            NativeFilePathEntry {
                source: ObjectRef(Digest([12; 32])),
                ..entry.clone()
            },
            NativeFilePathEntry {
                bytes: ObjectRef(Digest([13; 32])),
                ..entry.clone()
            },
            NativeFilePathEntry {
                byte_len: 4,
                ..entry.clone()
            },
            NativeFilePathEntry {
                path: "b.go".into(),
                ..entry.clone()
            },
        ] {
            anyhow::ensure!(verify_corpus_file(&changed, &source, 0, reference).is_err());
        }
        Ok(())
    }

    #[test]
    fn native_corpus_search_rejects_the_right_path_with_a_wrong_source() -> Result<()> {
        use quanta_index_contract::FiniteScore;
        use quanta_index_contract::index::SourceRecord;
        use quanta_index_contract::native_protocol::{
            NativeLiteralHit, NativeTextCoverage, NativeTextHit,
        };

        let view = ViewRef {
            workspace: workspace(),
            epoch: 1,
            sequence: 2,
            digest: Digest([42; 32]),
        };
        let (bytes, byte_len) = corpus_body_ref(b"uniqueCorpusNeedle")?;
        let expected = NativeFilePathEntry {
            owner: owner(0)?,
            path: "src/a.go".into(),
            source: ObjectRef(Digest([11; 32])),
            bytes,
            byte_len,
        };
        let source = |path: &str, bytes: &[u8]| SourceInput {
            path: path.into(),
            bytes: bytes.to_vec(),
            text: SourceTextAdmission::Utf8 {
                policy: CORPUS_TEXT_ADMISSION_POLICY,
            },
            language: None,
        };
        let files = [
            source("src/a.go", b"uniqueCorpusNeedle"),
            source("src/a.go.backup", b"backup"),
            source("src/a.go.old", b"older"),
        ];
        let refs = [
            expected.source,
            ObjectRef(Digest([21; 32])),
            ObjectRef(Digest([22; 32])),
        ];
        let (backup_bytes, backup_len) = corpus_body_ref(b"backup")?;
        let backup = NativeFilePathEntry {
            owner: owner(1)?,
            path: files[1].path.clone(),
            source: refs[1],
            bytes: backup_bytes,
            byte_len: backup_len,
        };
        let mut paths = NativePathPage {
            view,
            entries: vec![expected.clone()],
            has_more: false,
        };
        verify_corpus_path_prefix(&paths, view, &expected, &files[..1], &refs[..1])?;
        paths.entries.push(backup.clone());
        assert!(
            verify_corpus_path_prefix(&paths, view, &expected, &files[..1], &refs[..1]).is_err()
        );
        assert!(paths.entries.pop().is_some());
        paths.has_more = true;
        assert!(
            verify_corpus_path_prefix(&paths, view, &expected, &files[..1], &refs[..1]).is_err()
        );
        paths.entries.push(backup.clone());
        paths.has_more = false;
        verify_corpus_path_prefix(&paths, view, &expected, &files[..2], &refs[..2])?;
        paths.has_more = true;
        verify_corpus_path_prefix(&paths, view, &expected, &files, &refs)?;
        assert!(paths.entries.pop().is_some());
        assert!(verify_corpus_path_prefix(&paths, view, &expected, &files, &refs).is_err());
        paths.entries.push(backup);
        paths.has_more = false;
        assert!(verify_corpus_path_prefix(&paths, view, &expected, &files, &refs).is_err());
        let mut literal = NativeLiteralPage {
            view,
            hits: vec![NativeLiteralHit {
                owner: expected.owner,
                record: SourceRecord {
                    path: expected.path.clone(),
                    bytes,
                    byte_len,
                    text: SourceTextAdmission::Utf8 {
                        policy: CORPUS_TEXT_ADMISSION_POLICY,
                    },
                    source_repo_id: None,
                    language: None,
                },
            }],
            after: None,
            has_more: false,
        };
        verify_corpus_literal(&literal, view, &expected)?;
        literal.hits[0].record.bytes = ObjectRef(Digest([12; 32]));
        assert!(verify_corpus_literal(&literal, view, &expected).is_err());

        let mut text = NativeTextResult {
            view,
            instance: text_spec().instance,
            coverage: NativeTextCoverage::CoreRequired,
            artifact: ObjectRef(Digest([13; 32])),
            matched: 1,
            exhaustive: true,
            hits: vec![NativeTextHit {
                owner: expected.owner,
                source: expected.source,
                path: expected.path.clone(),
                score: FiniteScore::new(1.0)?,
            }],
        };
        verify_corpus_text(&text, view, &expected)?;
        text.hits[0].source = ObjectRef(Digest([12; 32]));
        assert!(verify_corpus_text(&text, view, &expected).is_err());
        text.hits[0].source = expected.source;
        text.hits[0].owner = owner(1)?;
        assert!(verify_corpus_text(&text, view, &expected).is_err());
        text.hits[0].owner = expected.owner;
        let duplicate = text.hits[0].clone();
        text.hits.push(duplicate);
        assert!(verify_corpus_text(&text, view, &expected).is_err());
        text.hits[1].path = "src/foreign.go".into();
        text.matched = 2;
        assert!(verify_corpus_text(&text, view, &expected).is_err());
        assert!(text.hits.pop().is_some());
        text.matched = 0;
        assert!(verify_corpus_text(&text, view, &expected).is_err());
        text.matched = 2;
        assert!(verify_corpus_text(&text, view, &expected).is_err());
        Ok(())
    }

    fn digest_hex(value: Digest) -> String {
        value.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn semantic_source_utf8_recipe_keeps_pinned_whole_file_identity() -> Result<()> {
        let (default_recipe, kind) = semantic_recipe_from_config(None, 1024)?;
        let (explicit_recipe, explicit_kind) =
            semantic_recipe_from_config(Some(&json!({"kind":"source_utf8"})), 1024)?;
        anyhow::ensure!(kind == "source_utf8" && explicit_kind == kind);
        anyhow::ensure!(default_recipe == explicit_recipe);
        anyhow::ensure!(default_recipe.chunk_policy.is_none() && default_recipe.max_vectors == 1);
        anyhow::ensure!(
            digest_hex(default_recipe.fingerprint())
                == "7d82b7075f51785fed6abfa1a7ffebdb69f1cb21bb02c021025c7329616001cf",
            "SourceUtf8 recipe identity drifted"
        );
        Ok(())
    }

    #[test]
    fn semantic_file_local_chunks_recipe_binds_policy_and_exact_capacity() -> Result<()> {
        let (recipe, kind) = semantic_recipe_from_config(
            Some(&json!({
                "kind":"file_local_chunks", "max_utf8_bytes":4096, "max_vectors":8,
            })),
            1024,
        )?;
        anyhow::ensure!(kind == "file_local_chunks");
        anyhow::ensure!(
            recipe.chunk_policy
                == Some(Utf8ChunkPolicy {
                    max_utf8_bytes: 4096
                })
        );
        anyhow::ensure!(recipe.max_vectors == 8 && recipe.max_source_bytes == 1024);
        anyhow::ensure!(
            digest_hex(recipe.output_policy)
                == "e13cd19b41a67899982906a865ea1ece2a19c9a7977f469a1a8560bafcedb62a",
            "FileLocalChunks output policy drifted"
        );
        anyhow::ensure!(
            digest_hex(recipe.fingerprint())
                == "7bdb1c69470a882b30ec6bbc81962c6b3f53ee025b76a98b9d72ecde968bfb3c",
            "FileLocalChunks recipe identity drifted"
        );
        Ok(())
    }

    #[test]
    fn semantic_recipe_refuses_wrong_kind_or_overflow_before_daemon() {
        for invalid in [
            json!({"kind":"certified_projection_chunks"}),
            json!({"kind":"source_utf8", "max_vectors":2}),
            json!({"kind":"file_local_chunks", "max_utf8_bytes":0, "max_vectors":8}),
            json!({"kind":"file_local_chunks", "max_utf8_bytes":u64::MAX, "max_vectors":8}),
            json!({"kind":"file_local_chunks", "max_utf8_bytes":4096, "max_vectors":261}),
            json!({"kind":"file_local_chunks", "max_utf8_bytes":4096, "max_vectors":u64::MAX}),
        ] {
            assert!(
                semantic_recipe_from_config(Some(&invalid), 1024).is_err(),
                "accepted {invalid}"
            );
        }
    }

    fn semantic_preflight_input<'a>(
        config: &'a Path,
        digest: &'a str,
        socket: &'a Path,
    ) -> NativeSemanticCorpusInput<'a> {
        NativeSemanticCorpusInput {
            config_path: config,
            config_sha256: digest,
            socket_path: socket,
            instance: [31; 16],
            kind: [32; 16],
            group: [33; 16],
            schema: [34; 16],
            format: [35; 16],
            max_source_bytes: 1024,
            source_universe_sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            source_binding_sha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            wait_seconds: 60,
        }
    }

    #[test]
    fn layered_text_semantic_config_is_bound_before_corpus_side_effects() -> Result<()> {
        let temp = TempDir::new()?;
        let config_path = temp.path().join("native.json");
        let socket = temp.path().join("native.sock");
        let state = temp.path().join("state");
        let workload = NativeForegroundWorkload {
            limits: FIXED_FOREGROUND_WORK_LIMITS,
            mode: NativeWorkloadMode::Fixed,
        };
        let mut config = native_config(&state, &socket, workload);
        config["text"]["layout"] = json!("segmented-layered-v2");
        config["text"]["descriptor"]["format"] = json!(vec![77_u8; 16]);
        config["resources"]["physical"]["inventory"]["max_files"] = json!(30_000);
        for class in ["capacity", "interactive", "enrichment"] {
            config["resources"]["execution"][class]["provider_units"] = json!(1);
        }
        let scope = json!({"workspace": workspace(), "epoch": 1});
        config["semantic"] = json!({
            "provider": {"kind": "local_code", "egress": {"source_content_consent": true}},
            "scopes": [scope.clone()],
            "max_source_bytes": 1024,
            "descriptor": {"kind": vec![32_u8; 16], "schema": vec![34_u8; 16], "format": vec![35_u8; 16]},
        });
        config["owned_work"] = json!({"scopes": [scope]});
        config["read_sessions"] = json!({});
        let input = NativeCorpusInput {
            source_root: temp.path(),
            manifest: temp.path(),
            manifest_sha256: "unused",
            repository_commit: "unused",
            query_path: "a.go",
            query_token: "needle",
            daemon_bin: temp.path(),
            output_root: temp.path(),
            trace_max_output_bytes: None,
            text_layout: NativeCorpusTextLayout::SegmentedLayeredV2,
        };
        let run_until_output_check =
            |config: &Value, input: &NativeCorpusInput<'_>| -> Result<Value> {
                let raw = serde_json::to_vec(config)?;
                fs::write(&config_path, &raw)?;
                let sha = digest(&raw);
                let semantic = semantic_preflight_input(&config_path, &sha, &socket);
                measure_native_corpus_with_semantic(input, &semantic)
            };
        let result = run_until_output_check(&config, &input);
        assert!(
            result
                .is_err_and(|cause| cause.to_string() == "output root must be a new absolute path"),
            "matching Layered and Semantic inputs should reach the output preflight"
        );

        let original = fs::read(&config_path)?;
        let sha = digest(&original);
        let admitted =
            semantic_preflight_input(&config_path, &sha, &socket).preflight(input.text_layout)?;
        let boot_config = temp.path().join("boot.json");
        admitted.write_boot_config(&boot_config)?;
        assert_eq!(fs::read(&boot_config)?, original);
        let equivalent = temp.path().join("equivalent.json");
        fs::rename(&config_path, &equivalent)?;
        std::os::unix::fs::symlink(&equivalent, &config_path)?;
        assert!(admitted.verify_config().is_err());
        assert_eq!(fs::read(&boot_config)?, original);
        fs::remove_file(&config_path)?;
        fs::write(
            &config_path,
            vec![0; usize::try_from(MAX_SEMANTIC_CONFIG_BYTES)? + 1],
        )?;
        assert!(
            admitted
                .verify_config()
                .is_err_and(|cause| { cause.to_string().contains("regular file <=64KiB") })
        );

        for (pointer, changed, expected) in [
            ("/text/layout", json!("tree-v1"), "Text layout"),
            (
                "/text/descriptor/format",
                json!(vec![75_u8; 16]),
                "Text descriptor",
            ),
            (
                "/text/descriptor/schema",
                json!(vec![17_u8; 16]),
                "Text descriptor",
            ),
            (
                "/text/descriptor/kind",
                json!(vec![1_u8; 16]),
                "Text descriptor",
            ),
            (
                "/text/admission_policy",
                json!(vec![17_u8; 32]),
                "Text admission policy",
            ),
        ] {
            let original = std::mem::replace(
                config
                    .pointer_mut(pointer)
                    .context("fixture field missing")?,
                changed,
            );
            assert!(
                run_until_output_check(&config, &input)
                    .is_err_and(|cause| cause.to_string().contains(expected)),
                "mismatched external config passed preflight at {pointer}"
            );
            *config
                .pointer_mut(pointer)
                .context("fixture field missing")? = original;
        }

        let isolated = NativeCorpusInput {
            text_layout: NativeCorpusTextLayout::SegmentedFullV1,
            ..input
        };
        assert!(
            run_until_output_check(&config, &isolated)
                .is_err_and(|cause| cause.to_string().contains("isolated Core profile"))
        );

        config["text"]["descriptor"]["format"] = json!(vec![75_u8; 16]);
        let _layout = config["text"]
            .as_object_mut()
            .context("fixture Text config missing")?
            .remove("layout");
        let tree = NativeCorpusInput {
            text_layout: NativeCorpusTextLayout::TreeV1,
            ..input
        };
        assert!(
            run_until_output_check(&config, &tree)
                .is_err_and(|cause| cause.to_string() == "output root must be a new absolute path")
        );
        assert!(!state.exists() && !socket.exists());
        Ok(())
    }

    #[test]
    fn semantic_preflight_refuses_text_only_config_before_daemon_or_state() -> Result<()> {
        let temp = TempDir::new()?;
        let config = temp.path().join("native.json");
        let socket = temp.path().join("native.sock");
        let bytes = serde_json::to_vec(&json!({
            "version": 1,
            "state_root": temp.path().join("state"),
            "socket_path": socket,
            "semantic": null,
            "owned_work": null,
        }))?;
        fs::write(&config, &bytes)?;
        let sha = digest(&bytes);
        let input = semantic_preflight_input(&config, &sha, &socket);
        anyhow::ensure!(
            input
                .preflight(NativeCorpusTextLayout::TreeV1)
                .is_err_and(|error| error.to_string().contains("local-code provider")),
            "Text-only config entered Semantic corpus publication"
        );
        anyhow::ensure!(
            !temp.path().join("state").exists(),
            "preflight created Native state"
        );
        Ok(())
    }

    #[test]
    fn semantic_preflight_refuses_source_only_without_owned_work() -> Result<()> {
        let temp = TempDir::new()?;
        let config = temp.path().join("native.json");
        let socket = temp.path().join("native.sock");
        let bytes = serde_json::to_vec(&json!({
            "semantic": {
                "provider": {"kind":"local_code", "egress":{"source_content_consent":true}},
                "input":{"kind":"source_utf8"}
            },
            "read_sessions": {},
            "owned_work": null,
        }))?;
        fs::write(&config, &bytes)?;
        let sha = digest(&bytes);
        let input = semantic_preflight_input(&config, &sha, &socket);
        anyhow::ensure!(
            input
                .preflight(NativeCorpusTextLayout::TreeV1)
                .is_err_and(|error| error.to_string().contains("owned-work pump")),
            "source-only Semantic config entered Native publication"
        );
        anyhow::ensure!(!socket.exists(), "preflight bound a Native socket");
        Ok(())
    }

    #[test]
    fn semantic_preflight_refuses_changed_operator_config_before_daemon() -> Result<()> {
        let temp = TempDir::new()?;
        let config = temp.path().join("native.json");
        let socket = temp.path().join("native.sock");
        fs::write(&config, b"{}")?;
        let original = digest(b"{}");
        fs::write(&config, b"{\"changed\":true}")?;
        let input = semantic_preflight_input(&config, &original, &socket);
        anyhow::ensure!(
            input
                .preflight(NativeCorpusTextLayout::TreeV1)
                .is_err_and(|error| error.to_string().contains("SHA-256 differs")),
            "changed operator config entered Native publication"
        );
        Ok(())
    }

    #[test]
    fn exact_manifest_rejects_wrong_digest_and_unlisted_file() -> Result<()> {
        let temp = TempDir::new()?;
        let source = temp.path().join("source");
        fs::create_dir_all(source.join("src"))?;
        fs::write(source.join("src/a.go"), b"uniqueCorpusNeedle")?;
        let manifest = temp.path().join("manifest.json");
        let raw = serde_json::to_vec(&json!({
            "repository_commit":"pinned-commit",
            "files":[{"path":"src/a.go","file_sha256":digest(b"uniqueCorpusNeedle")}],
        }))?;
        fs::write(&manifest, &raw)?;
        let actual_digest = digest(&raw);
        let input = NativeCorpusInput {
            source_root: &source,
            manifest: &manifest,
            manifest_sha256: &actual_digest,
            repository_commit: "pinned-commit",
            query_path: "src/a.go",
            query_token: "uniqueCorpusNeedle",
            daemon_bin: Path::new("/not-used"),
            output_root: Path::new("/not-used"),
            trace_max_output_bytes: None,
            text_layout: NativeCorpusTextLayout::TreeV1,
        };
        anyhow::ensure!(
            bound_corpus(&input, read_corpus_source)?.0.len() == 1,
            "valid manifest did not bind"
        );
        let wrong_digest = "0".repeat(64);
        let wrong = NativeCorpusInput {
            manifest_sha256: &wrong_digest,
            ..input
        };
        anyhow::ensure!(
            bound_corpus(&wrong, read_corpus_source).is_err(),
            "wrong manifest digest accepted"
        );
        let unlisted = source.join("unlisted.go");
        let changed_roster = bound_corpus(&input, |root, path| {
            let content = read_corpus_source(root, path)?;
            fs::write(&unlisted, b"extra")?;
            Ok(content)
        });
        anyhow::ensure!(
            changed_roster.is_err_and(|error| {
                error.to_string() == "source tree differs from manifest file set"
            }),
            "source file added during admission was accepted"
        );
        anyhow::ensure!(
            bound_corpus(&input, read_corpus_source).is_err(),
            "unlisted source file accepted"
        );
        let foreign = source.join("src/b.go");
        fs::remove_file(unlisted)?;
        for (body, accepted) in [
            ("prefixUniqueCorpusNeedle", true),
            ("UNIQUECORPUSNEEDLE", false),
        ] {
            fs::write(&foreign, body)?;
            let raw = serde_json::to_vec(&json!({
                "repository_commit":"pinned-commit",
                "files":[
                    {"path":"src/a.go","file_sha256":digest(b"uniqueCorpusNeedle")},
                    {"path":"src/b.go","file_sha256":digest(body.as_bytes())},
                ],
            }))?;
            fs::write(&manifest, &raw)?;
            let manifest_sha256 = digest(&raw);
            let changed = NativeCorpusInput {
                manifest_sha256: &manifest_sha256,
                ..input
            };
            let result = bound_corpus(&changed, read_corpus_source);
            if accepted {
                anyhow::ensure!(result?.0.len() == 2, "substring is not a second Text term");
            } else {
                anyhow::ensure!(
                    result.is_err_and(|error| {
                        error.to_string()
                            == "query token must match Native Text in exactly the declared source file"
                    }),
                    "a second folded Text match passed corpus admission"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn exact_corpus_refuses_aliases_and_special_inputs_before_output() -> Result<()> {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new()?;
        let source = temp.path().join("source");
        let outside = temp.path().join("outside");
        fs::create_dir(&source)?;
        fs::create_dir(&outside)?;
        fs::write(outside.join("a.go"), b"uniqueCorpusNeedle")?;
        symlink(&outside, source.join("src"))?;
        symlink(outside.join("a.go"), source.join("leaf.go"))?;
        let root = fs::File::open(&source)?;
        anyhow::ensure!(
            read_corpus_source(&root, Path::new("src/a.go")).is_err(),
            "manifest path followed a directory alias"
        );
        anyhow::ensure!(
            read_corpus_source(&root, Path::new("leaf.go")).is_err(),
            "manifest path followed a file alias"
        );
        anyhow::ensure!(
            actual_paths(&root).is_err(),
            "roster followed a directory alias"
        );

        let fifo = source.join("input.pipe");
        nix::unistd::mkfifo(&fifo, Mode::S_IRUSR | Mode::S_IWUSR)?;
        anyhow::ensure!(
            read_corpus_source(&root, Path::new("input.pipe"))
                .is_err_and(|error| error.to_string().contains("not a regular file")),
            "non-regular source entered corpus input"
        );

        let output = temp.path().join("output");
        let manifest_sha256 = "0".repeat(64);
        let input = NativeCorpusInput {
            source_root: &source,
            manifest: &fifo,
            manifest_sha256: &manifest_sha256,
            repository_commit: "pinned-commit",
            query_path: "src/a.go",
            query_token: "uniqueCorpusNeedle",
            daemon_bin: Path::new("/not-used"),
            output_root: &output,
            trace_max_output_bytes: None,
            text_layout: NativeCorpusTextLayout::TreeV1,
        };
        anyhow::ensure!(
            measure_native_corpus_inner(&input, None)
                .is_err_and(|error| error.to_string().contains("not a regular file")),
            "non-regular manifest entered corpus input"
        );
        anyhow::ensure!(!output.exists(), "invalid input created the output root");
        Ok(())
    }
}
