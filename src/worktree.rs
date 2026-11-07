//! Git worktree lifecycle and orphan directory scanner.

use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

use crate::git_cmd::{get_worktree_porcelain, prune_worktrees, GitError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub head_sha: String,
    pub branch: Option<String>,
    pub is_bare: bool,
    pub is_locked: bool,
    pub is_orphaned: bool,
}

impl WorktreeInfo {
    pub fn is_main_worktree(&self) -> bool {
        self.path.join(".git").is_dir()
    }
}

/// Parses raw porcelain output from `git worktree list --porcelain`.
pub fn parse_worktree_porcelain(raw_output: &str) -> Vec<WorktreeInfo> {
    let mut worktrees = Vec::new();
    let blocks = raw_output.split("\n\n");

    for block in blocks {
        let lines: Vec<&str> = block.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        if lines.is_empty() {
            continue;
        }

        let mut path = PathBuf::new();
        let mut head_sha = String::new();
        let mut branch = None;
        let mut is_bare = false;
        let mut is_locked = false;
        let mut is_prunable = false;

        for line in lines {
            if let Some(p) = line.strip_prefix("worktree ") {
                path = PathBuf::from(p.trim());
            } else if let Some(sha) = line.strip_prefix("HEAD ") {
                head_sha = sha.trim().to_string();
            } else if let Some(b) = line.strip_prefix("branch ") {
                let short_branch = b
                    .trim()
                    .strip_prefix("refs/heads/")
                    .unwrap_or(b.trim())
                    .to_string();
                branch = Some(short_branch);
            } else if line == "bare" {
                is_bare = true;
            } else if line.starts_with("locked") {
                is_locked = true;
            } else if line.starts_with("prunable") {
                is_prunable = true;
            }
        }

        if !path.as_os_str().is_empty() {
            // Check if path actually exists on the filesystem
            let exists_on_disk = path.exists();
            let is_orphaned = !exists_on_disk || is_prunable;

            worktrees.push(WorktreeInfo {
                path,
                head_sha,
                branch,
                is_bare,
                is_locked,
                is_orphaned,
            });
        }
    }

    worktrees
}

/// Audits all git worktrees in the repository and checks their filesystem existence.
pub fn audit_worktrees(cwd: &Path) -> Result<Vec<WorktreeInfo>, GitError> {
    let output = get_worktree_porcelain(cwd)?;
    Ok(parse_worktree_porcelain(&output))
}

/// Prunes orphaned worktrees using `git worktree prune`.
pub fn prune_orphans(cwd: &Path) -> Result<(), GitError> {
    prune_worktrees(cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_worktree_porcelain() {
        let sample = "worktree /path/to/main\n\
                      HEAD 1234567890abcdef1234567890abcdef12345678\n\
                      branch refs/heads/main\n\
                      \n\
                      worktree /nonexistent/orphaned/path\n\
                      HEAD abcdef1234567890abcdef1234567890abcdef12\n\
                      branch refs/heads/feature-x\n\
                      prunable gitdir file points to non-existent location\n";

        let wts = parse_worktree_porcelain(sample);
        assert_eq!(wts.len(), 2);
        assert_eq!(wts[0].branch.as_deref(), Some("main"));
        assert_eq!(wts[1].branch.as_deref(), Some("feature-x"));
        assert!(wts[1].is_orphaned);
    }
}
