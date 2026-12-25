//! AI generation history (v0.7.0): every generation is saved to the
//! project SQLite (`ai_history`, created IF NOT EXISTS on open so old
//! projects migrate in place) with model + prompt version, and can be
//! reviewed, compared, reopened as a Diff, or rolled back to the
//! pre-adoption snapshot.

use anyhow::{Context, Result};
use rusqlite::params;

use crate::store::project::Project;
use crate::store::types::AiHistoryEntry;
use crate::store::util::{new_id, now_secs};

const COLS: &str = "id,created_at,kind,model,prompt_id,prompt_version,instruction,\
    input_summary,original_text,output,reason,adopted,scene_id,lang,\
    sel_start,sel_end,snapshot_body";

fn row_to_entry(r: &rusqlite::Row) -> rusqlite::Result<AiHistoryEntry> {
    Ok(AiHistoryEntry {
        id: r.get(0)?,
        created_at: r.get(1)?,
        kind: r.get(2)?,
        model: r.get(3)?,
        prompt_id: r.get(4)?,
        prompt_version: r.get(5)?,
        instruction: r.get(6)?,
        input_summary: r.get(7)?,
        original_text: r.get(8)?,
        output: r.get(9)?,
        reason: r.get(10)?,
        adopted: r.get(11)?,
        scene_id: r.get(12)?,
        lang: r.get(13)?,
        sel_start: r.get(14)?,
        sel_end: r.get(15)?,
        snapshot_body: r.get(16)?,
    })
}

/// Short input summary stored with each entry (first ~80 chars).
pub fn input_summary(text: &str) -> String {
    let flat = text.replace('\n', " ");
    let mut s: String = flat.chars().take(80).collect();
    if flat.chars().count() > 80 {
        s.push('…');
    }
    s
}

impl Project {
    /// Record a generation. Returns the new entry id. The table is
    /// (re)created IF NOT EXISTS so a project opened by an older
    /// build still records history instead of erroring.
    pub fn record_ai_history(&mut self, entry: &AiHistoryEntry) -> Result<String> {
        self.ensure_writable("记录 AI 生成历史")?;
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS ai_history(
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
                snapshot_body TEXT NOT NULL DEFAULT '');",
        )?;
        let id = if entry.id.is_empty() {
            new_id("aih")
        } else {
            entry.id.clone()
        };
        let created = if entry.created_at == 0 {
            now_secs()
        } else {
            entry.created_at
        };
        self.conn.execute(
            &format!("INSERT INTO ai_history({COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)"),
            params![
                id, created, entry.kind, entry.model, entry.prompt_id,
                entry.prompt_version, entry.instruction, entry.input_summary,
                entry.original_text, entry.output, entry.reason, entry.adopted,
                entry.scene_id, entry.lang, entry.sel_start, entry.sel_end,
                entry.snapshot_body
            ],
        )?;
        Ok(id)
    }

    /// Newest-first history entries (empty vec if table missing).
    pub fn ai_history(&self, limit: usize) -> Vec<AiHistoryEntry> {
        let mut stmt = match self.conn.prepare(&format!(
            "SELECT {COLS} FROM ai_history ORDER BY created_at DESC, rowid DESC LIMIT ?1"
        )) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![limit as i64], row_to_entry);
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn ai_history_entry(&self, id: &str) -> Option<AiHistoryEntry> {
        self.conn
            .query_row(
                &format!("SELECT {COLS} FROM ai_history WHERE id=?1"),
                params![id],
                row_to_entry,
            )
            .ok()
    }

    /// Mark Diff Review outcome. When adopting, pass the pre-adoption
    /// full scene body so the adoption can be rolled back later.
    pub fn set_ai_history_adopted(
        &mut self,
        id: &str,
        adopted: i64,
        snapshot_body: Option<&str>,
    ) -> Result<()> {
        self.ensure_writable("更新 AI 采纳状态")?;
        match snapshot_body {
            Some(body) => {
                self.conn.execute(
                    "UPDATE ai_history SET adopted=?1, snapshot_body=?2 WHERE id=?3",
                    params![adopted, body, id],
                )?;
            }
            None => {
                self.conn.execute(
                    "UPDATE ai_history SET adopted=?1 WHERE id=?2",
                    params![adopted, id],
                )?;
            }
        }
        Ok(())
    }

    /// Roll back an adopted entry: restore the pre-adoption snapshot
    /// body into its scene (the current body is snapshotted first by
    /// `write_scene_body`'s versioning, so rollback is reversible)
    /// and mark the entry 已回退. Returns (scene_id, lang, body).
    pub fn rollback_ai_history(&mut self, id: &str) -> Result<(String, String, String)> {
        self.ensure_writable("回退 AI 采纳")?;
        let entry = self
            .ai_history_entry(id)
            .context("AI 历史记录不存在")?;
        if entry.snapshot_body.is_empty() || entry.scene_id.is_empty() {
            anyhow::bail!("该记录没有采纳前快照，无法回退（只有已采纳的修改可回退）");
        }
        self.write_scene_body(&entry.scene_id, &entry.lang, &entry.snapshot_body)?;
        self.set_ai_history_adopted(id, 2, None)?;
        self.log_activity("回退了一次 AI 采纳（恢复采纳前快照）");
        Ok((entry.scene_id, entry.lang, entry.snapshot_body))
    }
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
    fn ai_history_record_adopt_rollback() {
        let root = temp_root("ai-history");
        let mut p = Project::create(&root, "历史测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭。").unwrap();

        let entry = AiHistoryEntry {
            kind: "selection".into(),
            model: "qwen3:4b".into(),
            prompt_id: "selection-rewrite".into(),
            prompt_version: "1.0".into(),
            instruction: "更凝练".into(),
            input_summary: input_summary("一明一灭"),
            original_text: "一明一灭".into(),
            output: "明灭如呼吸".into(),
            reason: "意象更具体".into(),
            scene_id: sc.id.clone(),
            lang: "zh".into(),
            sel_start: 9,
            sel_end: 21,
            ..Default::default()
        };
        let id = p.record_ai_history(&entry).unwrap();
        let list = p.ai_history(10);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model, "qwen3:4b");
        assert_eq!(list[0].prompt_version, "1.0");
        assert_eq!(list[0].adopted, 0);
        assert_eq!(list[0].kind_label(), "选区改写");

        // rollback before adoption is refused (no snapshot)
        assert!(p.rollback_ai_history(&id).is_err());

        // adopt with pre-adoption snapshot, apply the change, roll back
        p.set_ai_history_adopted(&id, 1, Some("灯塔的光一明一灭。")).unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光明灭如呼吸。").unwrap();
        let (scene_id, lang, body) = p.rollback_ai_history(&id).unwrap();
        assert_eq!(scene_id, sc.id);
        assert_eq!(lang, "zh");
        assert_eq!(body, "灯塔的光一明一灭。");
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "灯塔的光一明一灭。");
        assert_eq!(p.ai_history_entry(&id).unwrap().adopted, 2);
        assert_eq!(p.ai_history_entry(&id).unwrap().adopted_label(), "已回退");

        // a second entry for compare; newest first
        let id2 = p
            .record_ai_history(&AiHistoryEntry {
                kind: "summary".into(),
                output: "摘要".into(),
                ..Default::default()
            })
            .unwrap();
        let list = p.ai_history(10);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, id2);
        // rejection marking
        p.set_ai_history_adopted(&id2, -1, None).unwrap();
        assert_eq!(p.ai_history_entry(&id2).unwrap().adopted_label(), "已拒绝");
        let _ = std::fs::remove_dir_all(&root);
    }
}
