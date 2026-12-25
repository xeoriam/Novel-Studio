//! Characters, world entries, timeline events, terms, relations,
//! scene dependencies, world links, annotations, paragraph review.

use crate::ai::rag::*;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::Result;
use rusqlite::params;
use std::collections::HashMap;

impl Project {
    pub fn characters(&self) -> Vec<Character> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,name,aliases,age,appearance,personality,background,identity,goal,\
             strengths,weaknesses,relationships,arc,status,updated_at \
             FROM characters ORDER BY name",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(Character {
                id: r.get(0)?,
                name: r.get(1)?,
                aliases: r.get(2)?,
                age: r.get(3)?,
                appearance: r.get(4)?,
                personality: r.get(5)?,
                background: r.get(6)?,
                identity: r.get(7)?,
                goal: r.get(8)?,
                strengths: r.get(9)?,
                weaknesses: r.get(10)?,
                relationships: r.get(11)?,
                arc: r.get(12)?,
                status: r.get(13)?,
                updated_at: r.get(14)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_character(&mut self, c: &mut Character) -> Result<()> {
        self.ensure_writable("保存人物")?;
        if c.id.is_empty() {
            c.id = new_id("char");
        }
        c.updated_at = now_secs();
        self.conn.execute(
            "INSERT INTO characters(id,name,aliases,age,appearance,personality,background,identity,\
             goal,strengths,weaknesses,relationships,arc,status,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) \
             ON CONFLICT(id) DO UPDATE SET name=?2,aliases=?3,age=?4,appearance=?5,personality=?6,\
             background=?7,identity=?8,goal=?9,strengths=?10,weaknesses=?11,relationships=?12,\
             arc=?13,status=?14,updated_at=?15",
            params![
                c.id,
                c.name,
                c.aliases,
                c.age,
                c.appearance,
                c.personality,
                c.background,
                c.identity,
                c.goal,
                c.strengths,
                c.weaknesses,
                c.relationships,
                c.arc,
                c.status,
                c.updated_at
            ],
        )?;
        self.touch();
        Ok(())
    }

    pub fn delete_character(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除人物")?;
        if let Some(c) = self.characters().into_iter().find(|c| c.id == id) {
            let rels: Vec<_> = self.relations().into_iter()
                .filter(|r| r.from_id == id || r.to_id == id)
                .map(|r| serde_json::json!({"id": r.id, "from_id": r.from_id, "to_id": r.to_id,
                    "kind": r.kind, "description": r.description}))
                .collect();
            let payload = serde_json::json!({
                "character": {"id": c.id, "name": c.name, "aliases": c.aliases, "age": c.age,
                    "appearance": c.appearance, "personality": c.personality,
                    "background": c.background, "identity": c.identity, "goal": c.goal,
                    "strengths": c.strengths, "weaknesses": c.weaknesses,
                    "relationships": c.relationships, "arc": c.arc, "status": c.status},
                "relations": rels,
            });
            let _ = self.trash_insert("character", id, &c.name, payload);
        }
        let _ = self.conn.execute(
            "DELETE FROM relations WHERE from_id=?1 OR to_id=?1", params![id]);
        self.cleanup_structure_refs("character", id);
        self.conn
            .execute("DELETE FROM characters WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    /// Chapters whose scene bodies mention the character name (appearances).
    pub fn character_appearances(&self, name: &str) -> Vec<String> {
        if name.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for ch in self.chapters() {
            let hit = self
                .scenes(&ch.id)
                .iter()
                .any(|sc| self.read_scene_body(&sc.id, "zh").contains(name));
            if hit {
                out.push(ch.title.clone());
            }
        }
        out
    }

    // ---- worldbuilding ----

    pub fn world_entries(&self) -> Vec<WorldEntry> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,category,title,body,tags,status,updated_at FROM world_entries \
             ORDER BY category, title",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(WorldEntry {
                id: r.get(0)?,
                category: r.get(1)?,
                title: r.get(2)?,
                body: r.get(3)?,
                tags: r.get(4)?,
                status: r.get(5)?,
                updated_at: r.get(6)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_world_entry(&mut self, e: &mut WorldEntry) -> Result<()> {
        self.ensure_writable("保存设定")?;
        if e.id.is_empty() {
            e.id = new_id("world");
        }
        e.updated_at = now_secs();
        self.conn.execute(
            "INSERT INTO world_entries(id,category,title,body,tags,status,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET \
             category=?2,title=?3,body=?4,tags=?5,status=?6,updated_at=?7",
            params![
                e.id,
                e.category,
                e.title,
                e.body,
                e.tags,
                e.status,
                e.updated_at
            ],
        )?;
        self.touch();
        Ok(())
    }

    pub fn delete_world_entry(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除设定")?;
        if let Some(e) = self.world_entries().into_iter().find(|e| e.id == id) {
            let payload = serde_json::json!({"entry": {
                "id": e.id, "category": e.category, "title": e.title, "body": e.body,
                "tags": e.tags, "status": e.status}});
            let _ = self.trash_insert("world", id, &e.title, payload);
        }
        let _ = self.conn.execute(
            "DELETE FROM world_links WHERE from_id=?1 OR to_id=?1", params![id]);
        self.cleanup_structure_refs("world", id);
        self.conn
            .execute("DELETE FROM world_entries WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    // ---- timeline ----

    pub fn timeline_events(&self) -> Vec<TimelineEvent> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,title,story_time,story_sort,duration,characters,location,description,\
             created_at,updated_at FROM timeline_events ORDER BY story_sort, created_at",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(TimelineEvent {
                id: r.get(0)?,
                title: r.get(1)?,
                story_time: r.get(2)?,
                story_sort: r.get(3)?,
                duration: r.get(4)?,
                characters: r.get(5)?,
                location: r.get(6)?,
                description: r.get(7)?,
                created_at: r.get(8)?,
                updated_at: r.get(9)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_timeline_event(&mut self, e: &mut TimelineEvent) -> Result<()> {
        self.ensure_writable("保存时间线事件")?;
        if e.id.is_empty() {
            e.id = new_id("evt");
            e.created_at = now_secs();
        }
        e.updated_at = now_secs();
        self.conn.execute(
            "INSERT INTO timeline_events(id,title,story_time,story_sort,duration,characters,\
             location,description,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) \
             ON CONFLICT(id) DO UPDATE SET title=?2,story_time=?3,story_sort=?4,duration=?5,\
             characters=?6,location=?7,description=?8,updated_at=?10",
            params![
                e.id,
                e.title,
                e.story_time,
                e.story_sort,
                e.duration,
                e.characters,
                e.location,
                e.description,
                e.created_at,
                e.updated_at
            ],
        )?;
        self.touch();
        Ok(())
    }

    pub fn delete_timeline_event(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除时间线事件")?;
        if let Some(e) = self.timeline_events().into_iter().find(|e| e.id == id) {
            let meta = self.entity_meta("event", id);
            let payload = serde_json::json!({"event": {
                "id": e.id, "title": e.title, "story_time": e.story_time,
                "story_sort": e.story_sort, "duration": e.duration,
                "characters": e.characters, "location": e.location,
                "description": e.description, "created_at": e.created_at,
                "status": meta.status, "label": meta.label,
                "label_color": meta.label_color}});
            let _ = self.trash_insert("event", id, &e.title, payload);
        }
        self.cleanup_structure_refs("event", id);
        self.conn
            .execute("DELETE FROM timeline_events WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    // ---- glossary terms （术语/专名， per-project) ----

    pub fn terms(&self) -> Vec<Term> {
        let mut stmt = match self
            .conn
            .prepare("SELECT id,zh,en,category,note,updated_at FROM terms ORDER BY category, zh")
        {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(Term {
                id: r.get(0)?,
                zh: r.get(1)?,
                en: r.get(2)?,
                category: r.get(3)?,
                note: r.get(4)?,
                updated_at: r.get(5)?,
            })
        });
        match rows {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_term(&mut self, t: &mut Term) -> Result<()> {
        self.ensure_writable("保存术语")?;
        if t.id.is_empty() {
            t.id = new_id("term");
        }
        t.updated_at = now_secs();
        self.conn.execute(
            "INSERT INTO terms(id,zh,en,category,note,updated_at) VALUES(?1,?2,?3,?4,?5,?6) \
             ON CONFLICT(id) DO UPDATE SET zh=?2,en=?3,category=?4,note=?5,updated_at=?6",
            params![t.id, t.zh, t.en, t.category, t.note, t.updated_at],
        )?;
        self.touch();
        Ok(())
    }

    pub fn delete_term(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除术语")?;
        if let Some(t) = self.terms().into_iter().find(|t| t.id == id) {
            let meta = self.entity_meta("term", id);
            let payload = serde_json::json!({"term": {
                "id": t.id, "zh": t.zh, "en": t.en, "category": t.category,
                "note": t.note, "status": meta.status, "label": meta.label,
                "label_color": meta.label_color}});
            let _ = self.trash_insert("term", id, &t.zh, payload);
        }
        self.cleanup_structure_refs("term", id);
        self.conn
            .execute("DELETE FROM terms WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }
}

impl Project {
    pub fn relations(&self) -> Vec<Relation> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,from_id,to_id,kind,description,updated_at FROM relations ORDER BY updated_at") {
            Ok(s) => s, Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| Ok(Relation {
            id: r.get(0)?, from_id: r.get(1)?, to_id: r.get(2)?,
            kind: r.get(3)?, description: r.get(4)?, updated_at: r.get(5)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn add_relation(&mut self, from_id: &str, to_id: &str, kind: &str, description: &str) -> Result<Relation> {
        self.ensure_writable("新建人物关系")?;
        anyhow::ensure!(from_id != to_id, "不能与自己建立关系");
        let chars = self.characters();
        anyhow::ensure!(chars.iter().any(|c| c.id == from_id), "起始人物不存在");
        anyhow::ensure!(chars.iter().any(|c| c.id == to_id), "目标人物不存在");
        let rel = Relation { id: new_id("rel"), from_id: from_id.into(), to_id: to_id.into(),
            kind: kind.into(), description: description.into(), updated_at: now_secs() };
        self.conn.execute(
            "INSERT INTO relations(id,from_id,to_id,kind,description,updated_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![rel.id, rel.from_id, rel.to_id, rel.kind, rel.description, rel.updated_at])?;
        self.touch();
        Ok(rel)
    }

    pub fn delete_relation(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除人物关系")?;
        self.conn.execute("DELETE FROM relations WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    // ---- scene version history (v0.3.0) ----
}

impl Project {
    pub fn scene_deps(&self) -> Vec<SceneDep> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,from_scene,to_scene,kind,description,updated_at FROM scene_deps ORDER BY updated_at") {
            Ok(s) => s, Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| Ok(SceneDep {
            id: r.get(0)?, from_scene: r.get(1)?, to_scene: r.get(2)?,
            kind: r.get(3)?, description: r.get(4)?, updated_at: r.get(5)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn add_scene_dep(&mut self, from_scene: &str, to_scene: &str, kind: &str, description: &str) -> Result<SceneDep> {
        self.ensure_writable("新建场景依赖")?;
        anyhow::ensure!(from_scene != to_scene, "场景不能依赖自己");
        let scenes = self.all_scenes();
        anyhow::ensure!(scenes.iter().any(|s| s.id == from_scene), "前置场景不存在");
        anyhow::ensure!(scenes.iter().any(|s| s.id == to_scene), "后置场景不存在");
        anyhow::ensure!(
            !self.scene_deps().iter().any(|d| d.from_scene == from_scene && d.to_scene == to_scene),
            "这条依赖已存在");
        let dep = SceneDep { id: new_id("dep"), from_scene: from_scene.into(),
            to_scene: to_scene.into(), kind: if kind.trim().is_empty() { "前置".into() } else { kind.into() },
            description: description.into(), updated_at: now_secs() };
        self.conn.execute(
            "INSERT INTO scene_deps(id,from_scene,to_scene,kind,description,updated_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![dep.id, dep.from_scene, dep.to_scene, dep.kind, dep.description, dep.updated_at])?;
        self.touch();
        Ok(dep)
    }

    pub fn delete_scene_dep(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除场景依赖")?;
        self.conn.execute("DELETE FROM scene_deps WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }
}

impl Project {
    pub fn world_links(&self) -> Vec<WorldLink> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,from_id,to_id,kind,description,updated_at FROM world_links ORDER BY updated_at") {
            Ok(s) => s, Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| Ok(WorldLink {
            id: r.get(0)?, from_id: r.get(1)?, to_id: r.get(2)?,
            kind: r.get(3)?, description: r.get(4)?, updated_at: r.get(5)?, derived: false,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn add_world_link(&mut self, from_id: &str, to_id: &str, kind: &str, description: &str) -> Result<WorldLink> {
        self.ensure_writable("新建设定关联")?;
        anyhow::ensure!(from_id != to_id, "设定不能关联自己");
        let entries = self.world_entries();
        anyhow::ensure!(entries.iter().any(|e| e.id == from_id), "起始设定不存在");
        anyhow::ensure!(entries.iter().any(|e| e.id == to_id), "目标设定不存在");
        let link = WorldLink { id: new_id("wlink"), from_id: from_id.into(), to_id: to_id.into(),
            kind: if kind.trim().is_empty() { "关联".into() } else { kind.into() },
            description: description.into(), updated_at: now_secs(), derived: false };
        self.conn.execute(
            "INSERT INTO world_links(id,from_id,to_id,kind,description,updated_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![link.id, link.from_id, link.to_id, link.kind, link.description, link.updated_at])?;
        self.touch();
        Ok(link)
    }

    pub fn delete_world_link(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除设定关联")?;
        self.conn.execute("DELETE FROM world_links WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    /// Stored links + links derived from `#设定` mentions and title
    /// occurrences inside other entries' bodies (marked derived).
    pub fn world_graph_links(&self) -> Vec<WorldLink> {
        let mut out = self.world_links();
        let entries = self.world_entries();
        for e in &entries {
            for other in &entries {
                if e.id == other.id || other.title.trim().is_empty() { continue; }
                let mentioned = extract_mentions(&e.body, '#').iter().any(|m| m == &other.title)
                    || e.body.contains(&other.title);
                if mentioned && !out.iter().any(|l| l.from_id == e.id && l.to_id == other.id) {
                    out.push(WorldLink { id: format!("derived-{}-{}", e.id, other.id),
                        from_id: e.id.clone(), to_id: other.id.clone(),
                        kind: "正文提及".into(), description: String::new(),
                        updated_at: 0, derived: true });
                }
            }
        }
        out
    }

    // ---- annotations (v0.5.0) ----

    pub fn annotations(&self, scene_id: &str) -> Vec<Annotation> {
        let mut stmt = match self.conn.prepare(
            "SELECT id,scene_id,lang,start,end,quote,note,created_at,updated_at \
             FROM annotations WHERE scene_id=?1 ORDER BY start, created_at") {
            Ok(s) => s, Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![scene_id], |r| Ok(Annotation {
            id: r.get(0)?, scene_id: r.get(1)?, lang: r.get(2)?,
            start: r.get(3)?, end: r.get(4)?, quote: r.get(5)?, note: r.get(6)?,
            created_at: r.get(7)?, updated_at: r.get(8)?, stale: false,
        }));
        let mut out: Vec<Annotation> = match rows {
            Ok(it) => it.flatten().collect(), Err(_) => Vec::new(),
        };
        for a in &mut out {
            let body = self.read_scene_body(scene_id, &a.lang);
            let (s, e) = (a.start.max(0) as usize, a.end.max(0) as usize);
            a.stale = !(s <= e && e <= body.len()
                && body.is_char_boundary(s) && body.is_char_boundary(e)
                && &body[s..e] == a.quote.as_str());
        }
        out
    }

    pub fn add_annotation(&mut self, scene_id: &str, lang: &str, start: usize, end: usize, note: &str) -> Result<Annotation> {
        self.ensure_writable("新建批注")?;
        let body = self.read_scene_body(scene_id, lang);
        anyhow::ensure!(start < end && end <= body.len()
            && body.is_char_boundary(start) && body.is_char_boundary(end),
            "批注选区无效（请先在正文中选中一段文字）");
        let ann = Annotation { id: new_id("ann"), scene_id: scene_id.into(), lang: lang.into(),
            start: start as i64, end: end as i64, quote: body[start..end].to_string(),
            note: note.into(), created_at: now_secs(), updated_at: now_secs(), stale: false };
        self.conn.execute(
            "INSERT INTO annotations(id,scene_id,lang,start,end,quote,note,created_at,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![ann.id, ann.scene_id, ann.lang, ann.start, ann.end, ann.quote,
                    ann.note, ann.created_at, ann.updated_at])?;
        self.touch();
        Ok(ann)
    }

    pub fn delete_annotation(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除批注")?;
        self.conn.execute("DELETE FROM annotations WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    // ---- per-paragraph translation alignment (v0.5.0) ----

    pub fn para_reviewed_hashes(&self, scene_id: &str) -> HashMap<usize, String> {
        let mut out = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT idx, zh_hash FROM para_state WHERE scene_id=?1") {
            if let Ok(rows) = stmt.query_map(params![scene_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            }) {
                for (idx, hash) in rows.flatten() {
                    if idx >= 0 { out.insert(idx as usize, hash); }
                }
            }
        }
        out
    }

    pub fn paragraph_alignment(&self, scene_id: &str) -> Vec<ParaPair> {
        align_paragraphs(
            &self.read_scene_body(scene_id, "zh"),
            &self.read_scene_body(scene_id, "en"),
            &self.para_reviewed_hashes(scene_id),
        )
    }

    /// Mark a paragraph pair as reviewed at the current zh text, so a
    /// later zh edit flips it to `stale` (待复核).
    pub fn mark_para_reviewed(&mut self, scene_id: &str, idx: usize) -> Result<()> {
        self.ensure_writable("标记段落已审校")?;
        let pairs = self.paragraph_alignment(scene_id);
        let Some(pair) = pairs.iter().find(|p| p.idx == idx) else {
            anyhow::bail!("段落不存在");
        };
        self.conn.execute(
            "INSERT INTO para_state(scene_id,idx,zh_hash,en_hash,updated_at) VALUES(?1,?2,?3,?4,?5) \
             ON CONFLICT(scene_id,idx) DO UPDATE SET zh_hash=?3,en_hash=?4,updated_at=?5",
            params![scene_id, idx as i64, content_hash(&pair.zh),
                    content_hash(&pair.en), now_secs()])?;
        self.touch();
        Ok(())
    }

    // ---- vector RAG index (v0.5.0) ----
}

#[cfg(test)]
mod tests {
    use super::*;
    
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn timeline_story_vs_creation_time() {
        let root = temp_root("timeline");
        let mut p = Project::create(&root, "时间线", "", "中文", 0).unwrap();
        let mut e = TimelineEvent {
            title: "大火".into(),
            story_time: "三年前".into(),
            story_sort: 1.0,
            ..Default::default()
        };
        p.save_timeline_event(&mut e).unwrap();
        assert!(e.created_at > 0);
        assert_eq!(p.timeline_events()[0].story_time, "三年前");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn relations_crud_and_cascade() {
        let root = temp_root("relations");
        let mut p = Project::create(&root, "关系测试", "", "中文", 0).unwrap();
        let mut a = Character { name: "甲".into(), ..Default::default() };
        let mut b = Character { name: "乙".into(), ..Default::default() };
        p.save_character(&mut a).unwrap();
        p.save_character(&mut b).unwrap();
        let rel = p.add_relation(&a.id, &b.id, "师徒", "说明").unwrap();
        assert_eq!(p.relations().len(), 1);
        assert!(p.add_relation(&a.id, &a.id, "自", "").is_err());
        assert!(p.add_relation(&a.id, "nope", "x", "").is_err());
        p.delete_relation(&rel.id).unwrap();
        assert!(p.relations().is_empty());
        p.add_relation(&a.id, &b.id, "师徒", "").unwrap();
        p.delete_character(&a.id).unwrap(); // cascades relations
        assert!(p.relations().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scene_drag_reorder_and_deps_cycle() {
        let root = temp_root("deps");
        let mut p = Project::create(&root, "依赖", "", "中文", 0).unwrap();
        let ch1 = p.add_chapter("一").unwrap();
        let ch2 = p.add_chapter("二").unwrap();
        let a = p.add_scene(&ch1.id, "A").unwrap();
        let b = p.add_scene(&ch1.id, "B").unwrap();
        let c = p.add_scene(&ch2.id, "C").unwrap();
        // drag B to front of chapter 1
        p.move_scene_to(&b.id, &ch1.id, 0).unwrap();
        let titles: Vec<String> = p.scenes(&ch1.id).iter().map(|s| s.title.clone()).collect();
        assert_eq!(titles, vec!["B", "A"]);
        // drag C into chapter 1 at index 1 (cross-chapter)
        p.move_scene_to(&c.id, &ch1.id, 1).unwrap();
        let titles: Vec<String> = p.scenes(&ch1.id).iter().map(|s| s.title.clone()).collect();
        assert_eq!(titles, vec!["B", "C", "A"]);
        assert!(p.scenes(&ch2.id).is_empty());
        // deps + cycle + order violation
        p.add_scene_dep(&a.id, &b.id, "前置", "").unwrap();
        assert!(p.scene_dep_issues().iter().any(|i| i.contains("顺序矛盾")));
        p.add_scene_dep(&b.id, &a.id, "前置", "").unwrap();
        assert!(p.scene_dep_issues().iter().any(|i| i.contains("成环")));
        assert!(p.add_scene_dep(&a.id, &a.id, "", "").is_err());
        assert!(p.add_scene_dep(&a.id, &b.id, "", "").is_err()); // duplicate
        // deleting a scene cascades deps
        p.delete_scene(&a.id).unwrap();
        assert!(p.scene_deps().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn world_links_and_derived_graph() {
        let root = temp_root("wlinks");
        let mut p = Project::create(&root, "图谱", "", "中文", 0).unwrap();
        let mut e1 = WorldEntry { category: "Geography 地理".into(), title: "雾港".into(),
            body: "雾港的雾来自雾中人。".into(), status: "Confirmed".into(), ..Default::default() };
        p.save_world_entry(&mut e1).unwrap();
        let mut e2 = WorldEntry { category: "Rules 规则".into(), title: "雾中人".into(),
            body: "只说真话的一半。".into(), status: "Confirmed".into(), ..Default::default() };
        p.save_world_entry(&mut e2).unwrap();
        // derived from body mention
        let graph = p.world_graph_links();
        assert!(graph.iter().any(|l| l.derived && l.from_id == e1.id && l.to_id == e2.id));
        p.add_world_link(&e2.id, &e1.id, "栖居于", "").unwrap();
        assert_eq!(p.world_links().len(), 1);
        assert!(p.add_world_link(&e1.id, &e1.id, "", "").is_err());
        p.delete_world_entry(&e1.id).unwrap();
        assert!(p.world_links().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn annotations_offsets_and_stale() {
        let root = temp_root("ann");
        let mut p = Project::create(&root, "批注", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        let body = "雾从海面上漫过来，灯塔的光一明一灭。";
        p.write_scene_body(&sc.id, "zh", body).unwrap();
        let start = body.find("灯塔").unwrap();
        let ann = p.add_annotation(&sc.id, "zh", start, start + "灯塔的光".len(), "意象重复").unwrap();
        assert_eq!(ann.quote, "灯塔的光");
        let list = p.annotations(&sc.id);
        assert_eq!(list.len(), 1);
        assert!(!list[0].stale);
        // edit body so offsets no longer match -> stale, honestly flagged
        p.write_scene_body(&sc.id, "zh", "完全不同的开头，灯塔的光一明一灭。").unwrap();
        assert!(p.annotations(&sc.id)[0].stale);
        assert!(p.add_annotation(&sc.id, "zh", 5, 5, "x").is_err());
        p.delete_annotation(&ann.id).unwrap();
        assert!(p.annotations(&sc.id).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paragraph_alignment_stale_flow() {
        let zh = "第一段。\n\n第二段。\n\n第三段。";
        let en = "First.\n\nSecond.";
        let pairs = align_paragraphs(zh, en, &HashMap::new());
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].status, "translated");
        assert_eq!(pairs[2].status, "untranslated");
        let extra = align_paragraphs("只有一段。", "One.\n\nExtra.", &HashMap::new());
        assert_eq!(extra[1].status, "extra-en");
        // reviewed then zh edited -> stale
        let root = temp_root("para");
        let mut p = Project::create(&root, "逐段", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", zh).unwrap();
        p.write_scene_body(&sc.id, "en", en).unwrap();
        p.mark_para_reviewed(&sc.id, 0).unwrap();
        assert_eq!(p.paragraph_alignment(&sc.id)[0].status, "translated");
        p.write_scene_body(&sc.id, "zh", "第一段改了。\n\n第二段。\n\n第三段。").unwrap();
        assert_eq!(p.paragraph_alignment(&sc.id)[0].status, "stale");
        // replace paragraph (applying reviewed translation)
        assert_eq!(replace_paragraph(en, 1, "Second revised."), "First.\n\nSecond revised.");
        assert_eq!(replace_paragraph(en, 2, "Third."), "First.\n\nSecond.\n\nThird.");
        let _ = std::fs::remove_dir_all(&root);
    }
}
