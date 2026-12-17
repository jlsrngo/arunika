use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::arunika_data_dir;

fn snapshot_git_dir(workspace_dir: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(workspace_dir.replace('\\', "/").as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    arunika_data_dir().join("snapshot").join(&hex[..16])
}

fn run_snapshot_git(git_dir: &Path, work_tree: &Path, args: &[&str]) -> Result<String, String> {
    let git_dir_str = git_dir.to_string_lossy().to_string();
    let work_tree_str = work_tree.to_string_lossy().to_string();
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
        "--work-tree",
        &work_tree_str,
    ])
    .args(args)
    .current_dir(work_tree);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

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

pub fn diff(workspace_dir: &str, tree_hash: &str) -> Result<String, String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = snapshot_git_dir(workspace_dir);
    if !git_dir.join("HEAD").exists() {
        return Err("Snapshot repository not initialized".to_string());
    }
    run_snapshot_git(&git_dir, work_tree, &["add", "."])?;
    run_snapshot_git(&git_dir, work_tree, &["diff", "--no-ext-diff", tree_hash])
}

pub fn restore(workspace_dir: &str, tree_hash: &str) -> Result<(), String> {
    let work_tree = Path::new(workspace_dir);
    let git_dir = snapshot_git_dir(workspace_dir);
    if !git_dir.join("HEAD").exists() {
        return Err("Snapshot repository not initialized".to_string());
    }
    run_snapshot_git(&git_dir, work_tree, &["read-tree", tree_hash])?;
    run_snapshot_git(&git_dir, work_tree, &["checkout-index", "-a", "-f"])?;
    Ok(())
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
}
