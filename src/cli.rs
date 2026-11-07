//! Clap CLI command-line interface and configuration definitions.

use std::path::PathBuf;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "git-drift",
    author = "SMK Telkom Makassar Developer Team <dev@smktelkom-mks.sch.id>",
    version,
    about = "Smart Git garbage collector detecting squash-merged branches via patch-id and orphan worktrees",
    long_about = "A high-performance Git housekeeping tool detecting squash-merged and rebased \
branches using cumulative patch-id diff hashing, identifying remote-deleted branches, and auditing \
orphaned Git worktrees for safe, automated repository pruning."
)]
pub struct Cli {
    /// Target repository path (defaults to current directory)
    #[arg(short, long, default_value = ".")]
    pub path: PathBuf,

    /// Target/base branch to compare against (e.g. main, master). Auto-detected if omitted.
    #[arg(short = 'b', long = "target-branch")]
    pub target_branch: Option<String>,

    /// Format output as JSON for machine parsing / CI integration
    #[arg(long)]
    pub json: bool,

    /// Automatically prune safe-to-delete branches and orphaned worktrees
    #[arg(long)]
    pub prune: bool,

    /// Automatically confirm deletion without prompting
    #[arg(short = 'y', long = "yes")]
    pub yes: bool,

    /// Force delete squash-merged branches using `git branch -D`
    #[arg(short = 'f', long = "force")]
    pub force: bool,

    /// Also prune local branches whose upstream remote tracking branch is deleted [gone]
    #[arg(long = "include-remote-gone")]
    pub include_remote_gone: bool,

    /// Inspect and prune worktrees only
    #[arg(long = "worktrees-only")]
    pub worktrees_only: bool,

    /// Inspect and prune branches only
    #[arg(long = "branches-only")]
    pub branches_only: bool,

    /// Optional explicit subcommand (defaults to repository scan if omitted)
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Scan repository for branch and worktree drift (default behavior)
    Scan {
        #[arg(short = 'b', long = "target-branch")]
        target_branch: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Prune squash-merged branches and orphaned worktrees
    Prune {
        #[arg(short = 'b', long = "target-branch")]
        target_branch: Option<String>,
        #[arg(short = 'y', long = "yes")]
        yes: bool,
        #[arg(short = 'f', long = "force")]
        force: bool,
        #[arg(long = "include-remote-gone")]
        include_remote_gone: bool,
    },
    /// Inspect or prune Git worktrees
    Worktrees {
        #[arg(long)]
        prune: bool,
        #[arg(long)]
        json: bool,
    },
    /// Compute stable patch-id from a diff file or standard input
    PatchId {
        /// Optional path to patch file. If omitted, reads diff from stdin.
        file: Option<PathBuf>,
    },
}
