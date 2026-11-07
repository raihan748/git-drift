//! git-drift: Smart Git garbage collector detecting squash-merged branches
//! via commit patch-id diff hashing and orphan worktree inspection.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
