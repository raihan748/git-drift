//! Branch metadata, merge-base, and commit log analysis.

use std::path::Path;
use serde::{Deserialize, Serialize};

use crate::git_cmd::{
    get_commit_patch, get_diff, get_merge_base, get_recent_commit_shas, get_rev_counts,
    list_raw_branches, GitError, RawBranchRecord,
};
use crate::patch_id::compute_patch_id;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BranchStatus {
    MergedDirect,
    SquashMerged {
        upstream_commit: String,
        patch_id: String,
    },
    ActiveDiverged {
        ahead_count: usize,
        behind_count: usize,
    },
    GoneOnRemote,
}

impl std::fmt::Display for BranchStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BranchStatus::MergedDirect => write!(f, "Merged (Direct)"),
            BranchStatus::SquashMerged { upstream_commit, .. } => {
                let short_sha = if upstream_commit.len() >= 7 {
                    &upstream_commit[..7]
                } else {
                    upstream_commit
                };
                write!(f, "Squash-Merged (in {})", short_sha)
            }
            BranchStatus::ActiveDiverged {
                ahead_count,
                behind_count,
            } => {
                write!(f, "Active (+{} / -{})", ahead_count, behind_count)
            }
            BranchStatus::GoneOnRemote => write!(f, "Gone on Remote"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub head_sha: String,
    pub upstream: Option<String>,
    pub status: BranchStatus,
    pub last_commit_date: String,
    pub last_commit_author: String,
}

impl BranchInfo {
    pub fn is_safe_to_prune(&self) -> bool {
        matches!(
            self.status,
            BranchStatus::MergedDirect | BranchStatus::SquashMerged { .. }
        )
    }
}

/// Audits a single branch against the target branch.
pub fn audit_branch(
    cwd: &Path,
    raw: &RawBranchRecord,
    target_branch: &str,
) -> Result<BranchInfo, GitError> {
    // 1. Check rev counts between target and branch
    let (ahead, behind) = get_rev_counts(cwd, target_branch, &raw.name)?;

    if ahead == 0 {
        return Ok(BranchInfo {
            name: raw.name.clone(),
            head_sha: raw.head_sha.clone(),
            upstream: raw.upstream.clone(),
            status: BranchStatus::MergedDirect,
            last_commit_date: raw.committer_date.clone(),
            last_commit_author: raw.author.clone(),
        });
    }

    // 2. Branch has commits ahead. Find merge-base with target branch.
    if let Ok(merge_base) = get_merge_base(cwd, target_branch, &raw.name) {
        // Compute cumulative diff from merge base to branch head
        let range = format!("{}..{}", merge_base, raw.name);
        if let Ok(diff) = get_diff(cwd, &range) {
            let branch_patch_id = compute_patch_id(&diff);

            if !branch_patch_id.is_empty()
                && branch_patch_id != "0000000000000000000000000000000000000000"
            {
                // Inspect candidate commits on target branch (up to 100 recent commits)
                if let Ok(candidates) = get_recent_commit_shas(cwd, target_branch, 100) {
                    for candidate in candidates {
                        if let Ok(commit_diff) = get_commit_patch(cwd, &candidate) {
                            let commit_patch_id = compute_patch_id(&commit_diff);
                            if commit_patch_id == branch_patch_id {
                                return Ok(BranchInfo {
                                    name: raw.name.clone(),
                                    head_sha: raw.head_sha.clone(),
                                    upstream: raw.upstream.clone(),
                                    status: BranchStatus::SquashMerged {
                                        upstream_commit: candidate,
                                        patch_id: branch_patch_id,
                                    },
                                    last_commit_date: raw.committer_date.clone(),
                                    last_commit_author: raw.author.clone(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Check if remote tracking branch is gone
    if let Some(track) = &raw.track {
        if track.contains("gone") {
            return Ok(BranchInfo {
                name: raw.name.clone(),
                head_sha: raw.head_sha.clone(),
                upstream: raw.upstream.clone(),
                status: BranchStatus::GoneOnRemote,
                last_commit_date: raw.committer_date.clone(),
                last_commit_author: raw.author.clone(),
            });
        }
    }

    // 4. Otherwise it is active and diverged
    Ok(BranchInfo {
        name: raw.name.clone(),
        head_sha: raw.head_sha.clone(),
        upstream: raw.upstream.clone(),
        status: BranchStatus::ActiveDiverged {
            ahead_count: ahead,
            behind_count: behind,
        },
        last_commit_date: raw.committer_date.clone(),
        last_commit_author: raw.author.clone(),
    })
}

/// Audits all local branches in the repository except the target branch itself.
pub fn audit_all_branches(cwd: &Path, target_branch: &str) -> Result<Vec<BranchInfo>, GitError> {
    let raw_branches = list_raw_branches(cwd)?;
    let mut infos = Vec::new();

    for raw in raw_branches {
        if raw.name == target_branch {
            continue;
        }
        let info = audit_branch(cwd, &raw, target_branch)?;
        infos.push(info);
    }

    Ok(infos)
}
