//! Project-level multi-instance lock (R-31, v0.7.1).
//!
//! A read-write [`Project`](super::project::Project) holds
//! `<project>/.novel-studio.lock` for its whole lifetime. The file is
//! JSON (`pid` / `hostname` / `started_at` / `heartbeat_at` /
//! `process_name` / `mode`, plus a random `token`) and is claimed with
//! an atomic `create_new`, so two instances racing to open the same
//! project cannot both win: the loser reads the winner's lock file and
//! gets a [`ProjectLockedError`] naming the holder. It may then
//! explicitly choose `Project::open_read_only`, `Project::open_copy`
//! or `Project::open_takeover` — opening never silently steals or
//! overwrites another instance's lock.
//!
//! Liveness rules for an existing lock:
//! - Same hostname and the pid is gone (`/proc/<pid>` absent on Linux)
//!   => the holder crashed / exited without cleanup: the lock is
//!   stale and is removed automatically, whatever the heartbeat says.
//! - Same hostname and the pid exists => live, even if the heartbeat
//!   is old. A long-running instance that has not heartbeated yet (or
//!   is suspended) must never have its lock stolen from under it; pid
//!   reuse after a crash is the accepted false-positive, resolved by
//!   the explicit takeover path.
//! - Different hostname (shared / synced folder): pid existence
//!   cannot be checked, so heartbeat freshness decides — older than
//!   [`HEARTBEAT_STALE_SECS`] is stale, fresher is live.
//! - Unparseable lock file (a peer caught between `create_new` and
//!   writing the JSON, or corruption): fresh mtime => treated as
//!   live with an unknown holder; old mtime => stale, cleaned up.
//!
//! Same-process re-entry is deliberately *not* special-cased: a
//! second `Project` object for the same directory in the same process
//! is a second writer and is rejected like any other instance (the
//! holder pid in the error will be our own pid). Code that needs a
//! second handle while one is open must use `open_read_only` or reuse
//! the existing `Project`.
//!
//! Release (explicit or via `Drop`) only deletes the lock file when
//! its `pid` + `token` still match ours, so a takeover by another
//! instance is never undone by our exit.

use crate::store::util::{atomic_write, new_id, now_secs};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Lock file name inside the project directory.
pub const LOCK_FILE_NAME: &str = ".novel-studio.lock";

/// Heartbeat age after which a lock whose holder cannot be probed
/// (different hostname, or unparseable file) is considered stale.
/// Same-host locks with a live pid are never stale on heartbeat alone.
pub const HEARTBEAT_STALE_SECS: i64 = 120;

/// How a project was opened. Serialized into the lock file's `mode`
/// for read-write holders (`"read-write"` / `"takeover"`); read-only
/// opens do not take the lock at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    ReadWrite,
    ReadOnly,
}

impl OpenMode {
    pub fn is_read_only(self) -> bool {
        matches!(self, OpenMode::ReadOnly)
    }
    // For the UI mode badge (coordinator wiring).
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            OpenMode::ReadWrite => "读写",
            OpenMode::ReadOnly => "只读",
        }
    }
}

/// Contents of `.novel-studio.lock`. `token` is a per-acquisition
/// random value: release/heartbeat only touch the file while it still
/// carries our token, so we never delete or refresh a successor's lock.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LockInfo {
    pub pid: u32,
    pub hostname: String,
    pub started_at: i64,
    pub heartbeat_at: i64,
    pub process_name: String,
    /// "read-write" for a normal open, "takeover" when this holder
    /// explicitly took over from a previous (possibly live) holder.
    pub mode: String,
    #[serde(default)]
    pub token: String,
}

impl LockInfo {
    /// One-line human description for dialogs / error messages.
    pub fn describe(&self) -> String {
        let pid = if self.pid == 0 {
            "未知".to_string()
        } else {
            self.pid.to_string()
        };
        format!(
            "pid {pid}（{}，主机 {}，自 {} 起打开，心跳 {}）",
            if self.process_name.is_empty() { "未知进程" } else { &self.process_name },
            if self.hostname.is_empty() { "未知" } else { &self.hostname },
            crate::store::util::format_time(self.started_at),
            crate::store::util::format_time(self.heartbeat_at),
        )
    }
}

/// Returned (inside `anyhow::Error`) when `Project::open` finds a live
/// lock held by another instance. The UI can `downcast_ref` to this to
/// offer read-only / copy / takeover choices instead of a dead end.
#[derive(Clone, Debug)]
#[allow(dead_code)] // fields are for the UI choice dialog
pub struct ProjectLockedError {
    pub project_dir: PathBuf,
    pub holder: LockInfo,
}

impl fmt::Display for ProjectLockedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "项目已被另一实例打开：{}。为避免并发写损坏，未以读写模式打开。\
             可选择只读打开、打开副本，或在确认另一实例已退出/不再写入后强制接管。",
            self.holder.describe()
        )
    }
}

impl std::error::Error for ProjectLockedError {}

pub fn lock_path(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE_NAME)
}

/// Read the current lock holder, if a parseable lock file exists.
pub fn read_lock(dir: &Path) -> Option<LockInfo> {
    let text = std::fs::read_to_string(lock_path(dir)).ok()?;
    serde_json::from_str(&text).ok()
}

fn hostname() -> String {
    // First non-empty source wins. Note /etc/hostname can exist but
    // be empty (containers), and $HOSTNAME is often unexported, so
    // /proc/sys/kernel/hostname is the reliable Linux fallback —
    // without a hostname, same-host pid liveness cannot be judged.
    if let Ok(h) = std::env::var("HOSTNAME") {
        if !h.trim().is_empty() {
            return h.trim().to_string();
        }
    }
    for path in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(s) = std::fs::read_to_string(path) {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
    }
    String::new()
}

fn process_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "novel-studio".into())
}

fn random_token() -> String {
    // /dev/urandom when available; time+pid+sequence otherwise. The
    // token only needs to distinguish successive holders, not to be
    // a cryptographic secret.
    let mut buf = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        if f.read_exact(&mut buf).is_ok() {
            return buf.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    format!("{}-{}-{}", std::process::id(), now_secs(), new_id("tok"))
}

/// Is `pid` a live process on this machine? Linux: `/proc/<pid>`.
/// Elsewhere we cannot probe without extra dependencies, so report
/// `None` (unknown) and let heartbeat freshness decide.
pub fn pid_alive(pid: u32) -> Option<bool> {
    if pid == 0 {
        return Some(false);
    }
    if pid == std::process::id() {
        return Some(true);
    }
    #[cfg(target_os = "linux")]
    {
        Some(Path::new(&format!("/proc/{pid}")).exists())
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Decide whether an existing lock is held by a live instance.
/// See the module docs for the exact rules.
pub fn lock_is_live(info: &LockInfo, now: i64) -> bool {
    let same_host = !info.hostname.is_empty() && info.hostname == hostname();
    if same_host {
        match pid_alive(info.pid) {
            Some(alive) => return alive,
            None => {} // cannot probe: fall through to heartbeat
        }
    }
    now - info.heartbeat_at <= HEARTBEAT_STALE_SECS
}

/// RAII handle for a held project lock. Dropping releases the lock
/// (only if the file still carries our pid+token).
#[derive(Debug)]
pub struct ProjectLock {
    path: PathBuf,
    info: LockInfo,
}

impl ProjectLock {
    pub fn info(&self) -> &LockInfo {
        &self.info
    }

    /// Claim the lock for `dir` (`mode` is recorded in the file:
    /// "read-write" or "takeover"). Atomically creates the lock file;
    /// a live holder yields [`ProjectLockedError`], a stale holder is
    /// cleaned up and the claim retried.
    pub fn acquire(dir: &Path, mode: &str) -> Result<Self> {
        let path = lock_path(dir);
        // Bounded retries: each pass either wins, proves a live
        // holder, or removes one stale lock and races again.
        for _ in 0..4 {
            let now = now_secs();
            let info = LockInfo {
                pid: std::process::id(),
                hostname: hostname(),
                started_at: now,
                heartbeat_at: now,
                process_name: process_name(),
                mode: mode.to_string(),
                token: random_token(),
            };
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let text = serde_json::to_string_pretty(&info)?;
                    if let Err(e) = f.write_all(text.as_bytes()).and_then(|_| f.sync_all()) {
                        // Do not leave a half-written lock of our own.
                        drop(f);
                        let _ = std::fs::remove_file(&path);
                        return Err(e).with_context(|| {
                            format!("写入项目锁文件失败: {}", path.display())
                        });
                    }
                    return Ok(Self { path, info });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    match Self::existing_state(&path) {
                        Existing::Live(holder) => {
                            return Err(ProjectLockedError {
                                project_dir: dir.to_path_buf(),
                                holder,
                            }
                            .into());
                        }
                        Existing::Stale => {
                            // Remove only if it is still the stale file
                            // we inspected (token/mtime re-checked in
                            // remove_if_unchanged); then loop to race
                            // for the atomic create again.
                            Self::remove_if_unchanged(&path);
                            continue;
                        }
                        Existing::Gone => continue,
                    }
                }
                Err(e) => {
                    return Err(e).with_context(|| {
                        format!("创建项目锁文件失败: {}", path.display())
                    });
                }
            }
        }
        anyhow::bail!(
            "项目锁竞争过于激烈，未能取得锁: {}。请稍后重试，或确认没有其他实例正在打开该项目。",
            path.display()
        )
    }

    /// Force-acquire: move any existing lock aside as
    /// `.novel-studio.lock.taken-over-<ts>-<pid>` (kept as an audit
    /// trail, never silently deleted), then claim a fresh lock.
    /// Returns the lock and the backup path of the displaced lock.
    /// The caller is responsible for confirming with the user first:
    /// if the old holder is actually still writing, two writers will
    /// exist until it exits (its heartbeat/release will notice the
    /// token change and refuse to touch our lock).
    pub fn takeover(dir: &Path) -> Result<(Self, Option<PathBuf>)> {
        let path = lock_path(dir);
        let mut backup = None;
        if path.exists() {
            let dest = dir.join(format!(
                "{LOCK_FILE_NAME}.taken-over-{}-{}",
                now_secs(),
                std::process::id()
            ));
            std::fs::rename(&path, &dest).with_context(|| {
                format!("接管时备份旧锁失败: {} -> {}", path.display(), dest.display())
            })?;
            backup = Some(dest);
        }
        match Self::acquire(dir, "takeover") {
            Ok(lock) => Ok((lock, backup)),
            Err(e) => Err(e.context(
                "强制接管后仍未能取得项目锁（可能又有实例抢先打开）；旧锁备份已保留，未覆盖任何数据",
            )),
        }
    }

    /// Refresh `heartbeat_at`. Fails explicitly if the lock file no
    /// longer carries our token (we were taken over) instead of
    /// silently refreshing someone else's lock.
    pub fn touch(&mut self) -> Result<()> {
        let current = read_lock(self.path.parent().unwrap_or(Path::new(".")));
        match current {
            Some(c) if c.pid == self.info.pid && c.token == self.info.token => {}
            Some(c) => anyhow::bail!(
                "项目锁已被其他实例接管（{}），本实例不应再写入该项目。",
                c.describe()
            ),
            None => anyhow::bail!(
                "项目锁文件已不存在（{}），本实例的写权限已失效，请重新打开项目。",
                self.path.display()
            ),
        }
        self.info.heartbeat_at = now_secs();
        atomic_write(&self.path, serde_json::to_string_pretty(&self.info)?.as_bytes())
            .with_context(|| format!("更新项目锁心跳失败: {}", self.path.display()))?;
        Ok(())
    }

    /// Release the lock now (same check as `Drop`).
    pub fn release(self) {
        // Drop does the work; taking self by value documents intent.
    }

    fn existing_state(path: &Path) -> Existing {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(_) => return Existing::Gone,
        };
        if let Ok(info) = serde_json::from_str::<LockInfo>(&text) {
            if lock_is_live(&info, now_secs()) {
                Existing::Live(info)
            } else {
                Existing::Stale
            }
        } else {
            // Unparseable: a peer mid-create, or corruption. Fresh
            // mtime => assume a live (unknown) holder; old => stale.
            let mtime = std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            if now_secs() - mtime <= HEARTBEAT_STALE_SECS {
                Existing::Live(LockInfo {
                    pid: 0,
                    hostname: String::new(),
                    started_at: mtime,
                    heartbeat_at: mtime,
                    process_name: String::new(),
                    mode: String::new(),
                    token: String::new(),
                })
            } else {
                Existing::Stale
            }
        }
    }

    /// Remove a stale lock only if its content has not changed since
    /// we classified it (guards against deleting a fresh lock that
    /// replaced the stale one in between). Best-effort: if the
    /// content changed, the next acquire pass reclassifies it.
    fn remove_if_unchanged(path: &Path) {
        // Re-read and re-classify immediately before removing; the
        // remaining race window (swap between check and remove) is
        // closed for well-behaved peers by create_new: a new holder
        // can only appear after the stale file is gone.
        if matches!(Self::existing_state(path), Existing::Stale) {
            let _ = std::fs::remove_file(path);
        }
    }
}

enum Existing {
    Live(LockInfo),
    Stale,
    Gone,
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        // Only delete our own lock: if another instance took over,
        // the file carries its token and must be left alone.
        if let Some(dir) = self.path.parent() {
            if let Some(current) = read_lock(dir) {
                if current.pid == self.info.pid && current.token == self.info.token {
                    let _ = std::fs::remove_file(&self.path);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-lock-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_fake_lock(dir: &Path, info: &LockInfo) {
        std::fs::write(lock_path(dir), serde_json::to_string_pretty(info).unwrap()).unwrap();
    }

    fn fake_info(pid: u32, hostname: &str, heartbeat_at: i64) -> LockInfo {
        LockInfo {
            pid,
            hostname: hostname.into(),
            started_at: heartbeat_at,
            heartbeat_at,
            process_name: "novel-studio".into(),
            mode: "read-write".into(),
            token: "fake-token".into(),
        }
    }

    #[test]
    fn acquire_touch_release_roundtrip() {
        let dir = temp_dir("roundtrip");
        let mut lock = ProjectLock::acquire(&dir, "read-write").unwrap();
        let on_disk = read_lock(&dir).unwrap();
        assert_eq!(on_disk.pid, std::process::id());
        assert_eq!(on_disk.token, lock.info().token);
        assert_eq!(on_disk.mode, "read-write");
        lock.touch().unwrap();
        assert!(read_lock(&dir).unwrap().heartbeat_at >= on_disk.heartbeat_at);
        drop(lock);
        assert!(!lock_path(&dir).exists(), "drop releases the lock");
        // Re-acquire after release works.
        let lock2 = ProjectLock::acquire(&dir, "read-write").unwrap();
        lock2.release();
        assert!(!lock_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_acquire_same_process_is_rejected_with_holder_info() {
        let dir = temp_dir("second");
        let _first = ProjectLock::acquire(&dir, "read-write").unwrap();
        let err = ProjectLock::acquire(&dir, "read-write").unwrap_err();
        let locked = err.downcast_ref::<ProjectLockedError>().expect("typed error");
        assert_eq!(locked.holder.pid, std::process::id());
        assert!(err.to_string().contains(&std::process::id().to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dead_pid_lock_is_cleaned_up() {
        let dir = temp_dir("dead-pid");
        // A pid that cannot exist (above typical pid_max) with a
        // *fresh* heartbeat: same-host dead pid => stale regardless.
        write_fake_lock(&dir, &fake_info(4_000_000_000, &hostname(), now_secs()));
        let lock = ProjectLock::acquire(&dir, "read-write").unwrap();
        assert_eq!(lock.info().pid, std::process::id());
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_pid_lock_with_stale_heartbeat_is_not_cleaned() {
        let dir = temp_dir("live-pid");
        // Our own pid is alive; an ancient heartbeat must not let a
        // second opener steal the lock.
        write_fake_lock(
            &dir,
            &fake_info(std::process::id(), &hostname(), now_secs() - 100_000),
        );
        let err = ProjectLock::acquire(&dir, "read-write").unwrap_err();
        assert!(err.downcast_ref::<ProjectLockedError>().is_some());
        assert_eq!(read_lock(&dir).unwrap().token, "fake-token", "lock untouched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_host_lock_uses_heartbeat_freshness() {
        let dir = temp_dir("other-host");
        // Fresh heartbeat from another host => live.
        write_fake_lock(&dir, &fake_info(12345, "some-other-host", now_secs()));
        assert!(ProjectLock::acquire(&dir, "read-write").is_err());
        // Stale heartbeat from another host => cleaned up.
        write_fake_lock(
            &dir,
            &fake_info(12345, "some-other-host", now_secs() - HEARTBEAT_STALE_SECS - 60),
        );
        let lock = ProjectLock::acquire(&dir, "read-write").unwrap();
        assert_eq!(lock.info().pid, std::process::id());
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn takeover_backs_up_old_lock_and_old_holder_cannot_release_new() {
        let dir = temp_dir("takeover");
        let mut old = ProjectLock::acquire(&dir, "read-write").unwrap();
        let (new, backup) = ProjectLock::takeover(&dir).unwrap();
        let backup = backup.expect("old lock backed up");
        assert!(backup.exists());
        assert_eq!(new.info().mode, "takeover");
        // Old holder heartbeat now fails explicitly...
        assert!(old.touch().is_err());
        // ...and dropping it must not delete the new holder's lock.
        drop(old);
        assert!(lock_path(&dir).exists());
        assert_eq!(read_lock(&dir).unwrap().token, new.info().token);
        drop(new);
        assert!(!lock_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unparseable_fresh_lock_is_treated_as_live() {
        let dir = temp_dir("corrupt");
        std::fs::write(lock_path(&dir), "{not json").unwrap();
        let err = ProjectLock::acquire(&dir, "read-write").unwrap_err();
        let locked = err.downcast_ref::<ProjectLockedError>().unwrap();
        assert_eq!(locked.holder.pid, 0, "unknown holder");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
