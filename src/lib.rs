//! git-drift: Smart Git garbage collector detecting squash-merged branches
//! via commit patch-id diff hashing and orphan worktree inspection.

pub mod branch;
pub mod cli;
pub mod git_cmd;
pub mod patch_id;
pub mod reporter;
pub mod worktree;

use std::path::Path;
use serde::{Deserialize, Serialize};

use branch::audit_all_branches;
use git_cmd::{delete_branch, detect_target_branch, get_repo_root, is_git_repository, GitError};
use reporter::DriftReport;
use worktree::{audit_worktrees, prune_orphans};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneSummary {
    pub deleted_branches: Vec<String>,
    pub failed_branches: Vec<(String, String)>,
    pub pruned_worktrees: bool,
}

/// Runs a complete branch and worktree drift analysis against a Git repository.
pub fn run_audit(repo_path: &Path, target_branch: Option<&str>) -> Result<DriftReport, GitError> {
    if !is_git_repository(repo_path) {
        return Err(GitError::NotARepository(repo_path.to_path_buf()));
    }

    let repo_root = get_repo_root(repo_path)?;
    let target = detect_target_branch(&repo_root, target_branch)?;

    let branches = audit_all_branches(&repo_root, &target)?;
    let worktrees = audit_worktrees(&repo_root)?;

    Ok(DriftReport::new(
        &repo_root.display().to_string(),
        &target,
        branches,
        worktrees,
    ))
}

/// Executes safe branch deletion and orphaned worktree cleanup according to configuration.
pub fn prune_drift(
    repo_path: &Path,
    report: &DriftReport,
    force: bool,
    include_remote_gone: bool,
) -> Result<PruneSummary, GitError> {
    let repo_root = get_repo_root(repo_path)?;
    let mut deleted = Vec::new();
    let mut failed = Vec::new();

    // 1. Delete safe branches (Directly merged & Verified squash-merged)
    for b in report.safe_branches() {
        // Direct merged can be deleted with -d; squash-merged needs -D because git doesn't recognize the commit hash
        let requires_force = force || matches!(b.status, branch::BranchStatus::SquashMerged { .. });
        match delete_branch(&repo_root, &b.name, requires_force) {
            Ok(_) => deleted.push(b.name.clone()),
            Err(e) => failed.push((b.name.clone(), e.to_string())),
        }
    }

    // 2. Delete gone-on-remote branches if configured
    if include_remote_gone {
        for b in report.gone_remote_branches() {
            if !deleted.contains(&b.name) {
                match delete_branch(&repo_root, &b.name, force) {
                    Ok(_) => deleted.push(b.name.clone()),
                    Err(e) => failed.push((b.name.clone(), e.to_string())),
                }
            }
        }
    }

    // 3. Prune orphaned worktrees if any are detected
    let mut pruned_worktrees = false;
    if !report.orphaned_worktrees().is_empty() {
        if prune_orphans(&repo_root).is_ok() {
            pruned_worktrees = true;
        }
    }

    Ok(PruneSummary {
        deleted_branches: deleted,
        failed_branches: failed,
        pruned_worktrees,
    })
}
