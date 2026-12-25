//! Project lifecycle (create/open), chapters and scenes, Markdown import.

use crate::store::lock::{LockInfo, OpenMode, ProjectLock, read_lock};
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// SQLite busy timeout: brief writer contention (e.g. a checkpoint or
/// the lock holder finishing a write) waits instead of erroring.
pub const DB_BUSY_TIMEOUT_MS: u64 = 5000;

/// Turn a raw SQLite failure into something a writer can act on,
/// especially `database is locked` (another instance writing).
pub(crate) fn friendly_db_error(e: rusqlite::Error) -> anyhow::Error {
    let msg = e.to_string();
    if msg.contains("database is locked") || msg.contains("database table is locked") {
        anyhow::anyhow!(
            "数据库正被另一实例占用（database is locked），本次写入未完成。\
             请确认没有其他 Novel Studio 实例正在写入该项目，稍后重试；原数据未被修改。"
        )
    } else if msg.contains("readonly") || msg.contains("read-only") {
        anyhow::anyhow!(
            "数据库以只读方式打开，写入被拒绝（{msg}）。\
             请关闭持有项目锁的另一实例后以读写模式重新打开，或打开副本编辑。"
        )
    } else {
        anyhow::Error::new(e)
    }
}

pub fn list_projects(root: &Path) -> Vec<ProjectInfo> {
    let dir = root.join("Projects");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Ok(text) = std::fs::read_to_string(p.join("project.json")) {
                    if let Ok(meta) = serde_json::from_str::<ProjectMeta>(&text) {
                        out.push(ProjectInfo { dir: p, meta });
                    }
                }
            }
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.meta.updated_at));
    out
}

#[derive(Clone, Copy)]
enum OpenKind {
    Normal,
    ReadOnly,
    Takeover,
}

/// Recursive copy for `open_copy`: everything except the lock file
/// (and takeover backups of it), SQLite db/sidecars (the db itself is
/// snapshotted via `VACUUM INTO`), and atomic-write temp leftovers.
fn copy_project_files(src: &Path, dest: &Path) -> Result<()> {
    for entry in std::fs::read_dir(src)
        .with_context(|| format!("读取项目目录失败: {}", src.display()))?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == crate::store::lock::LOCK_FILE_NAME
            || name.starts_with(&format!("{}.taken-over-", crate::store::lock::LOCK_FILE_NAME))
            || matches!(
                name.as_str(),
                "project.db" | "project.db-wal" | "project.db-shm" | "project.db-journal"
            )
            || (name.starts_with('.') && name.contains(".tmp-"))
        {
            continue;
        }
        let from = entry.path();
        let to = dest.join(&name);
        if from.is_dir() {
            std::fs::create_dir_all(&to)?;
            copy_project_files(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).with_context(|| {
                format!("复制项目文件失败: {} -> {}", from.display(), to.display())
            })?;
        }
    }
    Ok(())
}

pub struct Project {
    pub dir: PathBuf,
    pub meta: ProjectMeta,
    pub(crate) conn: Connection,
    /// Startup integrity-check / auto-backup note (v0.6.0), shown in UI.
    pub integrity_note: String,
    /// Read-write (holds the project lock) or read-only (R-31).
    /// Read-only projects reject every write path via
    /// [`Project::ensure_writable`] and a `query_only` connection.
    pub open_mode: OpenMode,
    /// Who holds the project lock: ourselves in read-write mode, the
    /// other instance in read-only mode (`None` if nobody holds it).
    pub lock_holder: Option<LockInfo>,
    /// Set when opened via `open_takeover`: where the displaced lock
    /// was backed up for audit.
    pub takeover_backup: Option<PathBuf>,
    /// Held lock (read-write only); released on drop.
    lock: Option<ProjectLock>,
    /// Pre-migration DB backup made during this open (v0.8.0), when
    /// the existing schema needed upgrading. The backup predates
    /// every DDL of this open and can be copied back over
    /// `project.db` (app closed) to roll back.
    pub migration_backup: Option<PathBuf>,
    /// v0.9.1: internal reverts (reject revision / rollback)
    /// must not record themselves as new revision ops.
    pub(crate) suppress_revision: bool,
    /// v1.0 R-40: schema version stamped in this database
    /// (0 = pre-v1.0 unstamped, migrated on read-write open).
    pub schema_version: u32,
    /// v1.0 R-40: true when the database was stamped by a NEWER
    /// Novel Studio and this build forced a read-only open
    /// (downgrade protection). Writes are rejected with a notice.
    pub downgrade_read_only: bool,
}

impl Project {
    pub fn create(
        root: &Path,
        name: &str,
        description: &str,
        language: &str,
        target_words: i64,
    ) -> Result<Self> {
        let base = slugify(name);
        let mut dir = root.join("Projects").join(&base);
        let mut n = 2;
        while dir.exists() {
            dir = root.join("Projects").join(format!("{base}-{n}"));
            n += 1;
        }
        for sub in [
            "Manuscript/Chinese",
            "Manuscript/English",
            "Characters",
            "Worldbuilding",
            "Plot",
            "Timeline",
            "Research",
            "Assets",
            "Exports",
            "Archive",
        ] {
            std::fs::create_dir_all(dir.join(sub))?;
        }
        let meta = ProjectMeta {
            id: new_id("proj"),
            name: name.to_string(),
            description: description.to_string(),
            language: language.to_string(),
            status: "Drafting".into(),
            target_words,
            created_at: now_secs(),
            updated_at: now_secs(),
            archived: false,
        };
        atomic_write(&dir.join("project.json"), serde_json::to_string_pretty(&meta)?.as_bytes())?;
        let mut p = Self::open(&dir)?;
        p.log_activity(&format!("创建项目《{}》", meta.name));
        Ok(p)
    }

    /// Open read-write, claiming the project lock (R-31). If another
    /// live instance holds the lock this fails with
    /// [`crate::store::ProjectLockedError`] (inside the anyhow error,
    /// `downcast_ref`-able) naming the holder; the caller may then
    /// explicitly pick [`Project::open_read_only`],
    /// [`Project::open_copy`] or [`Project::open_takeover`]. A stale
    /// lock (holder pid gone / heartbeat expired on another host) is
    /// cleaned up automatically. Note same-process re-entry is not
    /// special-cased: a second `Project` for the same dir in this
    /// process is rejected like any second instance.
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_internal(dir, OpenKind::Normal)
    }

    /// Open read-only: no lock taken, connection is SQLite read-only
    /// + `query_only`, no schema migration / auto-backup, and every
    /// write method rejects with an explicit error. Safe while
    /// another instance holds the lock (WAL allows concurrent
    /// readers); `lock_holder` says who that is, if anyone.
    pub fn open_read_only(dir: &Path) -> Result<Self> {
        Self::open_internal(dir, OpenKind::ReadOnly)
    }

    /// Force-takeover open: backs the existing lock up to
    /// `.novel-studio.lock.taken-over-<ts>-<pid>` (see
    /// `takeover_backup`) and claims the project read-write. Only
    /// call after the user confirms the previous holder is gone or
    /// will not write again — if it is actually still alive, two
    /// writers exist until it exits (its heartbeat/release detect
    /// the token change and stop touching the lock).
    pub fn open_takeover(dir: &Path) -> Result<Self> {
        Self::open_internal(dir, OpenKind::Takeover)
    }

    /// Copy the project to `dest_dir` (which must not exist — never
    /// overwrites) and open the copy read-write under its own lock.
    /// The database is snapshotted consistently with `VACUUM INTO`
    /// (safe while the original is open elsewhere); other files are
    /// copied as-is, excluding the lock file and SQLite sidecars.
    /// The copy gets a fresh project id and a "（副本）" name suffix.
    /// On failure the partially created `dest_dir` is removed.
    pub fn open_copy(dir: &Path, dest_dir: &Path) -> Result<Self> {
        if dest_dir.exists() {
            anyhow::bail!(
                "副本目标目录已存在，不会覆盖: {}。请选择一个新目录。",
                dest_dir.display()
            );
        }
        // A copy inside the source would recurse into itself.
        if let (Ok(src_abs), Some(parent), Some(name)) = (
            std::fs::canonicalize(dir),
            dest_dir.parent(),
            dest_dir.file_name(),
        ) {
            if let Ok(parent_abs) = std::fs::canonicalize(parent) {
                if parent_abs.join(name).starts_with(&src_abs) {
                    anyhow::bail!(
                        "副本目标不能位于原项目目录内部: {}。请选择项目外的目录。",
                        dest_dir.display()
                    );
                }
            }
        }
        // Validate the source is a project before creating anything.
        let text = std::fs::read_to_string(dir.join("project.json"))
            .with_context(|| format!("读取项目元数据失败: {}", dir.display()))?;
        let mut meta: ProjectMeta = serde_json::from_str(&text)?;
        let copy = (|| -> Result<()> {
            std::fs::create_dir_all(dest_dir)
                .with_context(|| format!("创建副本目录失败: {}", dest_dir.display()))?;
            // 1) Consistent DB snapshot first (see lock.rs / R-31):
            //    rows copied before bodies means a scene created by
            //    the other instance mid-copy leaves at worst an
            //    orphan body file, never a row with a missing body.
            let src_db = dir.join("project.db");
            if src_db.exists() {
                let conn = Connection::open_with_flags(
                    &src_db,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .map_err(friendly_db_error)
                .with_context(|| format!("只读打开原项目数据库失败: {}", src_db.display()))?;
                let _ = conn.busy_timeout(Duration::from_millis(DB_BUSY_TIMEOUT_MS));
                let escaped = dest_dir
                    .join("project.db")
                    .display()
                    .to_string()
                    .replace('\'', "''");
                conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))
                    .map_err(friendly_db_error)
                    .context("复制项目数据库快照失败")?;
            }
            // 2) Everything else except lock + DB sidecars.
            copy_project_files(dir, dest_dir)?;
            // 3) Fresh identity for the copy.
            meta.id = new_id("proj");
            if !meta.name.ends_with("（副本）") {
                meta.name = format!("{}（副本）", meta.name);
            }
            meta.updated_at = now_secs();
            atomic_write(
                &dest_dir.join("project.json"),
                serde_json::to_string_pretty(&meta)?.as_bytes(),
            )?;
            Ok(())
        })();
        if let Err(e) = copy {
            let _ = std::fs::remove_dir_all(dest_dir);
            return Err(e);
        }
        Self::open(dest_dir)
    }

    /// Sibling directory suggestion for [`Project::open_copy`]:
    /// `<name>-copy`, then `<name>-copy-2`, … (first unused).
    pub fn suggested_copy_dir(dir: &Path) -> PathBuf {
        let parent = dir.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into());
        let mut candidate = parent.join(format!("{name}-copy"));
        let mut n = 2;
        while candidate.exists() {
            candidate = parent.join(format!("{name}-copy-{n}"));
            n += 1;
        }
        candidate
    }

    fn open_internal(dir: &Path, kind: OpenKind) -> Result<Self> {
        // v1.0 R-40 downgrade guard: probe the stamped schema
        // version read-only BEFORE claiming the lock / migrating.
        // A newer database opens read-only in this build; it is
        // never migrated "down" or written to silently.
        let probed_schema = {
            let db = dir.join("project.db");
            if db.exists() {
                Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .map(|c| crate::store::structure::stored_schema_version(&c))
                    .unwrap_or(0)
            } else { 0 }
        };
        let downgrade = probed_schema > crate::store::structure::SCHEMA_VERSION;
        let kind = if downgrade { OpenKind::ReadOnly } else { kind };
        let text = std::fs::read_to_string(dir.join("project.json"))
            .with_context(|| format!("读取项目元数据失败: {}", dir.display()))?;
        let meta: ProjectMeta = serde_json::from_str(&text)?;
        // Claim the lock before touching the DB. If anything below
        // fails, `lock` drops and the claim is released again.
        let (lock, lock_holder, takeover_backup) = match kind {
            OpenKind::Normal => {
                let lock = ProjectLock::acquire(dir, "read-write")?;
                let holder = lock.info().clone();
                (Some(lock), Some(holder), None)
            }
            OpenKind::Takeover => {
                let (lock, backup) = ProjectLock::takeover(dir)?;
                let holder = lock.info().clone();
                (Some(lock), Some(holder), backup)
            }
            OpenKind::ReadOnly => (None, read_lock(dir), None),
        };
        let read_only = matches!(kind, OpenKind::ReadOnly);
        let conn = if read_only {
            Connection::open_with_flags(
                dir.join("project.db"),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(friendly_db_error)
            .with_context(|| {
                format!(
                    "只读打开项目数据库失败（project.db 不存在或不可读）: {}",
                    dir.display()
                )
            })?
        } else {
            Connection::open(dir.join("project.db")).map_err(friendly_db_error)?
        };
        conn.busy_timeout(Duration::from_millis(DB_BUSY_TIMEOUT_MS))
            .map_err(friendly_db_error)?;
        // v0.8.0 migration red line: when an existing database needs
        // schema upgrades, snapshot it BEFORE any DDL (the v0.7.1
        // known limitation was backup-after-migration). A corrupt
        // database errors here, untouched, before anything writes.
        let mut migration_backup: Option<PathBuf> = None;
        if !read_only {
            let db_path = dir.join("project.db");
            let has_data = std::fs::metadata(&db_path)
                .map(|m| m.len() > 0).unwrap_or(false);
            if has_data && crate::store::structure::schema_needs_upgrade(&conn)? {
                let backup_dir = dir.join("backups");
                std::fs::create_dir_all(&backup_dir).with_context(|| {
                    format!("创建迁移备份目录失败: {}", backup_dir.display())
                })?;
                let mut path = backup_dir.join(format!(
                    "pre-migration-{}.db", crate::store::util::now_secs()));
                let mut n = 2;
                while path.exists() {
                    path = backup_dir.join(format!(
                        "pre-migration-{}-{n}.db", crate::store::util::now_secs()));
                    n += 1;
                }
                let escaped = path.display().to_string().replace('\'', "''");
                conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))
                    .map_err(friendly_db_error)
                    .context("迁移前备份数据库失败，已中止打开（原库未修改）")?;
                migration_backup = Some(path);
            }
        }
        if read_only {
            // Belt and braces under ensure_writable: even a write
            // path that forgets the guard (e.g. in checks/) is
            // refused by SQLite itself.
            conn.pragma_update(None, "query_only", "ON")
                .map_err(friendly_db_error)?;
        } else {
            // WAL: readers (a read-only second instance) never block
            // the writer and vice versa. foreign_keys stays OFF as
            // before (schema has no FK constraints; enabling it is a
            // separate migration decision).
            conn.pragma_update(None, "journal_mode", "WAL")
                .map_err(friendly_db_error)?;
            conn.pragma_update(None, "foreign_keys", "OFF")
                .map_err(friendly_db_error)?;
            conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS chapters(
                id TEXT PRIMARY KEY, title TEXT NOT NULL, sort INTEGER NOT NULL,
                status TEXT NOT NULL DEFAULT 'Draft', updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS scenes(
                id TEXT PRIMARY KEY, chapter_id TEXT NOT NULL, title TEXT NOT NULL,
                sort INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'Draft',
                pov TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '',
                conflict TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS characters(
                id TEXT PRIMARY KEY, name TEXT NOT NULL, aliases TEXT NOT NULL DEFAULT '',
                age TEXT NOT NULL DEFAULT '', appearance TEXT NOT NULL DEFAULT '',
                personality TEXT NOT NULL DEFAULT '', background TEXT NOT NULL DEFAULT '',
                identity TEXT NOT NULL DEFAULT '', goal TEXT NOT NULL DEFAULT '',
                strengths TEXT NOT NULL DEFAULT '', weaknesses TEXT NOT NULL DEFAULT '',
                relationships TEXT NOT NULL DEFAULT '', arc TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS world_entries(
                id TEXT PRIMARY KEY, category TEXT NOT NULL, title TEXT NOT NULL,
                body TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'Draft', updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS timeline_events(
                id TEXT PRIMARY KEY, title TEXT NOT NULL, story_time TEXT NOT NULL DEFAULT '',
                story_sort REAL NOT NULL DEFAULT 0, duration TEXT NOT NULL DEFAULT '',
                characters TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '',
                description TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS terms(
                id TEXT PRIMARY KEY, zh TEXT NOT NULL, en TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS relations(
                id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS scene_versions(
                id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL,
                body TEXT NOT NULL, note TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS activity(
                id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS scene_deps(
                id TEXT PRIMARY KEY, from_scene TEXT NOT NULL, to_scene TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT '前置', description TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS world_links(
                id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT '关联', description TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS annotations(
                id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL DEFAULT 'zh',
                start INTEGER NOT NULL, end INTEGER NOT NULL,
                quote TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS para_state(
                scene_id TEXT NOT NULL, idx INTEGER NOT NULL,
                zh_hash TEXT NOT NULL DEFAULT '', en_hash TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL, PRIMARY KEY(scene_id, idx));
             CREATE TABLE IF NOT EXISTS trash(
                id TEXT PRIMARY KEY, kind TEXT NOT NULL, entity_id TEXT NOT NULL,
                title TEXT NOT NULL, payload TEXT NOT NULL, deleted_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS embeddings(
                doc_key TEXT PRIMARY KEY, kind TEXT NOT NULL, entity_id TEXT NOT NULL,
                chapter_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL,
                content TEXT NOT NULL, content_hash TEXT NOT NULL,
                model TEXT NOT NULL, dim INTEGER NOT NULL, vector BLOB NOT NULL,
                updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS ai_history(
                id TEXT PRIMARY KEY, created_at INTEGER NOT NULL,
                kind TEXT NOT NULL, model TEXT NOT NULL DEFAULT '',
                prompt_id TEXT NOT NULL DEFAULT '',
                prompt_version TEXT NOT NULL DEFAULT '',
                instruction TEXT NOT NULL DEFAULT '',
                input_summary TEXT NOT NULL DEFAULT '',
                original_text TEXT NOT NULL DEFAULT '',
                output TEXT NOT NULL DEFAULT '',
                reason TEXT NOT NULL DEFAULT '',
                adopted INTEGER NOT NULL DEFAULT 0,
                scene_id TEXT NOT NULL DEFAULT '',
                lang TEXT NOT NULL DEFAULT 'zh',
                sel_start INTEGER NOT NULL DEFAULT -1,
                sel_end INTEGER NOT NULL DEFAULT -1,
                snapshot_body TEXT NOT NULL DEFAULT '');
             CREATE TABLE IF NOT EXISTS check_feedback(
                id TEXT PRIMARY KEY, rule_id TEXT NOT NULL,
                object_key TEXT NOT NULL, kind TEXT NOT NULL,
                fingerprint TEXT NOT NULL, message TEXT NOT NULL DEFAULT '',
                note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS project_config(
                key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS index_state(
                id INTEGER PRIMARY KEY CHECK(id=1),
                model TEXT NOT NULL DEFAULT '', dim INTEGER NOT NULL DEFAULT 0,
                indexed INTEGER NOT NULL DEFAULT 0,
                total INTEGER NOT NULL DEFAULT 0,
                stale INTEGER NOT NULL DEFAULT 0,
                last_run_at INTEGER NOT NULL DEFAULT 0,
                last_status TEXT NOT NULL DEFAULT '');",
            )
            .map_err(friendly_db_error)
            .context("初始化项目数据库表结构失败")?;
            // v0.8.1 R-33 migration rollback: if schema DDL fails
            // after the pre-migration backup, restore the old DB
            // file so the project is exactly as before the attempt.
            if let Err(e) = crate::store::structure::migrate_structure(&conn) {
                drop(conn);
                let note = match &migration_backup {
                    Some(backup) => match crate::store::writing::restore_db_from_backup(dir, backup) {
                        Ok(()) => format!("已回滚到迁移前备份 {}", backup.display()),
                        Err(re) => format!("回滚失败（备份仍在 {}）: {re}", backup.display()),
                    },
                    None => "无迁移前备份（新库）".to_string(),
                };
                anyhow::bail!("数据库结构迁移失败，{note}。原稿未丢失。原因: {e}");
            }
        }
        let mut project = Self {
            dir: dir.to_path_buf(),
            meta,
            conn,
            integrity_note: String::new(),
            open_mode: if read_only { OpenMode::ReadOnly } else { OpenMode::ReadWrite },
            lock_holder,
            takeover_backup,
            lock,
            migration_backup,
            suppress_revision: false,
            schema_version: if downgrade { probed_schema }
                else { crate::store::structure::SCHEMA_VERSION },
            downgrade_read_only: downgrade,
        };
        // v0.6.0: startup integrity check + daily DB auto-backup.
        // Corruption is a hard error with a recovery path, never silent.
        // Read-only opens check integrity but never write a backup.
        match project.integrity_check() {
            Ok(msg) if msg == "ok" => {
                project.integrity_note = if read_only {
                    match &project.lock_holder {
                        Some(holder) => format!(
                            "数据库完整性 ok；只读打开（{}持有项目锁），未做自动备份",
                            holder.describe()
                        ),
                        None => "数据库完整性 ok；只读打开，未做自动备份".into(),
                    }
                } else if let Some(path) = &project.migration_backup {
                    format!(
                        "数据库完整性 ok；已在结构迁移前备份 {}（可回滚），迁移完成",
                        path.display())
                } else {
                    match project.auto_backup_db() {
                        Ok(Some(path)) => {
                            format!("数据库完整性 ok；已自动备份 {}", path.display())
                        }
                        Ok(None) => "数据库完整性 ok（今日已备份）".into(),
                        Err(e) => format!("数据库完整性 ok；自动备份失败: {e}"),
                    }
                };
                if project.downgrade_read_only {
                    project.integrity_note.push_str(&format!(
                        "；⚠ 该项目数据库 schema v{} 由更新版本的 Novel Studio 写入，\
                         本版（支持至 v{}）已只读打开，未做迁移、不会写入。\
                         请用新版打开编辑，或从 backups/ 恢复旧备份。",
                        project.schema_version,
                        crate::store::structure::SCHEMA_VERSION));
                }
                if let Some(backup) = &project.takeover_backup {
                    project.integrity_note.push_str(&format!(
                        "；已强制接管项目锁，旧锁备份于 {}",
                        backup.display()
                    ));
                }
            }
            Ok(msg) => {
                return Err(anyhow::anyhow!(
                    "数据库完整性检查未通过: {msg}。请从项目 backups/ 目录的最近备份恢复 project.db，                     或用项目备份包恢复为新项目；原文件未被修改。"
                ));
            }
            Err(e) => {
                return Err(e.context(
                    "数据库完整性检查失败。请从项目 backups/ 目录恢复 project.db，                     或用项目备份包恢复为新项目；原文件未被修改。"));
            }
        }
        Ok(project)
    }

    pub fn is_read_only(&self) -> bool {
        self.open_mode.is_read_only()
    }

    /// Central read-only write guard (R-31): every write method in
    /// the store layer calls this first; write methods living
    /// outside `store/` (export, checks feedback) should too — the
    /// `query_only` connection is only a backstop for DB writes and
    /// cannot stop file writes such as exports.
    pub fn ensure_writable(&self, action: &str) -> Result<()> {
        if self.downgrade_read_only {
            anyhow::bail!(
                "项目数据库 schema v{} 高于本版支持的 v{}，已只读打开（降级保护），不能{action}。\
                 请升级 Novel Studio 后再编辑；本版未修改任何数据。",
                self.schema_version, crate::store::structure::SCHEMA_VERSION);
        }
        if self.is_read_only() {
            let holder = match &self.lock_holder {
                Some(h) => format!("（{}持有项目锁）", h.describe()),
                None => String::new(),
            };
            anyhow::bail!(
                "项目以只读模式打开{holder}，不能{action}。\
                 请关闭另一实例后以读写模式重新打开，或打开副本编辑。"
            );
        }
        Ok(())
    }

    /// Refresh the project-lock heartbeat. The UI should call this
    /// periodically (e.g. every 30s) and/or on save; a same-host
    /// holder is never declared stale on heartbeat alone, but the
    /// heartbeat is what other-host / synced-folder openers judge
    /// liveness by. Errors explicitly if we were taken over.
    /// No-op (Ok) in read-only mode, which holds no lock.
    pub fn touch_lock(&mut self) -> Result<()> {
        match &mut self.lock {
            Some(lock) => {
                lock.touch()?;
                self.lock_holder = Some(lock.info().clone());
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub(crate) fn touch(&mut self) {
        // Read-only: never rewrite project.json (callers that mean
        // to write are already rejected by ensure_writable).
        if self.is_read_only() {
            return;
        }
        self.meta.updated_at = now_secs();
        let _ = atomic_write(
            &self.dir.join("project.json"),
            serde_json::to_string_pretty(&self.meta).unwrap_or_default().as_bytes(),
        );
    }

    pub fn save_meta(&mut self) -> Result<()> {
        self.ensure_writable("保存项目信息")?;
        self.touch();
        Ok(())
    }

    pub fn log_activity(&mut self, text: &str) {
        // Infallible side-effect log: silently skipped when read-only
        // (the user-facing write that would have logged is rejected
        // by ensure_writable before reaching here).
        if self.is_read_only() {
            return;
        }
        let _ = self.conn.execute(
            "INSERT INTO activity(text, at) VALUES(?1, ?2)",
            params![text, now_secs()],
        );
    }

    pub fn recent_activity(&self, limit: usize) -> Vec<(String, i64)> {
        let mut stmt = match self
            .conn
            .prepare("SELECT text, at FROM activity ORDER BY id DESC LIMIT ?1")
        {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    // ---- chapters & scenes ----

    pub fn chapters(&self) -> Vec<Chapter> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,title,sort,status,updated_at FROM chapters ORDER BY sort, updated_at",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(Chapter {
                id: r.get(0)?,
                title: r.get(1)?,
                sort: r.get(2)?,
                status: r.get(3)?,
                updated_at: r.get(4)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn add_chapter(&mut self, title: &str) -> Result<Chapter> {
        self.ensure_writable("新建章节")?;
        let sort: i64 =
            self.conn
                .query_row("SELECT COALESCE(MAX(sort),0)+1 FROM chapters", [], |r| {
                    r.get(0)
                })?;
        let ch = Chapter {
            id: new_id("ch"),
            title: title.to_string(),
            sort,
            status: "Draft".into(),
            updated_at: now_secs(),
        };
        self.conn.execute(
            "INSERT INTO chapters(id,title,sort,status,updated_at) VALUES(?1,?2,?3,?4,?5)",
            params![ch.id, ch.title, ch.sort, ch.status, ch.updated_at],
        )?;
        self.log_activity(&format!("新建章节「{}」", ch.title));
        self.touch();
        Ok(ch)
    }

    pub fn rename_chapter(&mut self, id: &str, title: &str) -> Result<()> {
        self.ensure_writable("重命名章节")?;
        self.conn.execute(
            "UPDATE chapters SET title=?1, updated_at=?2 WHERE id=?3",
            params![title, now_secs(), id],
        )?;
        self.touch();
        Ok(())
    }

    pub fn delete_chapter(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除章节")?;
        // v0.6.0: recycle bin first — deletion is recoverable.
        if let Some(ch) = self.chapters().into_iter().find(|c| c.id == id) {
            let scenes: Vec<_> = self.scenes(id).iter().map(|sc| self.scene_json(sc)).collect();
            let payload = serde_json::json!({
                "chapter": {"id": ch.id, "title": ch.title, "sort": ch.sort, "status": ch.status},
                "scenes": scenes,
            });
            let _ = self.trash_insert("chapter", id, &ch.title, payload);
        }
        for sc in self.scenes(id) {
            let _ = std::fs::remove_file(self.scene_path(&sc.id, "zh"));
            let _ = std::fs::remove_file(self.scene_path(&sc.id, "en"));
        }
        for sc in self.scenes(id) {
            let _ = self.conn.execute("DELETE FROM scene_versions WHERE scene_id=?1", params![sc.id]);
            let _ = self.conn.execute("DELETE FROM scene_deps WHERE from_scene=?1 OR to_scene=?1", params![sc.id]);
            let _ = self.conn.execute("DELETE FROM annotations WHERE scene_id=?1", params![sc.id]);
            let _ = self.conn.execute("DELETE FROM para_state WHERE scene_id=?1", params![sc.id]);
        }
        for sc in self.scenes(id) {
            self.cleanup_structure_refs("scene", &sc.id);
        }
        self.cleanup_structure_refs("chapter", id);
        self.conn
            .execute("DELETE FROM scenes WHERE chapter_id=?1", params![id])?;
        self.conn
            .execute("DELETE FROM chapters WHERE id=?1", params![id])?;
        self.log_activity("删除了一个章节");
        self.touch();
        Ok(())
    }

    pub fn move_chapter(&mut self, id: &str, delta: i64) -> Result<()> {
        self.ensure_writable("移动章节")?;
        let chapters = self.chapters();
        let Some(pos) = chapters.iter().position(|c| c.id == id) else {
            return Ok(());
        };
        let new_pos = pos as i64 + delta;
        if new_pos < 0 || new_pos as usize >= chapters.len() {
            return Ok(());
        }
        let mut ids: Vec<String> = chapters.iter().map(|c| c.id.clone()).collect();
        ids.swap(pos, new_pos as usize);
        for (i, cid) in ids.iter().enumerate() {
            self.conn.execute(
                "UPDATE chapters SET sort=?1 WHERE id=?2",
                params![i as i64 + 1, cid],
            )?;
        }
        self.touch();
        Ok(())
    }

    pub fn scenes(&self, chapter_id: &str) -> Vec<Scene> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,chapter_id,title,sort,status,pov,location,conflict,updated_at \
             FROM scenes WHERE chapter_id=?1 ORDER BY sort, updated_at",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![chapter_id], |r| {
            Ok(Scene {
                id: r.get(0)?,
                chapter_id: r.get(1)?,
                title: r.get(2)?,
                sort: r.get(3)?,
                status: r.get(4)?,
                pov: r.get(5)?,
                location: r.get(6)?,
                conflict: r.get(7)?,
                updated_at: r.get(8)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn all_scenes(&self) -> Vec<Scene> {
        let mut out = Vec::new();
        for ch in self.chapters() {
            out.extend(self.scenes(&ch.id));
        }
        out
    }

    pub fn add_scene(&mut self, chapter_id: &str, title: &str) -> Result<Scene> {
        self.ensure_writable("新建场景")?;
        let sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort),0)+1 FROM scenes WHERE chapter_id=?1",
            params![chapter_id],
            |r| r.get(0),
        )?;
        let sc = Scene {
            id: new_id("sc"),
            chapter_id: chapter_id.to_string(),
            title: title.to_string(),
            sort,
            status: "Draft".into(),
            pov: String::new(),
            location: String::new(),
            conflict: String::new(),
            updated_at: now_secs(),
        };
        self.conn.execute(
            "INSERT INTO scenes(id,chapter_id,title,sort,status,pov,location,conflict,updated_at) \
             VALUES(?1,?2,?3,?4,?5,'','','',?6)",
            params![
                sc.id,
                sc.chapter_id,
                sc.title,
                sc.sort,
                sc.status,
                sc.updated_at
            ],
        )?;
        atomic_write(&self.scene_path(&sc.id, "zh"), b"")?;
        self.touch();
        Ok(sc)
    }

    pub fn update_scene_meta(&mut self, sc: &Scene) -> Result<()> {
        self.ensure_writable("保存场景信息")?;
        self.conn.execute(
            "UPDATE scenes SET title=?1,status=?2,pov=?3,location=?4,conflict=?5,updated_at=?6 WHERE id=?7",
            params![sc.title, sc.status, sc.pov, sc.location, sc.conflict, now_secs(), sc.id],
        )?;
        self.touch();
        Ok(())
    }

    pub fn delete_scene(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除场景")?;
        if let Some(sc) = self.all_scenes().into_iter().find(|s| s.id == id) {
            let payload = self.scene_json(&sc);
            let _ = self.trash_insert("scene", id, &sc.title, payload);
        }
        let _ = std::fs::remove_file(self.scene_path(id, "zh"));
        let _ = std::fs::remove_file(self.scene_path(id, "en"));
        let _ = self.conn.execute("DELETE FROM scene_versions WHERE scene_id=?1", params![id]);
        let _ = self.conn.execute("DELETE FROM scene_deps WHERE from_scene=?1 OR to_scene=?1", params![id]);
        let _ = self.conn.execute("DELETE FROM annotations WHERE scene_id=?1", params![id]);
        let _ = self.conn.execute("DELETE FROM para_state WHERE scene_id=?1", params![id]);
        self.cleanup_structure_refs("scene", id);
        self.conn
            .execute("DELETE FROM scenes WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    pub fn move_scene(&mut self, chapter_id: &str, id: &str, delta: i64) -> Result<()> {
        self.ensure_writable("移动场景")?;
        let scenes = self.scenes(chapter_id);
        let Some(pos) = scenes.iter().position(|s| s.id == id) else {
            return Ok(());
        };
        let new_pos = pos as i64 + delta;
        if new_pos < 0 || new_pos as usize >= scenes.len() {
            return Ok(());
        }
        let mut ids: Vec<String> = scenes.iter().map(|s| s.id.clone()).collect();
        ids.swap(pos, new_pos as usize);
        for (i, sid) in ids.iter().enumerate() {
            self.conn.execute(
                "UPDATE scenes SET sort=?1 WHERE id=?2",
                params![i as i64 + 1, sid],
            )?;
        }
        self.touch();
        Ok(())
    }

    pub fn scene_path(&self, scene_id: &str, lang: &str) -> PathBuf {
        // v1.0 R-26: legacy zh/en keep their folders byte-for-byte;
        // any further language code gets Manuscript/<code>/ so the
        // architecture is not hard-coded to Chinese/English.
        let folder: String = match lang {
            "zh" => "Chinese".into(),
            "en" => "English".into(),
            other => other.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect::<String>(),
        };
        let folder = if folder.is_empty() { "Chinese".to_string() } else { folder };
        self.dir
            .join("Manuscript")
            .join(folder)
            .join(format!("{scene_id}.md"))
    }

    pub fn read_scene_body(&self, scene_id: &str, lang: &str) -> String {
        std::fs::read_to_string(self.scene_path(scene_id, lang)).unwrap_or_default()
    }

    pub fn write_scene_body(&mut self, scene_id: &str, lang: &str, body: &str) -> Result<()> {
        self.ensure_writable("保存正文")?;
        // Version history: snapshot the previous body before overwriting,
        // throttled to one auto-snapshot per 30s per scene+lang so that
        // per-keystroke autosave does not flood the history. Manual
        // snapshots (snapshot_scene force=true) are never throttled.
        let previous = self.read_scene_body(scene_id, lang);
        if !previous.trim().is_empty() && previous != body {
            let _ = self.insert_version_if_due(scene_id, lang, &previous, "自动快照（保存前）");
        }
        let path = self.scene_path(scene_id, lang);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic_write(&path, body.as_bytes())?;
        self.conn.execute(
            "UPDATE scenes SET updated_at=?1 WHERE id=?2",
            params![now_secs(), scene_id],
        )?;
        // v0.9.1: revision recording (active round only) + exact
        // writing-history events. Both are SQLite metadata; the
        // Markdown file above is the untouched manuscript.
        if previous != body {
            self.record_revision_if_active(scene_id, lang, &previous, body);
            self.record_writing_event(scene_id, lang, &previous, body);
        }
        self.touch();
        Ok(())
    }

    // ---- characters ----
}

impl Project {
    /// Import a Markdown file as a new chapter; `## ` headings split scenes.
    pub fn import_markdown(&mut self, path: &Path) -> Result<Chapter> {
        self.ensure_writable("导入 Markdown")?;
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("无法读取导入文件: {}", path.display()))?;
        let mut title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "导入章节".into());
        let mut scenes: Vec<(String, String)> = Vec::new();
        let mut cur_title = "场景 1".to_string();
        let mut cur_body = String::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# ") {
                if scenes.is_empty() && cur_body.trim().is_empty() {
                    title = rest.trim().to_string();
                    continue;
                }
            }
            if let Some(rest) = line.strip_prefix("## ") {
                if !cur_body.trim().is_empty() || !scenes.is_empty() {
                    scenes.push((cur_title.clone(), cur_body.clone()));
                    cur_body.clear();
                }
                cur_title = rest.trim().to_string();
                continue;
            }
            cur_body.push_str(line);
            cur_body.push('\n');
        }
        scenes.push((cur_title, cur_body));
        let ch = self.add_chapter(&title)?;
        for (t, body) in scenes {
            let sc = self.add_scene(&ch.id, &t)?;
            self.write_scene_body(&sc.id, "zh", body.trim())?;
        }
        self.log_activity(&format!("导入 Markdown「{}」", title));
        Ok(ch)
    }


    // ---- relations (v0.3.0) ----
}

impl Project {
    /// Move a scene to a position in a (possibly different) chapter.
    /// Used by Plot board drag-and-drop; renumbers both chapters.
    pub fn move_scene_to(&mut self, scene_id: &str, target_chapter: &str, target_index: usize) -> Result<()> {
        self.ensure_writable("移动场景")?;
        let all = self.all_scenes();
        let Some(scene) = all.iter().find(|s| s.id == scene_id) else {
            anyhow::bail!("场景不存在");
        };
        let source_chapter = scene.chapter_id.clone();
        if source_chapter == target_chapter {
            let ids: Vec<String> = self.scenes(target_chapter).iter().map(|s| s.id.clone()).collect();
            for (i, sid) in reorder_ids(&ids, scene_id, target_index).iter().enumerate() {
                self.conn.execute("UPDATE scenes SET sort=?1 WHERE id=?2",
                    params![i as i64 + 1, sid])?;
            }
        } else {
            self.conn.execute("UPDATE scenes SET chapter_id=?1 WHERE id=?2",
                params![target_chapter, scene_id])?;
            // renumber source
            for (i, sc) in self.scenes(&source_chapter).iter().enumerate() {
                self.conn.execute("UPDATE scenes SET sort=?1 WHERE id=?2",
                    params![i as i64 + 1, sc.id])?;
            }
            // insert into target at index (scene currently sorts last-ish)
            let mut ids: Vec<String> = self.scenes(target_chapter).iter()
                .map(|s| s.id.clone()).filter(|id| id != scene_id).collect();
            let pos = target_index.min(ids.len());
            ids.insert(pos, scene_id.to_string());
            for (i, sid) in ids.iter().enumerate() {
                self.conn.execute("UPDATE scenes SET sort=?1 WHERE id=?2",
                    params![i as i64 + 1, sid])?;
            }
        }
        self.touch();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::ProjectLockedError;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn project_crud_and_persistence() {
        let root = temp_root("crud");
        let mut p = Project::create(&root, "测试小说", "简介", "中文", 50000).unwrap();
        let ch = p.add_chapter("开端").unwrap();
        let sc = p.add_scene(&ch.id, "场景一").unwrap();
        p.write_scene_body(&sc.id, "zh", "雾港的清晨。").unwrap();
        p.write_scene_body(&sc.id, "en", "Morning in Fog Harbor.")
            .unwrap();
        let mut c = Character {
            name: "林晚舟".into(),
            personality: "冷静".into(),
            ..Default::default()
        };
        p.save_character(&mut c).unwrap();
        let mut e = WorldEntry {
            category: "Geography".into(),
            title: "雾港".into(),
            body: "终年有雾".into(),
            status: "Confirmed".into(),
            ..Default::default()
        };
        p.save_world_entry(&mut e).unwrap();
        let dir = p.dir.clone();
        drop(p);

        let p2 = Project::open(&dir).unwrap();
        assert_eq!(p2.chapters().len(), 1);
        assert_eq!(p2.read_scene_body(&sc.id, "zh"), "雾港的清晨。");
        assert_eq!(p2.characters()[0].name, "林晚舟");
        assert_eq!(p2.world_entries()[0].status, "Confirmed");
        assert!(p2.stats().total_words >= 9);
        assert_eq!(list_projects(&root).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn old_project_without_new_tables_opens() {
        // Simulate a v0.2.0 project: create, then drop the v0.3.0 tables;
        // reopening must recreate them (IF NOT EXISTS migration).
        let root = temp_root("migration");
        let dir = {
            let p = Project::create(&root, "旧项目", "", "中文", 0).unwrap();
            p.dir.clone()
        };
        {
            let conn = Connection::open(dir.join("project.db")).unwrap();
            conn.execute_batch("DROP TABLE relations; DROP TABLE scene_versions;").unwrap();
        }
        let mut p = Project::open(&dir).unwrap();
        assert!(p.relations().is_empty());
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "正文一。").unwrap();
        p.write_scene_body(&sc.id, "zh", "正文二。").unwrap();
        assert_eq!(p.scene_versions(&sc.id, "zh").len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    // ---- R-31: multi-instance lock / read-only / copy / takeover ----
    // Same-process note: a second Project for the same dir in this
    // process is a second writer and must be rejected (holder pid ==
    // our pid). That is exactly what these tests exercise; no real
    // second process is needed.

    fn lock_test_project(tag: &str) -> (PathBuf, Project, String) {
        let root = temp_root(tag);
        let mut p = Project::create(&root, "锁测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章一").unwrap();
        let sc = p.add_scene(&ch.id, "景一").unwrap();
        p.write_scene_body(&sc.id, "zh", "原文。").unwrap();
        (root, p, sc.id)
    }

    #[test]
    fn second_open_rejected_with_holder_pid_then_release_allows_reopen() {
        let (root, p, _sc) = lock_test_project("lock-second");
        let dir = p.dir.clone();
        assert!(dir.join(crate::store::LOCK_FILE_NAME).exists());
        let err = Project::open(&dir).err().expect("second open must fail");
        let locked = err
            .downcast_ref::<ProjectLockedError>()
            .expect("typed ProjectLockedError for UI choice dialog");
        assert_eq!(locked.holder.pid, std::process::id());
        assert!(err.to_string().contains(&std::process::id().to_string()));
        assert!(err.to_string().contains("只读"));
        // Heartbeat API works for the holder.
        let mut p = p;
        p.touch_lock().unwrap();
        // Release on drop: lock file gone, reopen succeeds.
        drop(p);
        assert!(!dir.join(crate::store::LOCK_FILE_NAME).exists());
        let p2 = Project::open(&dir).unwrap();
        assert_eq!(p2.chapters().len(), 1);
        drop(p2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_only_open_reads_but_every_write_is_rejected() {
        let (root, p, sc_id) = lock_test_project("lock-readonly");
        let dir = p.dir.clone();
        let mut ro = Project::open_read_only(&dir).unwrap();
        assert!(ro.is_read_only());
        assert_eq!(ro.open_mode, OpenMode::ReadOnly);
        assert_eq!(ro.lock_holder.as_ref().unwrap().pid, std::process::id());
        // Reads work while the writer holds the lock.
        assert_eq!(ro.chapters().len(), 1);
        assert_eq!(ro.read_scene_body(&sc_id, "zh"), "原文。");
        // Writes reject explicitly, across entry points.
        for err in [
            ro.write_scene_body(&sc_id, "zh", "改动。").unwrap_err(),
            ro.add_chapter("新章").unwrap_err(),
            ro.delete_scene(&sc_id).unwrap_err(),
            ro.save_meta().unwrap_err(),
            ro.snapshot_scene(&sc_id, "zh", "x").unwrap_err(),
            ro.export_backup_package().unwrap_err(),
        ] {
            assert!(err.to_string().contains("只读"), "{err}");
        }
        let mut c = Character { name: "某人".into(), ..Default::default() };
        assert!(ro.save_character(&mut c).unwrap_err().to_string().contains("只读"));
        // Backstop: even a raw SQL write is refused (query_only).
        assert!(ro
            .conn
            .execute("INSERT INTO activity(text, at) VALUES('x', 0)", [])
            .is_err());
        // Original untouched.
        assert_eq!(p.read_scene_body(&sc_id, "zh"), "原文。");
        assert_eq!(p.chapters().len(), 1);
        drop(ro);
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_copy_is_writable_and_independent() {
        let (root, p, sc_id) = lock_test_project("lock-copy");
        let dest = Project::suggested_copy_dir(&p.dir);
        let mut copy = Project::open_copy(&p.dir, &dest).unwrap();
        assert!(!copy.is_read_only());
        assert_ne!(copy.meta.id, p.meta.id);
        assert!(copy.meta.name.ends_with("（副本）"), "{}", copy.meta.name);
        assert_eq!(copy.read_scene_body(&sc_id, "zh"), "原文。");
        copy.write_scene_body(&sc_id, "zh", "副本改动。").unwrap();
        copy.add_chapter("副本新章").unwrap();
        // Original unaffected, still held by the first instance.
        assert_eq!(p.read_scene_body(&sc_id, "zh"), "原文。");
        assert_eq!(p.chapters().len(), 1);
        // Copy target must not exist: never overwrites.
        assert!(Project::open_copy(&p.dir, &dest).is_err());
        assert!(Project::open_copy(&p.dir, &p.dir).is_err());
        drop(copy);
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn takeover_is_writable_backs_up_old_lock_and_displaces_holder() {
        let (root, mut first, sc_id) = lock_test_project("lock-takeover");
        let dir = first.dir.clone();
        let mut second = Project::open_takeover(&dir).unwrap();
        assert!(!second.is_read_only());
        let backup = second.takeover_backup.clone().expect("old lock backed up");
        assert!(backup.exists(), "{}", backup.display());
        assert!(second.integrity_note.contains("强制接管"));
        second.write_scene_body(&sc_id, "zh", "接管后写入。").unwrap();
        // Displaced holder notices via heartbeat and cannot release
        // the successor's lock by dropping.
        assert!(first.touch_lock().is_err());
        let token = read_lock(&dir).unwrap().token;
        drop(first);
        assert_eq!(read_lock(&dir).unwrap().token, token);
        drop(second);
        assert!(!dir.join(crate::store::LOCK_FILE_NAME).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn crash_leftover_lock_auto_cleaned_live_lock_never() {
        let (root, p, _sc) = lock_test_project("lock-stale");
        let dir = p.dir.clone();
        let mut holder = p.lock_holder.clone().unwrap();
        drop(p);
        // Crashed holder: same host, pid that cannot exist, fresh
        // heartbeat => stale, auto-cleaned, open succeeds.
        holder.pid = 4_000_000_000;
        holder.token = "crashed".into();
        std::fs::write(
            dir.join(crate::store::LOCK_FILE_NAME),
            serde_json::to_string_pretty(&holder).unwrap(),
        )
        .unwrap();
        let p2 = Project::open(&dir).unwrap();
        drop(p2);
        // Live holder (our pid) with an ancient heartbeat: never
        // auto-cleaned.
        holder.pid = std::process::id();
        holder.heartbeat_at = now_secs() - 100_000;
        holder.token = "live".into();
        std::fs::write(
            dir.join(crate::store::LOCK_FILE_NAME),
            serde_json::to_string_pretty(&holder).unwrap(),
        )
        .unwrap();
        let err = Project::open(&dir).err().expect("second open must fail");
        assert!(err.downcast_ref::<ProjectLockedError>().is_some());
        assert_eq!(read_lock(&dir).unwrap().token, "live", "live lock untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn wal_and_busy_timeout_are_set() {
        let (root, p, _sc) = lock_test_project("lock-pragma");
        let mode: String = p
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");
        let timeout: i64 = p
            .conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, DB_BUSY_TIMEOUT_MS as i64);
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }
}
