//! Native Git process invoker with output parsers.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub enum GitError {
    CommandFailed {
        command: String,
        exit_code: Option<i32>,
        stderr: String,
    },
    Io(std::io::Error),
    Utf8(std::string::FromUtf8Error),
    NotARepository(PathBuf),
    BranchNotFound(String),
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::CommandFailed {
                command,
                exit_code,
                stderr,
            } => {
                write!(
                    f,
                    "Git command '{}' failed with code {:?}: {}",
                    command, exit_code, stderr
                )
            }
            GitError::Io(e) => write!(f, "IO error executing git: {}", e),
            GitError::Utf8(e) => write!(f, "Invalid UTF-8 in git output: {}", e),
            GitError::NotARepository(p) => {
                write!(f, "Path '{}' is not a valid Git repository", p.display())
            }
            GitError::BranchNotFound(b) => write!(f, "Branch '{}' not found", b),
        }
    }
}

impl std::error::Error for GitError {}

impl From<std::io::Error> for GitError {
    fn from(err: std::io::Error) -> Self {
        GitError::Io(err)
    }
}

impl From<std::string::FromUtf8Error> for GitError {
    fn from(err: std::string::FromUtf8Error) -> Self {
        GitError::Utf8(err)
    }
}

/// Executes a native git command in the specified directory and returns trimmed stdout.
pub fn run_git(args: &[&str], cwd: &Path) -> Result<String, GitError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(GitError::Io)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(GitError::CommandFailed {
            command: format!("git {}", args.join(" ")),
            exit_code: output.status.code(),
            stderr,
        });
    }

    let stdout = String::from_utf8(output.stdout)?;
    Ok(stdout.trim().to_string())
}

/// Verifies whether the path is inside a Git working tree.
pub fn is_git_repository(cwd: &Path) -> bool {
    run_git(&["rev-parse", "--is-inside-work-tree"], cwd)
        .map(|out| out == "true")
        .unwrap_or(false)
}

/// Resolves the root directory of the current Git repository.
pub fn get_repo_root(cwd: &Path) -> Result<PathBuf, GitError> {
    let root = run_git(&["rev-parse", "--show-toplevel"], cwd)?;
    Ok(PathBuf::from(root))
}

/// Returns the currently checked-out branch name.
pub fn get_current_branch(cwd: &Path) -> Result<String, GitError> {
    run_git(&["rev-parse", "--abbrev-ref", "HEAD"], cwd)
}

/// Detects the target/base branch (e.g. main or master), optionally validating an explicit name.
pub fn detect_target_branch(cwd: &Path, candidate: Option<&str>) -> Result<String, GitError> {
    if let Some(target) = candidate {
        // Verify branch exists locally or remotely
        let check = run_git(&["rev-parse", "--verify", target], cwd);
        if check.is_ok() {
            return Ok(target.to_string());
        }
        return Err(GitError::BranchNotFound(target.to_string()));
    }

    // Try detecting 'main'
    if run_git(&["rev-parse", "--verify", "main"], cwd).is_ok() {
        return Ok("main".to_string());
    }

    // Try detecting 'master'
    if run_git(&["rev-parse", "--verify", "master"], cwd).is_ok() {
        return Ok("master".to_string());
    }

    // Try origin/HEAD
    if let Ok(symref) = run_git(&["symbolic-ref", "refs/remotes/origin/HEAD"], cwd) {
        if let Some(short) = symref.strip_prefix("refs/remotes/origin/") {
            return Ok(short.to_string());
        }
    }

    // Fall back to current branch
    get_current_branch(cwd)
}

/// Computes the best common ancestor (merge-base) between two commits or branches.
pub fn get_merge_base(cwd: &Path, base: &str, branch: &str) -> Result<String, GitError> {
    run_git(&["merge-base", base, branch], cwd)
}

/// Returns the unified diff between two revisions (e.g. `M..branch`).
pub fn get_diff(cwd: &Path, range: &str) -> Result<String, GitError> {
    run_git(&["diff", "--binary", range], cwd)
}

/// Returns the single-commit patch diff for a given commit SHA (`C^..C` or `show`).
pub fn get_commit_patch(cwd: &Path, commit_sha: &str) -> Result<String, GitError> {
    // If commit is root commit, diff against empty tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904
    let parent_check = run_git(&["rev-parse", &format!("{}^", commit_sha)], cwd);
    if parent_check.is_ok() {
        run_git(
            &["diff", "--binary", &format!("{}^..{}", commit_sha, commit_sha)],
            cwd,
        )
    } else {
        run_git(
            &[
                "diff-tree",
                "-p",
                "--binary",
                "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
                commit_sha,
            ],
            cwd,
        )
    }
}

/// Returns (ahead_count, behind_count) between base and branch.
pub fn get_rev_counts(cwd: &Path, base: &str, branch: &str) -> Result<(usize, usize), GitError> {
    let spec = format!("{}...{}", base, branch);
    let output = run_git(&["rev-list", "--left-right", "--count", &spec], cwd)?;
    let parts: Vec<&str> = output.split_whitespace().collect();
    if parts.len() >= 2 {
        let behind = parts[0].parse::<usize>().unwrap_or(0);
        let ahead = parts[1].parse::<usize>().unwrap_or(0);
        Ok((ahead, behind))
    } else {
        Ok((0, 0))
    }
}

/// Fetches recent commit SHAs from a branch.
pub fn get_recent_commit_shas(
    cwd: &Path,
    branch: &str,
    limit: usize,
) -> Result<Vec<String>, GitError> {
    let limit_str = format!("-n{}", limit);
    let output = run_git(
        &["log", &limit_str, "--format=%H", branch],
        cwd,
    )?;

    if output.is_empty() {
        return Ok(Vec::new());
    }

    Ok(output.lines().map(|s| s.trim().to_string()).collect())
}

#[derive(Debug, Clone)]
pub struct RawBranchRecord {
    pub name: String,
    pub head_sha: String,
    pub upstream: Option<String>,
    pub track: Option<String>,
    pub committer_date: String,
    pub author: String,
}

/// Lists all local branches with their upstream tracking metadata.
pub fn list_raw_branches(cwd: &Path) -> Result<Vec<RawBranchRecord>, GitError> {
    let format_str = "--format=%(refname:short)|%(objectname)|%(upstream:short)|%(upstream:track)|%(committerdate:relative)|%(authorname)";
    let output = run_git(&["branch", "--list", format_str], cwd)?;

    let mut records = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() >= 6 {
            let name = parts[0].trim().to_string();
            let head_sha = parts[1].trim().to_string();
            let upstream = if parts[2].trim().is_empty() {
                None
            } else {
                Some(parts[2].trim().to_string())
            };
            let track = if parts[3].trim().is_empty() {
                None
            } else {
                Some(parts[3].trim().to_string())
            };
            let committer_date = parts[4].trim().to_string();
            let author = parts[5].trim().to_string();

            records.push(RawBranchRecord {
                name,
                head_sha,
                upstream,
                track,
                committer_date,
                author,
            });
        }
    }

    Ok(records)
}

/// Deletes a local branch (safe -d or force -D).
pub fn delete_branch(cwd: &Path, branch_name: &str, force: bool) -> Result<(), GitError> {
    let flag = if force { "-D" } else { "-d" };
    run_git(&["branch", flag, branch_name], cwd)?;
    Ok(())
}

/// Returns the porcelain output of `git worktree list --porcelain`.
pub fn get_worktree_porcelain(cwd: &Path) -> Result<String, GitError> {
    run_git(&["worktree", "list", "--porcelain"], cwd)
}

/// Runs `git worktree prune` to clean up stale worktree administrative records.
pub fn prune_worktrees(cwd: &Path) -> Result<(), GitError> {
    run_git(&["worktree", "prune"], cwd)?;
    Ok(())
}
