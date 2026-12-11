//! Semantic version gate for persisted native claims and registration payloads.
//!
//! A schema version alone cannot distinguish the old execution-base hash from
//! the logical capture hash. This row is checked before Catalog DDL or recovery.

use std::{fs::File, io::Read as _, path::Path};

use quanta_index_contract::{
    SearchPlaneErrorCodeV2,
    index::{
        NATIVE_INDEX_STATE_VERSION, NATIVE_SOURCE_CAPTURE_HASH_DOMAIN,
        NATIVE_SOURCE_CAPTURE_VERSION,
    },
};
use quanta_index_core::CoreError;
use quanta_index_core::index::{IndexError, MemoryLifetime, WorkBudget, WorkUsage};
use rusqlite::{Connection, params, types::ValueRef};

use super::{
    SCHEMA, SCHEMA_OBJECTS, SOURCE_BODY_INCIDENT_OBJECTS, SOURCE_BODY_INCIDENT_SCHEMA,
    VIEW_QUARANTINE_OBJECTS, VIEW_QUARANTINE_SCHEMA, fields_digest, private_product_observation,
    publication_request_custody, registration_codec, source_scrub_progress, source_scrub_roster,
    source_scrub_roster_verification, source_scrub_schedule, source_seal,
    source_stage_replay_receipt,
};
use crate::connection::{PublicSourceCaptureStamp, engine_error};

const DIGEST_DOMAIN: &[u8] = b"qidx.native.capture-format.v1\0";
const QUARANTINE_DIGEST_DOMAIN: &[u8] = b"qidx.native.capture-format.view-quarantine.v1\0";
const QUARANTINE_FANOUT_DOMAIN: &[u8] = b"qidx.native.capture-format.view-quarantine.v2\0";
const INCIDENT_PENDING_DOMAIN: &[u8] = b"qidx.native.capture-format.body-incident.pending.v1\0";
const INCIDENT_COMPLETE_DOMAIN: &[u8] = b"qidx.native.capture-format.body-incident.complete.v1\0";
const INCIDENT_IMPORT_DOMAIN: &[u8] = b"qidx.native.capture-format.body-incident.import.v1\0";
const CUSTODY_STAMP_DOMAIN: &[u8] = b"qidx.native.capture-format.publication-custody.v1\0";
const PRIVATE_PRODUCT_STAMP_DOMAIN: &[u8] = b"qidx.native.capture-format.private-product.v1\0";
const PRIVATE_PRODUCT_VIEW_STAMP_DOMAIN: &[u8] =
    b"qidx.native.capture-format.private-product.view-custody.v1\0";
const PUBLISHED_SOURCE_SEAL_STAMP_DOMAIN: &[u8] =
    b"qidx.native.capture-format.published-source-seal.v1\0";
const PUBLISHED_SOURCE_SCOPE_STAMP_DOMAIN: &[u8] =
    b"qidx.native.capture-format.published-source-scope.v1\0";
const SOURCE_SCOPE_MIGRATION_STAMP_DOMAIN: &[u8] =
    b"qidx.native.capture-format.published-source-scope.migration.v1\0";
const SCOPE_FENCE_SEAL_BACKFILL_DOMAIN: &[u8] =
    b"qidx.native.capture-format.source-scope-fence.seal-backfill.v1\0";
const SCOPE_FENCE_SCOPE_BACKFILL_DOMAIN: &[u8] =
    b"qidx.native.capture-format.source-scope-fence.scope-backfill.v1\0";
const SCOPE_FENCE_HISTORY_BACKFILL_DOMAIN: &[u8] =
    b"qidx.native.capture-format.source-scope-fence.history-backfill.v1\0";
const SCOPE_FENCED_WITHOUT_HISTORY_DOMAIN: &[u8] =
    b"qidx.native.capture-format.source-scope-fence.complete.v1\0";
const SCOPE_FENCED_STAMP_DOMAIN: &[u8] =
    b"qidx.native.capture-format.source-scope-fence.complete.v2\0";
const SOURCE_SCOPE_CURSOR_DOMAIN: &[u8] = b"qidx.native.published-source-scope.cursor.v1\0";
const SCOPE_FENCE_SEAL_CURSOR_DOMAIN: &[u8] = b"qidx.native.source-scope-fence.seal-cursor.v1\0";
const SCOPE_FENCE_SCOPE_CURSOR_DOMAIN: &[u8] = b"qidx.native.source-scope-fence.scope-cursor.v1\0";
const SCOPE_FENCE_HISTORY_CURSOR_DOMAIN: &[u8] =
    b"qidx.native.source-scope-fence.history-cursor.v1\0";
const SOURCE_SCOPE_MIGRATION_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_published_source_scope_migration_v1 (
    singleton INTEGER PRIMARY KEY NOT NULL CHECK(singleton=1),
    last_operation BLOB NOT NULL CHECK(typeof(last_operation)='blob'),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32)
);
";
const SOURCE_SCOPE_MIGRATION_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_published_source_scope_migration_v1",
    "native Published Source scope migration",
)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrivateProductFormat {
    Absent,
    Observation,
    ViewCustody,
    PublishedSourceSeals,
    SourceScopeMigration,
    ScopedSourceSeals,
    ScopeFenceSealBackfill,
    ScopeFenceScopeBackfill,
    ScopeFenceHistoryBackfill,
    FencedSourceScopesWithoutHistory,
    FencedSourceScopes,
}

impl PrivateProductFormat {
    fn has_view_custody(self) -> bool {
        self == Self::ViewCustody || self.has_source_seals()
    }

    fn has_source_seals(self) -> bool {
        self == Self::PublishedSourceSeals || self.has_source_scopes()
    }

    fn has_source_scopes(self) -> bool {
        self.scope_migration_in_progress()
            || matches!(
                self,
                Self::ScopedSourceSeals
                    | Self::FencedSourceScopesWithoutHistory
                    | Self::FencedSourceScopes
            )
    }

    fn scope_migration_in_progress(self) -> bool {
        matches!(
            self,
            Self::SourceScopeMigration
                | Self::ScopeFenceSealBackfill
                | Self::ScopeFenceScopeBackfill
                | Self::ScopeFenceHistoryBackfill
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceSealFormat {
    Absent,
    MigrationRequired,
    Scoped,
}

pub(super) const PROTECTED_SOURCE_VIEW_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_protected_source_view_v1",
    "native protected Source view",
)];
pub(super) const PROTECTED_SOURCE_VIEW_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_protected_source_view_v1 (
    workspace BLOB NOT NULL,
    epoch INTEGER NOT NULL CHECK(epoch >= 0),
    sequence INTEGER NOT NULL CHECK(sequence >= 0),
    repo TEXT NOT NULL,
    revision TEXT NOT NULL,
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    PRIMARY KEY(workspace, epoch, sequence, repo, revision),
    FOREIGN KEY(workspace, epoch, sequence)
        REFERENCES native_view_v1(workspace, epoch, sequence) ON DELETE CASCADE
) WITHOUT ROWID;
";
pub(super) const QUARANTINE_SCHEMA_ABSENT: u8 = 0;
const QUARANTINE_SCHEMA_LEGACY: u8 = 1;
pub(super) const QUARANTINE_SCHEMA_CURRENT: u8 = 2;

struct CaptureStamp {
    root_nonce: [u8; 32],
    row_digest: [u8; 32],
    quarantine_fanout_complete: bool,
    import_legacy_quarantine: bool,
    custody_enabled: bool,
    private_product_format: PrivateProductFormat,
    phase_domain: &'static [u8],
}

pub(super) struct PendingQuarantine {
    root_nonce: [u8; 32],
    pub(super) import_legacy: bool,
    custody_enabled: bool,
    private_product_format: PrivateProductFormat,
}

fn unsupported(path: &Path, detail: &str) -> CoreError {
    CoreError::Typed {
        code: SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
        message: format!(
            "catalog: {} has unsupported native source-capture format ({detail}); use a new state root and rebuild the index",
            path.display()
        ),
    }
}

fn expected_digest(root_nonce: &[u8; 32], has_quarantine: bool) -> Result<Vec<u8>, CoreError> {
    let domain = if has_quarantine {
        QUARANTINE_DIGEST_DOMAIN
    } else {
        DIGEST_DOMAIN
    };
    stamp_digest(root_nonce, domain)
}

fn phase_digest(
    root_nonce: &[u8; 32],
    domain: &[u8],
    custody_enabled: bool,
) -> Result<Vec<u8>, CoreError> {
    let prior = stamp_digest(root_nonce, domain)?;
    if !custody_enabled {
        return Ok(prior);
    }
    fields_digest(CUSTODY_STAMP_DOMAIN, &(domain, prior))
        .map_err(|error| CoreError::Storage(format!("encode publication custody stamp: {error}")))
}

fn selected_digest(
    root_nonce: &[u8; 32],
    domain: &[u8],
    custody_enabled: bool,
    private_product_format: PrivateProductFormat,
) -> Result<Vec<u8>, CoreError> {
    let prior = phase_digest(root_nonce, domain, custody_enabled)?;
    if private_product_format == PrivateProductFormat::Absent {
        return Ok(prior);
    }
    let observation =
        fields_digest(PRIVATE_PRODUCT_STAMP_DOMAIN, &(domain, prior)).map_err(|error| {
            CoreError::Storage(format!("encode private Product format stamp: {error}"))
        })?;
    if private_product_format == PrivateProductFormat::Observation {
        return Ok(observation);
    }
    let view = fields_digest(PRIVATE_PRODUCT_VIEW_STAMP_DOMAIN, &(domain, observation)).map_err(
        |error| {
            CoreError::Storage(format!(
                "encode private Product view custody stamp: {error}"
            ))
        },
    )?;
    if private_product_format == PrivateProductFormat::ViewCustody {
        return Ok(view);
    }
    let sealed =
        fields_digest(PUBLISHED_SOURCE_SEAL_STAMP_DOMAIN, &(domain, view)).map_err(|error| {
            CoreError::Storage(format!("encode Published Source seal stamp: {error}"))
        })?;
    if private_product_format == PrivateProductFormat::PublishedSourceSeals {
        return Ok(sealed);
    }
    let scope_domain = match private_product_format {
        PrivateProductFormat::SourceScopeMigration => SOURCE_SCOPE_MIGRATION_STAMP_DOMAIN,
        PrivateProductFormat::ScopeFenceSealBackfill => SCOPE_FENCE_SEAL_BACKFILL_DOMAIN,
        PrivateProductFormat::ScopeFenceScopeBackfill => SCOPE_FENCE_SCOPE_BACKFILL_DOMAIN,
        PrivateProductFormat::ScopeFenceHistoryBackfill => SCOPE_FENCE_HISTORY_BACKFILL_DOMAIN,
        PrivateProductFormat::FencedSourceScopesWithoutHistory => {
            SCOPE_FENCED_WITHOUT_HISTORY_DOMAIN
        }
        PrivateProductFormat::FencedSourceScopes => SCOPE_FENCED_STAMP_DOMAIN,
        _ => PUBLISHED_SOURCE_SCOPE_STAMP_DOMAIN,
    };
    fields_digest(scope_domain, &(domain, sealed)).map_err(|error| {
        CoreError::Storage(format!("encode Published Source scope stamp: {error}"))
    })
}

fn stamp_digest(root_nonce: &[u8; 32], domain: &[u8]) -> Result<Vec<u8>, CoreError> {
    fields_digest(
        domain,
        &(
            1_i64,
            i64::from(NATIVE_INDEX_STATE_VERSION),
            i64::from(NATIVE_SOURCE_CAPTURE_VERSION),
            NATIVE_SOURCE_CAPTURE_HASH_DOMAIN,
            registration_codec::VERSION,
            root_nonce,
        ),
    )
    .map_err(|error| CoreError::Storage(format!("encode native capture-format stamp: {error}")))
}

/// Return true only when this transaction sees no native namespace at all.
///
/// A generic preexisting Catalog is allowed through this gate; its own fence
/// and schema checks remain authoritative later in the same transaction.
pub(crate) fn preflight_capture_format(
    connection: &Connection,
    path: &Path,
) -> Result<bool, CoreError> {
    let mut query = connection
        .prepare(
            "SELECT type,name,typeof(sql),
                    CASE WHEN typeof(sql)='text' THEN octet_length(sql) END
             FROM sqlite_master
             WHERE (substr(name,1,7)='native_' COLLATE NOCASE
                    OR substr(tbl_name,1,7)='native_' COLLATE NOCASE)
               AND name NOT GLOB 'sqlite_autoindex_*'",
        )
        .map_err(|error| engine_error("inspect native namespace", path, &error))?;
    let mut rows = query
        .query([])
        .map_err(|error| engine_error("inspect native namespace", path, &error))?;
    let mut installed_base = 0usize;
    let mut installed_quarantine = false;
    let mut installed_incidents = false;
    let mut installed_source_stage = 0usize;
    let mut installed_source_scrub = 0usize;
    let mut installed_source_scrub_schedule = false;
    let mut installed_source_scrub_roster = 0usize;
    let mut installed_source_scrub_roster_verification = 0usize;
    let mut installed_source_views = false;
    let mut installed_publication_request_custody = false;
    let mut installed_publication_request_latch = false;
    let mut installed_private_product_observation = false;
    let mut installed_private_product_view_objects = 0;
    let mut installed_source_seals = false;
    let mut installed_source_scopes = false;
    let mut installed_source_scope_migration = false;
    while let Some(row) = rows
        .next()
        .map_err(|error| engine_error("inspect native namespace", path, &error))?
    {
        let kind_value = row
            .get_ref(0)
            .map_err(|error| engine_error("read native object kind", path, &error))?;
        let kind = kind_value
            .as_str()
            .map_err(|_error| unsupported(path, "invalid native object kind"))?;
        let name_value = row
            .get_ref(1)
            .map_err(|error| engine_error("read native object name", path, &error))?;
        let name = name_value
            .as_str()
            .map_err(|_error| unsupported(path, "invalid native object name"))?;
        let is_base = SCHEMA_OBJECTS
            .iter()
            .any(|(expected_kind, expected_name, _)| {
                *expected_kind == kind && *expected_name == name
            });
        let is_quarantine =
            VIEW_QUARANTINE_OBJECTS
                .iter()
                .any(|(expected_kind, expected_name, _)| {
                    *expected_kind == kind && *expected_name == name
                });
        let is_incident =
            SOURCE_BODY_INCIDENT_OBJECTS
                .iter()
                .any(|(expected_kind, expected_name, _)| {
                    *expected_kind == kind && *expected_name == name
                });
        let is_source_stage = source_stage_replay_receipt::is_schema_object(kind, name);
        let is_source_scrub = source_scrub_progress::is_schema_object(kind, name);
        let is_source_scrub_schedule = source_scrub_schedule::is_schema_object(kind, name);
        let is_source_scrub_roster = source_scrub_roster::is_schema_object(kind, name);
        let is_source_scrub_roster_verification =
            source_scrub_roster_verification::is_schema_object(kind, name);
        let is_source_view =
            PROTECTED_SOURCE_VIEW_OBJECTS
                .iter()
                .any(|(expected_kind, expected_name, _)| {
                    *expected_kind == kind && *expected_name == name
                });
        let is_publication_request_custody = publication_request_custody::SCHEMA_OBJECTS
            .iter()
            .any(|(expected_kind, expected_name, _)| {
                *expected_kind == kind && *expected_name == name
            });
        let is_publication_request_latch = publication_request_custody::LATCH_OBJECTS.iter().any(
            |(expected_kind, expected_name, _)| *expected_kind == kind && *expected_name == name,
        );
        let is_private_product_observation = private_product_observation::SCHEMA_OBJECTS
            .iter()
            .any(|(expected_kind, expected_name, _)| {
                *expected_kind == kind && *expected_name == name
            });
        let is_private_product_view_object = private_product_observation::VIEW_CUSTODY_OBJECTS
            .iter()
            .any(|(expected_kind, expected_name, _)| {
                *expected_kind == kind && *expected_name == name
            });
        let is_source_seal =
            source_seal::OBJECTS
                .iter()
                .any(|(expected_kind, expected_name, _)| {
                    *expected_kind == kind && *expected_name == name
                });
        let is_source_scope =
            source_seal::SCOPE_OBJECTS
                .iter()
                .any(|(expected_kind, expected_name, _)| {
                    *expected_kind == kind && *expected_name == name
                });
        let is_source_scope_migration =
            SOURCE_SCOPE_MIGRATION_OBJECTS
                .iter()
                .any(|(expected_kind, expected_name, _)| {
                    *expected_kind == kind && *expected_name == name
                });
        if !is_base
            && !is_quarantine
            && !is_incident
            && !is_source_stage
            && !is_source_scrub
            && !is_source_scrub_schedule
            && !is_source_scrub_roster
            && !is_source_scrub_roster_verification
            && !is_source_view
            && !is_publication_request_custody
            && !is_publication_request_latch
            && !is_private_product_observation
            && !is_private_product_view_object
            && !is_source_seal
            && !is_source_scope
            && !is_source_scope_migration
        {
            return Err(unsupported(path, "unknown native namespace object"));
        }
        // The shared canonical-schema verifier reads sqlite_master.sql into
        // a String. Reject recast definitions larger than this build's entire
        // canonical native schema before that read; all canonical definitions
        // are individually smaller than this conservative byte envelope.
        let sql_type_value = row
            .get_ref(2)
            .map_err(|error| engine_error("read native schema SQL type", path, &error))?;
        let sql_type = sql_type_value
            .as_str()
            .map_err(|_error| unsupported(path, "invalid native schema SQL type"))?;
        let sql_bytes: Option<i64> = row
            .get(3)
            .map_err(|error| engine_error("read native schema SQL byte length", path, &error))?;
        let max_sql_bytes = i64::try_from(
            SCHEMA
                .len()
                .max(VIEW_QUARANTINE_SCHEMA.len())
                .max(SOURCE_BODY_INCIDENT_SCHEMA.len())
                .max(source_stage_replay_receipt::SCHEMA.len())
                .max(source_scrub_progress::SCHEMA.len())
                .max(source_scrub_schedule::SCHEMA.len())
                .max(source_scrub_roster::SCHEMA.len())
                .max(source_scrub_roster::membership_schema_bytes())
                .max(source_scrub_roster_verification::SCHEMA.len())
                .max(PROTECTED_SOURCE_VIEW_SCHEMA.len())
                .max(publication_request_custody::SCHEMA.len())
                .max(publication_request_custody::LATCH_SCHEMA.len())
                .max(private_product_observation::SCHEMA.len())
                .max(private_product_observation::VIEW_CUSTODY_SCHEMA.len())
                .max(source_seal::SCHEMA.len())
                .max(source_seal::SCOPE_SCHEMA.len())
                .max(SOURCE_SCOPE_MIGRATION_SCHEMA.len()),
        )
        .map_err(|error| {
            CoreError::Storage(format!("native schema byte envelope overflow: {error}"))
        })?;
        if sql_type != "text"
            || !matches!(sql_bytes, Some(bytes) if bytes >= 0 && bytes <= max_sql_bytes)
        {
            return Err(unsupported(
                path,
                "native schema SQL exceeds canonical byte envelope",
            ));
        }
        if is_base {
            installed_base = installed_base
                .checked_add(1)
                .ok_or_else(|| CoreError::Storage("native schema count overflow".into()))?;
        }
        installed_quarantine |= is_quarantine;
        installed_incidents |= is_incident;
        installed_source_views |= is_source_view;
        installed_publication_request_custody |= is_publication_request_custody;
        installed_publication_request_latch |= is_publication_request_latch;
        installed_private_product_observation |= is_private_product_observation;
        installed_source_seals |= is_source_seal;
        installed_source_scopes |= is_source_scope;
        installed_source_scope_migration |= is_source_scope_migration;
        if is_private_product_view_object {
            installed_private_product_view_objects += 1;
        }
        installed_source_scrub_schedule |= is_source_scrub_schedule;
        if is_source_scrub_roster {
            installed_source_scrub_roster = installed_source_scrub_roster
                .checked_add(1)
                .ok_or_else(|| CoreError::Storage("native schema count overflow".into()))?;
        }
        if is_source_scrub_roster_verification {
            installed_source_scrub_roster_verification = installed_source_scrub_roster_verification
                .checked_add(1)
                .ok_or_else(|| CoreError::Storage("native schema count overflow".into()))?;
        }
        if is_source_stage {
            installed_source_stage = installed_source_stage
                .checked_add(1)
                .ok_or_else(|| CoreError::Storage("native schema count overflow".into()))?;
        }
        if is_source_scrub {
            installed_source_scrub = installed_source_scrub
                .checked_add(1)
                .ok_or_else(|| CoreError::Storage("native schema count overflow".into()))?;
        }
    }
    drop(rows);
    drop(query);
    if installed_base == 0
        && !installed_quarantine
        && !installed_incidents
        && installed_source_stage == 0
        && installed_source_scrub == 0
        && !installed_source_scrub_schedule
        && installed_source_scrub_roster == 0
        && installed_source_scrub_roster_verification == 0
        && !installed_source_views
        && !installed_publication_request_custody
        && !installed_publication_request_latch
        && !installed_private_product_observation
        && installed_private_product_view_objects == 0
        && !installed_source_seals
        && !installed_source_scopes
        && !installed_source_scope_migration
    {
        return Ok(true);
    }
    if installed_base != SCHEMA_OBJECTS.len() {
        return Err(unsupported(
            path,
            "partial native namespace or missing format table",
        ));
    }
    if !installed_private_product_observation {
        let issued: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM native_counter_v1 WHERE name='product_publisher_sequence'",
                [],
                |row| row.get(0),
            )
            .map_err(|error| {
                engine_error("inspect private Product observation counter", path, &error)
            })?;
        if issued != 0 {
            return Err(unsupported(
                path,
                "issued private Product observation schema is missing",
            ));
        }
    }
    if installed_incidents && !installed_quarantine {
        return Err(unsupported(
            path,
            "partial native Source body incident schema",
        ));
    }
    if installed_source_stage != 0
        && installed_source_stage != source_stage_replay_receipt::schema_object_count()
    {
        return Err(unsupported(
            path,
            "partial native Source stage replay schema",
        ));
    }
    // The canonical verifier below requires the primary progress table and
    // accepts the attempt table only when its definition matches this build.
    // The installed DDL must be checked before even idempotent CREATEs run.
    // Preserve actual SQLite errors; only incompatible DDL is a format refusal.
    verify_native_schema(connection, path)?;
    if installed_quarantine {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            VIEW_QUARANTINE_SCHEMA,
            VIEW_QUARANTINE_OBJECTS,
            |_label| unsupported(path, "native view quarantine schema definition differs"),
        )?;
    }
    if installed_incidents {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            SOURCE_BODY_INCIDENT_SCHEMA,
            SOURCE_BODY_INCIDENT_OBJECTS,
            |_label| {
                unsupported(
                    path,
                    "native Source body incident schema definition differs",
                )
            },
        )?;
    }
    if installed_source_stage != 0 {
        source_stage_replay_receipt::verify_schema_with_refusal(connection, path, |_label| {
            unsupported(path, "native Source stage replay schema definition differs")
        })?;
    }
    if installed_source_scrub != 0 {
        source_scrub_progress::verify_schema_with_refusal(connection, path, |_label| {
            unsupported(
                path,
                "native Source scrub progress schema definition differs",
            )
        })?;
    }
    if installed_source_scrub_schedule {
        source_scrub_schedule::verify_schema_with_refusal(connection, path, |_label| {
            unsupported(
                path,
                "native Source scrub schedule schema definition differs",
            )
        })?;
    }
    if installed_source_scrub_roster != 0 {
        if !source_scrub_roster::supports_schema_object_count(installed_source_scrub_roster)
            || !installed_source_scrub_schedule
        {
            return Err(unsupported(
                path,
                "native Source scrub roster lacks its schedule schema",
            ));
        }
        source_scrub_roster::verify_capture_schema_with_refusal(
            connection,
            path,
            installed_source_scrub_roster,
            |_label| unsupported(path, "native Source scrub roster schema definition differs"),
        )?;
        // Only schedule CAS installs a roster, and it writes the singleton
        // before the roster header. A missing row cannot mean unstarted here.
        let singleton: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM native_source_scrub_schedule_v1 WHERE id=1)",
                [],
                |row| row.get(0),
            )
            .map_err(|error| engine_error("inspect native Source scrub schedule", path, &error))?;
        if !singleton {
            return Err(unsupported(
                path,
                "native Source scrub roster lacks its schedule row",
            ));
        }
    }
    if installed_source_scrub_roster_verification != 0 {
        if !source_scrub_roster::supports_schema_object_count(installed_source_scrub_roster)
            || installed_source_scrub_roster_verification
                != source_scrub_roster_verification::schema_object_count()
        {
            return Err(unsupported(
                path,
                "partial native Source scrub roster verification schema",
            ));
        }
        source_scrub_roster_verification::verify_schema_with_refusal(connection, path, |_label| {
            unsupported(
                path,
                "native Source scrub roster verification schema differs",
            )
        })?;
    }
    if installed_source_views {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            PROTECTED_SOURCE_VIEW_SCHEMA,
            PROTECTED_SOURCE_VIEW_OBJECTS,
            |_| {
                unsupported(
                    path,
                    "native protected Source view schema definition differs",
                )
            },
        )?;
    }
    if installed_publication_request_custody {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            publication_request_custody::SCHEMA,
            publication_request_custody::SCHEMA_OBJECTS,
            |_| unsupported(path, "native publication request custody schema differs"),
        )?;
    }
    if installed_publication_request_latch {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            publication_request_custody::LATCH_SCHEMA,
            publication_request_custody::LATCH_OBJECTS,
            |_| {
                unsupported(
                    path,
                    "native publication request custody latch schema differs",
                )
            },
        )?;
    }
    if installed_private_product_observation {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            private_product_observation::SCHEMA,
            private_product_observation::SCHEMA_OBJECTS,
            |_| unsupported(path, "native private Product observation schema differs"),
        )?;
    }
    let stamp =
        verify_stamp_for_schema(connection, path, installed_quarantine, installed_incidents)?;
    if (stamp.private_product_format != PrivateProductFormat::Absent)
        != installed_private_product_observation
    {
        return Err(unsupported(
            path,
            "private Product schema and capture commitment differ",
        ));
    }
    if stamp.private_product_format != PrivateProductFormat::Absent && !stamp.custody_enabled {
        return Err(unsupported(
            path,
            "private Product format lacks publication custody",
        ));
    }
    let expected_view_objects = if stamp.private_product_format.has_view_custody() {
        private_product_observation::VIEW_CUSTODY_OBJECTS.len()
    } else {
        0
    };
    if installed_private_product_view_objects != expected_view_objects {
        return Err(unsupported(
            path,
            "private Product view schema and capture commitment differ",
        ));
    }
    if expected_view_objects != 0 {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            private_product_observation::VIEW_CUSTODY_SCHEMA,
            private_product_observation::VIEW_CUSTODY_OBJECTS,
            |_| unsupported(path, "native private Product view custody schema differs"),
        )?;
    }
    if installed_source_seals != stamp.private_product_format.has_source_seals() {
        return Err(unsupported(
            path,
            "Published Source seal schema and capture commitment differ",
        ));
    }
    if installed_source_seals {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            source_seal::SCHEMA,
            source_seal::OBJECTS,
            |_| unsupported(path, "native Published Source seal schema differs"),
        )?;
    }
    if installed_source_scopes != stamp.private_product_format.has_source_scopes() {
        return Err(unsupported(
            path,
            "Published Source scope schema and capture commitment differ",
        ));
    }
    if installed_source_scopes {
        verify_source_scope_schema(connection, path)?;
    }
    if installed_source_scope_migration
        != stamp.private_product_format.scope_migration_in_progress()
    {
        return Err(unsupported(
            path,
            "Published Source migration schema and capture commitment differ",
        ));
    }
    if installed_source_scope_migration {
        verify_source_scope_migration_schema(connection, path)?;
        let _cursor = read_scope_migration_cursor(connection, path, &stamp)?;
    }
    if stamp.custody_enabled
        && (!installed_publication_request_custody || !installed_publication_request_latch)
    {
        return Err(unsupported(
            path,
            "committed publication custody schema is missing",
        ));
    }
    if !stamp.custody_enabled && installed_publication_request_latch {
        return Err(unsupported(
            path,
            "publication custody latch lacks root commitment",
        ));
    }
    let _selected = super::boot_record::read_stored(connection)
        .map_err(|error| CoreError::Storage(error.to_string()))?;
    Ok(false)
}

fn verify_native_schema(connection: &Connection, path: &Path) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        SCHEMA,
        SCHEMA_OBJECTS,
        |_label| unsupported(path, "native schema definition differs"),
    )
}

pub(super) fn seed_and_verify(
    connection: &Connection,
    path: &Path,
    native_first_birth: bool,
) -> Result<(), CoreError> {
    if native_first_birth {
        let mut root_nonce = [0; 32];
        File::open("/dev/urandom")
            .and_then(|mut entropy| entropy.read_exact(&mut root_nonce))
            .map_err(|error| CoreError::Storage(format!("issue native root nonce: {error}")))?;
        if root_nonce == [0; 32] {
            return Err(CoreError::Storage(
                "native root entropy returned a zero nonce".into(),
            ));
        }
        let _inserted = connection
            .execute(
                "INSERT INTO native_capture_format_v1
                 (singleton,state_version,capture_version,hash_domain,registration_codec,root_nonce,row_digest)
                 VALUES (1,?1,?2,?3,?4,?5,?6)",
                params![
                    i64::from(NATIVE_INDEX_STATE_VERSION),
                    i64::from(NATIVE_SOURCE_CAPTURE_VERSION),
                    NATIVE_SOURCE_CAPTURE_HASH_DOMAIN,
                    registration_codec::VERSION,
                    root_nonce.as_slice(),
                    expected_digest(&root_nonce, false)?
                ],
            )
            .map_err(|error| engine_error("seed native capture format", path, &error))?;
        return Ok(());
    }
    let has_quarantine = has_quarantine_schema(connection, path)?;
    let has_incidents = has_incident_schema(connection, path)?;
    let _stamp = verify_stamp_for_schema(connection, path, has_quarantine, has_incidents)?;
    if has_quarantine && !has_incidents {
        let _current = ensure_current_quarantine_schema(connection, path)?;
    }
    Ok(())
}

pub(super) fn installed_extensions(
    connection: &Connection,
    path: &Path,
) -> Result<(u8, bool), CoreError> {
    let quarantine = quarantine_schema_state(connection, path)?;
    let source_stage: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            params![source_stage_replay_receipt::OBJECTS[0].1],
            |row| row.get(0),
        )
        .map_err(|error| engine_error("inspect native Source stage replay schema", path, &error))?;
    Ok((quarantine, source_stage))
}

pub(super) fn ensure_current_quarantine_schema(
    connection: &Connection,
    path: &Path,
) -> Result<u8, CoreError> {
    let state = quarantine_schema_state(connection, path)?;
    if state == QUARANTINE_SCHEMA_CURRENT {
        let _stamp = verify_stamp_for_schema(connection, path, true, true)?;
        return Ok(state);
    }
    let (has_quarantine, domain) = if state == QUARANTINE_SCHEMA_LEGACY {
        (true, INCIDENT_IMPORT_DOMAIN)
    } else {
        (false, INCIDENT_COMPLETE_DOMAIN)
    };
    let stamp = verify_stamp_for_schema(connection, path, has_quarantine, false)?;
    if !has_quarantine {
        connection
            .execute_batch(VIEW_QUARANTINE_SCHEMA)
            .map_err(|error| engine_error("create native view quarantine", path, &error))?;
        crate::connection::verify_installed_schema_objects(
            connection,
            path,
            VIEW_QUARANTINE_SCHEMA,
            VIEW_QUARANTINE_OBJECTS,
        )?;
    }
    connection
        .execute_batch(SOURCE_BODY_INCIDENT_SCHEMA)
        .map_err(|error| engine_error("create native Source body incident schema", path, &error))?;
    crate::connection::verify_installed_schema_objects(
        connection,
        path,
        SOURCE_BODY_INCIDENT_SCHEMA,
        SOURCE_BODY_INCIDENT_OBJECTS,
    )?;
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1
             WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    domain,
                    stamp.custody_enabled,
                    stamp.private_product_format,
                )?,
                stamp.row_digest.as_slice()
            ],
        )
        .map_err(|error| engine_error("stamp native quarantine extension", path, &error))?;
    if changed != 1 {
        return Err(unsupported(
            path,
            "capture stamp changed while installing quarantine extension",
        ));
    }
    let _stamp = verify_stamp_for_schema(connection, path, true, true)?;
    Ok(QUARANTINE_SCHEMA_CURRENT)
}

pub(super) fn require_current_quarantine_schema(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    if quarantine_schema_state(connection, path)? != QUARANTINE_SCHEMA_CURRENT {
        return Err(unsupported(
            path,
            "installed quarantine extension is incomplete",
        ));
    }
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        VIEW_QUARANTINE_SCHEMA,
        VIEW_QUARANTINE_OBJECTS,
        |_label| unsupported(path, "native view quarantine schema definition differs"),
    )?;
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        SOURCE_BODY_INCIDENT_SCHEMA,
        SOURCE_BODY_INCIDENT_OBJECTS,
        |_label| {
            unsupported(
                path,
                "native Source body incident schema definition differs",
            )
        },
    )?;
    let _stamp = verify_stamp_for_schema(connection, path, true, true)?;
    Ok(())
}

pub(super) fn verify_stamp(connection: &Connection, path: &Path) -> Result<[u8; 32], CoreError> {
    verify_stamp_with_source_seal_policy(connection, path).map(|(root_nonce, _)| root_nonce)
}

pub(super) fn verify_stamp_with_source_seal_policy(
    connection: &Connection,
    path: &Path,
) -> Result<([u8; 32], bool), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    Ok((
        stamp.root_nonce,
        stamp.private_product_format.has_source_seals(),
    ))
}

/// A public read with no protection witness checks the format before it
/// treats absence as evidence. A scoped cache hit also requires unchanged DDL.
pub(super) fn require_public_source_format(
    catalog: &crate::SqliteCatalog,
    connection: &Connection,
    scoped: bool,
    mut budget: Option<&mut WorkBudget>,
) -> Result<(), IndexError> {
    if scoped && let Some(budget) = budget.as_deref_mut() {
        budget.charge(WorkUsage {
            reads: 2,
            bytes: 64,
            ..WorkUsage::default()
        })?;
    }
    let identity: ([u8; 32], [u8; 32]) = super::cached_query_row(
        connection,
        "SELECT CASE WHEN typeof(root_nonce)='blob' AND length(root_nonce)=32 THEN root_nonce END,
                CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
         FROM native_capture_format_v1
         WHERE singleton=1 AND typeof(singleton)='integer'
           AND state_version=?1 AND typeof(state_version)='integer'
           AND capture_version=?2 AND typeof(capture_version)='integer'
           AND registration_codec=?3 AND typeof(registration_codec)='integer'
           AND hash_domain=?4 AND typeof(hash_domain)='blob'",
        params![
            i64::from(NATIVE_INDEX_STATE_VERSION),
            i64::from(NATIVE_SOURCE_CAPTURE_VERSION),
            registration_codec::VERSION,
            NATIVE_SOURCE_CAPTURE_HASH_DOMAIN,
        ],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|error| super::sql(&error))?;
    let scoped_schema_version = if scoped {
        Some(
            super::cached_query_row(connection, "PRAGMA main.schema_version", [], |row| {
                row.get(0)
            })
            .map_err(|error| super::sql(&error))?,
        )
    } else {
        None
    };
    let observed = PublicSourceCaptureStamp {
        identity,
        scoped_schema_version,
    };
    let mut verified = catalog.public_source_capture.lock().map_err(|_poisoned| {
        IndexError::Storage("native public Source capture stamp lock poisoned".into())
    })?;
    if verified.as_ref() == Some(&observed) {
        return Ok(());
    }
    let _format_memory = if let Some(budget) = budget {
        let bytes = if scoped { 4096 } else { 512 };
        budget.charge(WorkUsage {
            reads: if scoped { 8 } else { 4 },
            bytes,
            ..WorkUsage::default()
        })?;
        if scoped {
            budget.reserve_memory(bytes, MemoryLifetime::Temporary)?
        } else {
            None
        }
    } else {
        None
    };
    let path = &catalog.path;
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)
            .map_err(|error| IndexError::Storage(error.to_string()))?,
        has_incident_schema(connection, path)
            .map_err(|error| IndexError::Storage(error.to_string()))?,
    )
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    let format_matches = if scoped {
        stamp.private_product_format == PrivateProductFormat::FencedSourceScopes
    } else {
        !stamp.private_product_format.has_source_seals()
    };
    if !format_matches {
        return Err(IndexError::SnapshotUnavailable);
    }
    if scoped {
        verify_public_seal_schema(connection, path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
    }
    *verified = Some(observed);
    Ok(())
}

fn verify_public_seal_schema(connection: &Connection, path: &Path) -> Result<(), CoreError> {
    for (schema, objects) in [
        (source_seal::SCHEMA, source_seal::OBJECTS),
        (source_seal::SCOPE_SCHEMA, source_seal::SCOPE_OBJECTS),
    ] {
        // Bound the SQL text before the shared verifier reads and compacts it.
        for &(kind, name, _) in objects {
            let length: Option<i64> = super::cached_query_row(
                connection,
                "SELECT CASE WHEN typeof(sql)='text' THEN octet_length(sql) END
                 FROM sqlite_master WHERE type=?1 AND name=?2",
                params![kind, name],
                |row| row.get(0),
            )
            .map_err(|error| engine_error("size native Published Source schema", path, &error))?;
            if length
                .and_then(|bytes| usize::try_from(bytes).ok())
                .is_none_or(|bytes| bytes > schema.len())
            {
                return Err(unsupported(
                    path,
                    "native Published Source schema exceeds its byte bound",
                ));
            }
        }
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            schema,
            objects,
            |_| {
                unsupported(
                    path,
                    "native Published Source public admission schema differs",
                )
            },
        )?;
    }
    Ok(())
}

pub(super) fn publication_custody_enabled(
    connection: &Connection,
    path: &Path,
) -> Result<bool, CoreError> {
    Ok(verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?
    .custody_enabled)
}

#[cfg(test)]
pub(super) fn restore_pre_role_format_for_test(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if !stamp.custody_enabled {
        return Err(unsupported(
            path,
            "fixture has no publication custody commitment",
        ));
    }
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    stamp.phase_domain,
                    false,
                    stamp.private_product_format,
                )?,
                stamp.row_digest.as_slice(),
            ],
        )
        .map_err(|error| engine_error("restore pre-role fixture stamp", path, &error))?;
    if changed != 1 {
        return Err(unsupported(path, "fixture stamp changed"));
    }
    Ok(())
}

pub(super) fn enable_publication_request_custody(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if stamp.custody_enabled {
        return Ok(());
    }
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    stamp.phase_domain,
                    true,
                    stamp.private_product_format,
                )?,
                stamp.row_digest.as_slice(),
            ],
        )
        .map_err(|error| engine_error("commit publication custody format", path, &error))?;
    if changed != 1 {
        return Err(unsupported(
            path,
            "publication custody format changed during installation",
        ));
    }
    Ok(())
}

pub(super) fn private_product_enabled(
    connection: &Connection,
    path: &Path,
) -> Result<bool, CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if stamp.private_product_format != PrivateProductFormat::Absent && !stamp.custody_enabled {
        return Err(unsupported(
            path,
            "private Product format lacks publication custody",
        ));
    }
    Ok(stamp.private_product_format != PrivateProductFormat::Absent)
}

pub(super) fn private_product_view_custody_enabled(
    connection: &Connection,
    path: &Path,
) -> Result<bool, CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    Ok(stamp.private_product_format.has_view_custody())
}

/// Sealed Source publication extends the selected private Product format.
/// Check the table and its commitment in the same publication transaction.
pub(super) fn source_publication_format(
    connection: &Connection,
    path: &Path,
) -> Result<(bool, bool, SourceSealFormat), CoreError> {
    let format = checked_source_publication_stamp(connection, path)?.private_product_format;
    let seals = match format {
        PrivateProductFormat::FencedSourceScopes => SourceSealFormat::Scoped,
        format if format.has_source_seals() => SourceSealFormat::MigrationRequired,
        _ => SourceSealFormat::Absent,
    };
    Ok((
        format != PrivateProductFormat::Absent,
        format.has_view_custody(),
        seals,
    ))
}

fn checked_source_publication_stamp(
    connection: &Connection,
    path: &Path,
) -> Result<CaptureStamp, CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    let format = stamp.private_product_format;
    let product = format != PrivateProductFormat::Absent;
    let seals = format.has_source_seals();
    if product && !stamp.custody_enabled {
        return Err(unsupported(
            path,
            "private Product format lacks publication custody",
        ));
    }
    if product {
        let installed = source_seal::schema_installed(connection)
            .map_err(|error| CoreError::Storage(error.to_string()))?;
        if installed != seals {
            return Err(unsupported(
                path,
                "Published Source seal schema and capture commitment differ",
            ));
        }
    }
    if source_seal::scope_schema_installed(connection)
        .map_err(|error| CoreError::Storage(error.to_string()))?
        != format.has_source_scopes()
    {
        return Err(unsupported(
            path,
            "Published Source scope schema and capture commitment differ",
        ));
    }
    let migration_installed: bool = super::cached_query_row(
        connection,
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        params![SOURCE_SCOPE_MIGRATION_OBJECTS[0].1],
        |row| row.get(0),
    )
    .map_err(|error| engine_error("inspect Published Source scope migration", path, &error))?;
    if migration_installed != format.scope_migration_in_progress() {
        return Err(unsupported(
            path,
            "Published Source migration schema and capture commitment differ",
        ));
    }
    Ok(stamp)
}

pub(super) fn enable_published_source_seals(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if !stamp.custody_enabled || stamp.private_product_format != PrivateProductFormat::ViewCustody {
        return Err(unsupported(
            path,
            "Source seals require selected Product view custody",
        ));
    }
    connection
        .execute_batch(source_seal::SCHEMA)
        .map_err(|error| engine_error("create native Published Source seal", path, &error))?;
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        source_seal::SCHEMA,
        source_seal::OBJECTS,
        |_| unsupported(path, "native Published Source seal schema differs"),
    )?;
    install_source_scope_schema(connection, path)?;
    commit_source_seal_format(
        connection,
        path,
        &stamp,
        PrivateProductFormat::FencedSourceScopes,
    )
}

fn verify_source_scope_schema(connection: &Connection, path: &Path) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        source_seal::SCOPE_SCHEMA,
        source_seal::SCOPE_OBJECTS,
        |_| unsupported(path, "native Published Source scope schema differs"),
    )
}

fn install_source_scope_schema(connection: &Connection, path: &Path) -> Result<(), CoreError> {
    connection
        .execute_batch(source_seal::SCOPE_SCHEMA)
        .map_err(|error| engine_error("create native Published Source scope", path, &error))?;
    verify_source_scope_schema(connection, path)
}

fn verify_source_scope_migration_schema(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        SOURCE_SCOPE_MIGRATION_SCHEMA,
        SOURCE_SCOPE_MIGRATION_OBJECTS,
        |_| unsupported(path, "native Published Source migration schema differs"),
    )
}

fn cursor_digest(
    stamp: &CaptureStamp,
    format: PrivateProductFormat,
    cursor: &[u8],
) -> Result<Vec<u8>, CoreError> {
    let domain = match format {
        PrivateProductFormat::ScopeFenceSealBackfill => SCOPE_FENCE_SEAL_CURSOR_DOMAIN,
        PrivateProductFormat::ScopeFenceScopeBackfill => SCOPE_FENCE_SCOPE_CURSOR_DOMAIN,
        PrivateProductFormat::ScopeFenceHistoryBackfill => SCOPE_FENCE_HISTORY_CURSOR_DOMAIN,
        _ => SOURCE_SCOPE_CURSOR_DOMAIN,
    };
    fields_digest(domain, &(&stamp.root_nonce, cursor)).map_err(|error| {
        CoreError::Storage(format!("encode Published Source scope cursor: {error}"))
    })
}

fn scope_cursor_max_bytes() -> Result<usize, IndexError> {
    Ok(super::max_operation_key_bytes()?.max(source_seal::MAX_SCOPE_FENCE_CURSOR_BYTES))
}

fn read_scope_migration_cursor(
    connection: &Connection,
    path: &Path,
    stamp: &CaptureStamp,
) -> Result<Vec<u8>, CoreError> {
    let maximum = scope_cursor_max_bytes()
        .and_then(|maximum| i64::try_from(maximum).map_err(|_error| IndexError::ResourceLimited))
        .map_err(|error| CoreError::Storage(error.to_string()))?;
    let (cursor, committed): (Vec<u8>, [u8; 32]) = connection
        .query_row(
            "SELECT CASE WHEN typeof(last_operation)='blob'
                         AND length(last_operation)<=?1 THEN last_operation END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32
                         THEN row_digest END
             FROM native_published_source_scope_migration_v1 WHERE singleton=1",
            params![maximum],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| engine_error("read Published Source scope cursor", path, &error))?;
    if cursor_digest(stamp, stamp.private_product_format, &cursor)?.as_slice()
        != committed.as_slice()
    {
        return Err(unsupported(
            path,
            "Published Source scope cursor digest differs",
        ));
    }
    Ok(cursor)
}

impl super::SqliteCatalog {
    /// Commit one bounded page under the selected sealed writer's startup lease.
    /// A false result means the caller must keep the listener closed and continue.
    pub fn advance_published_source_scope_migration_v1(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        budget.charge(WorkUsage {
            reads: 10,
            ..WorkUsage::default()
        })?;
        let mut guard = self.lock_native_budget(budget)?;
        let tx = super::begin(&mut guard)?;
        let stamp = checked_source_publication_stamp(&tx, &self.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        let complete = match stamp.private_product_format {
            PrivateProductFormat::PublishedSourceSeals
            | PrivateProductFormat::SourceScopeMigration
            | PrivateProductFormat::ScopedSourceSeals
            | PrivateProductFormat::FencedSourceScopesWithoutHistory => {
                start_source_scope_migration(&tx, &self.path, &stamp, budget)?;
                false
            }
            PrivateProductFormat::ScopeFenceSealBackfill
            | PrivateProductFormat::ScopeFenceScopeBackfill
            | PrivateProductFormat::ScopeFenceHistoryBackfill => {
                advance_source_scope_migration_page(&tx, &self.path, &stamp, budget)?
            }
            _ => return Ok(true),
        };
        budget.checkpoint()?;
        tx.commit().map_err(|error| super::sql(&error))?;
        Ok(complete)
    }
}

fn start_source_scope_migration(
    connection: &Connection,
    path: &Path,
    stamp: &CaptureStamp,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let cursor_bytes =
        u64::try_from(scope_cursor_max_bytes()?).map_err(|_error| IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        reads: 6,
        writes: 4,
        mutations: 4,
        bytes: u64::try_from(source_seal::SCOPE_SCHEMA.len() + SOURCE_SCOPE_MIGRATION_SCHEMA.len())
            .map_err(|_error| IndexError::ResourceLimited)?
            + cursor_bytes
            + 64,
    })?;
    let _memory = budget.reserve_memory(cursor_bytes * 2 + 64, MemoryLifetime::Temporary)?;
    if stamp.private_product_format.has_source_scopes() {
        verify_source_scope_schema(connection, path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
    } else {
        install_source_scope_schema(connection, path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
    }
    let target =
        if stamp.private_product_format == PrivateProductFormat::FencedSourceScopesWithoutHistory {
            PrivateProductFormat::ScopeFenceHistoryBackfill
        } else {
            PrivateProductFormat::ScopeFenceSealBackfill
        };
    if stamp.private_product_format.scope_migration_in_progress() {
        // Rewalk old seal coverage for the independent ledger; keep the scope rows.
        verify_source_scope_migration_schema(connection, path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        let old = read_scope_migration_cursor(connection, path, stamp)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        write_scope_migration_cursor(connection, stamp, target, &old, &[])?;
    } else {
        connection
            .execute_batch(SOURCE_SCOPE_MIGRATION_SCHEMA)
            .map_err(|error| super::sql(&error))?;
        let initial = cursor_digest(stamp, target, &[])
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        super::exactly_one(
            connection
                .execute(
                    "INSERT INTO native_published_source_scope_migration_v1
                 (singleton,last_operation,row_digest) VALUES (1,X'',?1)",
                    params![initial],
                )
                .map_err(|error| super::sql(&error))?,
            "initialize Published Source scope cursor",
        )?;
    }
    commit_source_seal_format(connection, path, stamp, target)
        .map_err(|error| IndexError::Storage(error.to_string()))
}

fn advance_source_scope_migration_page(
    connection: &Connection,
    path: &Path,
    stamp: &CaptureStamp,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    let cursor_bytes =
        u64::try_from(scope_cursor_max_bytes()?).map_err(|_error| IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        reads: 7,
        writes: 2,
        mutations: 2,
        bytes: cursor_bytes * 2 + 64,
    })?;
    let _memory = budget.reserve_memory(cursor_bytes * 3 + 64, MemoryLifetime::Temporary)?;
    verify_source_scope_schema(connection, path)
        .and_then(|()| verify_source_scope_migration_schema(connection, path))
        .map_err(|error| IndexError::Storage(error.to_string()))?;
    let cursor = read_scope_migration_cursor(connection, path, stamp)
        .map_err(|error| IndexError::Storage(error.to_string()))?;
    let format = stamp.private_product_format;
    use source_seal::SourceScopeOperationEvidence;
    let page = match format {
        PrivateProductFormat::ScopeFenceSealBackfill => source_seal::populate_scope_operation_page(
            connection,
            &cursor,
            SourceScopeOperationEvidence::Seals,
            budget,
        )?,
        PrivateProductFormat::ScopeFenceScopeBackfill => {
            source_seal::populate_scope_fence_page(connection, &cursor, budget)?
        }
        PrivateProductFormat::ScopeFenceHistoryBackfill => {
            source_seal::populate_scope_operation_page(
                connection,
                &cursor,
                SourceScopeOperationEvidence::History,
                budget,
            )?
        }
        _ => return Err(IndexError::DigestConflict),
    };
    if let Some(next) = page {
        write_scope_migration_cursor(connection, stamp, format, &cursor, &next)?;
        return Ok(false);
    }
    let next_phase = match format {
        PrivateProductFormat::ScopeFenceSealBackfill => {
            Some(PrivateProductFormat::ScopeFenceScopeBackfill)
        }
        PrivateProductFormat::ScopeFenceScopeBackfill => {
            Some(PrivateProductFormat::ScopeFenceHistoryBackfill)
        }
        _ => None,
    };
    if let Some(target) = next_phase {
        write_scope_migration_cursor(connection, stamp, target, &cursor, &[])?;
        commit_source_seal_format(connection, path, stamp, target)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        return Ok(false);
    }
    connection
        .execute_batch("DROP TABLE native_published_source_scope_migration_v1")
        .map_err(|error| super::sql(&error))?;
    commit_source_seal_format(
        connection,
        path,
        stamp,
        PrivateProductFormat::FencedSourceScopes,
    )
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    Ok(true)
}

fn write_scope_migration_cursor(
    connection: &Connection,
    stamp: &CaptureStamp,
    format: PrivateProductFormat,
    old_cursor: &[u8],
    next: &[u8],
) -> Result<(), IndexError> {
    let checksum = cursor_digest(stamp, format, next)
        .map_err(|error| IndexError::Storage(error.to_string()))?;
    super::exactly_one(
        connection
            .execute(
                "UPDATE native_published_source_scope_migration_v1
             SET last_operation=?1,row_digest=?2 WHERE singleton=1 AND last_operation=?3",
                params![next, checksum, old_cursor],
            )
            .map_err(|error| super::sql(&error))?,
        "advance Published Source scope cursor",
    )
}

fn commit_source_seal_format(
    connection: &Connection,
    path: &Path,
    stamp: &CaptureStamp,
    format: PrivateProductFormat,
) -> Result<(), CoreError> {
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    stamp.phase_domain,
                    stamp.custody_enabled,
                    format,
                )?,
                stamp.row_digest.as_slice()
            ],
        )
        .map_err(|error| engine_error("commit Published Source scope format", path, &error))?;
    if changed != 1 {
        return Err(unsupported(
            path,
            "Published Source seal format changed during publication",
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn restore_legacy_source_scope_format_for_test(
    connection: &Connection,
    path: &Path,
    keep_scopes: bool,
) -> Result<(), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if stamp.private_product_format != PrivateProductFormat::FencedSourceScopes {
        return Err(unsupported(path, "fixture has no Published Source scopes"));
    }
    let format = if keep_scopes {
        PrivateProductFormat::ScopedSourceSeals
    } else {
        connection
            .execute_batch("DROP TABLE native_published_source_scope_v1")
            .map_err(|error| engine_error("restore pre-scope seal fixture", path, &error))?;
        PrivateProductFormat::PublishedSourceSeals
    };
    connection
        .execute_batch(
            "DELETE FROM native_counter_v1 WHERE name GLOB 'published_source_scope_fence_v1/*'",
        )
        .map_err(|error| engine_error("restore pre-scope counter fixture", path, &error))?;
    commit_source_seal_format(connection, path, &stamp, format)
}

/// Called only under the selected protected Native startup's Catalog
/// transaction. The table and this format commitment must commit together.
pub(super) fn enable_private_product_view_custody(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if !stamp.custody_enabled {
        return Err(unsupported(
            path,
            "private Product selection requires publication custody",
        ));
    }
    if stamp.private_product_format.has_view_custody() {
        return Ok(());
    }
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    stamp.phase_domain,
                    stamp.custody_enabled,
                    PrivateProductFormat::ViewCustody,
                )?,
                stamp.row_digest.as_slice(),
            ],
        )
        .map_err(|error| engine_error("commit private Product format", path, &error))?;
    if changed != 1 {
        return Err(unsupported(
            path,
            "private Product format changed during selection",
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn restore_observation_only_format_for_test(
    connection: &Connection,
    path: &Path,
) -> Result<(), CoreError> {
    let stamp = verify_stamp_for_schema(
        connection,
        path,
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    )?;
    if stamp.private_product_format != PrivateProductFormat::ViewCustody {
        return Err(unsupported(
            path,
            "fixture has no Product view custody commitment",
        ));
    }
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    stamp.phase_domain,
                    stamp.custody_enabled,
                    PrivateProductFormat::Observation,
                )?,
                stamp.row_digest.as_slice(),
            ],
        )
        .map_err(|error| engine_error("restore private Product fixture stamp", path, &error))?;
    if changed != 1 {
        return Err(unsupported(path, "fixture stamp changed"));
    }
    Ok(())
}

pub(super) fn pending_quarantine_fanout(
    connection: &Connection,
    path: &Path,
) -> Result<Option<PendingQuarantine>, CoreError> {
    let stamp = verify_stamp_for_schema(connection, path, true, true)?;
    Ok(
        (!stamp.quarantine_fanout_complete).then_some(PendingQuarantine {
            root_nonce: stamp.root_nonce,
            import_legacy: stamp.import_legacy_quarantine,
            custody_enabled: stamp.custody_enabled,
            private_product_format: stamp.private_product_format,
        }),
    )
}

pub(super) fn mark_quarantine_fanout_pending(
    connection: &Connection,
    path: &Path,
) -> Result<[u8; 32], CoreError> {
    let stamp = verify_stamp_for_schema(connection, path, true, true)?;
    if !stamp.quarantine_fanout_complete {
        return Ok(stamp.root_nonce);
    }
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &stamp.root_nonce,
                    INCIDENT_PENDING_DOMAIN,
                    stamp.custody_enabled,
                    stamp.private_product_format,
                )?,
                selected_digest(
                    &stamp.root_nonce,
                    INCIDENT_COMPLETE_DOMAIN,
                    stamp.custody_enabled,
                    stamp.private_product_format,
                )?
            ],
        )
        .map_err(|error| {
            engine_error("mark native view quarantine fan-out pending", path, &error)
        })?;
    if changed != 1 {
        return Err(unsupported(
            path,
            "quarantine fan-out marker changed before pending transition",
        ));
    }
    Ok(stamp.root_nonce)
}

pub(super) fn stamp_quarantine_fanout(
    connection: &Connection,
    path: &Path,
    pending: &PendingQuarantine,
) -> Result<(), CoreError> {
    let domain = if pending.import_legacy {
        INCIDENT_IMPORT_DOMAIN
    } else {
        INCIDENT_PENDING_DOMAIN
    };
    let changed = connection
        .execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1 AND row_digest=?2",
            params![
                selected_digest(
                    &pending.root_nonce,
                    INCIDENT_COMPLETE_DOMAIN,
                    pending.custody_enabled,
                    pending.private_product_format,
                )?,
                selected_digest(
                    &pending.root_nonce,
                    domain,
                    pending.custody_enabled,
                    pending.private_product_format,
                )?
            ],
        )
        .map_err(|error| {
            engine_error(
                "stamp completed native view quarantine fan-out",
                path,
                &error,
            )
        })?;
    if changed != 1 {
        return Err(unsupported(
            path,
            "quarantine fan-out stamp changed before commit",
        ));
    }
    Ok(())
}

fn has_quarantine_schema(connection: &Connection, path: &Path) -> Result<bool, CoreError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            params![VIEW_QUARANTINE_OBJECTS[0].1],
            |row| row.get(0),
        )
        .map_err(|error| engine_error("inspect native view quarantine schema", path, &error))
}

fn has_incident_schema(connection: &Connection, path: &Path) -> Result<bool, CoreError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            params![SOURCE_BODY_INCIDENT_OBJECTS[0].1],
            |row| row.get(0),
        )
        .map_err(|error| engine_error("inspect native Source body incident schema", path, &error))
}

fn quarantine_schema_state(connection: &Connection, path: &Path) -> Result<u8, CoreError> {
    match (
        has_quarantine_schema(connection, path)?,
        has_incident_schema(connection, path)?,
    ) {
        (false, false) => Ok(QUARANTINE_SCHEMA_ABSENT),
        (true, false) => Ok(QUARANTINE_SCHEMA_LEGACY),
        (true, true) => Ok(QUARANTINE_SCHEMA_CURRENT),
        (false, true) => Err(unsupported(
            path,
            "Source body incident schema lacks view quarantine authority",
        )),
    }
}

fn verify_stamp_for_schema(
    connection: &Connection,
    path: &Path,
    has_quarantine: bool,
    has_incidents: bool,
) -> Result<CaptureStamp, CoreError> {
    let mut query = connection
        .prepare(
            "SELECT
               CASE WHEN typeof(singleton)='integer' AND singleton=1 THEN 1 ELSE 0 END,
               CASE WHEN typeof(state_version)='integer' AND state_version=?1 THEN 1 ELSE 0 END,
               CASE WHEN typeof(capture_version)='integer' AND capture_version=?2 THEN 1 ELSE 0 END,
               CASE WHEN typeof(hash_domain)='blob'
                          AND typeof(registration_codec)='integer' AND registration_codec=?4
                    THEN length(hash_domain)=?3 ELSE 0 END,
               CASE WHEN typeof(row_digest)='blob' THEN length(row_digest)=32 ELSE 0 END,
               CASE WHEN typeof(root_nonce)='blob' THEN length(root_nonce)=32 ELSE 0 END
             FROM native_capture_format_v1 LIMIT 2",
        )
        .map_err(|error| engine_error("inspect native capture format", path, &error))?;
    let mut rows = query
        .query(params![
            i64::from(NATIVE_INDEX_STATE_VERSION),
            i64::from(NATIVE_SOURCE_CAPTURE_VERSION),
            i64::try_from(NATIVE_SOURCE_CAPTURE_HASH_DOMAIN.len()).map_err(|error| {
                CoreError::Storage(format!("native capture domain length overflow: {error}"))
            })?,
            registration_codec::VERSION
        ])
        .map_err(|error| engine_error("read native capture format", path, &error))?;
    let Some(row) = rows
        .next()
        .map_err(|error| engine_error("read native capture format", path, &error))?
    else {
        return Err(unsupported(path, "missing capture-format row"));
    };
    let shape: (i64, i64, i64, i64, i64, i64) = (
        row.get(0)
            .map_err(|error| engine_error("read native capture singleton shape", path, &error))?,
        row.get(1)
            .map_err(|error| engine_error("read native state version shape", path, &error))?,
        row.get(2)
            .map_err(|error| engine_error("read native capture version shape", path, &error))?,
        row.get(3).map_err(|error| {
            engine_error("read native capture domain/codec shape", path, &error)
        })?,
        row.get(4)
            .map_err(|error| engine_error("read native capture digest shape", path, &error))?,
        row.get(5)
            .map_err(|error| engine_error("read native root nonce shape", path, &error))?,
    );
    if rows
        .next()
        .map_err(|error| engine_error("read native capture format", path, &error))?
        .is_some()
    {
        return Err(unsupported(path, "capture-format singleton is not unique"));
    }
    if shape != (1, 1, 1, 1, 1, 1) {
        return Err(unsupported(
            path,
            "invalid state/capture/registration scalar or domain/digest/root nonce type/length",
        ));
    }
    drop(rows);
    drop(query);
    let contents: Option<([u8; 32], [u8; 32])> = connection
        .query_row(
            "SELECT CASE WHEN typeof(registration_codec)='integer' AND registration_codec=?1
                         THEN hash_domain END,
                    root_nonce,row_digest
             FROM native_capture_format_v1 WHERE singleton=1 LIMIT 1",
            params![registration_codec::VERSION],
            |row| {
                let domain = row.get_ref(0)?;
                let nonce = row.get_ref(1)?;
                let digest = row.get_ref(2)?;
                Ok(match (domain, nonce, digest) {
                    (ValueRef::Blob(domain), ValueRef::Blob(nonce), ValueRef::Blob(digest))
                        if domain == NATIVE_SOURCE_CAPTURE_HASH_DOMAIN
                            && nonce.len() == 32
                            && digest.len() == 32 =>
                    {
                        let nonce = <[u8; 32]>::try_from(nonce).map_err(|error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                1,
                                rusqlite::types::Type::Blob,
                                Box::new(error),
                            )
                        })?;
                        let digest = <[u8; 32]>::try_from(digest).map_err(|error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                2,
                                rusqlite::types::Type::Blob,
                                Box::new(error),
                            )
                        })?;
                        Some((nonce, digest))
                    }
                    _ => None,
                })
            },
        )
        .map_err(|error| engine_error("verify native capture format", path, &error))?;
    let Some((root_nonce, digest)) = contents else {
        return Err(unsupported(
            path,
            "capture domain, root nonce or digest mismatch",
        ));
    };
    if root_nonce == [0; 32] {
        return Err(unsupported(
            path,
            "zero root nonce or capture digest mismatch",
        ));
    }
    let phases: &[(&'static [u8], bool, bool)] = if has_incidents {
        &[
            (INCIDENT_COMPLETE_DOMAIN, true, false),
            (INCIDENT_IMPORT_DOMAIN, false, true),
            (INCIDENT_PENDING_DOMAIN, false, false),
        ]
    } else if has_quarantine {
        &[
            (QUARANTINE_FANOUT_DOMAIN, true, false),
            (QUARANTINE_DIGEST_DOMAIN, false, false),
        ]
    } else {
        &[(DIGEST_DOMAIN, false, false)]
    };
    let mut selected = None;
    for &(domain, complete, import_legacy) in phases {
        for custody_enabled in [false, true] {
            for private_product_format in [
                PrivateProductFormat::Absent,
                PrivateProductFormat::Observation,
                PrivateProductFormat::ViewCustody,
                PrivateProductFormat::PublishedSourceSeals,
                PrivateProductFormat::SourceScopeMigration,
                PrivateProductFormat::ScopedSourceSeals,
                PrivateProductFormat::ScopeFenceSealBackfill,
                PrivateProductFormat::ScopeFenceScopeBackfill,
                PrivateProductFormat::ScopeFenceHistoryBackfill,
                PrivateProductFormat::FencedSourceScopesWithoutHistory,
                PrivateProductFormat::FencedSourceScopes,
            ] {
                if digest.as_slice()
                    == selected_digest(
                        &root_nonce,
                        domain,
                        custody_enabled,
                        private_product_format,
                    )?
                    .as_slice()
                {
                    selected = Some((
                        domain,
                        complete,
                        import_legacy,
                        custody_enabled,
                        private_product_format,
                    ));
                    break;
                }
            }
            if selected.is_some() {
                break;
            }
        }
        if selected.is_some() {
            break;
        }
    }
    let Some((
        phase_domain,
        quarantine_fanout_complete,
        import_legacy_quarantine,
        custody_enabled,
        private_product_format,
    )) = selected
    else {
        return Err(unsupported(path, "capture digest mismatch"));
    };
    Ok(CaptureStamp {
        root_nonce,
        row_digest: digest,
        quarantine_fanout_complete,
        import_legacy_quarantine,
        custody_enabled,
        private_product_format,
        phase_domain,
    })
}

impl crate::SqliteCatalog {
    /// Read the once-issued Catalog incarnation under the existing authority.
    /// This does not authenticate a boot manifest, source cut or physical root.
    pub fn native_root_nonce(
        &self,
        budget: &mut quanta_index_core::index::WorkBudget,
    ) -> Result<[u8; 32], CoreError> {
        use quanta_index_core::index::existing_file::ExistingFileReadFailureV1 as Failure;
        budget.checkpoint().map_err(nonce_budget_error)?;
        let memory = budget
            .reserve_memory(1024, quanta_index_core::index::MemoryLifetime::Temporary)
            .map_err(nonce_budget_error)?;
        self.read_native_root_nonce_with_memory(budget, memory)
            .map_err(|error| match error {
                Failure::AdmissionOrIo(error) => nonce_budget_error(error),
                Failure::Canonical(error) => error,
            })
    }

    /// Observe fixed incarnation DATA through the existing writer connection.
    /// Original memory is mandatory; admission/lock failures keep IndexError.
    /// The caller separately holds and validates its actual StateRootLease.
    /// This does not authenticate a Source, installation, or publication permit.
    pub fn observe_native_root_nonce_v1(
        &self,
        budget: &mut quanta_index_core::index::WorkBudget,
    ) -> Result<[u8; 32], quanta_index_core::index::IndexError> {
        use quanta_index_core::index::{
            IndexError, MemoryLifetime, existing_file::ExistingFileReadFailureV1 as Failure,
        };
        budget.checkpoint()?;
        let memory = budget
            .reserve_memory(1024, MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        self.read_native_root_nonce_with_memory(budget, Some(memory))
            .map_err(|error| match error {
                Failure::AdmissionOrIo(error) => error,
                Failure::Canonical(CoreError::Typed {
                    code: SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
                    ..
                }) => IndexError::RebuildRequired,
                Failure::Canonical(CoreError::Typed {
                    code: SearchPlaneErrorCodeV2::CatalogBusy,
                    ..
                }) => IndexError::Conflict,
                Failure::Canonical(error) => IndexError::Storage(error.to_string()),
            })
    }

    // ONE canonical admission, connection and stamp parser path. The existing
    // Core-facing API retains its historical error/memory-scope contract; the
    // live Original-facing observer requires an actual grant before any SQL.
    fn read_native_root_nonce_with_memory(
        &self,
        budget: &mut quanta_index_core::index::WorkBudget,
        _memory: Option<quanta_index_core::index::MemoryLease>,
    ) -> Result<[u8; 32], quanta_index_core::index::existing_file::ExistingFileReadFailureV1> {
        use quanta_index_core::index::WorkUsage;
        budget.charge(WorkUsage {
            reads: 2,
            bytes: 160,
            ..WorkUsage::default()
        })?;
        let connection = self.lock_native_budget(budget)?;
        let nonce = verify_stamp(&connection, &self.path)?;
        budget.checkpoint()?;
        drop(connection);
        Ok(nonce)
    }
}

fn nonce_budget_error(error: quanta_index_core::index::IndexError) -> CoreError {
    use quanta_index_core::index::IndexError;
    match error {
        IndexError::ResourceLimited => CoreError::Typed {
            code: SearchPlaneErrorCodeV2::IngestResourceBudgetExceeded,
            message: error.to_string(),
        },
        IndexError::Cancelled => CoreError::Typed {
            code: SearchPlaneErrorCodeV2::RequestCancelled,
            message: error.to_string(),
        },
        error @ (IndexError::InvalidInput(_)
        | IndexError::Conflict
        | IndexError::DigestConflict
        | IndexError::FenceLost
        | IndexError::WorkFenceLost
        | IndexError::WorkLimitExceeded
        | IndexError::SnapshotUnavailable
        | IndexError::CorruptObject(_)
        | IndexError::BackendViolation(_)
        | IndexError::Storage(_)
        | IndexError::RebuildRequired
        | IndexError::FocusSubjectNotFound
        | IndexError::MaintenanceRequired) => CoreError::Storage(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::NATIVE_INDEX_STATE_VERSION;
    use std::{error::Error, path::Path, time::Duration};

    use quanta_index_contract::{
        SearchPlaneErrorCodeV2,
        index::{
            CollectionId, Digest, OperationKey, ProducerId, SlotId, SourceEvent, StreamId,
            TenantId, WorkspaceKey, WorktreeId,
        },
    };
    use quanta_index_core::CoreError;
    use rusqlite::{Connection, OptionalExtension as _, params, types::Value};

    use super::{
        super::{EventClaim, EventClaimState, operation_key, read_event_claim, write_event_claim},
        preflight_capture_format, verify_native_schema,
    };
    use crate::{
        SqliteCatalog,
        connection::{CATALOG_FILE_NAME, catalog_dir},
    };

    type StampRow = (Value, Value, Value, Value, Value, Value, Value);
    type StampShape = (
        String,
        String,
        String,
        String,
        i64,
        String,
        i64,
        String,
        i64,
    );

    macro_rules! check {
        ($condition:expr $(,)?) => {
            if !$condition {
                return Err(format!("check failed: {}", stringify!($condition)).into());
            }
        };
    }

    macro_rules! check_eq {
        ($left:expr, $right:expr $(,)?) => {{
            let left = &$left;
            let right = &$right;
            if left != right {
                return Err(format!("check failed: {left:?} != {right:?}").into());
            }
        }};
    }

    fn open(root: &std::path::Path) -> Result<SqliteCatalog, CoreError> {
        SqliteCatalog::open(root, Duration::from_millis(100))
    }

    fn path(root: &std::path::Path) -> std::path::PathBuf {
        catalog_dir(root).join(CATALOG_FILE_NAME)
    }

    fn require_format_refusal(root: &std::path::Path) -> Result<(), Box<dyn Error>> {
        check!(matches!(
            open(root),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn protected_source_view_schema_upgrades_and_refuses_changed_ddl() -> Result<(), Box<dyn Error>>
    {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let file = path(root.path());
        let db = Connection::open(&file)?;
        db.execute_batch("DROP TABLE native_protected_source_view_v1")?;
        drop(db);

        drop(open(root.path())?);
        let db = Connection::open(&file)?;
        let ddl: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_protected_source_view_v1'",
            [],
            |row| row.get(0),
        )?;
        check!(ddl.contains("ON DELETE CASCADE"));
        db.execute_batch(
            "DROP TABLE native_protected_source_view_v1;
             CREATE TABLE native_protected_source_view_v1 (row_digest BLOB NOT NULL)",
        )?;
        drop(db);
        require_format_refusal(root.path())
    }

    fn claim(
        sequence: u64,
        predecessor: u64,
        payload: Digest,
        state: EventClaimState,
    ) -> EventClaim {
        let key = OperationKey {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 7,
            producer: ProducerId([8; 16]),
            stream: StreamId([9; 16]),
            stream_epoch: 12,
            sequence,
        };
        EventClaim {
            operation: key,
            event: SourceEvent {
                producer: key.producer,
                stream: key.stream,
                stream_epoch: key.stream_epoch,
                predecessor,
                sequence,
                payload,
            },
            state,
        }
    }

    #[test]
    fn sql_read_failure_is_not_reclassified_by_path_text() -> Result<(), Box<dyn Error>> {
        let connection = Connection::open_in_memory()?;
        // SQLite's missing-row error must remain Storage even when the path
        // contains the old DDL-refusal wording. No format mismatch was observed.
        check!(matches!(
            verify_native_schema(&connection, Path::new("has an unsupported/catalog.sqlite")),
            Err(CoreError::Storage(_))
        ));
        Ok(())
    }

    #[test]
    fn fixed_nonce_stamp_has_independent_golden() -> Result<(), Box<dyn Error>> {
        // Independently computed SHA-256 of the stamp domain and canonical
        // JSON [1,20,2,byte-array hash domain,1,[7;32]] with compact separators.
        const GOLDEN: [u8; 32] = [
            0xc9, 0xfb, 0x42, 0x23, 0x7d, 0x0c, 0x58, 0x89, 0x3c, 0x7a, 0x0c, 0x22, 0xbf, 0x04,
            0x99, 0xd4, 0x9e, 0x18, 0x2a, 0xee, 0xda, 0x0d, 0xac, 0x77, 0x7f, 0x29, 0xdc, 0x42,
            0x77, 0x66, 0x2c, 0x1c,
        ];
        let actual = super::expected_digest(&[7; 32], false)?;
        check_eq!(actual.as_slice(), GOLDEN.as_slice());
        Ok(())
    }

    #[test]
    fn fixed_nonce_publication_custody_stamp_has_independent_golden() -> Result<(), Box<dyn Error>>
    {
        // Independent SHA-256 over the custody domain and compact JSON
        // [capture-phase byte array, prior capture stamp byte array].
        const GOLDEN: [u8; 32] = [
            0x01, 0x71, 0x23, 0x62, 0x97, 0x61, 0x46, 0xb1, 0x78, 0x7f, 0xe2, 0xd5, 0x84, 0x09,
            0x8a, 0x4e, 0xcf, 0xf9, 0x31, 0x1e, 0x11, 0x93, 0x7e, 0x6a, 0x7f, 0x96, 0xd4, 0xe5,
            0x76, 0xd1, 0xdc, 0x42,
        ];
        let actual = super::phase_digest(&[7; 32], super::DIGEST_DOMAIN, true)?;
        check_eq!(actual.as_slice(), GOLDEN.as_slice());
        Ok(())
    }

    #[test]
    fn ordinary_v20_catalog_defers_optional_extensions_and_reopens() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let file = path(root.path());
        let db = Connection::open(&file)?;
        let nonce = super::verify_stamp(&db, &file)?;
        let optional: i64 = db.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN (
               'native_view_source_body_quarantine_v1',
               'native_source_body_incident_v1',
               'native_source_stage_replay_v1',
               'native_source_stage_replay_rotate_v1',
               'native_source_stage_replay_delete_v1')",
            [],
            |row| row.get(0),
        )?;
        check_eq!(optional, 0);
        let digest: Vec<u8> = db.query_row(
            "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        check_eq!(
            digest,
            super::phase_digest(&nonce, super::DIGEST_DOMAIN, true)?
        );
        drop(db);

        drop(open(root.path())?);
        let db = Connection::open(&file)?;
        check_eq!(super::verify_stamp(&db, &file)?, nonce);
        check!(!super::has_quarantine_schema(&db, &file)?);
        check!(!super::has_incident_schema(&db, &file)?);
        Ok(())
    }

    #[test]
    fn previous_view_quarantine_catalog_upgrades_once_and_refuses_missing_incident_table()
    -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let file = path(root.path());
        let db = Connection::open(&file)?;
        let nonce = super::verify_stamp(&db, &file)?;
        db.execute_batch(super::VIEW_QUARANTINE_SCHEMA)?;
        let changed = db.execute(
            "UPDATE native_capture_format_v1 SET row_digest=?1 WHERE singleton=1",
            params![super::phase_digest(
                &nonce,
                super::QUARANTINE_DIGEST_DOMAIN,
                true
            )?],
        )?;
        check_eq!(changed, 1);
        drop(db);

        drop(open(root.path())?);
        let db = Connection::open(&file)?;
        check_eq!(super::verify_stamp(&db, &file)?, nonce);
        check!(super::has_quarantine_schema(&db, &file)?);
        check!(super::has_incident_schema(&db, &file)?);
        db.execute_batch("DROP TABLE native_source_body_incident_v1")?;
        drop(db);
        require_format_refusal(root.path())?;
        Ok(())
    }

    #[test]
    fn first_birth_stamps_current_semantics_and_reopen_verifies_it() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let db = Connection::open(path(root.path()))?;
        let (state, capture, domain, codec, nonce, digest): (i64, i64, Vec<u8>, i64, Vec<u8>, Vec<u8>) = db.query_row(
            "SELECT state_version,capture_version,hash_domain,registration_codec,root_nonce,row_digest FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
        )?;
        check_eq!(state, i64::from(NATIVE_INDEX_STATE_VERSION));
        check_eq!(capture, 2);
        check_eq!(codec, super::registration_codec::VERSION);
        check_eq!(
            domain.as_slice(),
            b"quanta-index-native-source-capture-v2\0".as_slice()
        );
        let nonce: [u8; 32] = nonce.try_into().map_err(|_nonce| "nonce width differs")?;
        check!(nonce != [0; 32]);
        check_eq!(
            digest,
            super::phase_digest(&nonce, super::DIGEST_DOMAIN, true)?
        );
        drop(db);
        let catalog = open(root.path())?;
        let mut budget = quanta_index_core::index::WorkBudget::with_request(
            quanta_index_core::index::WorkLimits {
                reads: 2,
                writes: 0,
                bytes: 160,
                mutations: 0,
            },
            quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(2)),
        );
        check_eq!(catalog.native_root_nonce(&mut budget)?, nonce);
        let usage = budget.usage();
        check_eq!(usage.reads, 2);
        check_eq!(usage.writes, 0);
        check_eq!(usage.bytes, 160);
        drop(catalog);
        drop(open(root.path())?);
        Ok(())
    }

    #[test]
    fn publication_custody_commitment_survives_quarantine_phase_cas() -> Result<(), Box<dyn Error>>
    {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let file = path(root.path());
        let db = Connection::open(&file)?;
        check!(super::publication_custody_enabled(&db, &file)?);
        check_eq!(
            super::ensure_current_quarantine_schema(&db, &file)?,
            super::QUARANTINE_SCHEMA_CURRENT
        );
        check!(super::publication_custody_enabled(&db, &file)?);
        let nonce = super::verify_stamp(&db, &file)?;
        let complete: Vec<u8> = db.query_row(
            "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        check_eq!(
            complete,
            super::phase_digest(&nonce, super::INCIDENT_COMPLETE_DOMAIN, true)?
        );
        check_eq!(super::mark_quarantine_fanout_pending(&db, &file)?, nonce);
        check!(super::publication_custody_enabled(&db, &file)?);
        let pending =
            super::pending_quarantine_fanout(&db, &file)?.ok_or("missing pending fanout")?;
        super::stamp_quarantine_fanout(&db, &file, &pending)?;
        check!(super::publication_custody_enabled(&db, &file)?);
        let after: Vec<u8> = db.query_row(
            "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        check_eq!(after, complete);
        drop(db);
        drop(open(root.path())?);
        Ok(())
    }

    #[test]
    fn source_stage_replay_schema_reopens_and_refuses_trigger_drift() -> Result<(), Box<dyn Error>>
    {
        let healthy = tempfile::tempdir()?;
        drop(open(healthy.path())?);
        let db = Connection::open(path(healthy.path()))?;
        db.execute_batch(super::source_stage_replay_receipt::SCHEMA)?;
        drop(db);
        drop(open(healthy.path())?);
        let db = Connection::open(path(healthy.path()))?;
        let installed: i64 = db.query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE (type='table' AND name='native_source_stage_replay_v1')
                OR (type='trigger' AND name IN (
                    'native_source_stage_replay_rotate_v1',
                    'native_source_stage_replay_delete_v1'
                ))",
            [],
            |row| row.get(0),
        )?;
        check_eq!(installed, 3);
        drop(db);

        for mutation in [
            "DROP TRIGGER native_source_stage_replay_rotate_v1",
            "DROP TRIGGER native_source_stage_replay_rotate_v1;
             CREATE TRIGGER native_source_stage_replay_rotate_v1
             AFTER UPDATE OF fence ON native_ingress_v1
             BEGIN SELECT 1; END",
        ] {
            let root = tempfile::tempdir()?;
            drop(open(root.path())?);
            let file = path(root.path());
            let db = Connection::open(&file)?;
            db.execute_batch(super::source_stage_replay_receipt::SCHEMA)?;
            db.execute_batch(mutation)?;
            let before: Option<String> = db
                .query_row(
                    "SELECT sql FROM sqlite_master
                     WHERE type='trigger' AND name='native_source_stage_replay_rotate_v1'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            drop(db);

            require_format_refusal(root.path())?;
            let db = Connection::open(&file)?;
            let after: Option<String> = db
                .query_row(
                    "SELECT sql FROM sqlite_master
                     WHERE type='trigger' AND name='native_source_stage_replay_rotate_v1'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            check_eq!(after, before);
        }
        Ok(())
    }

    #[test]
    fn nonce_getter_preserves_budget_and_state_refusal_classes() -> Result<(), Box<dyn Error>> {
        use quanta_index_core::{
            RequestBudgetV1,
            index::{WorkBudget, WorkLimits},
        };
        let root = tempfile::tempdir()?;
        let catalog = open(root.path())?;
        let limited = WorkLimits {
            reads: 1,
            writes: 0,
            bytes: 160,
            mutations: 0,
        };
        let mut budget = WorkBudget::with_request(limited, RequestBudgetV1::unbounded());
        check!(matches!(
            catalog.native_root_nonce(&mut budget),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::IngestResourceBudgetExceeded,
                ..
            })
        ));
        check_eq!(budget.usage().reads, 0);
        let request = RequestBudgetV1::unbounded();
        request.cancel_handle().cancel();
        let mut budget = WorkBudget::with_request(limited, request);
        check!(matches!(
            catalog.native_root_nonce(&mut budget),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::RequestCancelled,
                ..
            })
        ));
        check_eq!(budget.usage().reads, 0);
        let db = Connection::open(path(root.path()))?;
        db.execute_batch("UPDATE native_capture_format_v1 SET root_nonce=zeroblob(32)")?;
        let mut budget = WorkBudget::with_request(
            WorkLimits {
                reads: 2,
                ..limited
            },
            RequestBudgetV1::unbounded(),
        );
        check!(matches!(
            catalog.native_root_nonce(&mut budget),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn non_native_tables_do_not_claim_native_format() -> Result<(), Box<dyn Error>> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE generic_catalog_table(id INTEGER PRIMARY KEY)")?;
        check!(preflight_capture_format(&db, Path::new(":memory:"))?);
        Ok(())
    }

    #[test]
    fn old_native_namespace_refuses_without_rewriting_pending_or_refused_claims()
    -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let db = Connection::open(path(root.path()))?;
        let claims = [
            claim(1, 0, Digest([1; 32]), EventClaimState::Pending),
            claim(2, 1, Digest([2; 32]), EventClaimState::Refused),
        ];
        for claim in claims {
            let operation = operation_key(claim.operation)?;
            let _inserted = db.execute(
                "INSERT INTO native_operation_v1(operation,workspace,epoch,payload,row_digest)
                 VALUES (?1,x'01',0,?2,x'02')",
                params![operation, b"retained-operation".as_slice()],
            )?;
            write_event_claim(&db, claim, true)?;
            check_eq!(
                read_event_claim(&db, claim.operation, claim.event)?,
                Some(claim)
            );
        }
        db.execute_batch("DROP TABLE native_capture_format_v1")?;
        drop(db);
        require_format_refusal(root.path())?;
        let db = Connection::open(path(root.path()))?;
        for claim in claims {
            check_eq!(
                read_event_claim(&db, claim.operation, claim.event)?,
                Some(claim)
            );
            let operation_payload: Vec<u8> = db.query_row(
                "SELECT payload FROM native_operation_v1 WHERE operation=?1",
                params![operation_key(claim.operation)?],
                |row| row.get(0),
            )?;
            check_eq!(
                operation_payload.as_slice(),
                b"retained-operation".as_slice()
            );
        }
        Ok(())
    }

    #[test]
    fn corrupt_or_missing_capture_stamp_refuses_before_recovery() -> Result<(), Box<dyn Error>> {
        for mutation in [
            "DELETE FROM native_capture_format_v1",
            // The fully authenticated predecessor must refuse before DDL or
            // recovery. A v18 root is rebuilt in a separate v19 incarnation.
            "UPDATE native_capture_format_v1 SET state_version=18,
             root_nonce=x'0707070707070707070707070707070707070707070707070707070707070707',
             row_digest=x'd240ff8800f7b6af1148741ddeceb2e10f3c887f151519508895b92e2da6d1da'",
            // Authenticated previous17 must refuse before recovery, too.
            "UPDATE native_capture_format_v1 SET state_version=17,
             root_nonce=x'0707070707070707070707070707070707070707070707070707070707070707',
             row_digest=x'ecf3934e4b7e22db7024c8cccb0dc425f48dd0f1e52f19a39a1f28802048ab14'",
            // This checksum is the independent, formerly current v15 oracle.
            "UPDATE native_capture_format_v1 SET state_version=16,
             root_nonce=x'0707070707070707070707070707070707070707070707070707070707070707',
             row_digest=x'782cdffb296fab62665f9d1ae082a76b6aeecc69a592ecd1731c97de25d28bc5'",
            "UPDATE native_capture_format_v1 SET state_version=15,
             root_nonce=x'0707070707070707070707070707070707070707070707070707070707070707',
             row_digest=x'fe6f32b78b792b0a375ca033b6e105abfe29098c11e106d10a40a877562334aa'",
            "UPDATE native_capture_format_v1 SET state_version=14",
            // A fully authenticated v14 stamp still requires an explicit
            // rebuild: rejection must not depend on a stale checksum.
            "UPDATE native_capture_format_v1 SET state_version=14,
             root_nonce=x'0707070707070707070707070707070707070707070707070707070707070707',
             row_digest=x'55c2f71343d0ff2b4da237fa5c7bf968dafe9164717d8bd29bca7b76ea57efe2'",
            "UPDATE native_capture_format_v1 SET state_version=12",
            "UPDATE native_capture_format_v1 SET state_version=10",
            "UPDATE native_capture_format_v1 SET capture_version=1",
            "PRAGMA ignore_check_constraints=ON;
             UPDATE native_capture_format_v1 SET registration_codec=2",
            "PRAGMA ignore_check_constraints=ON;
             UPDATE native_capture_format_v1 SET registration_codec=x'01'",
            "UPDATE native_capture_format_v1 SET hash_domain=x'01'",
            "UPDATE native_capture_format_v1 SET row_digest=x'01'",
            "UPDATE native_capture_format_v1 SET root_nonce=zeroblob(32)",
            // Independent SHA-256 for zero nonce with otherwise valid v19
            // stamp: nonzero identity must refuse even when checksum matches.
            "UPDATE native_capture_format_v1 SET root_nonce=zeroblob(32),
             row_digest=x'e5b493a2896ae3234e0078b22a628f0cd2dc2fb06a8585bf76c6c2c57a7c004d'",
            "UPDATE native_capture_format_v1 SET root_nonce=randomblob(32)",
            "PRAGMA ignore_check_constraints=ON;
             UPDATE native_capture_format_v1 SET root_nonce=x'01'",
            "PRAGMA ignore_check_constraints=ON;
             UPDATE native_capture_format_v1 SET singleton=2",
            "PRAGMA ignore_check_constraints=ON;
             INSERT INTO native_capture_format_v1
             (singleton,state_version,capture_version,hash_domain,registration_codec,root_nonce,row_digest)
             SELECT 2,state_version,capture_version,hash_domain,registration_codec,root_nonce,row_digest
             FROM native_capture_format_v1 WHERE singleton=1",
        ] {
            let root = tempfile::tempdir()?;
            drop(open(root.path())?);
            let db = Connection::open(path(root.path()))?;
            db.execute_batch(mutation)?;
            let before: Option<StampRow> = db
                .query_row(
                    "SELECT singleton,state_version,capture_version,hash_domain,registration_codec,row_digest,root_nonce
                     FROM native_capture_format_v1 ORDER BY singleton LIMIT 1",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                        ))
                    },
                )
                .optional()?;
            let before_count: i64 =
                db.query_row("SELECT COUNT(*) FROM native_capture_format_v1", [], |row| {
                    row.get(0)
                })?;
            drop(db);
            require_format_refusal(root.path())?;
            let db = Connection::open(path(root.path()))?;
            let after: Option<StampRow> = db
                .query_row(
                    "SELECT singleton,state_version,capture_version,hash_domain,registration_codec,row_digest,root_nonce
                     FROM native_capture_format_v1 ORDER BY singleton LIMIT 1",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                        ))
                    },
                )
                .optional()?;
            let after_count: i64 =
                db.query_row("SELECT COUNT(*) FROM native_capture_format_v1", [], |row| {
                    row.get(0)
                })?;
            check_eq!(before, after);
            check_eq!(before_count, after_count);
        }
        Ok(())
    }

    #[test]
    fn v12_stamp_without_nonce_refuses_without_backfill() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let db = Connection::open(path(root.path()))?;
        db.execute_batch(
            "DROP TABLE native_capture_format_v1;
             CREATE TABLE native_capture_format_v1 (
                singleton INTEGER PRIMARY KEY NOT NULL CHECK(singleton=1),
                state_version INTEGER NOT NULL CHECK(state_version>0),
                capture_version INTEGER NOT NULL CHECK(capture_version>0),
                hash_domain BLOB NOT NULL, row_digest BLOB NOT NULL
             ) WITHOUT ROWID;
             INSERT INTO native_capture_format_v1 VALUES (1,12,2,x'01',x'02');",
        )?;
        let before: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_capture_format_v1'",
            [],
            |row| row.get(0),
        )?;
        drop(db);
        require_format_refusal(root.path())?;
        let db = Connection::open(path(root.path()))?;
        let after: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_capture_format_v1'",
            [],
            |row| row.get(0),
        )?;
        check_eq!(before, after);
        let row: (i64, i64, Vec<u8>, Vec<u8>) = db.query_row(
            "SELECT state_version,capture_version,hash_domain,row_digest FROM native_capture_format_v1",
            [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        check_eq!(row, (12, 2, vec![1], vec![2]));
        Ok(())
    }

    #[test]
    fn oversized_or_wrong_typed_stamp_refuses_without_materializing_payloads()
    -> Result<(), Box<dyn Error>> {
        for mutation in [
            "UPDATE native_capture_format_v1 SET hash_domain=zeroblob(1048576)",
            "UPDATE native_capture_format_v1 SET row_digest=zeroblob(1048576)",
            "UPDATE native_capture_format_v1 SET state_version=x'01'",
            "UPDATE native_capture_format_v1 SET capture_version='bad'",
            "UPDATE native_capture_format_v1 SET registration_codec='bad'",
            "UPDATE native_capture_format_v1 SET hash_domain='text-domain'",
            "UPDATE native_capture_format_v1 SET row_digest='text-digest'",
            "UPDATE native_capture_format_v1 SET root_nonce=zeroblob(1048576)",
            "UPDATE native_capture_format_v1 SET root_nonce='text-nonce'",
        ] {
            let root = tempfile::tempdir()?;
            drop(open(root.path())?);
            let db = Connection::open(path(root.path()))?;
            db.execute_batch("PRAGMA ignore_check_constraints=ON")?;
            db.execute_batch(mutation)?;
            let before: StampShape = db.query_row(
                "SELECT typeof(state_version),typeof(capture_version),typeof(registration_codec),
                        typeof(hash_domain),length(hash_domain),
                        typeof(row_digest),length(row_digest),typeof(root_nonce),length(root_nonce)
                 FROM native_capture_format_v1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                    ))
                },
            )?;
            drop(db);
            require_format_refusal(root.path())?;
            let db = Connection::open(path(root.path()))?;
            let after: StampShape = db.query_row(
                "SELECT typeof(state_version),typeof(capture_version),typeof(registration_codec),
                        typeof(hash_domain),length(hash_domain),
                        typeof(row_digest),length(row_digest),typeof(root_nonce),length(root_nonce)
                 FROM native_capture_format_v1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                    ))
                },
            )?;
            check_eq!(before, after);
        }
        Ok(())
    }

    #[test]
    fn unknown_or_partial_native_namespace_refuses_before_catalog_ddl() -> Result<(), Box<dyn Error>>
    {
        for fixture in [
            "CREATE TABLE native_future_v1(id INTEGER PRIMARY KEY)",
            "CREATE TABLE native_workspace_v1(id INTEGER PRIMARY KEY)",
            "CREATE TABLE NATIVE_workspace_v1(id INTEGER PRIMARY KEY)",
        ] {
            let root = tempfile::tempdir()?;
            let directory = catalog_dir(root.path());
            std::fs::create_dir_all(&directory)?;
            let db = Connection::open(path(root.path()))?;
            db.execute_batch(fixture)?;
            drop(db);
            require_format_refusal(root.path())?;
            let db = Connection::open(path(root.path()))?;
            let journal_exists: i64 = db.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='idempotency_v2'",
                [],
                |row| row.get(0),
            )?;
            check_eq!(journal_exists, 0);
        }
        Ok(())
    }

    #[test]
    fn recast_native_schema_refuses_before_any_catalog_repair() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let db = Connection::open(path(root.path()))?;
        db.execute_batch(
            "DROP INDEX native_operation_workspace_idx_v1;
             CREATE INDEX native_operation_workspace_idx_v1 ON native_operation_v1(epoch)",
        )?;
        let before: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_operation_workspace_idx_v1'",
            [],
            |row| row.get(0),
        )?;
        drop(db);
        require_format_refusal(root.path())?;
        let db = Connection::open(path(root.path()))?;
        let after: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_operation_workspace_idx_v1'",
            [],
            |row| row.get(0),
        )?;
        check_eq!(before, after);
        Ok(())
    }

    #[test]
    fn oversized_valid_native_ddl_refuses_before_shared_schema_reader() -> Result<(), Box<dyn Error>>
    {
        let root = tempfile::tempdir()?;
        drop(open(root.path())?);
        let db = Connection::open(path(root.path()))?;
        let comment = "x".repeat(super::super::SCHEMA.len());
        db.execute_batch(&format!(
            "DROP INDEX native_operation_workspace_idx_v1;
             CREATE INDEX native_operation_workspace_idx_v1
             ON native_operation_v1(workspace, /* {comment} */ epoch)"
        ))?;
        let before: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_operation_workspace_idx_v1'",
            [],
            |row| row.get(0),
        )?;
        check!(before.len() > super::super::SCHEMA.len());
        drop(db);
        require_format_refusal(root.path())?;
        let db = Connection::open(path(root.path()))?;
        let after: String = db.query_row(
            "SELECT sql FROM sqlite_master WHERE name='native_operation_workspace_idx_v1'",
            [],
            |row| row.get(0),
        )?;
        check_eq!(before, after);
        Ok(())
    }
    #[test]
    fn live_nonce_observer_refuses_unfunded_and_cancelled_before_sql() -> Result<(), Box<dyn Error>>
    {
        use quanta_index_core::{
            RequestBudgetV1,
            index::{IndexError, WorkBudget, WorkLimits},
        };
        let root = tempfile::tempdir()?;
        let catalog = open(root.path())?;
        let limits = WorkLimits {
            reads: 2,
            writes: 0,
            bytes: 160,
            mutations: 0,
        };
        let mut work = WorkBudget::with_request(limits, RequestBudgetV1::unbounded());
        check!(matches!(
            catalog.observe_native_root_nonce_v1(&mut work),
            Err(IndexError::ResourceLimited)
        ));
        check_eq!(work.usage().reads, 0);
        let request = RequestBudgetV1::unbounded();
        request.cancel_handle().cancel();
        let mut work = WorkBudget::with_request(limits, request);
        check!(matches!(
            catalog.observe_native_root_nonce_v1(&mut work),
            Err(IndexError::Cancelled)
        ));
        check_eq!(work.usage().reads, 0);
        Ok(())
    }
}
