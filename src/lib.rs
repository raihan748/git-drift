//! git-drift: Smart Git garbage collector detecting squash-merged branches
//! via commit patch-id diff hashing and orphan worktree inspection.

pub mod branch;
pub mod git_cmd;
pub mod patch_id;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
