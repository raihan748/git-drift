# git-drift

[![Build & Test](https://img.shields.io/badge/build-passing-brightgreen.svg)]()
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust: 2021](https://img.shields.io/badge/rust-2021-orange.svg)]()
[![Git: 2.x+](https://img.shields.io/badge/git-2.x%2B-red.svg)]()

> **Smart Git garbage collector detecting squash-merged branches via cumulative patch-id diff hashing and orphan worktree auditing.**

---

## The Problem

In modern trunk-based development and GitHub/GitLab pull request workflows, feature branches are predominantly merged using **Squash and Merge** or **Rebase and Merge**. 

When a branch is squash-merged, GitHub synthesizes a single brand-new commit on `main` containing the cumulative tree changes of the pull request. However:

1. **`git branch --merged` Fails**: The local feature branch's commit SHAs never exist in `main`'s history graph. Standard Git commands report the branch as **unmerged**, leaving developers with dozens or hundreds of obsolete local branches.
2. **Accidental Deletion Risk**: Running `git branch -D` manually risks deleting branches with unpushed, unmerged experimental work.
3. **Orphaned Worktrees**: Git worktrees (`git worktree add`) left behind when directories are deleted from disk accumulate stale metadata inside `.git/worktrees/`, leading to administrative lock collisions.

`git-drift` solves these repository hygiene challenges with mathematical precision.

---

## Architectural Workflow

```
                        ┌────────────────────────┐
                        │   Local Git Branches   │
                        └───────────┬────────────┘
                                    │
                                    ▼
                     ┌──────────────────────────────┐
                     │ git branch -vv format parser │
                     └──────────────┬───────────────┘
                                    │
           ┌────────────────────────┴────────────────────────┐
           │                                                 │
    ahead_count == 0                                  ahead_count > 0
           │                                                 │
           ▼                                                 ▼
┌─────────────────────┐                          ┌───────────────────────┐
│ Direct Merged Branch│                          │ Find merge-base M     │
│ (Safe to prune -d)  │                          │ git diff M..feature   │
└─────────────────────┘                          └───────────┬───────────┘
                                                             │
                                                             ▼
                                                 ┌───────────────────────┐
                                                 │ Cumulative Patch-ID   │
                                                 │ Pure-Rust RFC Hashing │
                                                 └───────────┬───────────┘
                                                             │
                                                             ▼
                                                 ┌───────────────────────┐
                                                 │ Scan candidate commits│
                                                 │ on target branch      │
                                                 └───────────┬───────────┘
                                                             │
                                        ┌────────────────────┴───────────────────┐
                                        │                                        │
                                  Match Found                              No Match Found
                                        │                                        │
                                        ▼                                        ▼
                           ┌───────────────────────────┐           ┌───────────────────────────┐
                           │   Squash-Merged Branch    │           │    Active Diverged WIP    │
                           │ Verified Safe to Prune -D │           │     PROTECTED FROM PRUNE  │
                           └───────────────────────────┘           └───────────────────────────┘
```

---

## Core Features

- **Cumulative Patch-ID Matching**: Computes the unified diff between the merge-base $M$ and the feature branch head, hashes normalized hunks with SHA-1 little-endian carry arithmetic, and searches candidate commits on `main`.
- **Pure-Rust RFC Implementation**: 100% authentic implementation of Git's stable patch-id algorithm without invoking external processes for hashing.
- **Active Branch Protection**: Branches with unmerged commits that have not been squashed upstream are strictly protected from accidental pruning.
- **Remote-Tracking "Gone" Detector**: Identifies local branches whose upstream tracking branch was deleted on the remote repository (`origin/branch: gone`).
- **Orphan Worktree Auditor**: Scans registered worktrees against the host filesystem to detect missing directories and prunes stale `.git/worktrees/` records.
- **Dual Output Modes**: Formatted terminal ANSI color tables for interactive developer use, plus structured JSON export for CI/CD repository automation.

---

## Installation & Build

### Prerequisites
- **Rust Toolchain**: 1.80+ (compatible with both MSVC and GNU toolchains)
- **Git CLI**: 2.20+ installed and accessible via `PATH`

### Build from Source
```bash
git clone https://github.com/smktelkom-dev/git-drift.git
cd git-drift
cargo build --release
```

The resulting binary is located at `./target/release/git-drift`.

---

## CLI Reference & Usage

### 1. Audit Current Repository (Dry-Run)
Inspect all local branches and worktrees against the default target branch (`main` or `master`):
```bash
git-drift
```

### 2. Specify Target Base Branch
Audit against a custom upstream branch (e.g. `staging` or `develop`):
```bash
git-drift --target-branch develop
```

### 3. Prune Safe Branches & Orphaned Worktrees
Preview branches scheduled for deletion:
```bash
git-drift --prune
```

Execute pruning with automated confirmation:
```bash
git-drift --prune --yes
```

### 4. Also Prune Branches Gone on Remote
Clean up branches whose remote tracking upstream was deleted after PR merge:
```bash
git-drift --prune --yes --include-remote-gone
```

### 5. Structured JSON Output
Export audit metrics for machine consumption or automated housekeeping scripts:
```bash
git-drift --json
```

Sample JSON structure:
```json
{
  "repo_root": "C:/Projects/enterprise-api",
  "target_branch": "main",
  "branches": [
    {
      "name": "feature/auth-jwt",
      "head_sha": "a1b2c3d4e5f6789012345678901234567890abcd",
      "upstream": "origin/feature/auth-jwt",
      "status": {
        "SquashMerged": {
          "upstream_commit": "e5f6a1b2c3d4789012345678901234567890abcd",
          "patch_id": "68610ac7e3a8bdc6492892f4520c0fb0e017b5d9"
        }
      },
      "last_commit_date": "3 days ago",
      "last_commit_author": "SMK Telkom Developer"
    }
  ],
  "worktrees": []
}
```

### 6. Standalone Patch-ID Utility
Compute the stable patch-id of any patch file or git diff stream:
```bash
git diff main..feature | git-drift patch-id
```

---

## Test Suite & Verification

`git-drift` includes a comprehensive unit and integration test suite utilizing dynamic synthetic Git repositories generated in temporary directories:

```bash
cargo test --verbose
```

### Test Coverage Highlights
- `test_patch_id_rfc_compliance`: Verifies byte-for-byte SHA-1 equivalence against native `git patch-id --stable`.
- `test_patch_id_multi_file`: Multi-file diff parsing with hunk headers, line offset stripping, and carry-over addition.
- `test_detect_squash_merged_branch`: Spins up a dynamic repository, commits files across branches, squash-merges into main, and verifies positive detection.
- `test_detect_active_branch_protection`: Confirms that branches with active WIP commits are never marked as safe to prune.
- `test_orphan_worktree_detection`: Creates an active worktree, removes its directory, and verifies detection as orphaned.
- `test_prune_drift_execution`: End-to-end execution of safe pruning operations with before-and-after state assertions.

---

## Technical Specifications

| Parameter | Specification |
|---|---|
| **Language** | Rust 2021 Edition |
| **Toolchain Target** | `stable-x86_64-pc-windows-gnu` & `stable-x86_64-pc-windows-msvc` |
| **Zero C-Dependencies** | 100% pure-Rust crates (`clap`, `serde`, `serde_json`, `sha1`, `colored`) |
| **Memory Footprint** | $< 15$ MB RSS during full repository scan |
| **Patch-ID Algorithm** | SHA-1 hunk accumulator with 20-byte carry addition |
| **License** | MIT License |

---

## Author & Credits

Developed by **SMK Telkom Makassar Developer Team** (`dev@smktelkom-mks.sch.id`).  
Designed for modern developer productivity and zero-friction repository housekeeping.
