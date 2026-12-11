//! `CodeSearch` match positions on retained path pages.
//!
//! Each ranked row arrives with its file's representative match, computed by
//! the scan (or carried by a cached ranking); this step never re-scores or
//! re-chooses it. A path match goes on the wire as is. A content match gains
//! the Legacy excerpt, read from the row's verified Source bytes: up to
//! [`quanta_index_contract::native_protocol::NATIVE_CODE_SEARCH_CONTEXT_BYTES`]
//! on each side of the match, inside the
//! Source, with both edges moved inward to UTF-8 boundaries. A Source over
//! [`MAX_NATIVE_CODE_SEARCH_EXCERPT_SOURCE_BYTES`] keeps its match lines and
//! carries no excerpt. Every read and every retained byte is charged to the
//! page's request.

use crate::native_result::ResultValue;
use crate::native_text_result::CodeSearchPageMatch;
use quanta_index_contract::index::ObjectRef;
use quanta_index_contract::native_protocol::{
    MAX_NATIVE_CODE_SEARCH_EXCERPT_SOURCE_BYTES, NativeCodeSearchExcerpt, NativeCodeSearchMatch,
    NativeTextPathPageV1,
};
use quanta_index_core::index::{
    IndexError, MemoryLease, MemoryLifetime, WorkBudget, ports::ImmutableObjectPort,
};
use quanta_index_lexical::native::OwnedCodeSearchExcerpt;

/// Attach each row's `CodeSearch` match to `page`, in row order. A page whose
/// rows carry no match, such as a non-`CodeSearch` query, is left unchanged.
pub(super) fn attach_code_search_matches(
    mut page: ResultValue<NativeTextPathPageV1>,
    witnesses: &mut [Option<CodeSearchPageMatch>],
    require_verified_excerpt: bool,
    objects: &dyn ImmutableObjectPort,
    work: &mut WorkBudget,
) -> Result<ResultValue<NativeTextPathPageV1>, IndexError> {
    if witnesses.iter().all(Option::is_none) {
        return Ok(page);
    }
    let hits = &page.result.ranked.ranking.hits;
    if witnesses.len() != hits.len() {
        return Err(IndexError::BackendViolation(
            "CodeSearch witnesses differ from the page rows".into(),
        ));
    }
    let list_bytes = hits
        .len()
        .checked_mul(std::mem::size_of::<Option<NativeCodeSearchMatch>>())
        .ok_or(IndexError::ResourceLimited)
        .and_then(|bytes| u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited))?;
    let needed_leases = witnesses
        .iter()
        .filter(|witness| matches!(witness, Some(CodeSearchPageMatch::Content { .. })))
        .count()
        .checked_add(1)
        .ok_or(IndexError::ResourceLimited)?;
    if page
        .payload_memory
        .capacity()
        .saturating_sub(page.payload_memory.len())
        < needed_leases
    {
        return Err(IndexError::BackendViolation(
            "CodeSearch page lacks funded lease capacity".into(),
        ));
    }
    let list_grant = work.reserve_memory(list_bytes, MemoryLifetime::Retained)?;
    let mut matches = Vec::new();
    matches
        .try_reserve_exact(hits.len())
        .map_err(|_error| IndexError::ResourceLimited)?;
    if matches.capacity() > hits.len() {
        return Err(IndexError::ResourceLimited);
    }
    page.payload_memory.push(list_grant);
    for witness in witnesses {
        work.checkpoint()?;
        matches.push(match witness.take() {
            None => None,
            Some(CodeSearchPageMatch::Path { start, end }) => {
                Some(NativeCodeSearchMatch::Path { start, end })
            }
            Some(CodeSearchPageMatch::Content {
                start,
                end,
                start_line,
                end_line,
                body,
                body_bytes,
                excerpt,
            }) => {
                let (excerpt, grant) = if let Some(excerpt) = excerpt {
                    let (excerpt, grant) = excerpt.into_parts();
                    (Some(excerpt), grant)
                } else if body_bytes > MAX_NATIVE_CODE_SEARCH_EXCERPT_SOURCE_BYTES {
                    (None, None)
                } else if require_verified_excerpt {
                    return Err(IndexError::BackendViolation(
                        "protected CodeSearch result lacks its verified excerpt".into(),
                    ));
                } else {
                    content_excerpt(body, body_bytes, start, end, objects, work)?
                };
                page.payload_memory.push(grant);
                Some(NativeCodeSearchMatch::Content {
                    start,
                    end,
                    start_line,
                    end_line,
                    excerpt,
                })
            }
        });
    }
    page.result.code_search = matches;
    page.result.validate_code_search().map_err(|message| {
        IndexError::BackendViolation(format!("CodeSearch page matches: {message}"))
    })?;
    work.checkpoint()?;
    Ok(page)
}

/// The Legacy excerpt of one content match and the grant for its text.
fn content_excerpt(
    body: ObjectRef,
    body_bytes: u64,
    start: u64,
    end: u64,
    objects: &dyn ImmutableObjectPort,
    work: &mut WorkBudget,
) -> Result<(Option<NativeCodeSearchExcerpt>, Option<MemoryLease>), IndexError> {
    let mut excerpt = None;
    objects.visit_utf8_leaf(body, body_bytes, work, &mut |raw, work| {
        excerpt = Some(OwnedCodeSearchExcerpt::from_text(raw, start, end, work)?);
        Ok(())
    })?;
    let excerpt = excerpt.ok_or_else(|| {
        IndexError::BackendViolation("CodeSearch Source body was not visited".into())
    })?;
    let (excerpt, grant) = excerpt.into_parts();
    Ok((Some(excerpt), grant))
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_lexical::native::legacy_context_window;

    #[test]
    fn path_match_finalization_requires_prepaid_lease_capacity()
    -> Result<(), Box<dyn std::error::Error>> {
        use quanta_index_contract::index::{
            CollectionId, Digest, IndexInstanceId, OwnerKey, ProducerId, SlotId, StableOwnerId,
            TenantId, ViewRef, WorkspaceKey, WorktreeId,
        };
        use quanta_index_contract::native_protocol::{
            NativeReadSessionId, NativeTextCoverage, NativeTextHit, NativeTextPathRankingV1,
            NativeTextResult,
        };
        use quanta_index_contract::{FiniteScore, RepoId};
        use quanta_index_core::RequestBudgetV1;
        use quanta_index_core::index::WorkLimits;
        use std::time::Duration;

        let directory = tempfile::tempdir()?;
        let objects = quanta_index_storage::FileObjectStore::open(directory.path().join("store"))?;
        let repo = RepoId::new("repo")?;
        let score = FiniteScore::new(1.0)?;
        let view = ViewRef {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 1,
            sequence: 1,
            digest: Digest([5; 32]),
        };
        let make_page = |lease_slots| ResultValue {
            result: NativeTextPathPageV1 {
                session: NativeReadSessionId([6; 32]),
                ranked: NativeTextPathRankingV1 {
                    ranking: NativeTextResult {
                        view,
                        instance: IndexInstanceId([7; 16]),
                        coverage: NativeTextCoverage::CoreRequired,
                        artifact: ObjectRef(Digest([8; 32])),
                        matched: 1,
                        exhaustive: true,
                        hits: vec![NativeTextHit {
                            owner: OwnerKey {
                                producer: ProducerId([9; 16]),
                                stable_id: StableOwnerId([10; 16]),
                            },
                            source: ObjectRef(Digest([11; 32])),
                            path: "a.rs".into(),
                            score,
                        }],
                    },
                    repositories: vec![repo.clone()],
                },
                remaining: 1,
                after: None,
                code_search: Vec::new(),
            },
            payload_memory: Vec::with_capacity(lease_slots),
            _capacity_memory: None,
        };
        let mut witness = [Some(CodeSearchPageMatch::Path { start: 0, end: 1 })];
        let mut work = WorkBudget::with_request(
            WorkLimits {
                reads: 0,
                writes: 0,
                bytes: 0,
                mutations: 0,
            },
            RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        assert!(matches!(
            attach_code_search_matches(make_page(0), &mut witness, false, &objects, &mut work),
            Err(IndexError::BackendViolation(_))
        ));
        let page =
            attach_code_search_matches(make_page(1), &mut witness, false, &objects, &mut work)?;
        assert_eq!(page.payload_memory.len(), 1);
        assert_eq!(page.payload_memory.capacity(), 1);
        assert_eq!(
            page.result.code_search,
            vec![Some(NativeCodeSearchMatch::Path { start: 0, end: 1 })]
        );

        // A protected projection has no second object read to fall back to.
        let content = |excerpt| {
            Some(CodeSearchPageMatch::Content {
                start: 0,
                end: 1,
                start_line: 1,
                end_line: 1,
                body: ObjectRef(Digest([12; 32])),
                body_bytes: 3,
                excerpt,
            })
        };
        assert!(matches!(
            attach_code_search_matches(
                make_page(2),
                &mut [content(None)],
                true,
                &objects,
                &mut work
            ),
            Err(IndexError::BackendViolation(_))
        ));
        let excerpt = OwnedCodeSearchExcerpt::from_text("abc", 0, 1, &work)?;
        let page = attach_code_search_matches(
            make_page(2),
            &mut [content(Some(excerpt))],
            true,
            &objects,
            &mut work,
        )?;
        assert!(matches!(
            page.result.code_search.as_slice(),
            [Some(NativeCodeSearchMatch::Content { excerpt: Some(excerpt), .. })]
                if excerpt.text == "abc"
        ));
        assert_eq!(work.usage().reads, 0);
        Ok(())
    }

    fn window(raw: &str, start: u64, end: u64) -> Option<(usize, usize)> {
        match legacy_context_window(raw, start, end) {
            Ok(range) => Some((range.start, range.end)),
            Err(_refused) => None,
        }
    }

    #[test]
    fn small_sources_show_the_whole_file() {
        // "todo!()\nfn main() {}\n" is 21 bytes; `main` is 11..15.
        assert_eq!(window("todo!()\nfn main() {}\n", 11, 15), Some((0, 21)));
        // A match at the first or last byte still clips to the file.
        assert_eq!(window("abc", 0, 1), Some((0, 3)));
        assert_eq!(window("abc", 2, 3), Some((0, 3)));
    }

    #[test]
    fn long_sources_show_120_bytes_on_each_side() {
        let raw = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
        // `needle` is 300..306; the window is 180..426.
        assert_eq!(window(&raw, 300, 306), Some((180, 426)));
        // Near either edge only the in-file side is clipped.
        assert_eq!(window(&raw, 10, 16), Some((0, 136)));
        assert_eq!(window(&raw, 590, 596), Some((470, 606)));
    }

    #[test]
    fn edges_move_inward_to_utf8_boundaries() {
        // `é` is two bytes. Here 120 bytes before `x` (at 121) is byte 1, the
        // middle of the leading `é`, so the window starts at 2.
        let raw = format!("\u{e9}{}x{}\u{e9}", "a".repeat(119), "b".repeat(119));
        assert_eq!(raw.len(), 2 + 119 + 1 + 119 + 2);
        // 120 bytes after `x` (ends at 122) is byte 242, the middle of the
        // trailing `é` at 241..243, so the window ends at 241.
        assert_eq!(window(&raw, 121, 122), Some((2, 241)));
    }

    #[test]
    fn misaligned_or_empty_matches_are_refused() {
        let raw = "\u{e9}t\u{e9}";
        assert_eq!(window(raw, 1, 2), None, "split inside `é`");
        assert_eq!(window(raw, 2, 2), None, "empty");
        assert_eq!(window(raw, 3, 2), None, "reversed");
        assert_eq!(window(raw, 2, 9), None, "past the end");
        assert_eq!(window(raw, 2, 3), Some((0, 5)));
    }

    /// Over generated mixed-width texts and matches, the window holds the
    /// match, both edges are UTF-8 boundaries within 120 bytes of the match
    /// and inside the text, and no boundary further out is left unused.
    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "generated window properties are asserted against independent bounds"
    )]
    fn generated_windows_are_the_widest_aligned_ones_in_reach() -> Result<(), String> {
        const UNITS: [&str; 5] = ["a", "\n", "\u{e9}", "\u{20ac}", "\u{1f600}"];
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut draw = |bound: usize| -> Result<usize, String> {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let value = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
            let bound = u64::try_from(bound).map_err(|error| error.to_string())?;
            let index = value.checked_rem(bound).ok_or("empty draw")?;
            usize::try_from(index).map_err(|error| error.to_string())
        };
        let reach = 120_usize;
        for _ in 0..400 {
            let mut raw = String::new();
            for _ in 0..draw(160)? {
                raw.push_str(UNITS.get(draw(UNITS.len())?).ok_or("unit")?);
            }
            let boundaries = (0..=raw.len())
                .filter(|index| raw.is_char_boundary(*index))
                .collect::<Vec<_>>();
            if boundaries.len() < 2 {
                continue;
            }
            let first = draw(boundaries.len().saturating_sub(1))?;
            let last = first.saturating_add(1).saturating_add(draw(4)?);
            let (Some(&start), Some(&end)) = (
                boundaries.get(first),
                boundaries.get(last.min(boundaries.len().saturating_sub(1))),
            ) else {
                return Err("generated match lost its boundaries".into());
            };
            let wire = |value: usize| u64::try_from(value).map_err(|error| error.to_string());
            let range = legacy_context_window(&raw, wire(start)?, wire(end)?)
                .map_err(|error| format!("{raw:?} {start}..{end}: {error}"))?;
            let low = start.saturating_sub(reach);
            let high = end.saturating_add(reach).min(raw.len());
            let case = format!("{raw:?} {start}..{end} -> {range:?}");
            assert!(range.start <= start && end <= range.end, "{case}");
            assert!(low <= range.start && range.end <= high, "{case}");
            assert!(raw.get(range.clone()).is_some(), "{case}");
            assert!(
                !boundaries
                    .iter()
                    .any(|edge| (low..range.start).contains(edge)
                        || (range.end.saturating_add(1)..=high).contains(edge)),
                "{case}"
            );
        }
        Ok(())
    }
}
