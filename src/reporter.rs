//! Terminal ANSI colored table and JSON drift exporter.

use colored::Colorize;
use serde::{Deserialize, Serialize};

use crate::branch::{BranchInfo, BranchStatus};
use crate::worktree::WorktreeInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriftReport {
    pub repo_root: String,
    pub target_branch: String,
    pub branches: Vec<BranchInfo>,
    pub worktrees: Vec<WorktreeInfo>,
}

impl DriftReport {
    pub fn new(
        repo_root: &str,
        target_branch: &str,
        branches: Vec<BranchInfo>,
        worktrees: Vec<WorktreeInfo>,
    ) -> Self {
        Self {
            repo_root: repo_root.to_string(),
            target_branch: target_branch.to_string(),
            branches,
            worktrees,
        }
    }

    pub fn safe_branches(&self) -> Vec<&BranchInfo> {
        self.branches.iter().filter(|b| b.is_safe_to_prune()).collect()
    }

    pub fn active_branches(&self) -> Vec<&BranchInfo> {
        self.branches
            .iter()
            .filter(|b| matches!(b.status, BranchStatus::ActiveDiverged { .. }))
            .collect()
    }

    pub fn gone_remote_branches(&self) -> Vec<&BranchInfo> {
        self.branches
            .iter()
            .filter(|b| matches!(b.status, BranchStatus::GoneOnRemote))
            .collect()
    }

    pub fn orphaned_worktrees(&self) -> Vec<&WorktreeInfo> {
        self.worktrees.iter().filter(|w| w.is_orphaned).collect()
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn render_ansi(&self) -> String {
        let mut out = String::new();

        out.push_str(&format!(
            "\n{} {} (target: {})\n\n",
            "git-drift repository analysis:".bold(),
            self.repo_root.cyan(),
            self.target_branch.green().bold()
        ));

        // 1. Branch table
        out.push_str(&format!("{}\n", "Branch Drift Audit".bold().underline()));
        if self.branches.is_empty() {
            out.push_str("  No secondary local branches found.\n\n");
        } else {
            out.push_str(&format!(
                "  {:<26} {:<28} {:<18} {:<16} {:<15}\n",
                "BRANCH".bold(),
                "STATUS".bold(),
                "UPSTREAM/PATCH-ID".bold(),
                "LAST COMMIT".bold(),
                "AUTHOR".bold()
            ));
            out.push_str(&format!("  {}\n", "-".repeat(105)));

            for b in &self.branches {
                let status_display = match &b.status {
                    BranchStatus::MergedDirect => "Merged (Direct)".green().to_string(),
                    BranchStatus::SquashMerged { upstream_commit, .. } => {
                        let short = if upstream_commit.len() >= 7 {
                            &upstream_commit[..7]
                        } else {
                            upstream_commit
                        };
                        format!("Squash-Merged ({})", short).green().bold().to_string()
                    }
                    BranchStatus::ActiveDiverged { ahead_count, behind_count } => {
                        format!("Active (+{} / -{})", ahead_count, behind_count).yellow().to_string()
                    }
                    BranchStatus::GoneOnRemote => "Gone on Remote".magenta().to_string(),
                };

                let extra_info = match &b.status {
                    BranchStatus::SquashMerged { patch_id, .. } => {
                        if patch_id.len() >= 12 {
                            &patch_id[..12]
                        } else {
                            patch_id
                        }
                    }
                    _ => b.upstream.as_deref().unwrap_or("-"),
                };

                let author = if b.last_commit_author.len() > 15 {
                    &b.last_commit_author[..15]
                } else {
                    &b.last_commit_author
                };

                let date = if b.last_commit_date.len() > 16 {
                    &b.last_commit_date[..16]
                } else {
                    &b.last_commit_date
                };

                out.push_str(&format!(
                    "  {:<26} {:<28} {:<18} {:<16} {:<15}\n",
                    b.name.bold(),
                    status_display,
                    extra_info,
                    date,
                    author
                ));
            }
            out.push('\n');
        }

        // 2. Worktree table
        out.push_str(&format!("{}\n", "Git Worktrees Audit".bold().underline()));
        if self.worktrees.is_empty() {
            out.push_str("  No worktrees registered.\n\n");
        } else {
            out.push_str(&format!(
                "  {:<45} {:<20} {:<12} {:<12}\n",
                "WORKTREE PATH".bold(),
                "BRANCH".bold(),
                "HEAD SHA".bold(),
                "STATUS".bold()
            ));
            out.push_str(&format!("  {}\n", "-".repeat(95)));

            for wt in &self.worktrees {
                let status_display = if wt.is_orphaned {
                    "ORPHANED".red().bold().to_string()
                } else {
                    "Active".green().to_string()
                };

                let branch = wt.branch.as_deref().unwrap_or("(detached)");
                let short_sha = if wt.head_sha.len() >= 7 {
                    &wt.head_sha[..7]
                } else {
                    &wt.head_sha
                };

                let path_str = wt.path.display().to_string();
                let path_display = if path_str.len() > 44 {
                    format!("...{}", &path_str[path_str.len() - 41..])
                } else {
                    path_str
                };

                out.push_str(&format!(
                    "  {:<45} {:<20} {:<12} {:<12}\n",
                    path_display, branch, short_sha, status_display
                ));
            }
            out.push('\n');
        }

        // 3. Summary metrics
        let safe_count = self.safe_branches().len();
        let active_count = self.active_branches().len();
        let gone_count = self.gone_remote_branches().len();
        let orphan_count = self.orphaned_worktrees().len();

        out.push_str(&format!("{}\n", "Summary:".bold()));
        out.push_str(&format!(
            "  Branches:  {} total ({} safe to prune, {} active, {} remote-gone)\n",
            self.branches.len(),
            safe_count.to_string().green().bold(),
            active_count.to_string().yellow(),
            gone_count.to_string().magenta()
        ));
        out.push_str(&format!(
            "  Worktrees: {} total ({} orphaned)\n",
            self.worktrees.len(),
            if orphan_count > 0 {
                orphan_count.to_string().red().bold()
            } else {
                orphan_count.to_string().green()
            }
        ));

        if safe_count > 0 || orphan_count > 0 {
            out.push_str(&format!(
                "\n{} Run '{}' to prune safe branches and clean orphan worktrees.\n",
                "Advice:".cyan().bold(),
                "git-drift --prune".bold()
            ));
        }

        out
    }
}
