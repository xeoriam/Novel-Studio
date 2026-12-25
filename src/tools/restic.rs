//! System `restic` CLI integration for encrypted backup. Passwords
//! come from a password file or RESTIC_PASSWORD env only.

use super::{detect, run};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct ResticConfig {
    pub repo: String,
    /// Path to a password file, or empty to use RESTIC_PASSWORD env.
    pub password_file: String,
}

/// Build the restic argv (pure, unit-tested). Passwords never appear
/// in argv: only `--password-file <path>` or the environment.
pub fn restic_args(cfg: &ResticConfig, sub: &[&str]) -> Vec<String> {
    let mut args = vec!["-r".to_string(), cfg.repo.clone()];
    if !cfg.password_file.trim().is_empty() {
        args.push("--password-file".into());
        args.push(cfg.password_file.clone());
    }
    args.extend(sub.iter().map(|s| s.to_string()));
    args
}

fn restic_cmd(cfg: &ResticConfig, sub: &[&str]) -> Command {
    let mut cmd = Command::new("restic");
    cmd.args(restic_args(cfg, sub));
    cmd
}

fn ensure_restic(cfg: &ResticConfig) -> Result<()> {
    if !detect("restic").available {
        bail!("系统未安装 restic，请先安装（Ubuntu: sudo apt install restic），安装后重试");
    }
    if cfg.repo.trim().is_empty() {
        bail!("请先配置 Restic 仓库路径");
    }
    if cfg.password_file.trim().is_empty()
        && std::env::var("RESTIC_PASSWORD").map(|v| v.is_empty()).unwrap_or(true)
    {
        bail!("未提供密码来源：请填写密码文件路径，或设置环境变量 RESTIC_PASSWORD（密码不会写入项目文件）");
    }
    Ok(())
}

pub fn restic_init(cfg: &ResticConfig) -> Result<String> {
    ensure_restic(cfg)?;
    run(&mut restic_cmd(cfg, &["init"]), "restic init")?;
    Ok(format!("Restic 仓库已初始化：{}", cfg.repo))
}

pub fn restic_backup(cfg: &ResticConfig, project_dir: &Path) -> Result<String> {
    ensure_restic(cfg)?;
    let out = run(
        &mut restic_cmd(cfg, &["backup", &project_dir.to_string_lossy()]),
        "restic backup",
    )?;
    let summary = out.lines().rev().find(|l| l.contains("snapshot"))
        .unwrap_or("备份完成").trim().to_string();
    Ok(summary)
}

pub fn restic_snapshots(cfg: &ResticConfig) -> Result<Vec<String>> {
    ensure_restic(cfg)?;
    let out = run(&mut restic_cmd(cfg, &["snapshots", "--compact"]), "restic snapshots")?;
    Ok(out.lines().map(|s| s.to_string())
        .filter(|l| l.chars().next().map(|c| c.is_ascii_hexdigit()).unwrap_or(false))
        .collect())
}

/// Restore a snapshot into an isolated directory (never directly over
/// the live project). Returns the target directory.
pub fn restic_restore(cfg: &ResticConfig, snapshot: &str, target: &Path) -> Result<PathBuf> {
    ensure_restic(cfg)?;
    std::fs::create_dir_all(target)?;
    run(
        &mut restic_cmd(cfg, &[
            "restore",
            if snapshot.trim().is_empty() { "latest" } else { snapshot.trim() },
            "--target",
            &target.to_string_lossy(),
        ]),
        "restic restore",
    )?;
    Ok(target.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn restic_args_never_contain_password() {
        let cfg = ResticConfig {
            repo: "/tmp/repo".into(),
            password_file: "/home/u/.restic-pass".into(),
        };
        let args = restic_args(&cfg, &["backup", "/tmp/proj"]);
        assert_eq!(args, vec!["-r", "/tmp/repo", "--password-file",
                               "/home/u/.restic-pass", "backup", "/tmp/proj"]);
        let cfg2 = ResticConfig { repo: "/tmp/repo".into(), password_file: String::new() };
        assert_eq!(restic_args(&cfg2, &["snapshots"]),
                   vec!["-r", "/tmp/repo", "snapshots"]);
        // missing repo / password source are honest errors, not fake success
        assert!(restic_backup(&ResticConfig::default(), Path::new("/tmp")).is_err());
    }
}

// ---- v0.9.2 R-34: status state machine + copyable commands ----
// NOTE: this environment has no restic installed; the state machine
// and command construction are unit-tested, the real
// init/backup/restore flow still needs real-device verification
// (docs/REGRESSION.md v0.9.2).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResticState {
    NotInstalled,
    NotConfigured,
    NoPasswordSource,
    NotInitialized,
    Ready,
    LastFailed,
}

impl ResticState {
    pub fn label(&self) -> &'static str {
        match self {
            ResticState::NotInstalled => "未安装",
            ResticState::NotConfigured => "未配置仓库路径",
            ResticState::NoPasswordSource => "未配置密码来源",
            ResticState::NotInitialized => "仓库未初始化",
            ResticState::Ready => "就绪",
            ResticState::LastFailed => "上次操作失败",
        }
    }
}

/// Pure classification (unit-tested without a real restic).
pub fn classify_restic(installed: bool, repo: &str, has_password_source: bool,
                       repo_initialized: bool, last_error: bool) -> ResticState {
    if !installed { return ResticState::NotInstalled; }
    if repo.trim().is_empty() { return ResticState::NotConfigured; }
    if !has_password_source { return ResticState::NoPasswordSource; }
    if !repo_initialized { return ResticState::NotInitialized; }
    if last_error { return ResticState::LastFailed; }
    ResticState::Ready
}

pub fn restic_repo_initialized(repo: &str) -> bool {
    !repo.trim().is_empty()
        && std::path::Path::new(repo).join("config").exists()
}

pub fn restic_has_password_source(cfg: &ResticConfig) -> bool {
    !cfg.password_file.trim().is_empty()
        || std::env::var("RESTIC_PASSWORD").map(|v| !v.is_empty()).unwrap_or(false)
}

pub fn restic_state(cfg: &ResticConfig, last_error: bool) -> ResticState {
    classify_restic(
        detect("restic").available,
        &cfg.repo,
        restic_has_password_source(cfg),
        restic_repo_initialized(&cfg.repo),
        last_error,
    )
}

/// Copyable commands for the UI. The app never installs software
/// silently and never puts a password in a command: the password
/// file path (or env var name) is the only credential reference.
pub fn restic_commands(cfg: &ResticConfig, project_dir: &Path) -> Vec<(String, String)> {
    let repo = if cfg.repo.trim().is_empty() { "/path/to/restic-repo" } else { cfg.repo.trim() };
    let pw = if cfg.password_file.trim().is_empty() {
        "--password-file /path/to/restic-password.txt".to_string()
    } else {
        format!("--password-file {}", cfg.password_file.trim())
    };
    vec![
        ("安装 restic（Ubuntu）".into(), "sudo apt install restic".into()),
        ("创建密码文件（自行填写强密码，勿提交到 Git）".into(),
         "install -m 600 /dev/null ~/.restic-password.txt && nano ~/.restic-password.txt".into()),
        ("初始化仓库".into(), format!("restic -r {repo} {pw} init")),
        ("备份项目".into(), format!("restic -r {repo} {pw} backup {}", project_dir.display())),
        ("查看快照".into(), format!("restic -r {repo} {pw} snapshots")),
        ("恢复到隔离目录".into(),
         format!("restic -r {repo} {pw} restore latest --target /tmp/novel-studio-restore")),
        ("校验仓库".into(), format!("restic -r {repo} {pw} check")),
    ]
}

#[cfg(test)]
mod tests_supplement {
    use super::*;
    use std::path::Path;

    #[test]
    fn restic_state_machine_and_commands() {
        use ResticState::*;
        assert_eq!(classify_restic(false, "/r", true, true, false), NotInstalled);
        assert_eq!(classify_restic(true, "", true, false, false), NotConfigured);
        assert_eq!(classify_restic(true, "/r", false, false, false), NoPasswordSource);
        assert_eq!(classify_restic(true, "/r", true, false, false), NotInitialized);
        assert_eq!(classify_restic(true, "/r", true, true, true), LastFailed);
        assert_eq!(classify_restic(true, "/r", true, true, false), Ready);
        let cfg = ResticConfig {
            repo: "/mnt/backup/repo".into(),
            password_file: "/home/u/.restic-pass".into(),
        };
        let cmds = restic_commands(&cfg, Path::new("/home/u/NovelStudio/Projects/book"));
        assert!(cmds.iter().any(|(l, c)| l.contains("安装") && c.contains("apt install restic")));
        assert!(cmds.iter().any(|(_, c)| c.contains("init")));
        assert!(cmds.iter().any(|(_, c)| c.contains("--target /tmp/novel-studio-restore")));
        // No password value ever appears; only the password-file path.
        for (_, c) in &cmds {
            assert!(!c.contains("RESTIC_PASSWORD="), "命令不得含密码: {c}");
        }
        assert!(cmds.iter().all(|(_, c)| !c.contains("--password ")));
    }
}
