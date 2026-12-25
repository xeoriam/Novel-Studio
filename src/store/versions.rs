//! Scene version snapshots: insert, list, restore, prune, diff.

use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::params;
use std::collections::HashMap;

impl Project {
    pub(crate) fn insert_version(&mut self, scene_id: &str, lang: &str, body: &str, note: &str) -> Result<()> {
        self.ensure_writable("保存版本快照")?;
        self.conn.execute(
            "INSERT INTO scene_versions(id,scene_id,lang,body,note,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![new_id("ver"), scene_id, lang, body, note, now_secs()])?;
        // Retention (v0.6.0): newest 100 + one sparse snapshot per older day.
        let _ = self.prune_versions(100);
        Ok(())
    }

    pub(crate) fn insert_version_if_due(&mut self, scene_id: &str, lang: &str, body: &str, note: &str) -> Result<bool> {
        self.ensure_writable("保存版本快照")?;
        let last: Option<(String, i64)> = self.conn.query_row(
            "SELECT body, created_at FROM scene_versions WHERE scene_id=?1 AND lang=?2              ORDER BY created_at DESC, rowid DESC LIMIT 1",
            params![scene_id, lang], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        if let Some((last_body, last_at)) = last {
            if last_body == body || now_secs() - last_at < 30 { return Ok(false); }
        }
        self.insert_version(scene_id, lang, body, note)?;
        Ok(true)
    }

    /// Manual snapshot of the current body. Returns false if identical
    /// to the newest snapshot.
    pub fn snapshot_scene(&mut self, scene_id: &str, lang: &str, note: &str) -> Result<bool> {
        self.ensure_writable("保存版本快照")?;
        let body = self.read_scene_body(scene_id, lang);
        if body.trim().is_empty() { return Ok(false); }
        let last: Option<String> = self.conn.query_row(
            "SELECT body FROM scene_versions WHERE scene_id=?1 AND lang=?2              ORDER BY created_at DESC, rowid DESC LIMIT 1",
            params![scene_id, lang], |r| r.get(0)).ok();
        if last.as_deref() == Some(body.as_str()) { return Ok(false); }
        self.insert_version(scene_id, lang, &body, note)?;
        Ok(true)
    }

    pub fn scene_versions(&self, scene_id: &str, lang: &str) -> Vec<SceneVersion> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,scene_id,lang,body,note,created_at FROM scene_versions              WHERE scene_id=?1 AND lang=?2 ORDER BY created_at DESC, rowid DESC") {
            Ok(s) => s, Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![scene_id, lang], |r| Ok(SceneVersion {
            id: r.get(0)?, scene_id: r.get(1)?, lang: r.get(2)?,
            body: r.get(3)?, note: r.get(4)?, created_at: r.get(5)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    /// Restore a snapshot. The current body is force-snapshotted first,
    /// so restoring is itself reversible. Returns (lang, restored body).
    pub fn restore_scene_version(&mut self, version_id: &str) -> Result<(String, String)> {
        self.ensure_writable("恢复历史版本")?;
        let v: SceneVersion = self.conn.query_row(
            "SELECT id,scene_id,lang,body,note,created_at FROM scene_versions WHERE id=?1",
            params![version_id], |r| Ok(SceneVersion {
                id: r.get(0)?, scene_id: r.get(1)?, lang: r.get(2)?,
                body: r.get(3)?, note: r.get(4)?, created_at: r.get(5)?,
            })).context("版本不存在")?;
        let _ = self.snapshot_scene(&v.scene_id, &v.lang, "恢复前自动快照");
        // write directly (write_scene_body would snapshot the pre-restore
        // body again, throttled — harmless but redundant)
        let path = self.scene_path(&v.scene_id, &v.lang);
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        atomic_write(&path, v.body.as_bytes())?;
        self.conn.execute("UPDATE scenes SET updated_at=?1 WHERE id=?2",
            params![now_secs(), v.scene_id])?;
        self.log_activity("恢复了一个场景历史版本");
        self.touch();
        Ok((v.lang, v.body))
    }

    // ---- timeline conflicts & lanes (v0.3.0, report-only) ----
}

/// Read-only preview of restoring one snapshot (v0.7.1). Building it
/// modifies nothing: no body write, no new snapshot, no activity log.
/// `diff` is current-body -> snapshot-body, so `+` lines are what
/// restoring would bring back and `-` lines are what it would remove.
/// (Note: the older `version_diff` uses the opposite direction,
/// snapshot -> current.)
#[derive(Clone, Debug)]
#[allow(dead_code)] // UI wiring pending (v0.7.1 snapshot panel)
pub struct RestorePreview {
    pub version_id: String,
    pub scene_id: String,
    pub lang: String,
    pub note: String,
    pub created_at: i64,
    /// Body that a confirmed restore would write.
    pub restored_body: String,
    /// Body currently on disk for that scene+lang.
    pub current_body: String,
    pub diff: Vec<(char, String)>,
    pub current_words: usize,
    pub restored_words: usize,
    /// restored_words - current_words (negative = restore shortens).
    pub word_delta: i64,
    /// True when restoring would change nothing.
    pub identical: bool,
}

/// Snapshot disk usage for one scene+lang (v0.7.1). `bytes` counts the
/// stored body+note bytes in SQLite (UTF-8), not page overhead, so it
/// is the logical size cleanup can reclaim (the .db file itself only
/// shrinks after VACUUM).
#[derive(Clone, Debug)]
#[allow(dead_code)] // UI wiring pending (v0.7.1 snapshot panel)
pub struct SceneVersionUsage {
    pub scene_id: String,
    /// Scene title, empty if the scene row no longer exists.
    pub scene_title: String,
    pub lang: String,
    pub versions: usize,
    pub bytes: u64,
}

/// Whole-project snapshot disk usage (v0.7.1), largest scene first.
#[derive(Clone, Debug, Default)]
#[allow(dead_code)] // UI wiring pending (v0.7.1 snapshot panel)
pub struct VersionUsage {
    pub total_versions: usize,
    pub total_bytes: u64,
    pub per_scene: Vec<SceneVersionUsage>,
}

/// What a prune with a given `keep_recent` would delete (preview) or
/// did delete (report from `prune_versions_with_report`). `freed_bytes`
/// is logical body+note bytes; the .db file shrinks only after VACUUM.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)] // UI wiring pending (v0.7.1 snapshot panel)
pub struct PrunePreview {
    pub keep_recent: usize,
    pub keep_count: usize,
    pub delete_count: usize,
    pub freed_bytes: u64,
}

impl Project {
    fn version_by_id(&self, version_id: &str) -> Result<SceneVersion> {
        self.conn
            .query_row(
                "SELECT id,scene_id,lang,body,note,created_at FROM scene_versions WHERE id=?1",
                params![version_id],
                |r| {
                    Ok(SceneVersion {
                        id: r.get(0)?,
                        scene_id: r.get(1)?,
                        lang: r.get(2)?,
                        body: r.get(3)?,
                        note: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                },
            )
            .context("版本不存在")
    }

    /// Rename / re-note an existing snapshot (v0.7.1). The note is
    /// trimmed; an empty note clears it. Errors if the version does
    /// not exist or the note is longer than 200 characters.
    pub fn rename_version_note(&mut self, version_id: &str, note: &str) -> Result<()> {
        self.ensure_writable("修改版本备注")?;
        let note = note.trim();
        anyhow::ensure!(
            note.chars().count() <= 200,
            "快照备注太长（最多 200 字）"
        );
        let changed = self.conn.execute(
            "UPDATE scene_versions SET note=?1 WHERE id=?2",
            params![note, version_id],
        )?;
        anyhow::ensure!(changed == 1, "版本不存在");
        Ok(())
    }

    /// Snapshot disk usage: totals plus a per-scene+lang breakdown,
    /// largest first (v0.7.1). Read-only.
    pub fn version_usage(&self) -> Result<VersionUsage> {
        let mut stmt = self.conn.prepare(
            "SELECT v.scene_id, COALESCE(s.title,''), v.lang, COUNT(*), \
                    COALESCE(SUM(LENGTH(CAST(v.body AS BLOB)) \
                               + LENGTH(CAST(v.note AS BLOB))),0) \
             FROM scene_versions v LEFT JOIN scenes s ON s.id = v.scene_id \
             GROUP BY v.scene_id, v.lang \
             ORDER BY 5 DESC, v.scene_id, v.lang",
        )?;
        let per_scene: Vec<SceneVersionUsage> = stmt
            .query_map([], |r| {
                Ok(SceneVersionUsage {
                    scene_id: r.get(0)?,
                    scene_title: r.get(1)?,
                    lang: r.get(2)?,
                    versions: r.get::<_, i64>(3)? as usize,
                    bytes: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(VersionUsage {
            total_versions: per_scene.iter().map(|u| u.versions).sum(),
            total_bytes: per_scene.iter().map(|u| u.bytes).sum(),
            per_scene,
        })
    }

    /// Read-only restore preview (v0.7.1): the body a restore would
    /// write, its diff against the current body, and the word-count
    /// change. Modifies nothing; confirm with `restore_scene_version`
    /// (which snapshots the current body first, so it stays undoable).
    pub fn restore_preview(&self, version_id: &str) -> Result<RestorePreview> {
        let v = self.version_by_id(version_id)?;
        let current_body = self.read_scene_body(&v.scene_id, &v.lang);
        let current_words = count_words(&current_body);
        let restored_words = count_words(&v.body);
        Ok(RestorePreview {
            version_id: v.id,
            scene_id: v.scene_id,
            lang: v.lang,
            note: v.note,
            created_at: v.created_at,
            diff: diff_lines(&current_body, &v.body),
            identical: current_body == v.body,
            current_body,
            restored_body: v.body,
            current_words,
            restored_words,
            word_delta: restored_words as i64 - current_words as i64,
        })
    }

    /// Ids a prune would delete, plus the preview numbers. Shared by
    /// preview and execution so the two can never disagree.
    fn prune_plan(&self, keep_recent: usize) -> Result<(Vec<String>, PrunePreview)> {
        let mut stmt = self.conn.prepare(
            "SELECT id, scene_id, lang, created_at, \
                    LENGTH(CAST(body AS BLOB)) + LENGTH(CAST(note AS BLOB)) \
             FROM scene_versions \
             ORDER BY scene_id, lang, created_at DESC, rowid DESC",
        )?;
        let rows: Vec<(String, String, String, i64, i64)> = stmt
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        drop(stmt);
        // v0.9.2 R-32: milestone snapshots survive every prune.
        let mut keep: std::collections::HashSet<String> = self.milestone_version_ids();
        let mut per_key: HashMap<(String, String), usize> = HashMap::new();
        let mut per_day: std::collections::HashSet<(String, String, i64)> = Default::default();
        for (id, scene, lang, at, _bytes) in &rows {
            let key = (scene.clone(), lang.clone());
            let count = per_key.entry(key).or_insert(0);
            *count += 1;
            if *count <= keep_recent {
                keep.insert(id.clone());
            } else if per_day.insert((scene.clone(), lang.clone(), at / 86_400)) {
                keep.insert(id.clone()); // newest of that day (rows are desc)
            }
        }
        let mut delete_ids = Vec::new();
        let mut freed_bytes = 0u64;
        for (id, _scene, _lang, _at, bytes) in &rows {
            if !keep.contains(id) {
                delete_ids.push(id.clone());
                freed_bytes += (*bytes).max(0) as u64;
            }
        }
        let preview = PrunePreview {
            keep_recent,
            keep_count: keep.len(),
            delete_count: delete_ids.len(),
            freed_bytes,
        };
        Ok((delete_ids, preview))
    }

    /// Cleanup preview (v0.7.1): how many snapshots a prune with this
    /// `keep_recent` would delete and how many logical bytes it would
    /// free. Read-only — pair with `prune_versions_with_report`.
    pub fn prune_preview(&self, keep_recent: usize) -> Result<PrunePreview> {
        Ok(self.prune_plan(keep_recent)?.1)
    }

    /// Execute a prune and report exactly what was deleted (the same
    /// numbers `prune_preview` promised for the same `keep_recent`).
    pub fn prune_versions_with_report(&mut self, keep_recent: usize) -> Result<PrunePreview> {
        self.ensure_writable("清理历史版本")?;
        let (delete_ids, preview) = self.prune_plan(keep_recent)?;
        for id in &delete_ids {
            self.conn
                .execute("DELETE FROM scene_versions WHERE id=?1", params![id])?;
        }
        Ok(preview)
    }

    /// Snapshot retention (v0.6.0): keep the newest `keep_recent`
    /// versions per scene+lang, plus the newest version of each older
    /// day (sparse history). Returns how many were pruned.
    pub fn prune_versions(&mut self, keep_recent: usize) -> Result<usize> {
        self.ensure_writable("清理历史版本")?;
        Ok(self.prune_versions_with_report(keep_recent)?.delete_count)
    }

    /// Line diff between a snapshot and the current body (read-only).
    pub fn version_diff(&self, version_id: &str) -> Result<Vec<(char, String)>> {
        let v: SceneVersion = self
            .conn
            .query_row(
                "SELECT id,scene_id,lang,body,note,created_at FROM scene_versions WHERE id=?1",
                params![version_id],
                |r| {
                    Ok(SceneVersion {
                        id: r.get(0)?,
                        scene_id: r.get(1)?,
                        lang: r.get(2)?,
                        body: r.get(3)?,
                        note: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                },
            )
            .context("版本不存在")?;
        let current = self.read_scene_body(&v.scene_id, &v.lang);
        Ok(diff_lines(&v.body, &current))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::*;
    
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scene_version_history_and_restore() {
        let root = temp_root("versions");
        let mut p = Project::create(&root, "版本测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "第一稿。").unwrap();
        assert!(p.scene_versions(&sc.id, "zh").is_empty());
        p.write_scene_body(&sc.id, "zh", "第二稿，改了很多。").unwrap();
        let versions = p.scene_versions(&sc.id, "zh");
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].body, "第一稿。");
        // manual snapshot dedupes identical body
        assert!(p.snapshot_scene(&sc.id, "zh", "手动快照").unwrap());
        assert!(!p.snapshot_scene(&sc.id, "zh", "手动快照").unwrap());
        // restore first draft; current body is snapshotted first (reversible)
        let first_id = versions[0].id.clone();
        let (lang, body) = p.restore_scene_version(&first_id).unwrap();
        assert_eq!(lang, "zh");
        assert_eq!(body, "第一稿。");
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "第一稿。");
        assert!(p.scene_versions(&sc.id, "zh").iter().any(|v| v.body.contains("第二稿")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn integrity_check_and_snapshot_diff_and_prune() {
        let root = temp_root("integrity");
        let mut p = Project::create(&root, "完整性书", "", "中文", 1000).unwrap();
        assert_eq!(p.integrity_check().unwrap(), "ok");
        assert_eq!(check_db_file(&p.dir.join("project.db")).unwrap(), "ok");
        assert!(p.integrity_note.contains("完整性 ok"));
        // auto-backup created on open/create; second call same day is a no-op
        assert!(p.dir.join("backups").exists());
        assert!(p.auto_backup_db().unwrap().is_none());
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "第一行\n第二行\n第三行").unwrap();
        assert!(p.snapshot_scene(&sc.id, "zh", "手动").unwrap());
        p.write_scene_body(&sc.id, "zh", "第一行\n改过的第二行\n第三行\n第四行").unwrap();
        let versions = p.scene_versions(&sc.id, "zh");
        let diff = p.version_diff(&versions[0].id).unwrap();
        assert!(diff.iter().any(|(t, l)| *t == '-' && l == "第二行"));
        assert!(diff.iter().any(|(t, l)| *t == '+' && l == "改过的第二行"));
        assert!(diff.iter().any(|(t, l)| *t == ' ' && l == "第一行"));
        // prune keeps newest N (+ daily sparse); with keep=1 same-day
        // versions collapse to the newest of the day.
        let pruned = p.prune_versions(1).unwrap();
        assert!(pruned >= 1 || p.scene_versions(&sc.id, "zh").len() <= 2);
        assert!(!p.scene_versions(&sc.id, "zh").is_empty());
        // diff_lines unit behaviour
        assert_eq!(
            diff_lines("a\nb", "a\nc"),
            vec![(' ', "a".into()), ('-', "b".into()), ('+', "c".into())]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rename_note_usage_and_restore_preview_are_read_only() {
        let root = temp_root("rename-preview");
        let mut p = Project::create(&root, "快照书", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "雾港").unwrap();
        let sc2 = p.add_scene(&ch.id, "灯塔").unwrap();
        p.write_scene_body(&sc.id, "zh", "第一行\n旧第二行").unwrap();
        assert!(p.snapshot_scene(&sc.id, "zh", "初稿").unwrap());
        p.write_scene_body(&sc2.id, "zh", "灯塔的光。").unwrap();
        assert!(p.snapshot_scene(&sc2.id, "zh", "").unwrap());
        let v = p.scene_versions(&sc.id, "zh")[0].clone();

        // rename: trims, persists, empty clears, missing id / overlong error
        p.rename_version_note(&v.id, "  投稿前定稿  ").unwrap();
        assert_eq!(p.scene_versions(&sc.id, "zh")[0].note, "投稿前定稿");
        assert!(p.rename_version_note("ver-nope", "x").is_err());
        assert!(p.rename_version_note(&v.id, &"长".repeat(201)).is_err());
        assert_eq!(p.scene_versions(&sc.id, "zh")[0].note, "投稿前定稿");

        // usage: totals + per-scene breakdown, bytes = body+note UTF-8
        let usage = p.version_usage().unwrap();
        assert_eq!(usage.total_versions, 2);
        let expect = ("第一行\n旧第二行".len() + "投稿前定稿".len()
            + "灯塔的光。".len()) as u64;
        assert_eq!(usage.total_bytes, expect);
        assert_eq!(usage.per_scene.len(), 2);
        assert_eq!(usage.per_scene[0].scene_title, "雾港"); // largest first
        assert_eq!(usage.per_scene[0].versions, 1);

        // preview: current -> snapshot diff, word delta, zero mutation
        p.write_scene_body(&sc.id, "zh", "第一行\n新第二行多了几个字\n第三行").unwrap();
        let before_body = p.read_scene_body(&sc.id, "zh");
        let before_count = p.version_usage().unwrap().total_versions;
        let preview = p.restore_preview(&v.id).unwrap();
        assert_eq!(preview.restored_body, "第一行\n旧第二行");
        assert_eq!(preview.current_body, before_body);
        assert!(!preview.identical);
        assert_eq!(preview.note, "投稿前定稿");
        assert!(preview.diff.iter().any(|(t, l)| *t == '+' && l == "旧第二行"));
        assert!(preview.diff.iter().any(|(t, l)| *t == '-' && l == "第三行"));
        assert_eq!(preview.word_delta,
                   preview.restored_words as i64 - preview.current_words as i64);
        assert!(preview.word_delta < 0);
        assert_eq!(p.read_scene_body(&sc.id, "zh"), before_body);
        assert_eq!(p.version_usage().unwrap().total_versions, before_count);
        assert!(p.restore_preview("ver-nope").is_err());

        // confirmed restore snapshots current first => itself undoable
        let (_lang, restored) = p.restore_scene_version(&v.id).unwrap();
        assert_eq!(restored, "第一行\n旧第二行");
        let undo = p.scene_versions(&sc.id, "zh").into_iter()
            .find(|x| x.body == before_body)
            .expect("恢复前自动快照应存在");
        assert!(undo.note.contains("恢复前"));
        let preview2 = p.restore_preview(&v.id).unwrap();
        assert!(preview2.identical);
        assert_eq!(preview2.word_delta, 0);
        p.restore_scene_version(&undo.id).unwrap();
        assert_eq!(p.read_scene_body(&sc.id, "zh"), before_body);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_preview_matches_execution() {
        let root = temp_root("prune-preview");
        let mut p = Project::create(&root, "清理书", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "现稿。").unwrap();
        // Hand-insert snapshots with controlled timestamps: 4 today,
        // 1 three days ago (daily-sparse keeper). Direct SQL avoids the
        // insert_version auto-prune and the 30s throttle.
        let today = now_secs();
        let bodies = ["甲甲甲", "乙乙", "丙", "丁丁丁丁", "旧日稿"];
        for (i, body) in bodies.iter().enumerate() {
            let at = if i == 4 { today - 3 * 86_400 } else { today - (3 - i as i64) * 60 };
            p.conn.execute(
                "INSERT INTO scene_versions(id,scene_id,lang,body,note,created_at) \
                 VALUES(?1,?2,'zh',?3,'',?4)",
                params![format!("ver-test-{i}"), sc.id, body, at]).unwrap();
        }
        // keep_recent=2, existing retention semantics: newest 2 today,
        // plus the newest beyond that of each day (today's 乙 and the
        // old day's 旧日稿); only 甲 is deleted.
        let preview = p.prune_preview(2).unwrap();
        assert_eq!(preview.keep_count, 4);
        assert_eq!(preview.delete_count, 1);
        assert_eq!(preview.freed_bytes, "甲甲甲".len() as u64);
        // preview is read-only
        assert_eq!(p.version_usage().unwrap().total_versions, 5);
        let report = p.prune_versions_with_report(2).unwrap();
        assert_eq!(report, preview);
        let left: Vec<String> = p.scene_versions(&sc.id, "zh")
            .iter().map(|v| v.body.clone()).collect();
        assert_eq!(left, vec!["丁丁丁丁", "丙", "乙乙", "旧日稿"]);
        // second run is a no-op and says so
        assert_eq!(p.prune_preview(2).unwrap().delete_count, 0);
        assert_eq!(p.prune_versions(2).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
