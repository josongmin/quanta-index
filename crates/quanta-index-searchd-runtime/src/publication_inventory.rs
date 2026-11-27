//! Fail-closed boot inventory and shared native device-number normalization.
//!
//! This records logical file lengths, not allocated blocks or free-space reserve.
//! The caller must hold the state-root lease and run this before opening writers.
//! The opened root is authenticated against the directory and lock-file FDs
//! retained by that lease; a canonical pathname alone is not its identity.
//! The resulting capacity is a logical file-length authority. Installing it
//! still requires the shared estimator and all controlled writer bindings.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::fd::AsFd as _;
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use quanta_index_contract::SearchPlaneErrorCodeV2;
use quanta_index_core::publication_capacity::{
    InodeKey, PublicationCapacity, PublicationCapacityLedger,
};
use quanta_index_core::{CoreError, RequestBudgetV1};
use quanta_index_searchd::app::runtime::StateRootLease;
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat};

pub(crate) use crate::publication_file_capacity::{checked_device_id, link_count_u64};

#[path = "publication_inventory/admitted.rs"]
mod admitted;
pub(crate) use admitted::AdmittedBootInventoryV1;
use admitted::{InventoryControl, ScanFile};

/// All ceilings are supplied by the service configuration; no implicit scan
/// or publication capacity is inferred from observed usage.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_field_names,
    reason = "public limit fields deliberately name each configured maximum"
)]
pub struct PublicationBootInventoryLimits {
    pub max_bytes: u64,
    pub max_files: u64,
    pub max_pending: u64,
    pub max_entries: u64,
    pub max_depth: u32,
    pub max_pending_frames: u32,
}

impl<'de> serde::Deserialize<'de> for PublicationBootInventoryLimits {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};

        const FIELDS: &[&str] = &[
            "max_bytes",
            "max_files",
            "max_pending",
            "max_entries",
            "max_depth",
            "max_pending_frames",
        ];

        struct Field;
        impl<'de> DeserializeSeed<'de> for Field {
            type Value = &'static str;

            fn deserialize<D: serde::Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> Result<Self::Value, D::Error> {
                deserializer.deserialize_identifier(self)
            }
        }

        impl Visitor<'_> for Field {
            type Value = &'static str;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("field identifier")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                FIELDS
                    .iter()
                    .copied()
                    .find(|name| *name == value)
                    .ok_or_else(|| E::unknown_field(value, FIELDS))
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
                self.visit_str(&String::from_utf8_lossy(value))
            }

            fn visit_u64<E: de::Error>(self, index: u64) -> Result<Self::Value, E> {
                usize::try_from(index)
                    .ok()
                    .and_then(|index| FIELDS.get(index).copied())
                    .ok_or_else(|| {
                        E::invalid_value(de::Unexpected::Unsigned(index), &"field index 0 <= i < 6")
                    })
            }
        }

        struct Limits;

        fn read_field<'de, M, T>(
            map: &mut M,
            slot: &mut Option<T>,
            field: &'static str,
        ) -> Result<(), M::Error>
        where
            M: MapAccess<'de>,
            T: serde::Deserialize<'de>,
        {
            if slot.is_some() {
                return Err(de::Error::duplicate_field(field));
            }
            *slot = Some(map.next_value()?);
            Ok(())
        }

        fn read_element<'de, S, T>(sequence: &mut S, index: usize) -> Result<T, S::Error>
        where
            S: SeqAccess<'de>,
            T: serde::Deserialize<'de>,
        {
            sequence.next_element()?.ok_or_else(|| {
                de::Error::invalid_length(
                    index,
                    &"struct PublicationBootInventoryLimits with 6 elements",
                )
            })
        }

        impl<'de> Visitor<'de> for Limits {
            type Value = PublicationBootInventoryLimits;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("struct PublicationBootInventoryLimits")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let (mut max_bytes, mut max_files, mut max_pending, mut max_entries) =
                    (None, None, None, None);
                let (mut max_depth, mut max_pending_frames) = (None, None);
                while let Some(field) = map.next_key_seed(Field)? {
                    match field {
                        "max_bytes" => read_field(&mut map, &mut max_bytes, field)?,
                        "max_files" => read_field(&mut map, &mut max_files, field)?,
                        "max_pending" => read_field(&mut map, &mut max_pending, field)?,
                        "max_entries" => read_field(&mut map, &mut max_entries, field)?,
                        "max_depth" => read_field(&mut map, &mut max_depth, field)?,
                        "max_pending_frames" => {
                            read_field(&mut map, &mut max_pending_frames, field)?
                        }
                        _ => return Err(de::Error::unknown_field(field, FIELDS)),
                    }
                }
                Ok(PublicationBootInventoryLimits {
                    max_bytes: max_bytes.ok_or_else(|| de::Error::missing_field("max_bytes"))?,
                    max_files: max_files.ok_or_else(|| de::Error::missing_field("max_files"))?,
                    max_pending: max_pending
                        .ok_or_else(|| de::Error::missing_field("max_pending"))?,
                    max_entries: max_entries
                        .ok_or_else(|| de::Error::missing_field("max_entries"))?,
                    max_depth: max_depth.ok_or_else(|| de::Error::missing_field("max_depth"))?,
                    max_pending_frames: max_pending_frames
                        .ok_or_else(|| de::Error::missing_field("max_pending_frames"))?,
                })
            }

            fn visit_seq<S: SeqAccess<'de>>(
                self,
                mut sequence: S,
            ) -> Result<Self::Value, S::Error> {
                Ok(PublicationBootInventoryLimits {
                    max_bytes: read_element(&mut sequence, 0)?,
                    max_files: read_element(&mut sequence, 1)?,
                    max_pending: read_element(&mut sequence, 2)?,
                    max_entries: read_element(&mut sequence, 3)?,
                    max_depth: read_element(&mut sequence, 4)?,
                    max_pending_frames: read_element(&mut sequence, 5)?,
                })
            }
        }

        deserializer.deserialize_struct("PublicationBootInventoryLimits", FIELDS, Limits)
    }
}

struct Frame<G> {
    directory: PendingDirectory<G>,
    path: PathBuf,
    depth: usize,
    _memory: G,
}

enum PendingDirectory<G> {
    Root(ScanFile),
    Child {
        parent: Rc<OpenDirectory<G>>,
        expected: InodeKey,
    },
}

struct OpenDirectory<G> {
    scan: ScanFile,
    _memory: G,
}

impl<G> PendingDirectory<G> {
    fn open<C: InventoryControl<Memory = G>>(
        self,
        path: &Path,
        stock_catalog: Option<&StockCatalogNames>,
        control: &mut C,
    ) -> Result<ScanFile, C::Error> {
        let (parent, expected) = match self {
            Self::Root(root) => return Ok(root),
            Self::Child { parent, expected } => (parent, expected),
        };
        let name = path
            .file_name()
            .ok_or_else(|| inventory_error("pending directory has no entry name"))?;
        let parent = parent.scan.file()?;
        let directory = ScanFile::open(control, || open_child(parent, name, true))?;
        control.charge(2, 0)?;
        let metadata = compare_discovered_entry(
            parent,
            name,
            directory.file()?,
            expected,
            FileType::Directory,
            path,
        )?;
        if stock_catalog.is_some_and(|names| path == names.directory)
            && (metadata.uid() != rustix::process::geteuid().as_raw()
                || metadata.mode() & 0o077 != 0)
        {
            return Err(
                (inventory_error("stock Catalog directory must be private and owned")).into(),
            );
        }
        Ok(directory)
    }
}

struct Observed {
    bytes: u64,
    links: u64,
    aliases: u64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CatalogAccounting {
    AppLedger,
    StockPhysical,
}

struct StockCatalogNames {
    directory: PathBuf,
    main: &'static [u8],
    wal: String,
    shm: String,
    journal: String,
}

impl StockCatalogNames {
    fn new(state_root: &Path) -> Self {
        let main = quanta_index_catalog::CATALOG_FILE_NAME;
        Self {
            directory: quanta_index_catalog::catalog_dir(state_root),
            main: main.as_bytes(),
            wal: format!("{main}-wal"),
            shm: format!("{main}-shm"),
            journal: format!("{main}-journal"),
        }
    }

    fn is_stock_file(&self, parent: &Path, name: &[u8]) -> bool {
        parent == self.directory
            && (name == self.main
                || name == self.wal.as_bytes()
                || name == self.shm.as_bytes()
                || name == self.journal.as_bytes())
    }
}

fn inventory_error(detail: impl std::fmt::Display) -> CoreError {
    CoreError::Storage(format!("publication boot inventory: {detail}"))
}

fn require_listed_inode(listed: Option<u64>, observed: u64) -> Result<(), CoreError> {
    if listed.is_some_and(|inode| inode != observed) {
        return Err(inventory_error(
            "enumerated entry file ID changed before stat",
        ));
    }
    Ok(())
}

fn inventory_capacity(detail: &'static str) -> CoreError {
    CoreError::Typed {
        code: SearchPlaneErrorCodeV2::IngestResourceBudgetExceeded,
        message: format!("publication boot inventory: {detail}"),
    }
}

fn open_child(parent: &File, name: &OsStr, directory: bool) -> Result<File, CoreError> {
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    if directory {
        flags |= OFlags::DIRECTORY;
    }
    openat(parent, Path::new(name), flags, Mode::empty())
        .map(File::from)
        .map_err(|error| {
            inventory_error(format!(
                "open entry {}: {error}",
                name.as_encoded_bytes().escape_ascii()
            ))
        })
}

fn inode(metadata: &std::fs::Metadata) -> InodeKey {
    InodeKey {
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

fn stat_inode(stat: &rustix::fs::Stat) -> Result<InodeKey, CoreError> {
    Ok(InodeKey {
        device: checked_device_id(stat.st_dev)
            .map_err(|error| inventory_error(format!("entry device width: {error}")))?,
        inode: stat.st_ino,
    })
}

fn compare_entry(
    parent: &File,
    name: &OsStr,
    opened: &File,
) -> Result<std::fs::Metadata, CoreError> {
    let before = statat(parent, Path::new(name), AtFlags::SYMLINK_NOFOLLOW).map_err(|error| {
        inventory_error(format!(
            "stat entry {}: {error}",
            name.as_encoded_bytes().escape_ascii()
        ))
    })?;
    let metadata = opened.metadata().map_err(|error| {
        inventory_error(format!(
            "stat opened entry {}: {error}",
            name.as_encoded_bytes().escape_ascii()
        ))
    })?;
    let length = u64::try_from(before.st_size)
        .map_err(|error| inventory_error(format!("entry size width: {error}")))?;
    if stat_inode(&before)? != inode(&metadata)
        || length != metadata.len()
        || link_count_u64(before.st_nlink) != metadata.nlink()
    {
        return Err(inventory_error(format!(
            "entry changed during scan: {}",
            name.as_encoded_bytes().escape_ascii()
        )));
    }
    Ok(metadata)
}

fn compare_discovered_entry(
    parent: &File,
    name: &OsStr,
    opened: &File,
    expected: InodeKey,
    expected_type: FileType,
    path: &Path,
) -> Result<std::fs::Metadata, CoreError> {
    let metadata = compare_entry(parent, name, opened)?;
    let (matches_type, changed) = match expected_type {
        FileType::Directory => (metadata.is_dir(), "directory changed before scan"),
        FileType::RegularFile => (metadata.is_file(), "file changed before accounting"),
        _ => (false, "entry changed after discovery"),
    };
    if inode(&metadata) != expected || !matches_type {
        return Err(inventory_error(format!("{changed}: {}", path.display())));
    }
    Ok(metadata)
}

/// Scan under the held lease and return a sealed ledger only after all paths,
/// alias counts, and ceilings have passed. A failed scan exposes no authority.
pub fn seed_publication_capacity(
    lease: &StateRootLease,
    state_root: &Path,
    limits: PublicationBootInventoryLimits,
    allowed_socket_entries: &[PathBuf],
    budget: &RequestBudgetV1,
) -> Result<PublicationCapacity, CoreError> {
    Ok(seed_with_control(
        lease,
        state_root,
        limits,
        allowed_socket_entries,
        &mut admitted::Ordinary::new(budget),
        CatalogAccounting::AppLedger,
    )?
    .0)
}

/// The stock Catalog's physical files remain under the XFS project quota.
/// Inventory still authenticates their namespace and file identities, but
/// does not seed them into the application's logical publication ledger.
pub fn seed_publication_capacity_stock_catalog(
    lease: &StateRootLease,
    state_root: &Path,
    limits: PublicationBootInventoryLimits,
    allowed_socket_entries: &[PathBuf],
    budget: &RequestBudgetV1,
) -> Result<PublicationCapacity, CoreError> {
    Ok(seed_with_control(
        lease,
        state_root,
        limits,
        allowed_socket_entries,
        &mut admitted::Ordinary::new(budget),
        CatalogAccounting::StockPhysical,
    )?
    .0)
}

/// Same canonical inode census, now funded by the ORIGINAL Control budget.
/// This does not create roots, default limits, a new execution or a Source permit.
pub(crate) fn seed_publication_capacity_admitted_v1(
    registration: &crate::publication_file_capacity::RecoveryReadRootRegistrationV1,
    limits: PublicationBootInventoryLimits,
    allowed_socket_entries: &[PathBuf],
    max_open_handles: usize,
    budget: &mut quanta_index_core::index::WorkBudget,
) -> Result<
    AdmittedBootInventoryV1,
    quanta_index_core::index::existing_file::ExistingFileReadFailureV1,
> {
    let lease = registration.lease()?;
    let state_root = lease.state_root_identity_v1();
    let mut control = admitted::Admitted::new(budget, max_open_handles, registration)?;
    let (capacity, observed_files, observed_entries, max_path_bytes) = seed_with_control(
        lease,
        state_root,
        limits,
        allowed_socket_entries,
        &mut control,
        CatalogAccounting::AppLedger,
    )?;
    Ok(AdmittedBootInventoryV1 {
        capacity,
        observed_files,
        observed_entries,
        max_path_bytes,
        memory: control.memory,
    })
}

/// Recovery variant of stock Catalog inventory, charged to the caller's
/// original Control budget instead of allocating a new independent scan.
pub(crate) fn seed_publication_capacity_admitted_stock_catalog_v1(
    registration: &crate::publication_file_capacity::RecoveryReadRootRegistrationV1,
    limits: PublicationBootInventoryLimits,
    allowed_socket_entries: &[PathBuf],
    max_open_handles: usize,
    budget: &mut quanta_index_core::index::WorkBudget,
) -> Result<
    AdmittedBootInventoryV1,
    quanta_index_core::index::existing_file::ExistingFileReadFailureV1,
> {
    let lease = registration.lease()?;
    let state_root = lease.state_root_identity_v1();
    let mut control = admitted::Admitted::new(budget, max_open_handles, registration)?;
    let (capacity, observed_files, observed_entries, max_path_bytes) = seed_with_control(
        lease,
        state_root,
        limits,
        allowed_socket_entries,
        &mut control,
        CatalogAccounting::StockPhysical,
    )?;
    Ok(AdmittedBootInventoryV1 {
        capacity,
        observed_files,
        observed_entries,
        max_path_bytes,
        memory: control.memory,
    })
}
fn seed_with_control<C: InventoryControl>(
    lease: &StateRootLease,
    state_root: &Path,
    limits: PublicationBootInventoryLimits,
    allowed_socket_entries: &[PathBuf],
    control: &mut C,
    catalog_accounting: CatalogAccounting,
) -> Result<(PublicationCapacity, u64, u64, usize), C::Error> {
    if limits.max_bytes == 0
        || limits.max_files == 0
        || limits.max_pending == 0
        || limits.max_entries == 0
        || limits.max_pending_frames == 0
    {
        return Err((CoreError::InvalidContract(
            "publication boot inventory limits must be positive".into(),
        ))
        .into());
    }
    control.retain(PublicationCapacityLedger::boot_state_allocation_bytes_v1()?)?;
    control.charge(
        u64::try_from(state_root.components().count())
            .map_err(|_| inventory_error("root component width"))?
            .checked_mul(8)
            .and_then(|n| n.checked_add(8))
            .ok_or_else(|| inventory_error("root admission width"))?,
        0,
    )?;
    lease.require_state_root_v1(state_root)?;
    control.checkpoint("publication boot inventory root")?;
    // Borrow the original leased FD, then admit an independently positioned scan FD.
    let root_custody = lease.borrow_root_directory_read_v1()?;
    let root = ScanFile::open(control, || {
        openat(
            root_custody.as_fd(),
            Path::new("."),
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::DIRECTORY,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(|error| {
            inventory_error(format!(
                "open independently positioned leased root: {error}"
            ))
        })
    })?;
    let root_path_memory = control.temporary(
        u64::try_from(state_root.as_os_str().len())
            .map_err(|_| inventory_error("root path width"))?,
    )?;
    let stock_catalog = (catalog_accounting == CatalogAccounting::StockPhysical)
        .then(|| StockCatalogNames::new(state_root));
    let _stock_names_memory = stock_catalog
        .as_ref()
        .map(|names| {
            let bytes = std::mem::size_of::<StockCatalogNames>()
                .checked_add(names.directory.as_os_str().len())
                .and_then(|bytes| bytes.checked_add(names.wal.len()))
                .and_then(|bytes| bytes.checked_add(names.shm.len()))
                .and_then(|bytes| bytes.checked_add(names.journal.len()))
                .ok_or_else(|| inventory_error("stock Catalog names allocation overflow"))?;
            control.temporary(
                u64::try_from(bytes)
                    .map_err(|_| inventory_error("stock Catalog names allocation width"))?,
            )
        })
        .transpose()?;
    let mut stack = Vec::<Frame<C::Memory>>::new();
    admitted::vector_slot(&mut stack, control)?;
    stack.push(Frame {
        directory: PendingDirectory::Root(root),
        path: state_root.to_path_buf(),
        depth: 0,
        _memory: root_path_memory,
    });
    let mut max_path_bytes = state_root.as_os_str().len();
    let mut entries_seen = 0_u64;
    let mut regular = BTreeMap::<InodeKey, Observed>::new();
    let mut used_bytes = 0_u64;
    let mut used_files = 0_u64;
    let directory_layout = std::alloc::Layout::new::<[usize; 2]>()
        .extend(std::alloc::Layout::new::<OpenDirectory<C::Memory>>())
        .map_err(|_| inventory_error("inventory directory allocation overflow"))?
        .0
        .pad_to_align();
    let directory_bytes = u64::try_from(directory_layout.size())
        .map_err(|_| inventory_error("inventory directory allocation width"))?;
    while let Some(frame) = stack.pop() {
        control.checkpoint("publication boot inventory directory")?;
        let directory_memory = control.temporary(directory_bytes)?;
        let directory = Rc::new(OpenDirectory {
            scan: frame
                .directory
                .open(&frame.path, stock_catalog.as_ref(), control)?,
            _memory: directory_memory,
        });
        let parent = directory.scan.file()?;
        admitted::entries(&directory.scan, control, &mut |raw, listed, control| {
            if raw == b"." || raw == b".." {
                return Ok(());
            }
            entries_seen = entries_seen
                .checked_add(1)
                .ok_or_else(|| inventory_error("entry count overflow"))?;
            if entries_seen > limits.max_entries {
                return Err((inventory_error("entry count exceeds configured bound")).into());
            }
            let path_bytes = frame
                .path
                .as_os_str()
                .len()
                .checked_add(raw.len())
                .and_then(|n| n.checked_add(1))
                .ok_or_else(|| inventory_error("inventory path width overflow"))?;
            let entry_memory = control.temporary(
                u64::try_from(
                    path_bytes
                        .checked_mul(2)
                        .and_then(|n| n.checked_add(raw.len()))
                        .ok_or_else(|| inventory_error("inventory entry allocation overflow"))?,
                )
                .map_err(|_| inventory_error("inventory entry allocation width"))?,
            )?;
            let name = OsString::from_vec(raw.to_vec());
            let path = frame.path.join(&name);
            max_path_bytes = max_path_bytes.max(path.as_os_str().len());
            control.charge(
                1,
                u64::try_from(std::mem::size_of::<rustix::fs::Stat>())
                    .map_err(|_| inventory_error("inventory stat width"))?,
            )?;
            let stat = statat(parent, Path::new(&name), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|error| inventory_error(format!("stat {}: {error}", path.display())))?;
            require_listed_inode(listed, stat.st_ino)?;
            if let Some(names) = &stock_catalog {
                if path == names.directory
                    && FileType::from_raw_mode(stat.st_mode) != FileType::Directory
                {
                    return Err(
                        (inventory_error("stock Catalog directory is not a directory")).into(),
                    );
                }
            }
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => {
                    let depth = frame
                        .depth
                        .checked_add(1)
                        .ok_or_else(|| inventory_error("directory depth overflow"))?;
                    if depth
                        > usize::try_from(limits.max_depth)
                            .map_err(|error| inventory_error(format!("depth bound: {error}")))?
                        || stack.len()
                            >= usize::try_from(limits.max_pending_frames)
                                .map_err(|error| inventory_error(format!("frame bound: {error}")))?
                    {
                        return Err((inventory_error(
                            "directory depth or pending frames exceeds bound",
                        ))
                        .into());
                    }
                    let expected = stat_inode(&stat)?;
                    admitted::vector_slot(&mut stack, control)?;
                    // All pending siblings share the pinned parent. Open and
                    // authenticate each child only when it is ready to scan.
                    stack.push(Frame {
                        directory: PendingDirectory::Child {
                            parent: Rc::clone(&directory),
                            expected,
                        },
                        path,
                        depth,
                        _memory: entry_memory,
                    });
                }
                FileType::RegularFile => {
                    let file = ScanFile::open(control, || open_child(parent, &name, false))?;
                    control.charge(2, 0)?;
                    let expected = stat_inode(&stat)?;
                    let metadata = compare_discovered_entry(
                        parent,
                        &name,
                        file.file()?,
                        expected,
                        FileType::RegularFile,
                        &path,
                    )?;
                    if stock_catalog
                        .as_ref()
                        .is_some_and(|names| names.is_stock_file(&frame.path, raw))
                    {
                        if metadata.nlink() != 1
                            || metadata.uid() != rustix::process::geteuid().as_raw()
                            || metadata.mode() & 0o077 != 0
                        {
                            return Err((inventory_error(format!(
                                "stock Catalog input must be a private, owned, single-link regular file: {}",
                                path.display()
                            )))
                            .into());
                        }
                        return Ok(());
                    }
                    let key = expected;
                    if let Some(aliases) = regular.get_mut(&key) {
                        if aliases.bytes != metadata.len() || aliases.links != metadata.nlink() {
                            return Err((inventory_error(format!(
                                "conflicting hardlink width or count: {}",
                                path.display()
                            )))
                            .into());
                        }
                        aliases.aliases = aliases
                            .aliases
                            .checked_add(1)
                            .ok_or_else(|| inventory_error("hardlink alias count overflow"))?;
                    } else {
                        let next_bytes = used_bytes
                            .checked_add(metadata.len())
                            .ok_or_else(|| inventory_capacity("boot byte capacity overflow"))?;
                        if next_bytes > limits.max_bytes {
                            return Err((inventory_capacity("boot byte capacity exceeded")).into());
                        }
                        let next_files = used_files
                            .checked_add(1)
                            .ok_or_else(|| inventory_capacity("boot file capacity overflow"))?;
                        if next_files > limits.max_files {
                            return Err((inventory_capacity("boot file capacity exceeded")).into());
                        }
                        control.scratch(quanta_index_core::publication_capacity::publication_inventory_map_node_bytes_v1::<InodeKey,Observed>()?)?;
                        let _previous = regular.insert(
                            key,
                            Observed {
                                bytes: metadata.len(),
                                links: metadata.nlink(),
                                aliases: 1,
                            },
                        );
                        used_bytes = next_bytes;
                        used_files = next_files;
                    }
                }
                FileType::Socket
                    if allowed_socket_entries
                        .iter()
                        .any(|allowed| allowed.as_path() == path) =>
                {
                    // Socket inodes have no regular-file byte charge. The caller
                    // declares the exact service socket paths, including stale
                    // entries that its socket binder will authenticate/remove.
                }
                FileType::Symlink
                | FileType::Fifo
                | FileType::Socket
                | FileType::CharacterDevice
                | FileType::BlockDevice
                | FileType::Unknown => {
                    return Err((inventory_error(format!(
                        "symlink or unsupported entry type: {}",
                        path.display()
                    )))
                    .into());
                }
            }
            Ok(())
        })?;
    }
    admitted::require_retired(control)?;
    for (key, observed) in &regular {
        if observed.links != observed.aliases {
            return Err((inventory_error(format!(
                "external or changing hardlink count at inode {}:{}: nlink={} root_aliases={}",
                key.device, key.inode, observed.links, observed.aliases
            )))
            .into());
        }
    }
    control.charge(
        u64::try_from(state_root.components().count())
            .map_err(|_| inventory_error("root retirement component width"))?
            .checked_mul(16)
            .and_then(|n| n.checked_add(32))
            .ok_or_else(|| inventory_error("root retirement admission width"))?,
        0,
    )?;
    lease.require_state_root_v1(state_root)?;
    root_custody.require_current_v1()?;
    control.checkpoint("publication boot inventory seal")?;
    let mut ledger =
        PublicationCapacityLedger::new(limits.max_bytes, limits.max_files, limits.max_pending)?;
    for (key, observed) in regular {
        control.retain(PublicationCapacityLedger::boot_inode_allocation_bytes_v1()?)?;
        let _retained = ledger.seed_inode(key, observed.bytes)?;
    }
    let capacity = ledger.seal_boot()?;
    Ok((capacity, used_files, entries_seen, max_path_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Debug;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    use std::time::Duration;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn require(condition: bool, message: impl Into<String>) -> TestResult {
        if condition {
            Ok(())
        } else {
            Err(message.into().into())
        }
    }

    fn require_equal<T: Debug + PartialEq>(actual: &T, expected: &T, label: &str) -> TestResult {
        require(
            actual == expected,
            format!("{label}: expected {expected:?}, got {actual:?}"),
        )
    }

    fn root() -> Result<(tempfile::TempDir, PathBuf, StateRootLease), Box<dyn std::error::Error>> {
        let temporary = tempfile::tempdir()?;
        let state_root = temporary.path().join("state");
        fs::create_dir(&state_root)?;
        fs::set_permissions(&state_root, fs::Permissions::from_mode(0o700))?;
        let lease = StateRootLease::acquire(&state_root)?;
        Ok((temporary, state_root, lease))
    }

    fn limits() -> PublicationBootInventoryLimits {
        PublicationBootInventoryLimits {
            max_bytes: 1024,
            max_files: 16,
            max_pending: 16,
            max_entries: 32,
            max_depth: 4,
            max_pending_frames: 8,
        }
    }

    fn seed(
        lease: &StateRootLease,
        state_root: &Path,
        limits: PublicationBootInventoryLimits,
        budget: &RequestBudgetV1,
    ) -> Result<PublicationCapacity, CoreError> {
        seed_publication_capacity(lease, state_root, limits, &[], budget)
    }

    #[test]
    fn boot_inventory_limits_preserve_closed_map_and_positional_diagnostics() -> TestResult {
        let limits: PublicationBootInventoryLimits = serde_json::from_str("[1,2,3,4,5,6]")?;
        require_equal(&limits.max_depth, &5, "positional depth")?;
        require_equal(&limits.max_pending_frames, &6, "positional frame count")?;
        for (wire, expected) in [
            (
                "[1,2,3,4,5]",
                "invalid length 5, expected struct PublicationBootInventoryLimits with 6 elements",
            ),
            ("[1,2,3,4,5,6,7]", "trailing characters"),
            (
                r#"{"max_bytes":1,"max_bytes":2}"#,
                "duplicate field `max_bytes`",
            ),
            (r#"{"future":1}"#, "unknown field `future`"),
        ] {
            let Err(error) = serde_json::from_str::<PublicationBootInventoryLimits>(wire) else {
                return Err(format!("accepted invalid boot inventory limits: {wire}").into());
            };
            require(
                error.to_string().contains(expected),
                format!("unexpected boot inventory error for {wire}: {error}"),
            )?;
        }
        Ok(())
    }

    #[test]
    fn hardlinks_charge_once_and_zero_length_file_charges_one_slot() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        fs::write(state_root.join("a"), b"four")?;
        fs::hard_link(state_root.join("a"), state_root.join("b"))?;
        fs::write(state_root.join("empty"), b"")?;
        let authority = seed(&lease, &state_root, limits(), &RequestBudgetV1::unbounded())?;
        let usage = authority.snapshot()?;
        require_equal(&usage.used_bytes, &4, "hardlink inventory bytes")?;
        require_equal(&usage.used_files, &3, "hardlink inventory files")?; // lease file, hardlink inode, empty inode
        require_equal(&usage.retained_inodes, &3, "hardlink inventory inodes")?;
        Ok(())
    }

    #[test]
    fn authenticated_root_alias_seeds_the_pinned_directory() -> TestResult {
        let (temporary, state_root, lease) = root()?;
        fs::write(state_root.join("payload"), b"four")?;
        let alias = temporary.path().join("state-alias");
        symlink(&state_root, &alias)?;
        let canonical = seed(&lease, &state_root, limits(), &RequestBudgetV1::unbounded())?;
        let aliased = seed(&lease, &alias, limits(), &RequestBudgetV1::unbounded())?;
        let canonical_usage = canonical.snapshot()?;
        let alias_usage = aliased.snapshot()?;
        require_equal(&alias_usage.used_bytes, &4, "alias inventory bytes")?;
        require_equal(&alias_usage.used_files, &2, "alias inventory file count")?;
        require_equal(
            &alias_usage,
            &canonical_usage,
            "alias inventory matches pinned root",
        )?;
        Ok(())
    }

    #[test]
    fn byte_and_file_capacity_refuse_complete_boot_inventory() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        fs::write(state_root.join("four"), b"four")?;
        fs::write(state_root.join("empty"), b"")?;
        let mut byte_limit = limits();
        byte_limit.max_bytes = 3;
        require(
            seed(
                &lease,
                &state_root,
                byte_limit,
                &RequestBudgetV1::unbounded(),
            )
            .is_err(),
            "byte-limited boot inventory was accepted",
        )?;
        let mut file_limit = limits();
        file_limit.max_files = 2;
        require(
            seed(
                &lease,
                &state_root,
                file_limit,
                &RequestBudgetV1::unbounded(),
            )
            .is_err(),
            "file-limited boot inventory was accepted",
        )?;
        require_equal(
            &fs::read(state_root.join("four"))?,
            &b"four".to_vec(),
            "refused inventory preserved source bytes",
        )?;
        Ok(())
    }

    #[test]
    fn known_oversize_inode_stops_before_later_entry_limit() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        let lease_file =
            state_root.join(quanta_index_searchd::app::state_format::STATE_ROOT_LEASE_FILE_NAME);
        fs::write(lease_file, b"large")?;
        fs::write(state_root.join("other"), b"large")?;
        let mut byte_limit = limits();
        byte_limit.max_bytes = 4;
        byte_limit.max_entries = 1;
        let byte_error = seed(
            &lease,
            &state_root,
            byte_limit,
            &RequestBudgetV1::unbounded(),
        )
        .err()
        .ok_or_else(|| std::io::Error::other("oversize byte inventory unexpectedly succeeded"))?;
        require(
            byte_error
                .to_string()
                .contains("boot byte capacity exceeded"),
            format!(
                "first known oversized inode must refuse before reading a second entry: {byte_error}"
            ),
        )?;

        fs::write(state_root.join("third"), b"large")?;
        let mut file_limit = limits();
        file_limit.max_files = 1;
        file_limit.max_entries = 2;
        let file_error = seed(
            &lease,
            &state_root,
            file_limit,
            &RequestBudgetV1::unbounded(),
        )
        .err()
        .ok_or_else(|| std::io::Error::other("oversize file inventory unexpectedly succeeded"))?;
        require(
            file_error
                .to_string()
                .contains("boot file capacity exceeded"),
            format!("second distinct inode must refuse before reading a third entry: {file_error}"),
        )?;
        Ok(())
    }

    #[test]
    fn symlink_and_external_hardlink_refuse_without_exposing_authority() -> TestResult {
        let (temporary, state_root, lease) = root()?;
        let external = temporary.path().join("external");
        fs::write(&external, b"external")?;
        symlink(&external, state_root.join("link"))?;
        require(
            seed(&lease, &state_root, limits(), &RequestBudgetV1::unbounded()).is_err(),
            "symlink inventory was accepted",
        )?;
        fs::remove_file(state_root.join("link"))?;
        fs::hard_link(&external, state_root.join("alias"))?;
        require(
            seed(&lease, &state_root, limits(), &RequestBudgetV1::unbounded()).is_err(),
            "external hardlink inventory was accepted",
        )?;
        require_equal(
            &fs::read(&external)?,
            &b"external".to_vec(),
            "external source bytes",
        )?;
        Ok(())
    }

    #[test]
    fn pending_directory_refuses_replacement_before_open() -> TestResult {
        let (_temporary, state_root, _lease) = root()?;
        let path = state_root.join("shard");
        fs::create_dir(&path)?;
        let expected = inode(&fs::metadata(&path)?);
        let budget = RequestBudgetV1::unbounded();
        let mut control = admitted::Ordinary::new(&budget);
        let scan = ScanFile::open(&mut control, || {
            File::open(&state_root).map_err(inventory_error)
        })?;
        let pending = PendingDirectory::Child {
            parent: Rc::new(OpenDirectory { scan, _memory: () }),
            expected,
        };
        fs::rename(&path, state_root.join("old-shard"))?;
        fs::create_dir(&path)?;
        require(
            matches!(pending.open(&path, None, &mut control),
                Err(CoreError::Storage(detail)) if detail.contains("directory changed before scan")),
            "inventory accepted a different inode at the queued directory name",
        )?;
        admitted::require_retired(&control)?;
        Ok(())
    }

    #[test]
    fn discovered_regular_file_refuses_replacement_before_accounting() -> TestResult {
        let (_temporary, state_root, _lease) = root()?;
        let path = state_root.join("payload");
        fs::write(&path, b"original")?;
        let parent = File::open(&state_root)?;
        let name = OsStr::new("payload");
        let listed = statat(&parent, Path::new(name), AtFlags::SYMLINK_NOFOLLOW)?;
        let expected = stat_inode(&listed)?;

        fs::rename(&path, state_root.join("old-payload"))?;
        fs::write(&path, b"replacement")?;
        let opened = open_child(&parent, name, false)?;
        require(
            compare_entry(&parent, name, &opened).is_ok(),
            "replacement did not reach the discovered identity check",
        )?;
        require(
            matches!(
                compare_discovered_entry(
                    &parent,
                    name,
                    &opened,
                    expected,
                    FileType::RegularFile,
                    &path,
                ),
                Err(CoreError::Storage(detail)) if detail.contains("file changed before accounting")
            ),
            "inventory accepted a different regular inode at the discovered name",
        )?;
        Ok(())
    }

    #[test]
    fn cancelled_scan_and_entry_depth_frame_bounds_refuse() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        fs::create_dir(state_root.join("left"))?;
        fs::create_dir(state_root.join("right"))?;
        fs::write(state_root.join("left").join("file"), b"payload")?;
        let cancelled = RequestBudgetV1::for_duration(Duration::from_secs(60));
        cancelled.cancel_handle().cancel();
        require(
            seed(&lease, &state_root, limits(), &cancelled).is_err(),
            "cancelled inventory was accepted",
        )?;
        let mut entries = limits();
        entries.max_entries = 1;
        require(
            seed(&lease, &state_root, entries, &RequestBudgetV1::unbounded()).is_err(),
            "entry-bound inventory was accepted",
        )?;
        let mut depth = limits();
        depth.max_depth = 0;
        require(
            seed(&lease, &state_root, depth, &RequestBudgetV1::unbounded()).is_err(),
            "depth-bound inventory was accepted",
        )?;
        let mut frames = limits();
        frames.max_pending_frames = 1;
        require(
            seed(&lease, &state_root, frames, &RequestBudgetV1::unbounded()).is_err(),
            "pending-frame-bound inventory was accepted",
        )?;
        Ok(())
    }

    #[test]
    fn lease_for_different_root_refuses_before_inventory() -> TestResult {
        let (_first_temp, first_root, lease) = root()?;
        let (_second_temp, second_root, _second_lease) = root()?;
        require(
            seed(
                &lease,
                &second_root,
                limits(),
                &RequestBudgetV1::unbounded(),
            )
            .is_err(),
            "foreign root accepted another root's lease",
        )?;
        let authority = seed(&lease, &first_root, limits(), &RequestBudgetV1::unbounded())?;
        require_equal(
            &authority.snapshot()?.used_files,
            &1,
            "leased root file count",
        )?;
        Ok(())
    }

    #[test]
    fn same_path_replaced_root_cannot_seed_a_foreign_inventory() -> TestResult {
        let (temporary, state_root, lease) = root()?;
        let moved = temporary.path().join("moved-state");
        fs::rename(&state_root, &moved)?;
        fs::create_dir(&state_root)?;
        fs::set_permissions(&state_root, fs::Permissions::from_mode(0o700))?;
        fs::write(state_root.join("foreign"), b"replacement")?;
        let error = seed(&lease, &state_root, limits(), &RequestBudgetV1::unbounded())
            .err()
            .ok_or_else(|| std::io::Error::other("replaced root exposed a capacity authority"))?;
        require(
            matches!(error, CoreError::InvalidContract(_)),
            "replaced root did not fail with InvalidContract",
        )?;
        require_equal(
            &fs::read(state_root.join("foreign"))?,
            &b"replacement".to_vec(),
            "replaced root foreign bytes",
        )?;
        require(
            moved
                .join(quanta_index_searchd::app::state_format::STATE_ROOT_LEASE_FILE_NAME)
                .exists(),
            "moved root lost its lease file",
        )?;
        Ok(())
    }

    #[test]
    fn only_declared_service_socket_is_outside_regular_file_charge() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        let socket = state_root.join("ingest.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&socket)?;
        require(
            seed(&lease, &state_root, limits(), &RequestBudgetV1::unbounded()).is_err(),
            "undeclared socket inventory was accepted",
        )?;
        let authority = seed_publication_capacity(
            &lease,
            &state_root,
            limits(),
            &[socket],
            &RequestBudgetV1::unbounded(),
        )?;
        require_equal(
            &authority.snapshot()?.used_files,
            &1,
            "declared socket file count",
        )?;
        Ok(())
    }

    #[test]
    fn stock_catalog_inventory_excludes_only_its_physical_sqlite_files() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        let request = RequestBudgetV1::unbounded();
        let baseline = seed(&lease, &state_root, limits(), &request)?.snapshot()?;
        let catalog = quanta_index_catalog::catalog_dir(&state_root);
        fs::create_dir(&catalog)?;
        fs::set_permissions(&catalog, fs::Permissions::from_mode(0o700))?;
        let main = quanta_index_catalog::CATALOG_FILE_NAME;
        for name in [
            main.to_owned(),
            format!("{main}-wal"),
            format!("{main}-shm"),
            format!("{main}-journal"),
        ] {
            let path = catalog.join(name);
            fs::write(&path, [7_u8; 64])?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
        let other = state_root.join("other");
        fs::create_dir(&other)?;
        fs::write(other.join(main), b"other")?;
        fs::write(catalog.join(format!("{main}-unknown")), b"extra")?;
        let mut exact = limits();
        exact.max_bytes = baseline.used_bytes + 10;
        exact.max_files = baseline.used_files + 2;
        require(
            seed(&lease, &state_root, exact, &request).is_err(),
            "legacy inventory unexpectedly excluded Catalog files",
        )?;
        let usage =
            seed_publication_capacity_stock_catalog(&lease, &state_root, exact, &[], &request)?
                .snapshot()?;
        require_equal(&usage.used_bytes, &exact.max_bytes, "stock ledger bytes")?;
        require_equal(&usage.used_files, &exact.max_files, "stock ledger files")?;
        require_equal(
            &usage.retained_inodes,
            &exact.max_files,
            "stock retained inodes",
        )
    }

    #[test]
    fn stock_catalog_inventory_admits_journal_but_refuses_hardlink() -> TestResult {
        let (_temporary, state_root, lease) = root()?;
        let request = RequestBudgetV1::unbounded();
        let catalog = quanta_index_catalog::catalog_dir(&state_root);
        fs::create_dir(&catalog)?;
        fs::set_permissions(&catalog, fs::Permissions::from_mode(0o700))?;
        let main = catalog.join(quanta_index_catalog::CATALOG_FILE_NAME);
        fs::write(&main, b"main")?;
        fs::set_permissions(&main, fs::Permissions::from_mode(0o600))?;
        let journal = catalog.join(format!(
            "{}-journal",
            quanta_index_catalog::CATALOG_FILE_NAME
        ));
        fs::write(&journal, b"rollback")?;
        fs::set_permissions(&journal, fs::Permissions::from_mode(0o600))?;
        let admitted =
            seed_publication_capacity_stock_catalog(&lease, &state_root, limits(), &[], &request)?
                .snapshot()?;
        require_equal(&admitted.used_files, &1, "journal remains quota-owned")?;
        fs::set_permissions(&journal, fs::Permissions::from_mode(0o644))?;
        require(
            seed_publication_capacity_stock_catalog(&lease, &state_root, limits(), &[], &request)
                .is_err(),
            "stock Catalog accepted a public rollback journal",
        )?;
        fs::remove_file(&journal)?;
        fs::hard_link(&main, state_root.join("catalog-alias"))?;
        require(
            seed_publication_capacity_stock_catalog(&lease, &state_root, limits(), &[], &request)
                .is_err(),
            "stock Catalog excluded a multiply linked file",
        )?;
        Ok(())
    }
}
