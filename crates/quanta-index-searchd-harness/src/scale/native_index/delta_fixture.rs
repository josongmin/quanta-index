//! Deterministic source changes shared by the measured lifecycle and the FULL oracle.

use anyhow::{Result, ensure};

use super::DELTA_TOKEN;
use crate::source_fixture::ScopedFile;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeDelta {
    pub files: usize,
    pub rename: bool,
}

impl Default for NativeDelta {
    fn default() -> Self {
        Self {
            files: 1,
            rename: false,
        }
    }
}

impl NativeDelta {
    pub fn validate(self, corpus_files: usize) -> Result<()> {
        ensure!(
            (1..=1000).contains(&self.files) && self.files <= corpus_files,
            "Native DELTA must change 1..=1000 available files"
        );
        ensure!(
            !self.rename || self.files == 1,
            "Native rename requires one file"
        );
        Ok(())
    }

    pub(super) fn postimages(self, corpus: &[ScopedFile]) -> Result<Vec<ScopedFile>> {
        self.validate(corpus.len())?;
        let mut files = corpus[..self.files].to_vec();
        for file in &mut files {
            if self.rename {
                file.repo_relative_path.push_str(".renamed.rs");
            } else {
                file.content.push_str("\n// ");
                file.content.push_str(DELTA_TOKEN);
                file.content.push('\n');
            }
        }
        Ok(files)
    }

    pub(super) fn kind(self) -> &'static str {
        if self.rename { "rename" } else { "replace" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_delta_only_changes_the_selected_axis() -> Result<()> {
        let initial = [ScopedFile {
            source_repo_id: "repo0".into(),
            repo_relative_path: "src/file_0.rs".into(),
            content: "original".into(),
        }];
        let replaced = NativeDelta::default().postimages(&initial)?;
        assert_eq!(
            replaced[0].repo_relative_path,
            initial[0].repo_relative_path
        );
        assert_eq!(replaced[0].content, format!("original\n// {DELTA_TOKEN}\n"));
        let renamed = NativeDelta {
            files: 1,
            rename: true,
        }
        .postimages(&initial)?;
        assert_eq!(renamed[0].repo_relative_path, "src/file_0.rs.renamed.rs");
        assert_eq!(renamed[0].content, initial[0].content);
        assert!(
            NativeDelta {
                files: 100,
                rename: false
            }
            .postimages(&initial)
            .is_err()
        );
        assert!(
            NativeDelta {
                files: 2,
                rename: true
            }
            .validate(16)
            .is_err()
        );
        Ok(())
    }
}
