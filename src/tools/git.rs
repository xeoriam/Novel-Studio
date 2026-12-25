//! System `git` CLI integration for project version control.

use super::{detect, run};
use anyhow::{Result, bail};
use std::path::Path;
use std::process::Command;

pub fn git_is_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

pub fn git_init(dir: &Path) -> Result<String> {
    if !detect("git").available {
        bail!("系统未安装 git，请先安装（Ubuntu: sudo apt install git）");
    }
    if git_is_repo(dir) {
        return Ok("已是 Git 仓库".into());
    }
    run(Command::new("git").arg("init").arg(dir), "git init")?;
    // Local identity fallback so commits work on a fresh machine;
    // only set when the user has no global identity configured.
    let has_name = Command::new("git").args(["config", "--global", "user.name"])
        .output().map(|o| o.status.success() && !o.stdout.is_empty()).unwrap_or(false);
    if !has_name {
        let _ = Command::new("git").arg("-C").arg(dir)
            .args(["config", "user.name", "Novel Studio"]).output();
        let _ = Command::new("git").arg("-C").arg(dir)
            .args(["config", "user.email", "novel-studio@localhost"]).output();
    }
    // Keep exports and the SQLite WAL sidecars out of history noise,
    // but DO track project.db (structured data) and manuscripts.
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        let _ = std::fs::write(&ignore, "Exports/\n*.db-wal\n*.db-shm\n");
    }
    Ok("Git 仓库已初始化".into())
}

/// Stage everything and commit. Returns a human summary; a clean tree
/// is reported as such instead of creating an empty commit.
pub fn git_commit(dir: &Path, message: &str) -> Result<String> {
    if !git_is_repo(dir) {
        bail!("项目还不是 Git 仓库，请先初始化");
    }
    run(Command::new("git").arg("-C").arg(dir).args(["add", "-A"]), "git add")?;
    let status = run(
        Command::new("git").arg("-C").arg(dir).args(["status", "--porcelain"]),
        "git status",
    )?;
    if status.trim().is_empty() {
        return Ok("工作区干净，无新变更可提交".into());
    }
    let msg = if message.trim().is_empty() { "Novel Studio 快照" } else { message.trim() };
    run(
        Command::new("git").arg("-C").arg(dir).args(["commit", "-m", msg]),
        "git commit",
    )?;
    Ok(format!("已提交：{msg}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct GitCommit {
    pub hash: String,
    pub date: String,
    pub subject: String,
}

pub fn parse_git_log(text: &str) -> Vec<GitCommit> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            Some(GitCommit {
                hash: parts.next()?.to_string(),
                date: parts.next()?.to_string(),
                subject: parts.next().unwrap_or("").to_string(),
            })
        })
        .filter(|c| !c.hash.is_empty())
        .collect()
}

pub fn git_log(dir: &Path, limit: usize) -> Result<Vec<GitCommit>> {
    if !git_is_repo(dir) {
        return Ok(Vec::new());
    }
    let out = run(
        Command::new("git").arg("-C").arg(dir).args([
            "log",
            &format!("-{limit}"),
            "--pretty=format:%h\t%ad\t%s",
            "--date=format:%Y-%m-%d %H:%M",
        ]),
        "git log",
    )?;
    Ok(parse_git_log(&out))
}

/// Files changed in one commit (name only).
pub fn git_commit_files(dir: &Path, hash: &str) -> Result<Vec<String>> {
    let out = run(
        Command::new("git").arg("-C").arg(dir)
            .args(["show", "--name-only", "--pretty=format:", hash]),
        "git show",
    )?;
    Ok(out.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
}

/// Content of one file at one commit (`git show <hash>:<path>`).
pub fn git_file_at(dir: &Path, hash: &str, rel_path: &str) -> Result<String> {
    run(
        Command::new("git").arg("-C").arg(dir)
            .arg("show").arg(format!("{hash}:{rel_path}")),
        "git show file",
    )
}

/// Restore the whole working tree to a commit. The caller must have
/// taken a safety snapshot (commit) of the current state first; this
/// function refuses to run on a dirty tree so nothing is silently lost.
pub fn git_restore(dir: &Path, hash: &str) -> Result<String> {
    if !git_is_repo(dir) {
        bail!("项目还不是 Git 仓库");
    }
    let status = run(
        Command::new("git").arg("-C").arg(dir).args(["status", "--porcelain"]),
        "git status",
    )?;
    if !status.trim().is_empty() {
        bail!("工作区有未提交变更，已拒绝恢复（请先提交快照）");
    }
    run(
        Command::new("git").arg("-C").arg(dir)
            .args(["checkout", hash, "--", "."]),
        "git checkout",
    )?;
    Ok(format!("已恢复到提交 {hash}（恢复本身未提交，可再提交为新快照）"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::detect;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-tools-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn git_real_roundtrip() {
        if !detect("git").available {
            return; // environment without git: detection path covered elsewhere
        }
        let dir = temp_dir("git");
        std::fs::create_dir_all(dir.join("Manuscript/Chinese")).unwrap();
        std::fs::write(dir.join("Manuscript/Chinese/sc1.md"), "第一版正文").unwrap();
        git_init(&dir).unwrap();
        assert!(git_is_repo(&dir));
        let msg = git_commit(&dir, "初稿").unwrap();
        assert!(msg.contains("已提交"));
        // clean tree: no empty commit
        assert!(git_commit(&dir, "again").unwrap().contains("干净"));
        std::fs::write(dir.join("Manuscript/Chinese/sc1.md"), "第二版正文").unwrap();
        git_commit(&dir, "改稿").unwrap();
        let log = git_log(&dir, 10).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].subject, "改稿");
        let files = git_commit_files(&dir, &log[0].hash).unwrap();
        assert!(files.iter().any(|f| f.ends_with("sc1.md")));
        let old = git_file_at(&dir, &log[1].hash, "Manuscript/Chinese/sc1.md").unwrap();
        assert_eq!(old, "第一版正文");
        // dirty tree refuses restore
        std::fs::write(dir.join("Manuscript/Chinese/sc1.md"), "未提交").unwrap();
        assert!(git_restore(&dir, &log[1].hash).is_err());
        git_commit(&dir, "安全快照").unwrap();
        git_restore(&dir, &log[1].hash).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("Manuscript/Chinese/sc1.md")).unwrap(),
            "第一版正文"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_git_log_lines() {
        let log = parse_git_log("abc1234\t2026-12-23 10:00\t初稿\ndef5678\t2026-12-23 11:00\t改稿\t含制表");
        assert_eq!(log.len(), 2);
        assert_eq!(log[1].subject, "改稿\t含制表");
    }
}

// ---- v0.9.2 R-34: push/pull via system credentials, conflict view ----

#[derive(Clone, Debug, Default)]
pub struct GitStatusInfo {
    pub is_repo: bool,
    pub branch: String,
    pub dirty_files: usize,
    pub conflicts: Vec<String>,
    pub remote: String,
    pub upstream: String,
}

/// Parse `git status --porcelain` conflict entries (UU/AA/DD/AU/UA/DU/UD).
pub fn parse_porcelain_conflicts(porcelain: &str) -> Vec<String> {
    porcelain.lines().filter_map(|line| {
        let code = line.get(..2)?;
        if matches!(code, "UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD") {
            Some(line[3..].trim().to_string())
        } else { None }
    }).collect()
}

pub fn git_status_info(dir: &Path) -> GitStatusInfo {
    let mut info = GitStatusInfo { is_repo: git_is_repo(dir), ..Default::default() };
    if !info.is_repo { return info; }
    let run_out = |args: &[&str]| -> String {
        Command::new("git").arg("-C").arg(dir).args(args).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    info.branch = run_out(&["rev-parse", "--abbrev-ref", "HEAD"]);
    let porcelain = run_out(&["status", "--porcelain"]);
    info.dirty_files = porcelain.lines().filter(|l| !l.trim().is_empty()).count();
    info.conflicts = parse_porcelain_conflicts(&porcelain);
    if dir.join(".git/MERGE_HEAD").exists() && info.conflicts.is_empty() {
        info.conflicts.push("（合并进行中，尚无文件级冲突标记）".into());
    }
    info.remote = run_out(&["remote", "get-url", "origin"]);
    info.upstream = run_out(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
    info
}

impl GitStatusInfo {
    pub fn summary(&self) -> String {
        if !self.is_repo { return "尚未初始化 Git 仓库".into(); }
        let mut s = format!("分支 {} · 未提交变更 {} 个文件", self.branch, self.dirty_files);
        if self.remote.is_empty() {
            s.push_str(" · 未配置远程 origin（推送/拉取不可用）");
        } else {
            s.push_str(&format!(" · origin: {}", self.remote));
        }
        if !self.conflicts.is_empty() {
            s.push_str(&format!(" · ⚠ 冲突 {} 个：{}", self.conflicts.len(),
                self.conflicts.join("、")));
        }
        s
    }
}

/// Conflict handling guidance shown in the UI (never auto-resolves).
pub fn git_conflict_guidance(conflicts: &[String]) -> String {
    if conflicts.is_empty() {
        return "无合并冲突。推送/拉取使用系统 Git 凭据（SSH key / credential helper），应用不保存密码。".into();
    }
    format!(
        "检测到 {} 个冲突文件：{}。处理指引：1) 先在 Novel Studio 里打一个里程碑快照保底；\
         2) 打开冲突文件，逐处保留需要的段落并删掉 <<<<<<< / ======= / >>>>>>> 标记；\
         3) 回到本页点「提交快照」完成合并提交；4) 若想放弃合并，在终端运行 git merge --abort。\
         应用不会自动改写冲突文件。",
        conflicts.len(), conflicts.join("、"))
}

/// Push with the system git credential setup. No password is ever
/// read, stored or passed by Novel Studio.
pub fn git_push(dir: &Path) -> Result<String> {
    if !git_is_repo(dir) { bail!("项目还不是 Git 仓库，请先初始化"); }
    let info = git_status_info(dir);
    if info.remote.is_empty() {
        bail!("未配置远程 origin，无法推送。请先在终端运行 git remote add origin <仓库地址>（凭据由系统 Git 管理，应用不保存密码）");
    }
    if !info.conflicts.is_empty() {
        bail!("存在合并冲突，已拒绝推送。请先按冲突指引解决：{}", info.conflicts.join("、"));
    }
    run(Command::new("git").arg("-C").arg(dir).arg("push"), "git push")?;
    Ok(format!("已推送到 origin（分支 {}，使用系统 Git 凭据）", info.branch))
}

pub fn git_pull(dir: &Path) -> Result<String> {
    if !git_is_repo(dir) { bail!("项目还不是 Git 仓库，请先初始化"); }
    let info = git_status_info(dir);
    if info.remote.is_empty() {
        bail!("未配置远程 origin，无法拉取。请先在终端运行 git remote add origin <仓库地址>");
    }
    if info.dirty_files > 0 {
        bail!("工作区有 {} 个未提交变更，已拒绝拉取（请先提交快照，避免覆盖本地修改）",
            info.dirty_files);
    }
    let out = run(Command::new("git").arg("-C").arg(dir).arg("pull"), "git pull")?;
    let after = git_status_info(dir);
    if !after.conflicts.is_empty() {
        return Ok(format!("拉取产生合并冲突：{}。{}", after.conflicts.join("、"),
            git_conflict_guidance(&after.conflicts)));
    }
    Ok(format!("拉取完成：{}", out.lines().last().unwrap_or("已是最新")))
}

#[cfg(test)]
mod tests_supplement {
    use super::*;

    #[test]
    fn porcelain_conflicts_and_guidance() {
        let porcelain = "UU Manuscript/Chinese/sc1.md\n M project.json\nAA both-added.md\n?? new.md\n";
        assert_eq!(parse_porcelain_conflicts(porcelain),
                   vec!["Manuscript/Chinese/sc1.md", "both-added.md"]);
        assert!(git_conflict_guidance(&[]).contains("无合并冲突"));
        let g = git_conflict_guidance(&["a.md".into()]);
        assert!(g.contains("里程碑快照") && g.contains("git merge --abort"));
    }

    #[test]
    fn push_pull_without_remote_are_honest_errors() {
        if !crate::tools::detect("git").available { return; }
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-git-noremote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git_init(&dir).unwrap();
        std::fs::write(dir.join("a.md"), "正文").unwrap();
        git_commit(&dir, "初稿").unwrap();
        let info = git_status_info(&dir);
        assert!(info.is_repo && info.remote.is_empty());
        assert!(git_push(&dir).unwrap_err().to_string().contains("未配置远程"));
        assert!(git_pull(&dir).unwrap_err().to_string().contains("未配置远程"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
