use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::arunika_data_dir;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotPatch {
    pub hash: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileDiff {
    pub file: String,
    pub patch: String,
    pub additions: u64,
    pub deletions: u64,
    pub status: String,
}

fn snapshot_git_dir(workspace_dir: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(workspace_dir.replace('\\', "/").as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    arunika_data_dir().join("snapshot").join(&hex[..16])
}

fn snapshot_git_command(git_dir: &Path, work_tree: Option<&Path>) -> Command {
    let git_dir_str = git_dir.to_string_lossy().to_string();
    let mut cmd = Command::new("git");
    cmd.args([
        "-c",
        "core.autocrlf=false",
        "-c",
        "core.longpaths=true",
        "-c",
        "core.quotepath=false",
        "--git-dir",
        &git_dir_str,
    ]);
    if let Some(wt) = work_tree {
        cmd.args(["--work-tree", &wt.to_string_lossy()]);
        cmd.current_dir(wt);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn run_snapshot_git(git_dir: &Path, work_tree: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = snapshot_git_command(git_dir, Some(work_tree));
    cmd.args(args);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to execute git snapshot: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn ensure_snapshot_repo(git_dir: &Path, work_tree: &Path) -> Result<(), String> {
    if git_dir.join("HEAD").exists() {
        return Ok(());
    }
    let _ = std::fs::create_dir_all(git_dir);
    let git_dir_str = git_dir.to_string_lossy().to_string();
    let mut cmd = Command::new("git");
    cmd.args(["init", "--bare", &git_dir_str])
        .current_dir(work_tree);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to init snapshot repo: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

fn require_snapshot_repo(workspace_dir: &str) -> Result<PathBuf, String> {
    let git_dir = snapshot_git_dir(workspace_dir);
    if !git_dir.join("HEAD").exists() {
        return Err("Snapshot repository not initialized".to_string());
    }
    Ok(git_dir)
}

fn normalize_relative(work_tree: &Path, file: &str) -> String {
    let path = Path::new(file);
    let rel = path.strip_prefix(work_tree).unwrap_or(path);
    rel.to_string_lossy().replace('\\', "/")
}

pub fn track(workspace_dir: &str) -> Result<String, String> {
    let work_tree = Path::new(workspace_dir);
    if !work_tree.exists() {
        return Err("Workspace directory does not exist".to_string());
    }
    let git_dir = snapshot_git_dir(workspace_dir);
    ensure_snapshot_repo(&git_dir, work_tree)?;
    run_snapshot_git(&git_dir, work_tree, &["add", "."])?;
    run_snapshot_git(&git_dir, work_tree, &["write-tree"])
}

pub fn patch(workspace_dir: &str, tree_hash: &str) -> Result<SnapshotPatch, String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = require_snapshot_repo(workspace_dir)?;
    run_snapshot_git(&git_dir, work_tree, &["add", "."])?;
    let out = run_snapshot_git(
        &git_dir,
        work_tree,
        &[
            "diff",
            "--cached",
            "--no-ext-diff",
            "--name-only",
            tree_hash,
            "--",
            ".",
        ],
    )?;
    let files = out
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|rel| {
            work_tree
                .join(rel)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    Ok(SnapshotPatch {
        hash: tree_hash.to_string(),
        files,
    })
}

pub fn diff(workspace_dir: &str, tree_hash: &str) -> Result<String, String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = require_snapshot_repo(workspace_dir)?;
    run_snapshot_git(&git_dir, work_tree, &["add", "."])?;
    run_snapshot_git(
        &git_dir,
        work_tree,
        &["diff", "--no-ext-diff", tree_hash],
    )
}

pub fn restore(workspace_dir: &str, tree_hash: &str) -> Result<(), String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = require_snapshot_repo(workspace_dir)?;
    run_snapshot_git(&git_dir, work_tree, &["read-tree", tree_hash])?;
    run_snapshot_git(&git_dir, work_tree, &["checkout-index", "-a", "-f"])?;
    Ok(())
}

pub fn revert(workspace_dir: &str, patches: &[SnapshotPatch]) -> Result<(), String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = require_snapshot_repo(workspace_dir)?;
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for item in patches {
        for file in &item.files {
            let rel = normalize_relative(work_tree, file);
            if rel.is_empty() || !seen.insert((item.hash.clone(), rel.clone())) {
                continue;
            }
            let tree = run_snapshot_git(
                &git_dir,
                work_tree,
                &["ls-tree", "-r", "--name-only", &item.hash, "--", &rel],
            )?;
            if tree.lines().any(|l| l.trim() == rel) {
                run_snapshot_git(
                    &git_dir,
                    work_tree,
                    &["checkout", &item.hash, "--", &rel],
                )?;
            } else {
                let target = work_tree.join(&rel);
                if target.exists() {
                    std::fs::remove_file(&target)
                        .map_err(|e| format!("Failed to remove {}: {}", rel, e))?;
                }
            }
        }
    }
    Ok(())
}

pub fn diff_full(
    workspace_dir: &str,
    from: &str,
    to: &str,
) -> Result<Vec<FileDiff>, String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = require_snapshot_repo(workspace_dir)?;
    let statuses_out = run_snapshot_git(
        &git_dir,
        work_tree,
        &[
            "diff",
            "--no-ext-diff",
            "--name-status",
            "--no-renames",
            from,
            to,
            "--",
            ".",
        ],
    )?;
    let mut status_map: HashMap<String, String> = HashMap::new();
    for line in statuses_out.lines() {
        let mut parts = line.splitn(2, '\t');
        let code = parts.next().unwrap_or("").trim();
        let file = parts.next().unwrap_or("").trim();
        if code.is_empty() || file.is_empty() {
            continue;
        }
        let status = if code.starts_with('A') {
            "added"
        } else if code.starts_with('D') {
            "deleted"
        } else {
            "modified"
        };
        status_map.insert(file.to_string(), status.to_string());
    }

    let numstat_out = run_snapshot_git(
        &git_dir,
        work_tree,
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--numstat",
            from,
            to,
            "--",
            ".",
        ],
    )?;
    let mut result = Vec::new();
    for line in numstat_out.lines() {
        let mut parts = line.splitn(3, '\t');
        let adds = parts.next().unwrap_or("").trim();
        let dels = parts.next().unwrap_or("").trim();
        let file = parts.next().unwrap_or("").trim();
        if file.is_empty() {
            continue;
        }
        let binary = adds == "-" && dels == "-";
        let additions = if binary { 0 } else { adds.parse().unwrap_or(0) };
        let deletions = if binary { 0 } else { dels.parse().unwrap_or(0) };
        let patch_text = if binary {
            String::new()
        } else {
            run_snapshot_git(
                &git_dir,
                work_tree,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-renames",
                    from,
                    to,
                    "--",
                    file,
                ],
            )?
        };
        result.push(FileDiff {
            file: file.to_string(),
            patch: patch_text,
            additions,
            deletions,
            status: status_map
                .get(file)
                .cloned()
                .unwrap_or_else(|| "modified".to_string()),
        });
    }
    Ok(result)
}

pub fn cleanup(workspace_dir: &str) -> Result<(), String> {
    let git_dir = require_snapshot_repo(workspace_dir)?;
    let mut cmd = snapshot_git_command(&git_dir, None);
    cmd.args(["gc", "--prune=7.days"]);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to cleanup snapshot repo: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

pub fn cleanup_all() -> usize {
    let root = arunika_data_dir().join("snapshot");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return 0;
    };
    let mut cleaned = 0;
    for entry in entries.flatten() {
        let git_dir = entry.path();
        if !git_dir.join("HEAD").exists() {
            continue;
        }
        let mut cmd = snapshot_git_command(&git_dir, None);
        cmd.args(["gc", "--prune=7.days"]);
        if cmd.status().map(|s| s.success()).unwrap_or(false) {
            cleaned += 1;
        }
    }
    cleaned
}

pub fn start_cleanup_task() {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        loop {
            let _ = tokio::task::spawn_blocking(cleanup_all).await;
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::now_ms;

    #[test]
    fn test_snapshot_track_diff_and_restore() {
        let ws = std::env::temp_dir().join(format!("arunika_snap_ws_{}", now_ms()));
        let _ = std::fs::create_dir_all(&ws);
        let file = ws.join("notes.txt");
        std::fs::write(&file, "v1\n").unwrap();

        let ws_str = ws.to_string_lossy().to_string();
        let tree = track(&ws_str).unwrap();
        assert!(!tree.is_empty());

        std::fs::write(&file, "v2\n").unwrap();
        let patch = diff(&ws_str, &tree).unwrap();
        assert!(patch.contains("-v1"));
        assert!(patch.contains("+v2"));

        restore(&ws_str, &tree).unwrap();
        let restored = std::fs::read_to_string(&file).unwrap();
        assert_eq!(restored, "v1\n");

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(snapshot_git_dir(&ws_str));
    }

    #[test]
    fn test_snapshot_patch_revert_diff_full_and_cleanup() {
        let ws = std::env::temp_dir().join(format!("arunika_snap_full_{}", now_ms()));
        let _ = std::fs::create_dir_all(&ws);
        let notes = ws.join("notes.txt");
        let added = ws.join("added.txt");
        std::fs::write(&notes, "v1\n").unwrap();

        let ws_str = ws.to_string_lossy().to_string();
        let tree1 = track(&ws_str).unwrap();

        std::fs::write(&notes, "v2\n").unwrap();
        std::fs::write(&added, "new\n").unwrap();

        let snapshot_patch = patch(&ws_str, &tree1).unwrap();
        assert_eq!(snapshot_patch.hash, tree1);
        assert_eq!(snapshot_patch.files.len(), 2);
        assert!(snapshot_patch
            .files
            .iter()
            .any(|f| f.ends_with("/notes.txt")));
        assert!(snapshot_patch
            .files
            .iter()
            .any(|f| f.ends_with("/added.txt")));

        let tree2 = track(&ws_str).unwrap();
        let file_diffs = diff_full(&ws_str, &tree1, &tree2).unwrap();
        let notes_diff = file_diffs
            .iter()
            .find(|d| d.file == "notes.txt")
            .expect("notes diff");
        assert_eq!(notes_diff.status, "modified");
        assert_eq!(notes_diff.additions, 1);
        assert_eq!(notes_diff.deletions, 1);
        assert!(notes_diff.patch.contains("-v1"));
        assert!(notes_diff.patch.contains("+v2"));
        let added_diff = file_diffs
            .iter()
            .find(|d| d.file == "added.txt")
            .expect("added diff");
        assert_eq!(added_diff.status, "added");
        assert_eq!(added_diff.additions, 1);
        assert_eq!(added_diff.deletions, 0);

        revert(&ws_str, &[snapshot_patch]).unwrap();
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "v1\n");
        assert!(!added.exists());

        cleanup(&ws_str).unwrap();

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(snapshot_git_dir(&ws_str));
    }
}
