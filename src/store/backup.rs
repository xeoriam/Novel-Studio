//! Data safety: DB integrity check, automatic DB backup, and the
//! portable backup package (export / restore).

use crate::export::zip::zip_store;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

impl Project {
    pub fn integrity_check(&self) -> Result<String> {
        let msg: String = self
            .conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        Ok(msg)
    }

    /// Daily SQLite auto-backup into <project>/backups/, keep newest 7.
    /// Returns the backup path when a new backup was made.
    pub fn auto_backup_db(&mut self) -> Result<Option<PathBuf>> {
        self.ensure_writable("自动备份数据库")?;
        let dir = self.dir.join("backups");
        std::fs::create_dir_all(&dir)?;
        let newest = std::fs::read_dir(&dir)
            .map(|it| {
                it.flatten()
                    .filter(|e| e.file_name().to_string_lossy().ends_with(".db"))
                    .filter_map(|e| e.metadata().ok().and_then(|m| m.modified().ok()))
                    .max()
            })
            .ok()
            .flatten();
        if let Some(t) = newest {
            if let Ok(age) = t.elapsed() {
                if age.as_secs() < 86_400 {
                    return Ok(None);
                }
            }
        }
        let path = dir.join(format!("project-{}.db", now_secs()));
        let escaped = path.display().to_string().replace('\'', "''");
        self.conn
            .execute_batch(&format!("VACUUM INTO '{escaped}'"))?;
        // prune to newest 7
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|it| {
                it.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .map(|n| n.to_string_lossy().starts_with("project-"))
                            .unwrap_or(false)
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        while files.len() > 7 {
            let old = files.remove(0);
            let _ = std::fs::remove_file(old);
        }
        Ok(Some(path))
    }
}

impl Project {
    /// Export a complete project backup package (zip, stored entries)
    /// with a checksum manifest. Restorable as a brand-new project.
    pub fn export_backup_package(&mut self) -> Result<PathBuf> {
        self.ensure_writable("导出备份包到项目目录")?;
        let zip = self.build_backup_zip()?;
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!(
            "{}-backup-{}.zip",
            slugify(&self.meta.name),
            now_secs()
        ));
        atomic_write(&path, &zip)?;
        let _ = self.project_config_set("last_backup_at", &now_secs().to_string());
        self.log_activity("导出了项目完整备份包");
        Ok(path)
    }

    /// Build the backup zip bytes in memory (shared by the plain
    /// package and the v0.8.1 encrypted package, R-33).
    pub fn build_backup_zip(&mut self) -> Result<Vec<u8>> {
        self.ensure_writable("构建备份包")?;
        // Flush WAL/journal state into the main db file first.
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        self.build_backup_zip_inner(None)
    }

    /// v4.2.0 background-compile safety snapshot: same zip from a
    /// read-only handle. The DB entry comes from `VACUUM INTO`
    /// (consistent incl. WAL) instead of the raw file; no write
    /// guard / checkpoint on the project DB. Caller must have
    /// already verified the project is writable in the GUI.
    pub fn build_backup_zip_detached(&self) -> Result<Vec<u8>> {
        let tmp = self.dir.join("backups")
            .join(format!(".compile-snapshot-{}.db", new_id("snap")));
        if let Some(parent) = tmp.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let escaped = tmp.display().to_string().replace('\'', "''");
        let vacuum = self.conn
            .execute_batch(&format!("VACUUM INTO '{escaped}'"));
        let db_bytes = match vacuum {
            Ok(()) => std::fs::read(&tmp).ok(),
            Err(_) => None,
        };
        let _ = std::fs::remove_file(&tmp);
        self.build_backup_zip_inner(db_bytes)
    }

    fn build_backup_zip_inner(&self, db_override: Option<Vec<u8>>)
        -> Result<Vec<u8>> {
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
            for e in std::fs::read_dir(dir)?.flatten() {
                let path = e.path();
                let rel = path.strip_prefix(base)?.to_string_lossy().replace('\\', "/");
                if rel.starts_with("Exports/") || rel.starts_with("backups/") {
                    continue;
                }
                // Never pack the instance lock (R-31): a restored
                // project must not inherit a (possibly live) holder.
                if rel == crate::store::lock::LOCK_FILE_NAME
                    || rel.starts_with(&format!(
                        "{}.taken-over-",
                        crate::store::lock::LOCK_FILE_NAME
                    ))
                {
                    continue;
                }
                if path.is_dir() {
                    walk(&path, base, out)?;
                } else if !rel.ends_with("-wal") && !rel.ends_with("-shm") {
                    out.push((rel, std::fs::read(&path)?));
                }
            }
            Ok(())
        }
        walk(&self.dir.clone(), &self.dir.clone(), &mut files)?;
        if let Some(db) = db_override {
            files.retain(|(name, _)| name != "project.db");
            files.push(("project.db".to_string(), db));
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let manifest = serde_json::json!({
            "format": "novel-studio-backup/1",
            "project": self.meta.name,
            "created_at": now_secs(),
            "files": files.iter().map(|(name, bytes)| serde_json::json!({
                "path": name, "size": bytes.len(), "checksum": checksum_hex(bytes)
            })).collect::<Vec<_>>(),
        });
        let mut entries: Vec<(&str, &[u8])> = Vec::new();
        let manifest_text = serde_json::to_string_pretty(&manifest)?;
        entries.push(("backup-manifest.json", manifest_text.as_bytes()));
        for (name, bytes) in &files {
            entries.push((name.as_str(), bytes.as_slice()));
        }
        Ok(zip_store(&entries))
    }
}

/// Parse a zip package (stored entries from older versions, deflate
/// entries too since v0.7.0). Returns (name, bytes) pairs; rejects
/// unsafe paths. Thin wrapper over the shared export zip reader.
pub fn read_zip_store(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    crate::export::zip::read_zip(bytes)
}

/// Restore a backup package as a NEW project under `root`
/// (never overwrites an existing project). Verifies the manifest
/// checksums before writing anything.
pub fn restore_backup_package(root: &Path, package: &Path) -> Result<ProjectInfo> {
    let bytes = std::fs::read(package)
        .with_context(|| format!("读取备份包失败: {}", package.display()))?;
    restore_backup_bytes(root, &bytes)
}

/// Restore verified backup zip bytes as a NEW project (never
/// overwrites). Checksums are verified before anything is written,
/// so a corrupt/wrong-password package leaves no partial project.
pub fn restore_backup_bytes(root: &Path, bytes: &[u8]) -> Result<ProjectInfo> {
    let entries = read_zip_store(bytes)?;
    let manifest_entry = entries
        .iter()
        .find(|(n, _)| n == "backup-manifest.json")
        .context("备份包缺少 backup-manifest.json，不是 Novel Studio 备份包")?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_entry.1)?;
    let listed = manifest["files"]
        .as_array()
        .context("备份清单格式不正确")?;
    for item in listed {
        let path = item["path"].as_str().unwrap_or("");
        let entry = entries
            .iter()
            .find(|(n, _)| n == path)
            .with_context(|| format!("备份包缺少文件: {path}"))?;
        anyhow::ensure!(
            checksum_hex(&entry.1) == item["checksum"].as_str().unwrap_or(""),
            "备份文件校验和不匹配（已损坏）: {path}"
        );
    }
    let meta_entry = entries
        .iter()
        .find(|(n, _)| n == "project.json")
        .context("备份包缺少 project.json")?;
    let meta: ProjectMeta = serde_json::from_slice(&meta_entry.1)?;
    let base = format!("{}-restored", slugify(&meta.name));
    let mut dir = root.join("Projects").join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = root.join("Projects").join(format!("{base}-{n}"));
        n += 1;
    }
    for (name, data) in &entries {
        if name == "backup-manifest.json" {
            continue;
        }
        // Packages made before R-31 may contain a lock file; a
        // restored project starts unlocked (see export walk).
        if name == crate::store::lock::LOCK_FILE_NAME
            || name.starts_with(&format!("{}.taken-over-", crate::store::lock::LOCK_FILE_NAME))
        {
            continue;
        }
        atomic_write(&dir.join(name), data)?;
    }
    // Verify the restored project actually opens (integrity included).
    let project = match Project::open(&dir) {
        Ok(p) => p,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e.context("恢复的项目无法打开，已清理未完成的恢复目录"));
        }
    };
    Ok(ProjectInfo {
        dir,
        meta: project.meta.clone(),
    })
}

/// Integrity-check a project.db file without opening the project
/// (used by --doctor; read-only, creates nothing).
pub fn check_db_file(path: &Path) -> Result<String> {
    let conn = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let msg: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn backup_package_export_restore_roundtrip() {
        let root = temp_root("backup-pkg");
        let mut p = Project::create(&root, "备份书", "简介", "中文", 2000).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景一").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭。").unwrap();
        let package = p.export_backup_package().unwrap();
        assert!(package.exists());
        let info = restore_backup_package(&root, &package).unwrap();
        assert_ne!(info.dir, p.dir);
        let restored = Project::open(&info.dir).unwrap();
        assert_eq!(restored.meta.name, "备份书");
        let scenes = restored.all_scenes();
        assert_eq!(scenes.len(), 1);
        assert_eq!(restored.read_scene_body(&scenes[0].id, "zh"), "灯塔的光一明一灭。");
        // Corrupted package is rejected by checksum verification.
        let mut bytes = std::fs::read(&package).unwrap();
        let needle = "灯塔的光".as_bytes();
        let pos = bytes.windows(needle.len()).position(|w| w == needle).unwrap();
        bytes[pos] ^= 0xFF;
        let bad = root.join("bad.zip");
        std::fs::write(&bad, &bytes).unwrap();
        assert!(restore_backup_package(&root, &bad).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    // ---- v0.7.1 fault injection ----
    //
    // These live as unit tests, not tests/ integration tests: the
    // crate is binary-only (no lib target), so an integration test
    // cannot import the store layer. They run under plain
    // `cargo test` with only std + existing dependencies.
    //
    // Note on "read-only directory": CI/dev containers often run as
    // root, where chmod 0555 does not block writes. The deterministic
    // equivalent used here is a regular file where a directory is
    // expected (ENOTDIR on create_dir_all / temp-file creation),
    // which exercises the same error paths. The chmod variant also
    // runs when the process is not root.

    fn euid_is_root() -> bool {
        std::fs::read_to_string("/proc/self/status")
            .map(|s| s.lines().any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(1) == Some("0")))
            .unwrap_or(false)
    }

    fn tree_snapshot(dir: &Path) -> Vec<(String, u64)> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, u64)>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    let rel = path.strip_prefix(base).unwrap().to_string_lossy().into_owned();
                    if path.is_dir() {
                        walk(&path, base, out);
                    } else {
                        out.push((rel, e.metadata().map(|m| m.len()).unwrap_or(0)));
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn fault_save_into_unwritable_dir_preserves_original() {
        let root = temp_root("fault-save");
        let mut p = Project::create(&root, "故障书", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "原稿，一字不能丢。").unwrap();
        let chinese = p.dir.join("Manuscript/Chinese");
        let preserved = p.dir.join("Manuscript/Chinese.preserved");
        std::fs::rename(&chinese, &preserved).unwrap();
        std::fs::write(&chinese, "blocker").unwrap(); // file where dir belongs
        let err = p.write_scene_body(&sc.id, "zh", "新稿").unwrap_err();
        assert!(!format!("{err:#}").is_empty(), "错误必须明确: {err:#}");
        // original body untouched, no temp litter next to it
        assert_eq!(
            std::fs::read_to_string(preserved.join(format!("{}.md", sc.id))).unwrap(),
            "原稿，一字不能丢。");
        assert!(tree_snapshot(&preserved).iter().all(|(n, _)| !n.contains(".tmp-")));
        // chmod-readonly variant (only meaningful when not root)
        std::fs::remove_file(&chinese).unwrap();
        std::fs::rename(&preserved, &chinese).unwrap();
        if !euid_is_root() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&chinese, std::fs::Permissions::from_mode(0o555)).unwrap();
            assert!(p.write_scene_body(&sc.id, "zh", "新稿").is_err());
            std::fs::set_permissions(&chinese, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(p.read_scene_body(&sc.id, "zh"), "原稿，一字不能丢。");
        }
        // and saving works again once the directory is back
        p.write_scene_body(&sc.id, "zh", "恢复后的新稿。").unwrap();
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "恢复后的新稿。");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fault_corrupt_db_open_errors_and_preserves_file() {
        let root = temp_root("fault-db");
        let dir = {
            let mut p = Project::create(&root, "坏库书", "", "中文", 0).unwrap();
            let ch = p.add_chapter("第一章").unwrap();
            let sc = p.add_scene(&ch.id, "场景").unwrap();
            p.write_scene_body(&sc.id, "zh", "正文还在。").unwrap();
            p.dir.clone()
        };
        let db = dir.join("project.db");
        let garbage = b"this is not a sqlite database at all, just text padding........".repeat(64);
        std::fs::write(&db, &garbage).unwrap();
        let err = match Project::open(&dir) {
            Ok(_) => panic!("损坏的 db 必须报错，不能静默打开"),
            Err(e) => e,
        };
        assert!(!format!("{err:#}").is_empty());
        // the corrupt file is byte-for-byte untouched (no overwrite,
        // no truncation, no fresh empty db swapped in)
        assert_eq!(std::fs::read(&db).unwrap(), garbage);
        assert!(check_db_file(&db).map(|m| m != "ok").unwrap_or(true));
        // manuscript survives independently of the db
        let bodies = tree_snapshot(&dir.join("Manuscript"));
        assert!(bodies.iter().any(|(n, len)| n.ends_with(".md") && *len > 0));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fault_corrupt_backup_package_rejected_project_unchanged() {
        let root = temp_root("fault-backup");
        let mut p = Project::create(&root, "原项目", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭。").unwrap();
        let package = p.export_backup_package().unwrap();
        let before = tree_snapshot(&root.join("Projects"));

        // 1. bit-flipped payload -> checksum mismatch
        let mut bytes = std::fs::read(&package).unwrap();
        let needle = "灯塔的光".as_bytes();
        let pos = bytes.windows(needle.len()).position(|w| w == needle).unwrap();
        bytes[pos] ^= 0xFF;
        let bad = root.join("bad-checksum.zip");
        std::fs::write(&bad, &bytes).unwrap();
        let err = restore_backup_package(&root, &bad).unwrap_err();
        assert!(format!("{err:#}").contains("校验和"), "错误应指出校验和: {err:#}");

        // 2. truncated package
        let trunc = root.join("truncated.zip");
        std::fs::write(&trunc, &bytes[..bytes.len() / 3]).unwrap();
        assert!(restore_backup_package(&root, &trunc).is_err());

        // 3. not a zip at all / missing manifest
        let junk = root.join("junk.zip");
        std::fs::write(&junk, b"hello").unwrap();
        assert!(restore_backup_package(&root, &junk).is_err());

        // existing project tree identical, no half-restored sibling
        assert_eq!(tree_snapshot(&root.join("Projects")), before);
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "灯塔的光一明一灭。");
        assert_eq!(crate::store::project::list_projects(&root).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fault_export_to_unwritable_path_preserves_project() {
        let root = temp_root("fault-export");
        let mut p = Project::create(&root, "导出书", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "正文。").unwrap();
        let exports = p.dir.join("Exports");
        let _ = std::fs::remove_dir_all(&exports);
        std::fs::write(&exports, "blocker").unwrap(); // file where dir belongs
        assert!(p.export_book("md").is_err());
        let opts = crate::export::model::ExportTemplate::Submission.default_options();
        assert!(p.export_docx_with_options(&opts).is_err());
        assert!(p.export_pdf_with_options(&opts).is_err());
        // project itself unharmed and still editable
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "正文。");
        assert_eq!(p.chapters().len(), 1);
        assert_eq!(p.integrity_check().unwrap(), "ok");
        std::fs::remove_file(&exports).unwrap();
        assert!(p.export_book("md").unwrap().exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fault_disk_full_atomic_write_preserves_original() {
        // Disk-full simulation method (documented equivalent): a small
        // tmpfs mount needs privileges CI may not grant, and pointing
        // atomic_write at /dev/full directly would rename over the
        // device node. So: (a) prove the write layer surfaces ENOSPC
        // from /dev/full, (b) prove atomic_write's failure path (temp
        // creation/write failure) leaves the original byte-identical
        // and removes its temp file — the same code path a real
        // ENOSPC during write_all/fsync takes.
        use std::io::Write;
        if let Ok(mut full) = std::fs::OpenOptions::new().write(true).open("/dev/full") {
            let err = full.write_all(b"x".repeat(8192).as_slice()).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(28), "应为 ENOSPC: {err}");
        }
        let root = temp_root("fault-full");
        let path = root.join("body.md");
        atomic_write(&path, "原稿全文。".as_bytes()).unwrap();
        // failure injection: parent component is a regular file, so
        // temp-file creation fails before any rename can happen
        let blocker = root.join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        assert!(atomic_write(&blocker.join("body.md"), "新稿".as_bytes()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "原稿全文。");
        assert!(tree_snapshot(&root).iter().all(|(n, _)| !n.contains(".tmp-")));
        let _ = std::fs::remove_dir_all(&root);
    }

    // ---- v0.7.1 migration verification ----

    fn table_names(conn: &Connection) -> Vec<String> {
        let mut stmt = conn.prepare(
            "SELECT name FROM sqlite_master WHERE type='table' ORDER BY name").unwrap();
        stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect()
    }

    #[test]
    fn migration_v05_project_opens_data_and_markdown_intact() {
        // Hand-built v0.5.0-format project: exactly the 14 tables the
        // v0.5.0 schema created (no trash / ai_history /
        // check_feedback / project_config / index_state), same
        // project.json fields, Markdown bodies on disk.
        let root = temp_root("migration-v05");
        let dir = root.join("Projects").join("old-book");
        std::fs::create_dir_all(dir.join("Manuscript/Chinese")).unwrap();
        std::fs::create_dir_all(dir.join("Manuscript/English")).unwrap();
        let body = "雾港的清晨，林晚舟数了数船票。\n\n第二段，一字不改。\n";
        std::fs::write(dir.join("Manuscript/Chinese/sc-old-1.md"), body).unwrap();
        std::fs::write(dir.join("project.json"), serde_json::json!({
            "id": "proj-old", "name": "旧书", "description": "v0.5 样本",
            "language": "中文", "status": "Drafting", "target_words": 50000,
            "created_at": 1700000000, "updated_at": 1700000000,
        }).to_string()).unwrap();
        {
            let conn = Connection::open(dir.join("project.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE chapters(id TEXT PRIMARY KEY, title TEXT NOT NULL, sort INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'Draft', updated_at INTEGER NOT NULL);
                 CREATE TABLE scenes(id TEXT PRIMARY KEY, chapter_id TEXT NOT NULL, title TEXT NOT NULL, sort INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'Draft', pov TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '', conflict TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE characters(id TEXT PRIMARY KEY, name TEXT NOT NULL, aliases TEXT NOT NULL DEFAULT '', age TEXT NOT NULL DEFAULT '', appearance TEXT NOT NULL DEFAULT '', personality TEXT NOT NULL DEFAULT '', background TEXT NOT NULL DEFAULT '', identity TEXT NOT NULL DEFAULT '', goal TEXT NOT NULL DEFAULT '', strengths TEXT NOT NULL DEFAULT '', weaknesses TEXT NOT NULL DEFAULT '', relationships TEXT NOT NULL DEFAULT '', arc TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE world_entries(id TEXT PRIMARY KEY, category TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'Draft', updated_at INTEGER NOT NULL);
                 CREATE TABLE timeline_events(id TEXT PRIMARY KEY, title TEXT NOT NULL, story_time TEXT NOT NULL DEFAULT '', story_sort REAL NOT NULL DEFAULT 0, duration TEXT NOT NULL DEFAULT '', characters TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE terms(id TEXT PRIMARY KEY, zh TEXT NOT NULL, en TEXT NOT NULL, category TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE relations(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE scene_versions(id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL, body TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
                 CREATE TABLE activity(id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL, at INTEGER NOT NULL);
                 CREATE TABLE scene_deps(id TEXT PRIMARY KEY, from_scene TEXT NOT NULL, to_scene TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '前置', description TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE world_links(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, kind TEXT NOT NULL DEFAULT '关联', description TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
                 CREATE TABLE annotations(id TEXT PRIMARY KEY, scene_id TEXT NOT NULL, lang TEXT NOT NULL DEFAULT 'zh', start INTEGER NOT NULL, end INTEGER NOT NULL, quote TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE para_state(scene_id TEXT NOT NULL, idx INTEGER NOT NULL, zh_hash TEXT NOT NULL DEFAULT '', en_hash TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL, PRIMARY KEY(scene_id, idx));
                 CREATE TABLE embeddings(doc_key TEXT PRIMARY KEY, kind TEXT NOT NULL, entity_id TEXT NOT NULL, chapter_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL, content TEXT NOT NULL, content_hash TEXT NOT NULL, model TEXT NOT NULL, dim INTEGER NOT NULL, vector BLOB NOT NULL, updated_at INTEGER NOT NULL);
                 INSERT INTO chapters VALUES('ch-old-1','开端',1,'Draft',1700000000);
                 INSERT INTO scenes VALUES('sc-old-1','ch-old-1','雾港清晨',1,'Draft','林晚舟','防波堤','',1700000000);
                 INSERT INTO characters(id,name,updated_at) VALUES('char-old-1','林晚舟',1700000000);
                 INSERT INTO scene_versions VALUES('ver-old-1','sc-old-1','zh','更早的一稿。','v0.5 快照',1700000000);",
            ).unwrap();
            let tables = table_names(&conn);
            for new_table in ["trash", "ai_history", "check_feedback", "project_config", "index_state"] {
                assert!(!tables.iter().any(|t| t == new_table), "样本不应有 {new_table}");
            }
        }
        assert!(!dir.join("backups").exists());

        // Open with current code: auto-migration + auto-backup.
        // Known ordering (project.rs, not changed here): CREATE TABLE
        // IF NOT EXISTS runs before auto_backup_db, so the backup is
        // taken during the migrating open and contains the migrated
        // schema with all pre-migration data — it is not a byte-copy
        // of the pre-migration file.
        let mut p = Project::open(&dir).unwrap();
        assert_eq!(p.meta.name, "旧书");
        assert_eq!(p.chapters()[0].title, "开端");
        assert_eq!(p.read_scene_body("sc-old-1", "zh"), body);
        assert_eq!(std::fs::read_to_string(dir.join("Manuscript/Chinese/sc-old-1.md")).unwrap(), body);
        assert_eq!(p.characters()[0].name, "林晚舟");
        assert_eq!(p.scene_versions("sc-old-1", "zh")[0].note, "v0.5 快照");
        assert_eq!(p.integrity_check().unwrap(), "ok");
        let tables = table_names(&p.conn);
        for new_table in ["trash", "ai_history", "check_feedback", "project_config", "index_state"] {
            assert!(tables.iter().any(|t| t == new_table), "迁移后应有 {new_table}");
        }
        // auto-backup exists and holds the pre-migration data
        let backups: Vec<PathBuf> = std::fs::read_dir(dir.join("backups")).unwrap()
            .flatten().map(|e| e.path()).collect();
        assert_eq!(backups.len(), 1);
        {
            let conn = Connection::open_with_flags(
                &backups[0], rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let title: String = conn.query_row(
                "SELECT title FROM chapters WHERE id='ch-old-1'", [], |r| r.get(0)).unwrap();
            assert_eq!(title, "开端");
            let note: String = conn.query_row(
                "SELECT note FROM scene_versions WHERE id='ver-old-1'", [], |r| r.get(0)).unwrap();
            assert_eq!(note, "v0.5 快照");
        }
        // new-version features work on the migrated project
        p.rename_version_note("ver-old-1", "迁移后改名").unwrap();
        assert!(p.snapshot_scene("sc-old-1", "zh", "迁移后快照").unwrap());
        drop(p);
        // reopening is idempotent; no second same-day backup
        let p2 = Project::open(&dir).unwrap();
        assert_eq!(p2.read_scene_body("sc-old-1", "zh"), body);
        assert_eq!(std::fs::read_dir(dir.join("backups")).unwrap().count(), 1);
        drop(p2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migration_v07_project_reopens_intact() {
        let root = temp_root("migration-v07");
        let (dir, scene_id) = {
            let mut p = Project::create(&root, "新书", "v0.7 样本", "中文", 1000).unwrap();
            let ch = p.add_chapter("第一章").unwrap();
            let sc = p.add_scene(&ch.id, "场景").unwrap();
            p.write_scene_body(&sc.id, "zh", "现行版本正文。").unwrap();
            assert!(p.snapshot_scene(&sc.id, "zh", "现行快照").unwrap());
            (p.dir.clone(), sc.id)
        };
        let p = Project::open(&dir).unwrap();
        assert_eq!(p.read_scene_body(&scene_id, "zh"), "现行版本正文。");
        assert_eq!(p.scene_versions(&scene_id, "zh")[0].note, "现行快照");
        let tables = table_names(&p.conn);
        for t in ["trash", "ai_history", "check_feedback", "project_config", "index_state"] {
            assert!(tables.iter().any(|x| x == t), "v0.7 样本应有 {t}");
        }
        assert!(dir.join("backups").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    // ---- v0.7.1 performance benchmark (ignored; scripts/bench.sh) ----

    /// Synthetic-project benchmark. Ignored by default; run via
    /// `scripts/bench.sh` (release) or directly:
    /// `cargo test --release bench_synthetic_project -- --ignored --nocapture`
    /// Scale via env: NS_BENCH_CHARS / NS_BENCH_SCENES /
    /// NS_BENCH_CHAPTERS / NS_BENCH_CHARACTERS. JSON to stdout as
    /// `BENCH_JSON={...}` and to $NS_BENCH_OUT when set. Data lives
    /// in a temp dir and is deleted unless NS_BENCH_KEEP=1.
    #[test]
    #[ignore]
    fn bench_synthetic_project() {
        use std::time::Instant;
        fn env_usize(key: &str, default: usize) -> usize {
            std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
        }
        fn median_ms(mut samples: Vec<f64>) -> f64 {
            samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
            samples[samples.len() / 2]
        }
        let total_chars = env_usize("NS_BENCH_CHARS", 300_000);
        let scene_count = env_usize("NS_BENCH_SCENES", 300).max(1);
        let chapter_count = env_usize("NS_BENCH_CHAPTERS", 30).max(1);
        let character_count = env_usize("NS_BENCH_CHARACTERS", 60);
        let per_scene = (total_chars / scene_count).max(50);

        let root = temp_root("bench");
        let gen_start = Instant::now();
        let mut p = Project::create(&root, "合成基准书", "性能基准合成项目", "中文",
                                    total_chars as i64).unwrap();
        for i in 0..character_count {
            let mut c = Character {
                name: format!("人物{:02}", i + 1),
                personality: "冷静，观察细致".into(),
                background: "雾港本地人，熟悉潮汐与航线。".into(),
                goal: "找到十年前那封信的寄信人".into(),
                ..Default::default()
            };
            p.save_character(&mut c).unwrap();
        }
        let places = ["防波堤", "灯塔下", "旧邮局", "石板路口", "渔港码头", "海图室", "茶馆二楼", "潮汐观测站"];
        let actions = [
            "把信封捏得发皱，望着海面上慢慢散开的雾，半天没有说话",
            "数了数口袋里的船票，忽然想起十年前那个没有等到的人",
            "把航海日志翻到最后一页，墨迹被海水洇开，只剩半句",
            "听见远处汽笛拖长的尾音，像谁在雾里喊他的名字",
            "在旧地图上用铅笔画了一个圈，圈里是沉船的位置",
            "望着灯塔的光一明一灭，心里盘算着明天的潮汐",
        ];
        let mut seed: u64 = 0x9E3779B97F4A7C15;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut actual_chars = 0usize;
        for s in 0..scene_count {
            if s % (scene_count / chapter_count).max(1) == 0 && s / (scene_count / chapter_count).max(1) < chapter_count {
                p.add_chapter(&format!("第{}章", s / (scene_count / chapter_count).max(1) + 1)).unwrap();
            }
            let ch_id = p.chapters().last().unwrap().id.clone();
            let sc = p.add_scene(&ch_id, &format!("场景 {}", s + 1)).unwrap();
            let mut body = String::with_capacity(per_scene * 3 + 256);
            if s % 50 == 0 {
                body.push_str("雾港灯塔密钥藏在第七级台阶下面。\n\n");
            }
            let mut sentences = 0usize;
            while body.chars().count() < per_scene {
                let who = format!("人物{:02}", (next() % character_count.max(1) as u64) + 1);
                let place = places[(next() % places.len() as u64) as usize];
                let action = actions[(next() % actions.len() as u64) as usize];
                body.push_str(&format!("{who}站在雾港的{place}，{action}。"));
                sentences += 1;
                if sentences % 5 == 0 {
                    body.push_str("\n\n");
                }
            }
            body.push_str("\n\n");
            actual_chars += body.chars().count();
            p.write_scene_body(&sc.id, "zh", &body).unwrap();
        }
        let generate_ms = gen_start.elapsed().as_secs_f64() * 1000.0;
        let dir = p.dir.clone();
        drop(p);

        // project open (logic layer: metadata + schema + integrity +
        // auto-backup freshness check), median of 3
        let mut open_samples = Vec::new();
        let mut p = None;
        for _ in 0..3 {
            drop(p.take()); // release the multi-instance lock first
            let t = Instant::now();
            let opened = Project::open(&dir).unwrap();
            open_samples.push(t.elapsed().as_secs_f64() * 1000.0);
            p = Some(opened);
        }
        let mut p = p.unwrap();

        let bench_search = |p: &Project, q: &str| -> (f64, usize) {
            let mut samples = Vec::new();
            let mut hits = 0;
            for _ in 0..5 {
                let t = Instant::now();
                hits = p.search(q).len();
                samples.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            (median_ms(samples), hits)
        };
        let (search_common_ms, search_common_hits) = bench_search(&p, "雾港");
        let (search_rare_ms, search_rare_hits) = bench_search(&p, "雾港灯塔密钥");
        let (search_miss_ms, search_miss_hits) = bench_search(&p, "不存在的词组xyz");

        // outliner data preparation: chapter/scene tree + per-scene
        // word counts and metadata aggregate, median of 5
        let mut outliner_samples = Vec::new();
        let mut outliner_words = 0usize;
        for _ in 0..5 {
            let t = Instant::now();
            let mut words = 0usize;
            let mut scenes_seen = 0usize;
            for ch in p.chapters() {
                for sc in p.scenes(&ch.id) {
                    let _meta = (sc.status.len(), sc.pov.len(), sc.location.len());
                    words += count_words(&p.read_scene_body(&sc.id, "zh"));
                    scenes_seen += 1;
                }
            }
            let _chars = p.characters().len();
            assert_eq!(scenes_seen, scene_count);
            outliner_words = words;
            outliner_samples.push(t.elapsed().as_secs_f64() * 1000.0);
        }

        // v0.8.0 R-07: real Outliner data preparation (rows with
        // metadata + check counts) and sort/filter query, median of 5
        let mut outliner_rows_samples = Vec::new();
        let mut outliner_query_samples = Vec::new();
        let mut outliner_row_count = 0usize;
        for _ in 0..5 {
            let t = Instant::now();
            let rows = p.outliner_rows();
            outliner_rows_samples.push(t.elapsed().as_secs_f64() * 1000.0);
            outliner_row_count = rows.len();
            let query = crate::store::OutlinerQuery {
                sort_col: "words".into(), sort_desc: true,
                filter_kind: "scene".into(), filter_status: "Draft".into(),
                ..Default::default()
            };
            let t = Instant::now();
            let filtered = crate::store::apply_outliner_query(&rows, &query);
            outliner_query_samples.push(t.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(filtered.len(), scene_count);
        }
        let outliner_rows_ms = median_ms(outliner_rows_samples);
        let outliner_query_ms = median_ms(outliner_query_samples);

        let t = Instant::now();
        let md_path = p.export_book("md").unwrap();
        let export_md_ms = t.elapsed().as_secs_f64() * 1000.0;
        let export_md_bytes = std::fs::metadata(&md_path).unwrap().len();
        let opts = crate::export::model::ExportTemplate::Submission.default_options();
        let t = Instant::now();
        let pdf_path = p.export_pdf_with_options(&opts).unwrap();
        let export_pdf_ms = t.elapsed().as_secs_f64() * 1000.0;
        let export_pdf_bytes = std::fs::metadata(&pdf_path).unwrap().len();

        let report = serde_json::json!({
            "scale": {
                "target_chars": total_chars, "actual_chars": actual_chars,
                "scenes": scene_count, "chapters": p.chapters().len(),
                "characters": character_count, "outliner_words": outliner_words,
            },
            "generate_ms": generate_ms,
            "open_ms_median3": median_ms(open_samples),
            "search_common_ms_median5": search_common_ms, "search_common_hits": search_common_hits,
            "search_rare_ms_median5": search_rare_ms, "search_rare_hits": search_rare_hits,
            "search_miss_ms_median5": search_miss_ms, "search_miss_hits": search_miss_hits,
            "outliner_ms_median5": median_ms(outliner_samples),
            "outliner_rows_ms_median5": outliner_rows_ms,
            "outliner_query_ms_median5": outliner_query_ms,
            "outliner_row_count": outliner_row_count,
            "export_md_ms": export_md_ms, "export_md_bytes": export_md_bytes,
            "export_pdf_ms": export_pdf_ms, "export_pdf_bytes": export_pdf_bytes,
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        });
        println!("| 指标 | 耗时 (ms) | 备注 |");
        println!("|---|---|---|");
        println!("| 生成合成项目 | {generate_ms:.1} | {} 字 / {} 场景 / {} 人物 |",
                 actual_chars, scene_count, character_count);
        println!("| 项目打开（逻辑层，中位×3） | {:.1} | 含完整性检查 |",
                 report["open_ms_median3"].as_f64().unwrap_or_default());
        println!("| 全文搜索·常用词「雾港」（中位×5） | {search_common_ms:.1} | {search_common_hits} 命中 |");
        println!("| 全文搜索·稀有词（中位×5） | {search_rare_ms:.1} | {search_rare_hits} 命中 |");
        println!("| 全文搜索·无命中（中位×5） | {search_miss_ms:.1} | {search_miss_hits} 命中 |");
        println!("| Outliner 数据准备（中位×5） | {:.1} | 场景树+字数聚合 |",
                 report["outliner_ms_median5"].as_f64().unwrap_or_default());
        println!("| Outliner 表格行准备 R-07（中位×5） | {outliner_rows_ms:.1} | {outliner_row_count} 行（章+场景，含元数据/检查计数） |");
        println!("| Outliner 排序筛选 R-07（中位×5） | {outliner_query_ms:.1} | 字数降序+状态筛选 |");
        println!("| Markdown 导出 | {export_md_ms:.1} | {export_md_bytes} 字节 |");
        println!("| PDF 导出（投稿版） | {export_pdf_ms:.1} | {export_pdf_bytes} 字节 |");
        println!("BENCH_JSON={report}");
        if let Ok(out) = std::env::var("NS_BENCH_OUT") {
            atomic_write(Path::new(&out), serde_json::to_string_pretty(&report).unwrap().as_bytes()).unwrap();
        }
        drop(p);
        if std::env::var("NS_BENCH_KEEP").as_deref() == Ok("1") {
            println!("bench project kept at {}", root.display());
        } else {
            let _ = std::fs::remove_dir_all(&root);
        }
    }
}
