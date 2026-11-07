use std::fs;
use std::io::{self, Read};
use std::process::exit;

use clap::Parser;
use colored::Colorize;
use git_drift::cli::{Cli, Commands};
use git_drift::patch_id::compute_patch_id;
use git_drift::reporter::DriftReport;
use git_drift::{prune_drift, run_audit};

fn main() {
    let cli = Cli::parse();
    let repo_path = &cli.path;

    // Handle subcommands if specified
    if let Some(cmd) = &cli.command {
        match cmd {
            Commands::PatchId { file } => {
                let diff_content = if let Some(path) = file {
                    fs::read_to_string(path).unwrap_or_else(|e| {
                        eprintln!("{}: Failed to read patch file '{}': {}", "error".red().bold(), path.display(), e);
                        exit(1);
                    })
                } else {
                    let mut buffer = String::new();
                    io::stdin().read_to_string(&mut buffer).unwrap_or_else(|e| {
                        eprintln!("{}: Failed to read diff from stdin: {}", "error".red().bold(), e);
                        exit(1);
                    });
                    buffer
                };

                let patch_id = compute_patch_id(&diff_content);
                println!("{}", patch_id);
                return;
            }
            Commands::Worktrees { prune, json } => {
                match git_drift::worktree::audit_worktrees(repo_path) {
                    Ok(worktrees) => {
                        if *json {
                            println!("{}", serde_json::to_string_pretty(&worktrees).unwrap());
                        } else {
                            println!("\n{}", "Git Worktrees Audit".bold().underline());
                            for wt in &worktrees {
                                let status = if wt.is_orphaned {
                                    "ORPHANED".red().bold().to_string()
                                } else {
                                    "Active".green().to_string()
                                };
                                println!("  {:<45} {:<15} {}", wt.path.display(), wt.branch.as_deref().unwrap_or("-"), status);
                            }
                        }

                        if *prune {
                            if let Err(e) = git_drift::worktree::prune_orphans(repo_path) {
                                eprintln!("{}: Failed to prune worktrees: {}", "error".red().bold(), e);
                                exit(1);
                            }
                            println!("{}", "Orphaned worktrees pruned successfully.".green().bold());
                        }
                    }
                    Err(e) => {
                        eprintln!("{}: {}", "error".red().bold(), e);
                        exit(1);
                    }
                }
                return;
            }
            Commands::Prune {
                target_branch,
                yes,
                force,
                include_remote_gone,
            } => {
                run_prune_flow(repo_path, target_branch.as_deref(), *yes, *force, *include_remote_gone, cli.json);
                return;
            }
            Commands::Scan { target_branch, json } => {
                run_scan_flow(repo_path, target_branch.as_deref(), *json);
                return;
            }
        }
    }

    // Default top-level flow
    let target_branch = cli.target_branch.as_deref();

    if cli.prune {
        run_prune_flow(
            repo_path,
            target_branch,
            cli.yes,
            cli.force,
            cli.include_remote_gone,
            cli.json,
        );
    } else {
        run_scan_flow(repo_path, target_branch, cli.json);
    }
}

fn run_scan_flow(repo_path: &std::path::Path, target_branch: Option<&str>, json: bool) -> DriftReport {
    match run_audit(repo_path, target_branch) {
        Ok(report) => {
            if json {
                println!("{}", report.to_json().unwrap());
            } else {
                print!("{}", report.render_ansi());
            }
            report
        }
        Err(e) => {
            eprintln!("{}: {}", "error".red().bold(), e);
            exit(1);
        }
    }
}

fn run_prune_flow(
    repo_path: &std::path::Path,
    target_branch: Option<&str>,
    auto_yes: bool,
    force: bool,
    include_remote_gone: bool,
    json: bool,
) {
    let report = match run_audit(repo_path, target_branch) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{}: {}", "error".red().bold(), e);
            exit(1);
        }
    };

    let safe_branches = report.safe_branches();
    let orphan_worktrees = report.orphaned_worktrees();

    if safe_branches.is_empty() && orphan_worktrees.is_empty() {
        if json {
            println!(r#"{{"message":"Repository is clean. No branches or worktrees to prune."}}"#);
        } else {
            println!("{}", "Repository is clean. No branches or worktrees need pruning.".green().bold());
        }
        return;
    }

    if !auto_yes && !json {
        println!("{}", report.render_ansi());
        println!(
            "{}: About to prune {} safe branch(es) and {} orphaned worktree(s).",
            "warning".yellow().bold(),
            safe_branches.len(),
            orphan_worktrees.len()
        );
        println!("Pass '--yes' / '-y' to proceed with deletion.");
        return;
    }

    match prune_drift(repo_path, &report, force, include_remote_gone) {
        Ok(summary) => {
            if json {
                println!("{}", serde_json::to_string_pretty(&summary).unwrap());
            } else {
                println!("\n{}", "Pruning Operations Result:".bold().underline());
                for b in &summary.deleted_branches {
                    println!("  {} Deleted branch '{}'", "✔".green(), b.bold());
                }
                for (b, err) in &summary.failed_branches {
                    println!("  {} Failed to delete branch '{}': {}", "✖".red(), b.bold(), err);
                }
                if summary.pruned_worktrees {
                    println!("  {} Pruned orphaned worktrees administrative cache", "✔".green());
                }
                println!();
            }
        }
        Err(e) => {
            eprintln!("{}: Pruning failed: {}", "error".red().bold(), e);
            exit(1);
        }
    }
}
