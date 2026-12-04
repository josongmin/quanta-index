use quanta_index_contract::index::Digest;
use quanta_index_lexical::native::TextRecipe;

/// Freeze the Tree policy used by cross-process producers that cannot link
/// this SQLite-backed adapter. The digest includes the term dictionary and
/// path postings layouts.
#[test]
fn native_full_process_fixture_text_policy_matches_recipe_contract() {
    assert_eq!(
        TextRecipe::new(Digest([31; 32])).output_policy(),
        Digest([
            206, 198, 42, 189, 225, 13, 22, 255, 108, 112, 49, 163, 97, 16, 35, 142, 207, 184, 153,
            109, 28, 15, 145, 204, 31, 64, 195, 27, 26, 80, 171, 176,
        ])
    );
    assert_eq!(
        TextRecipe::new(Digest([31; 32])).retained_source_tree_policy_v20(),
        Some(Digest([
            11, 34, 232, 218, 194, 139, 191, 146, 78, 100, 117, 64, 140, 141, 169, 115, 202, 243,
            45, 220, 179, 43, 208, 223, 133, 230, 168, 17, 185, 192, 175, 197,
        ])),
    );
    assert_eq!(
        TextRecipe::segmented_full(Digest([31; 32])).retained_source_tree_policy_v20(),
        None,
    );
}
