//! Helper module generating synthetic Git repositories for integration tests.

use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

pub struct TestRepo {
    pub dir: TempDir,
}

impl TestRepo {
    /// Creates a new temporary Git repository with main branch and initial commit.
    pub fn new() -> Self {
        let dir = TempDir::new().expect("Failed to create temporary directory for test repo");
        let path = dir.path();

        Self::run_git(path, &["init", "-b", "main"]);
        Self::run_git(path, &["config", "user.name", "SMK Telkom Developer"]);
        Self::run_git(path, &["config", "user.email", "dev@smktelkom-mks.sch.id"]);
        Self::run_git(path, &["config", "commit.gpgsign", "false"]);

        fs::write(path.join("README.md"), "# Synthetic Test Repository\n").unwrap();
        Self::run_git(path, &["add", "README.md"]);
        Self::run_git(path, &["commit", "-m", "Initial commit"]);

        Self { dir }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn run_git(cwd: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(cwd)
            .output()
            .unwrap_or_else(|e| panic!("Failed to execute git {:?}: {}", args, e));

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            panic!("git command {:?} failed: {}", args, stderr);
        }

        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// Creates and checks out a new branch.
    pub fn create_branch(&self, branch: &str) {
        Self::run_git(self.path(), &["checkout", "-b", branch]);
    }

    /// Checks out an existing branch.
    pub fn checkout(&self, branch: &str) {
        Self::run_git(self.path(), &["checkout", branch]);
    }

    /// Writes content to a file, stages it, and commits.
    pub fn commit_file(&self, filename: &str, content: &str, message: &str) {
        let file_path = self.path().join(filename);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&file_path, content).unwrap();
        Self::run_git(self.path(), &["add", filename]);
        Self::run_git(self.path(), &["commit", "-m", message]);
    }

    /// Squash-merges a branch into the main branch.
    pub fn squash_merge(&self, branch: &str, message: &str) {
        self.checkout("main");
        Self::run_git(self.path(), &["merge", "--squash", branch]);
        Self::run_git(self.path(), &["commit", "-m", message]);
    }

    /// Adds a git worktree at a relative or absolute path.
    pub fn add_worktree(&self, worktree_path: &Path, branch: &str) {
        Self::run_git(
            self.path(),
            &[
                "worktree",
                "add",
                "-b",
                branch,
                worktree_path.to_str().unwrap(),
            ],
        );
    }
}
