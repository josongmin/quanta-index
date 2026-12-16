//! The request's path predicate is distinct from the protected Source grant.

use serde::{Deserialize, Serialize};

pub const MAX_SOURCE_PATH_SCOPE_PATTERN_COUNT_V1: usize = 64;
pub const MAX_SOURCE_PATH_SCOPE_PATTERN_BYTES_V1: usize = 1024;
pub const MAX_SOURCE_PATH_SCOPE_TOTAL_BYTES_V1: usize = 4096;
pub const MAX_SOURCE_PATH_MATCH_CELLS_V1: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeTextPathOrderV1 {
    #[default]
    Score,
    Path,
}

impl NativeTextPathOrderV1 {
    pub fn accepts_score_v1(self, score: crate::FiniteScore) -> bool {
        match self {
            Self::Score => score.get() >= 0.0,
            Self::Path => score.get() == 1.0,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeProtectedTextPathOptionsV1 {
    /// A union of repository-relative inclusions followed by exclusions.
    pub scope: Vec<NativeSourcePathPatternV1>,
    pub order: NativeTextPathOrderV1,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeSourcePathPatternV1 {
    pub exclude: bool,
    /// Whole-component `**/` consumes complete directory prefixes, including
    /// zero directories. Other wildcards retain their case-sensitive semantics.
    pub glob: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum GlobToken {
    Literal(char),
    AnyNonSeparator,
    SingleStar,
    DoubleStar,
    RecursiveDirectories,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct GlobPattern {
    tokens: Vec<GlobToken>,
    has_wildcard: bool,
}

impl GlobPattern {
    fn new(pattern: &str) -> Self {
        let tokens = tokenize(pattern);
        let has_wildcard = tokens.iter().any(|token| {
            matches!(
                token,
                GlobToken::SingleStar | GlobToken::DoubleStar | GlobToken::RecursiveDirectories
            )
        });
        Self {
            tokens,
            has_wildcard,
        }
    }

    fn matches(&self, chars: &[char], rows: &mut Vec<bool>) -> bool {
        if !self.has_wildcard {
            return self.tokens.len() == chars.len()
                && self
                    .tokens
                    .iter()
                    .zip(chars)
                    .all(|(token, ch)| match token {
                        GlobToken::Literal(literal) => ch == literal,
                        GlobToken::AnyNonSeparator => *ch != '/',
                        GlobToken::SingleStar
                        | GlobToken::DoubleStar
                        | GlobToken::RecursiveDirectories => false,
                    });
        }
        let cells = 2 * (chars.len() + 1);
        if rows.len() < cells {
            rows.reserve_exact(cells - rows.len());
            rows.resize(cells, false);
        }
        matches_glob(&self.tokens, chars, rows)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSourcePathScopeV1 {
    include: Vec<GlobPattern>,
    exclude: Vec<GlobPattern>,
    tokens: usize,
}

/// Request-local workspace for evaluating a compiled Source path scope.
#[derive(Debug, Default)]
pub struct NativeSourcePathMatchScratchV1 {
    chars: Vec<char>,
    rows: Vec<bool>,
}

impl NativeSourcePathScopeV1 {
    fn check_pattern_bounds(patterns: &[NativeSourcePathPatternV1]) -> Result<usize, &'static str> {
        if patterns.len() > MAX_SOURCE_PATH_SCOPE_PATTERN_COUNT_V1 {
            return Err("source path scope has more than 64 patterns");
        }
        let mut bytes = 0;
        for pattern in patterns {
            let size = pattern
                .glob
                .len()
                .saturating_add(usize::from(pattern.exclude));
            if pattern.glob.is_empty() || size > MAX_SOURCE_PATH_SCOPE_PATTERN_BYTES_V1 {
                return Err("source path scope pattern is empty or exceeds 1024 bytes");
            }
            bytes += size;
        }
        if bytes > MAX_SOURCE_PATH_SCOPE_TOTAL_BYTES_V1 {
            return Err("source path scope exceeds 4096 bytes");
        }
        Ok(bytes)
    }

    /// Upper bound for compiled tokens plus the pattern vector slots. Call
    /// before retaining the matcher under an admitted request budget.
    pub fn backing_bytes(patterns: &[NativeSourcePathPatternV1]) -> Result<usize, &'static str> {
        let bytes = Self::check_pattern_bounds(patterns)?;
        Ok(bytes * std::mem::size_of::<GlobToken>()
            + 2 * patterns.len() * std::mem::size_of::<GlobPattern>())
    }

    pub fn validate_patterns(patterns: &[NativeSourcePathPatternV1]) -> Result<(), &'static str> {
        let _bytes = Self::check_pattern_bounds(patterns)?;
        for entry in patterns {
            if !crate::index::is_canonical_source_path(&entry.glob) {
                return Err("source path scope requires a canonical relative glob");
            }
            if entry.glob.contains(['[', ']', '{', '}', '\\']) {
                return Err("source path scope glob has an unsupported metacharacter");
            }
        }
        Ok(())
    }

    pub fn compile(patterns: &[NativeSourcePathPatternV1]) -> Result<Self, &'static str> {
        Self::validate_patterns(patterns)?;
        let mut include = Vec::with_capacity(patterns.len());
        let mut exclude = Vec::with_capacity(patterns.len());
        for entry in patterns {
            let pattern = entry.glob.as_str();
            let branch = if entry.exclude {
                &mut exclude
            } else {
                &mut include
            };
            branch.push(GlobPattern::new(pattern));
        }
        for branch in [&mut include, &mut exclude] {
            branch.sort_unstable();
            branch.dedup();
        }
        let tokens = include
            .iter()
            .chain(&exclude)
            .map(|pattern| pattern.tokens.len())
            .sum();
        Ok(Self {
            include,
            exclude,
            tokens,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.tokens == 0
    }

    /// Charge the worst-case DP cells, independent of include/exclude
    /// short-circuiting. Both axes of a local projected path share this charge.
    pub fn work_cells(&self, paths: &[&str]) -> Option<usize> {
        let cells = paths.iter().try_fold(0usize, |sum, path| {
            sum.checked_add(path.chars().count().checked_add(1)?)
        })?;
        cells.checked_mul(self.tokens)
    }

    /// Scratch for one verified path. Callers can keep the permit across
    /// successive paths because glob programs are evaluated sequentially.
    pub fn maximum_scratch_bytes() -> usize {
        (crate::index::MAX_SOURCE_PATH_BYTES + 1)
            * (std::mem::size_of::<char>() + 2 * std::mem::size_of::<bool>())
    }

    pub fn matches_paths(&self, paths: &[&str]) -> bool {
        self.matches_paths_with_scratch(paths, &mut NativeSourcePathMatchScratchV1::default())
    }

    pub fn matches_paths_with_scratch(
        &self,
        paths: &[&str],
        scratch: &mut NativeSourcePathMatchScratchV1,
    ) -> bool {
        if self.is_empty() || paths.is_empty() {
            return self.include.is_empty();
        }
        let NativeSourcePathMatchScratchV1 { chars, rows } = scratch;
        let mut any = |branch: &[GlobPattern]| {
            paths.iter().any(|path| {
                chars.clear();
                chars.reserve_exact(path.len());
                chars.extend(path.chars());
                branch.iter().any(|pattern| pattern.matches(chars, rows))
            })
        };
        (self.include.is_empty() || any(&self.include))
            && (self.exclude.is_empty() || !any(&self.exclude))
    }
}

fn tokenize(pattern: &str) -> Vec<GlobToken> {
    let mut chars = pattern.chars().peekable();
    let mut tokens = Vec::with_capacity(pattern.len());
    while let Some(ch) = chars.next() {
        let token = match ch {
            '*' if chars.next_if_eq(&'*').is_some() => {
                if matches!(
                    tokens.last(),
                    None | Some(GlobToken::Literal('/') | GlobToken::RecursiveDirectories)
                ) && chars.next_if_eq(&'/').is_some()
                {
                    GlobToken::RecursiveDirectories
                } else {
                    GlobToken::DoubleStar
                }
            }
            '*' => GlobToken::SingleStar,
            '?' => GlobToken::AnyNonSeparator,
            literal => GlobToken::Literal(literal),
        };
        tokens.push(token);
    }
    tokens
}

fn matches_glob(pattern: &[GlobToken], chars: &[char], rows: &mut [bool]) -> bool {
    let row_len = chars.len() + 1;
    let (mut suffix, mut current) = rows[..2 * row_len].split_at_mut(row_len);
    suffix.fill(false);
    suffix[chars.len()] = true;
    for token in pattern.iter().rev() {
        // For a whole-component `**/`, only an actual slash can end the
        // consumed prefix. Zero directories starts the suffix at this index.
        let mut after_directory_matches = false;
        for index in (0..=chars.len()).rev() {
            let ch = chars.get(index).copied();
            current[index] = match token {
                GlobToken::Literal(literal) => ch == Some(*literal) && suffix[index + 1],
                GlobToken::AnyNonSeparator => ch.is_some_and(|ch| ch != '/') && suffix[index + 1],
                GlobToken::SingleStar => {
                    suffix[index] || (ch.is_some_and(|ch| ch != '/') && current[index + 1])
                }
                GlobToken::DoubleStar => suffix[index] || (ch.is_some() && current[index + 1]),
                GlobToken::RecursiveDirectories => {
                    if ch == Some('/') {
                        after_directory_matches |= suffix[index + 1];
                    }
                    suffix[index] || after_directory_matches
                }
            };
        }
        std::mem::swap(&mut suffix, &mut current);
    }
    suffix[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_width_scope_matches_without_dynamic_programming_rows() {
        let pattern = GlobPattern::new("pkg/?.rs");
        let mut rows = Vec::new();
        for (path, expected) in [
            ("pkg/é.rs", true),
            ("pkg//.rs", false),
            ("pkg/xy.rs", false),
            ("pkg/x.ts", false),
        ] {
            let chars: Vec<_> = path.chars().collect();
            assert_eq!(pattern.matches(&chars, &mut rows), expected, "{path}");
        }
        assert!(rows.is_empty());
    }

    #[test]
    fn path_scope_preserves_recursive_exclusion_and_unicode_case()
    -> Result<(), Box<dyn std::error::Error>> {
        let entry = |glob: &str, exclude| NativeSourcePathPatternV1 {
            exclude,
            glob: glob.into(),
        };
        let scope = NativeSourcePathScopeV1::compile(&[
            entry("src/**/?.rs", false),
            entry("src/**/🚫.rs", true),
        ])?;
        for path in ["src/é.rs", "src/nested/漢.rs"] {
            assert!(scope.matches_paths(&[path]), "{path}");
        }
        assert!(scope.matches_paths(&["docs/longer/first-axis.rs", "src/é.rs"]));
        assert!(!scope.matches_paths(&["src/nested/漢.rs", "src/🚫.rs"]));
        assert!(!scope.matches_paths(&["src/🚫.rs", "src/nested/漢.rs"]));
        for path in [
            "Src/é.rs",
            "src/a.RS",
            "src/🚫.rs",
            "src/b/🚫.rs",
            "src/ab.rs",
            "src/nested/ab.rs",
        ] {
            assert!(!scope.matches_paths(&[path]), "{path}");
        }
        for glob in ["**/main.rs", "**/**/main.rs"] {
            let anchored = NativeSourcePathScopeV1::compile(&[entry(glob, false)])?;
            assert!(anchored.matches_paths(&["main.rs"]));
            assert!(anchored.matches_paths(&["src/pkg/main.rs"]));
            assert!(!anchored.matches_paths(&["src/domain.rs"]));
        }
        let restricted = NativeSourcePathScopeV1::compile(&[entry("src/private/**", true)])?;
        assert!(restricted.matches_paths(&["docs/file.md"]));
        assert!(!restricted.matches_paths(&["src/private/file.md"]));
        let literal = NativeSourcePathScopeV1::compile(&[entry("!file.rs", false)])?;
        assert!(literal.matches_paths(&["!file.rs"]));
        assert!(!literal.matches_paths(&["file.rs"]));
        for invalid in ["./src/*", "src//*.rs", "src/[ab].rs", "", "../src/*"] {
            assert!(
                NativeSourcePathScopeV1::compile(&[entry(invalid, false)]).is_err(),
                "{invalid}"
            );
        }
        Ok(())
    }
}
