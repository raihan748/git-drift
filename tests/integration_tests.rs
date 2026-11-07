mod test_repo_builder;

use std::fs;
use std::process::Command;
use git_drift::branch::BranchStatus;
use git_drift::patch_id::compute_patch_id;
use git_drift::{prune_drift, run_audit};
use test_repo_builder::TestRepo;

#[test]
fn test_patch_id_rfc_compliance() {
    let diff = r#"diff --git a/src/main.rs b/src/main.rs
index e69de29..499dd5a 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -0,0 +1,5 @@
+fn main() {
+    println!("Hello, git-drift!");
+}
"#;

    let computed = compute_patch_id(diff);
    assert!(!computed.is_empty());
    assert_eq!(computed.len(), 40);

    // Verify against native git patch-id if git is installed
    let mut child = Command::new("git")
        .args(&["patch-id", "--stable"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("git must be installed");

    use std::io::Write;
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(diff.as_bytes())
        .unwrap();

    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let git_patch_id = stdout.split_whitespace().next().unwrap_or("");

    assert_eq!(computed, git_patch_id, "Pure-Rust patch-id must match git patch-id --stable");
}

#[test]
fn test_detect_squash_merged_branch() {
    let repo = TestRepo::new();

    // 1. Create feature branch with multiple commits
    repo.create_branch("feature/user-auth");
    repo.commit_file("auth.rs", "pub fn login() -> bool { true }\n", "Add login function");
    repo.commit_file("token.rs", "pub fn verify() -> bool { true }\n", "Add token validation");
    repo.commit_file("auth.rs", "pub fn login() -> bool { true }\npub fn logout() {}\n", "Add logout");

    // 2. Squash merge feature branch into main
    repo.squash_merge("feature/user-auth", "feat: squash merge user authentication system (#42)");

    // 3. Run audit against repo
    let report = run_audit(repo.path(), Some("main")).expect("Audit should succeed");

    let auth_branch = report
        .branches
        .iter()
        .find(|b| b.name == "feature/user-auth")
        .expect("feature/user-auth must be found in branch audit");

    match &auth_branch.status {
        BranchStatus::SquashMerged { upstream_commit, patch_id } => {
            assert!(!upstream_commit.is_empty(), "Squash commit SHA must be populated");
            assert!(!patch_id.is_empty(), "Patch ID must be populated");
        }
        other => panic!("Expected BranchStatus::SquashMerged, got {:?}", other),
    }

    assert!(auth_branch.is_safe_to_prune());
}

#[test]
fn test_detect_active_branch_protection() {
    let repo = TestRepo::new();

    // 1. Create active WIP branch
    repo.create_branch("feature/active-payment");
    repo.commit_file("payment.rs", "pub fn charge() {}\n", "WIP payment gateway");

    // 2. Add unrelated commit on main
    repo.checkout("main");
    repo.commit_file("config.toml", "[server]\nport = 8080\n", "Update config");

    // 3. Run audit
    let report = run_audit(repo.path(), Some("main")).expect("Audit should succeed");

    let payment_branch = report
        .branches
        .iter()
        .find(|b| b.name == "feature/active-payment")
        .expect("feature/active-payment branch must be present");

    match &payment_branch.status {
        BranchStatus::ActiveDiverged { ahead_count, .. } => {
            assert_eq!(*ahead_count, 1);
        }
        other => panic!("Expected ActiveDiverged, but branch was marked as {:?}", other),
    }

    assert!(!payment_branch.is_safe_to_prune(), "Active branch must NEVER be flagged safe to prune");
}

#[test]
fn test_orphan_worktree_detection() {
    let repo = TestRepo::new();
    let temp_wt_dir = tempfile::TempDir::new().unwrap();
    let wt_path = temp_wt_dir.path().join("wt-feature");

    // 1. Add worktree
    repo.add_worktree(&wt_path, "feature/worktree-branch");
    assert!(wt_path.exists());

    // 2. Delete the directory from disk to simulate orphaned worktree
    fs::remove_dir_all(&wt_path).expect("Failed to delete worktree directory");
    assert!(!wt_path.exists());

    // 3. Audit worktrees
    let report = run_audit(repo.path(), Some("main")).expect("Audit should succeed");
    let orphaned = report.orphaned_worktrees();

    assert!(!orphaned.is_empty(), "Orphaned worktree must be detected");
    let found = orphaned.iter().find(|w| w.path == wt_path);
    assert!(found.is_some(), "Deleted worktree path must be flagged as orphaned");
    assert!(found.unwrap().is_orphaned);
}

#[test]
fn test_cli_json_export() {
    let repo = TestRepo::new();
    repo.create_branch("feature/simple-fix");
    repo.commit_file("fix.txt", "fixed\n", "Quick fix");
    repo.squash_merge("feature/simple-fix", "fix: applied quick fix");

    let report = run_audit(repo.path(), Some("main")).unwrap();
    let json_str = report.to_json().expect("JSON serialization must succeed");

    let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("Must parse valid JSON");
    assert_eq!(parsed["target_branch"], "main");
    assert!(parsed["branches"].is_array());
    assert!(parsed["worktrees"].is_array());
}

#[test]
fn test_prune_drift_execution() {
    let repo = TestRepo::new();

    // 1. Create squash-merged branch
    repo.create_branch("feature/obsolete-squash");
    repo.commit_file("obsolete.txt", "obsolete\n", "Temporary feature");
    repo.squash_merge("feature/obsolete-squash", "feat: squash obsolete feature");

    // 2. Create active branch
    repo.create_branch("feature/do-not-delete");
    repo.commit_file("important.txt", "important\n", "Important active work");

    repo.checkout("main");

    // 3. Run audit
    let report = run_audit(repo.path(), Some("main")).unwrap();
    assert_eq!(report.safe_branches().len(), 1);

    // 4. Prune drift
    let summary = prune_drift(repo.path(), &report, false, false).unwrap();
    assert_eq!(summary.deleted_branches, vec!["feature/obsolete-squash"]);
    assert!(summary.failed_branches.is_empty());

    // 5. Verify branch is gone from repo
    let post_audit = run_audit(repo.path(), Some("main")).unwrap();
    assert!(post_audit.branches.iter().all(|b| b.name != "feature/obsolete-squash"));
    assert!(post_audit.branches.iter().any(|b| b.name == "feature/do-not-delete"));
}
