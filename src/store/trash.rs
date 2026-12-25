//! Recycle bin (v0.6.0): deleted entities serialized for exact restore.

use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::params;

impl Project {
    pub(crate) fn trash_insert(
        &mut self,
        kind: &str,
        entity_id: &str,
        title: &str,
        payload: serde_json::Value,
    ) -> Result<String> {
        self.ensure_writable("移入回收站")?;
        let id = new_id("trash");
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS trash(id TEXT PRIMARY KEY, kind TEXT NOT NULL, \
             entity_id TEXT NOT NULL, title TEXT NOT NULL, payload TEXT NOT NULL, \
             deleted_at INTEGER NOT NULL)",
            [],
        )?;
        self.conn.execute(
            "INSERT INTO trash(id,kind,entity_id,title,payload,deleted_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id, kind, entity_id, title, payload.to_string(), now_secs()],
        )?;
        Ok(id)
    }

    pub fn trash_items(&self) -> Vec<TrashItem> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,kind,entity_id,title,deleted_at FROM trash ORDER BY deleted_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(TrashItem {
                id: r.get(0)?,
                kind: r.get(1)?,
                entity_id: r.get(2)?,
                title: r.get(3)?,
                deleted_at: r.get(4)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn trash_purge(&mut self, trash_id: &str) -> Result<()> {
        self.ensure_writable("彻底删除回收站条目")?;
        self.conn
            .execute("DELETE FROM trash WHERE id=?1", params![trash_id])?;
        self.touch();
        Ok(())
    }

    /// Restore a recycle-bin entry to its original place (same ids).
    pub fn trash_restore(&mut self, trash_id: &str) -> Result<String> {
        self.ensure_writable("恢复回收站条目")?;
        let (kind, payload_text): (String, String) = self
            .conn
            .query_row(
                "SELECT kind,payload FROM trash WHERE id=?1",
                params![trash_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("回收站条目不存在")?;
        let v: serde_json::Value = serde_json::from_str(&payload_text)?;
        let s = |o: &serde_json::Value, k: &str| {
            o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
        };
        let n = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
        match kind.as_str() {
            "scene" => {
                let sc = &v["scene"];
                let chapter_id = s(sc, "chapter_id");
                let exists: i64 = self.conn.query_row(
                    "SELECT COUNT(*) FROM chapters WHERE id=?1",
                    params![chapter_id],
                    |r| r.get(0),
                )?;
                if exists == 0 {
                    self.conn.execute(
                        "INSERT INTO chapters(id,title,sort,status,updated_at) VALUES(?1,'回收站恢复',999,'Draft',?2)",
                        params![chapter_id, now_secs()],
                    )?;
                }
                self.restore_scene_json(sc, &s(&v, "zh"), &s(&v, "en"))?;
            }
            "chapter" => {
                let ch = &v["chapter"];
                self.conn.execute(
                    "INSERT OR REPLACE INTO chapters(id,title,sort,status,updated_at) VALUES(?1,?2,?3,?4,?5)",
                    params![s(ch, "id"), s(ch, "title"), n(ch, "sort"), s(ch, "status"), now_secs()],
                )?;
                if let Some(scenes) = v["scenes"].as_array() {
                    for item in scenes {
                        self.restore_scene_json(&item["scene"], &s(item, "zh"), &s(item, "en"))?;
                    }
                }
            }
            "character" => {
                let c = &v["character"];
                let mut ch = Character {
                    id: s(c, "id"),
                    name: s(c, "name"),
                    aliases: s(c, "aliases"),
                    age: s(c, "age"),
                    appearance: s(c, "appearance"),
                    personality: s(c, "personality"),
                    background: s(c, "background"),
                    identity: s(c, "identity"),
                    goal: s(c, "goal"),
                    strengths: s(c, "strengths"),
                    weaknesses: s(c, "weaknesses"),
                    relationships: s(c, "relationships"),
                    arc: s(c, "arc"),
                    status: s(c, "status"),
                    updated_at: now_secs(),
                };
                self.save_character(&mut ch)?;
                if let Some(rels) = v["relations"].as_array() {
                    for r in rels {
                        let _ = self.conn.execute(
                            "INSERT OR IGNORE INTO relations(id,from_id,to_id,kind,description,updated_at) VALUES(?1,?2,?3,?4,?5,?6)",
                            params![s(r,"id"), s(r,"from_id"), s(r,"to_id"), s(r,"kind"), s(r,"description"), now_secs()],
                        );
                    }
                }
            }
            "world" => {
                let e = &v["entry"];
                let mut entry = WorldEntry {
                    id: s(e, "id"),
                    category: s(e, "category"),
                    title: s(e, "title"),
                    body: s(e, "body"),
                    tags: s(e, "tags"),
                    status: s(e, "status"),
                    updated_at: now_secs(),
                };
                self.save_world_entry(&mut entry)?;
            }
            "event" => {
                let e = &v["event"];
                let mut event = TimelineEvent {
                    id: s(e, "id"), title: s(e, "title"),
                    story_time: s(e, "story_time"),
                    story_sort: e.get("story_sort").and_then(|x| x.as_f64()).unwrap_or(0.0),
                    duration: s(e, "duration"), characters: s(e, "characters"),
                    location: s(e, "location"), description: s(e, "description"),
                    created_at: n(e, "created_at"), updated_at: now_secs(),
                };
                self.save_timeline_event(&mut event)?;
                let mut meta = self.entity_meta("event", &event.id);
                meta.status = s(e, "status");
                meta.label = s(e, "label");
                meta.label_color = s(e, "label_color");
                let _ = self.save_entity_meta(&meta);
            }
            "term" => {
                let t = &v["term"];
                let mut term = Term {
                    id: s(t, "id"), zh: s(t, "zh"), en: s(t, "en"),
                    category: s(t, "category"), note: s(t, "note"),
                    updated_at: now_secs(),
                };
                self.save_term(&mut term)?;
                let mut meta = self.entity_meta("term", &term.id);
                meta.status = s(t, "status");
                meta.label = s(t, "label");
                meta.label_color = s(t, "label_color");
                let _ = self.save_entity_meta(&meta);
            }
            "research" => {
                let rel = s(&v, "rel");
                anyhow::ensure!(!rel.contains(".."), "非法研究资料路径: {rel}");
                atomic_write(&self.dir.join("Research").join(&rel),
                    s(&v, "content").as_bytes())?;
            }
            other => anyhow::bail!("未知回收站类型: {other}"),
        }
        self.conn
            .execute("DELETE FROM trash WHERE id=?1", params![trash_id])?;
        self.log_activity("从回收站恢复了一项内容");
        self.touch();
        Ok(kind)
    }

    pub(crate) fn restore_scene_json(
        &mut self,
        sc: &serde_json::Value,
        zh: &str,
        en: &str,
    ) -> Result<()> {
        self.ensure_writable("恢复回收站条目")?;
        let s = |k: &str| sc.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let id = s("id");
        self.conn.execute(
            "INSERT OR REPLACE INTO scenes(id,chapter_id,title,sort,status,pov,location,conflict,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                id,
                s("chapter_id"),
                s("title"),
                sc.get("sort").and_then(|x| x.as_i64()).unwrap_or(1),
                s("status"),
                s("pov"),
                s("location"),
                s("conflict"),
                now_secs()
            ],
        )?;
        atomic_write(&self.scene_path(&id, "zh"), zh.as_bytes())?;
        if !en.is_empty() {
            atomic_write(&self.scene_path(&id, "en"), en.as_bytes())?;
        }
        Ok(())
    }

    pub(crate) fn scene_json(&self, sc: &Scene) -> serde_json::Value {
        serde_json::json!({
            "scene": {"id": sc.id, "chapter_id": sc.chapter_id, "title": sc.title,
                "sort": sc.sort, "status": sc.status, "pov": sc.pov,
                "location": sc.location, "conflict": sc.conflict},
            "zh": self.read_scene_body(&sc.id, "zh"),
            "en": self.read_scene_body(&sc.id, "en"),
        })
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
    fn trash_delete_restore_roundtrip() {
        let root = temp_root("trash");
        let mut p = Project::create(&root, "回收站书", "", "中文", 1000).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "雾港的清晨。").unwrap();
        let mut c = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        // scene -> trash -> restore
        p.delete_scene(&sc.id).unwrap();
        assert!(p.all_scenes().is_empty());
        let items = p.trash_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, "scene");
        p.trash_restore(&items[0].id).unwrap();
        assert_eq!(p.all_scenes().len(), 1);
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "雾港的清晨。");
        assert!(p.trash_items().is_empty());
        // character -> trash -> purge
        p.delete_character(&c.id).unwrap();
        assert!(p.characters().is_empty());
        let items = p.trash_items();
        assert_eq!(items.len(), 1);
        p.trash_purge(&items[0].id).unwrap();
        assert!(p.trash_items().is_empty());
        assert!(p.characters().is_empty());
        // chapter (with scenes) -> trash -> restore
        p.delete_chapter(&ch.id).unwrap();
        assert!(p.chapters().is_empty());
        let items = p.trash_items();
        assert_eq!(items[0].kind, "chapter");
        p.trash_restore(&items[0].id).unwrap();
        assert_eq!(p.chapters().len(), 1);
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "雾港的清晨。");
        let _ = std::fs::remove_dir_all(&root);
    }
}
