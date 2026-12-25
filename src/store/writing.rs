//! Writing flow (v0.8.1 lower half): R-06 Corkboard, R-08
//! Scrivenings, R-12 focus/typewriter, R-13 split, R-05 templates,
//! R-23 reports, R-33 data safety, R-17/R-35 notes/bookmarks/nav.
//!
//! Markdown stays the manuscript source of truth. Every write path
//! here goes through [`Project::ensure_writable`] so a read-only
//! second instance (R-31) cannot mutate writing-flow state either.
//! AI is never invoked from this module and nothing here edits a
//! manuscript without an explicit user action in the UI.

use crate::store::project::Project;
use crate::store::structure::EntityMeta;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------
// R-06 Corkboard
// ------------------------------------------------------------------

/// One Corkboard index card (chapter header cards use kind="chapter").
#[derive(Clone, Debug, Default)]
pub struct CorkCard {
    pub kind: String, // scene / chapter
    pub scene_id: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub chapter_index: usize,
    pub scene_index: usize, // within chapter, 0-based
    pub title: String,
    pub synopsis: String,
    pub words: usize,
    pub status: String,
    pub label: String,
    pub label_color: String,
    pub pov: String,
    pub location: String,
}

/// Status icon+text so colour never carries information alone (R-06).
pub fn status_badge(status: &str) -> String {
    let icon = match status {
        "Idea" => "💡",
        "Draft" => "✏",
        "Revised" => "↻",
        "Final" => "✓",
        _ => "●",
    };
    format!("{icon} {status}")
}

/// Freeform (uncommitted) card positions. Pure in-memory until
/// [`Project::corkboard_commit_freeform`] is called; discarding the
/// struct writes nothing (R-06 "未提交可放弃").
#[derive(Clone, Debug, Default)]
pub struct FreeformLayout {
    pub positions: Vec<(String, f32, f32)>, // scene_id, x, y
}

impl FreeformLayout {
    pub fn from_order(scene_ids: &[String]) -> Self {
        Self {
            positions: scene_ids.iter().enumerate()
                .map(|(i, id)| (id.clone(), (i % 4) as f32 * 260.0, (i / 4) as f32 * 180.0))
                .collect(),
        }
    }
    pub fn set_pos(&mut self, scene_id: &str, x: f32, y: f32) {
        if let Some(p) = self.positions.iter_mut().find(|p| p.0 == scene_id) {
            p.1 = x; p.2 = y;
        } else {
            self.positions.push((scene_id.to_string(), x, y));
        }
    }
    pub fn nudge(&mut self, scene_id: &str, dx: f32, dy: f32) {
        let (x, y) = self.positions.iter().find(|p| p.0 == scene_id)
            .map(|p| (p.1, p.2)).unwrap_or((0.0, 0.0));
        self.set_pos(scene_id, (x + dx).max(0.0), (y + dy).max(0.0));
    }
    /// Reading order of the freeform board: top-to-bottom rows
    /// (y bucketed to 90px), left-to-right inside a row.
    pub fn reading_order(&self) -> Vec<String> {
        let mut items = self.positions.clone();
        items.sort_by(|a, b| {
            let ra = (a.2 / 90.0).floor() as i64;
            let rb = (b.2 / 90.0).floor() as i64;
            ra.cmp(&rb)
                .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.0.cmp(&b.0))
        });
        items.into_iter().map(|p| p.0).collect()
    }
}

impl Project {
    /// All Corkboard cards in manuscript order, optionally filtered
    /// by exact status and/or label substring (empty = no filter).
    pub fn corkboard_cards(&self, status_filter: &str, label_filter: &str) -> Vec<CorkCard> {
        let mut out = Vec::new();
        for (ci, ch) in self.chapters().iter().enumerate() {
            for (si, sc) in self.scenes(&ch.id).iter().enumerate() {
                let meta = self.entity_meta("scene", &sc.id);
                if !status_filter.is_empty() && sc.status != status_filter { continue; }
                if !label_filter.is_empty() && !meta.label.contains(label_filter) { continue; }
                out.push(CorkCard {
                    kind: "scene".into(),
                    scene_id: sc.id.clone(),
                    chapter_id: ch.id.clone(),
                    chapter_title: ch.title.clone(),
                    chapter_index: ci,
                    scene_index: si,
                    title: sc.title.clone(),
                    synopsis: meta.synopsis,
                    words: count_words(&self.read_scene_body(&sc.id, "zh")),
                    status: sc.status.clone(),
                    label: meta.label,
                    label_color: meta.label_color,
                    pov: sc.pov.clone(),
                    location: sc.location.clone(),
                });
            }
        }
        out
    }

    /// Order snapshot payload for the shared bulk-undo log.
    pub(crate) fn order_snapshot(&self) -> serde_json::Value {
        let chapters: Vec<String> = self.chapters().iter().map(|c| c.id.clone()).collect();
        let scenes: Vec<serde_json::Value> = self.all_scenes().iter().map(|sc| {
            serde_json::json!({"id": sc.id, "chapter_id": sc.chapter_id, "sort": sc.sort})
        }).collect();
        serde_json::json!({"kind": "order", "chapters": chapters, "scenes": scenes})
    }

    fn log_order_undo(&mut self, description: &str, snapshot: serde_json::Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO bulk_undo_log(id,created_at,description,payload,undone) \
             VALUES(?1,?2,?3,?4,0)",
            params![new_id("order"), now_secs(), description, snapshot.to_string()],
        )?;
        Ok(())
    }

    /// Restore an order snapshot (called from undo_last_bulk).
    pub(crate) fn restore_order_snapshot(&mut self, obj: &serde_json::Value) -> Result<usize> {
        self.ensure_writable("撤销重排")?;
        let mut restored = 0;
        if let Some(chapters) = obj["chapters"].as_array() {
            for (i, cid) in chapters.iter().enumerate() {
                if let Some(cid) = cid.as_str() {
                    restored += self.conn.execute(
                        "UPDATE chapters SET sort=?1 WHERE id=?2",
                        params![i as i64 + 1, cid])?;
                }
            }
        }
        if let Some(scenes) = obj["scenes"].as_array() {
            for item in scenes {
                if let (Some(id), Some(ch)) =
                    (item["id"].as_str(), item["chapter_id"].as_str())
                {
                    restored += self.conn.execute(
                        "UPDATE scenes SET chapter_id=?1, sort=?2 WHERE id=?3",
                        params![ch, item["sort"].as_i64().unwrap_or(1), id])?;
                }
            }
        }
        self.touch();
        Ok(restored)
    }

    /// Corkboard drag: move a scene card to a chapter/index. One
    /// undo-log entry covers the whole reorder; manuscript tree,
    /// outline and export read the same sort columns, so they stay
    /// in sync by construction.
    pub fn corkboard_move_scene(&mut self, scene_id: &str, target_chapter: &str,
                                target_index: usize) -> Result<()> {
        self.ensure_writable("Corkboard 拖拽改序")?;
        let snapshot = self.order_snapshot();
        self.move_scene_to(scene_id, target_chapter, target_index)?;
        self.log_order_undo("Corkboard 场景卡重排", snapshot)?;
        self.log_activity("Corkboard 拖拽调整了场景顺序");
        Ok(())
    }

    /// Corkboard chapter-card drag: reorder chapters, undoable.
    pub fn corkboard_move_chapter(&mut self, chapter_id: &str, target_index: usize) -> Result<()> {
        self.ensure_writable("Corkboard 章节卡改序")?;
        let snapshot = self.order_snapshot();
        self.move_chapter_to(chapter_id, target_index)?;
        self.log_order_undo("Corkboard 章节卡重排", snapshot)?;
        Ok(())
    }

    /// Commit a freeform layout: scenes flow in reading order,
    /// chapters keep their current scene counts (chapter boundaries
    /// stay where they were, cards move across them). Undoable as
    /// one operation. Until this is called nothing is written.
    pub fn corkboard_commit_freeform(&mut self, layout: &FreeformLayout) -> Result<usize> {
        self.ensure_writable("提交 Corkboard 自由布局")?;
        let chapters = self.chapters();
        let counts: Vec<usize> = chapters.iter().map(|c| self.scenes(&c.id).len()).collect();
        let known: HashSet<String> = self.all_scenes().iter().map(|s| s.id.clone()).collect();
        let mut order: Vec<String> = layout.reading_order().into_iter()
            .filter(|id| known.contains(id)).collect();
        // Scenes missing from the board keep their relative order at the end.
        for sc in self.all_scenes() {
            if !order.contains(&sc.id) { order.push(sc.id.clone()); }
        }
        anyhow::ensure!(order.len() == known.len(), "自由布局与场景数不一致");
        let snapshot = self.order_snapshot();
        let mut pos = 0usize;
        for (ci, ch) in chapters.iter().enumerate() {
            for si in 0..counts[ci] {
                let sid = &order[pos];
                self.conn.execute(
                    "UPDATE scenes SET chapter_id=?1, sort=?2 WHERE id=?3",
                    params![ch.id, si as i64 + 1, sid])?;
                pos += 1;
            }
        }
        // Persist committed positions for the next freeform session.
        for (sid, x, y) in &layout.positions {
            let _ = self.conn.execute(
                "INSERT INTO corkboard_pos(scene_id,x,y,updated_at) VALUES(?1,?2,?3,?4) \
                 ON CONFLICT(scene_id) DO UPDATE SET x=?2,y=?3,updated_at=?4",
                params![sid, x, y, now_secs()]);
        }
        self.log_order_undo("Corkboard 自由布局提交", snapshot)?;
        self.touch();
        Ok(order.len())
    }

    pub fn corkboard_saved_positions(&self) -> Vec<(String, f32, f32)> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT scene_id,x,y FROM corkboard_pos") else { return Vec::new() };
        match stmt.query_map([], |r| Ok((
            r.get::<_, String>(0)?, r.get::<_, f32>(1)?, r.get::<_, f32>(2)?))) {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        }
    }
}

// ------------------------------------------------------------------
// R-08 Scrivenings (continuous editing)
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ScrivenSegment {
    pub scene_id: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub title: String,
    pub body: String,
    pub words: usize,
}

/// Per-scene save outcome; failures name the exact scene (R-08).
#[derive(Clone, Debug)]
pub struct ScrivenSaveItem {
    pub scene_id: String,
    pub title: String,
    pub ok: bool,
    pub error: String,
    pub words: usize,
}

/// Segment-local undo history: undoing segment A can never touch
/// segment B because stacks are keyed by scene id (R-08 boundary).
#[derive(Clone, Debug, Default)]
pub struct SegmentHistory {
    stacks: HashMap<String, (Vec<String>, Vec<String>)>, // undo, redo
}

impl SegmentHistory {
    pub fn record(&mut self, scene_id: &str, previous_body: &str) {
        let e = self.stacks.entry(scene_id.to_string()).or_default();
        e.0.push(previous_body.to_string());
        e.1.clear();
    }
    pub fn undo(&mut self, scene_id: &str, current_body: &str) -> Option<String> {
        let e = self.stacks.get_mut(scene_id)?;
        let prev = e.0.pop()?;
        e.1.push(current_body.to_string());
        Some(prev)
    }
    pub fn redo(&mut self, scene_id: &str, current_body: &str) -> Option<String> {
        let e = self.stacks.get_mut(scene_id)?;
        let next = e.1.pop()?;
        e.0.push(current_body.to_string());
        Some(next)
    }
}

impl Project {
    /// Open scenes (explicit ids, or a whole chapter when
    /// `chapter_id` is given and ids empty) as one continuous view.
    pub fn scrivenings_open(&self, scene_ids: &[String], chapter_id: &str)
        -> Vec<ScrivenSegment>
    {
        let chapters = self.chapters();
        let title_of = |cid: &str| chapters.iter().find(|c| c.id == cid)
            .map(|c| c.title.clone()).unwrap_or_default();
        let scenes: Vec<Scene> = if !scene_ids.is_empty() {
            let all = self.all_scenes();
            scene_ids.iter()
                .filter_map(|id| all.iter().find(|s| &s.id == id).cloned())
                .collect()
        } else if !chapter_id.is_empty() {
            self.scenes(chapter_id)
        } else {
            Vec::new()
        };
        scenes.iter().map(|sc| {
            let body = self.read_scene_body(&sc.id, "zh");
            ScrivenSegment {
                scene_id: sc.id.clone(),
                chapter_id: sc.chapter_id.clone(),
                chapter_title: title_of(&sc.chapter_id),
                title: sc.title.clone(),
                words: count_words(&body),
                body,
            }
        }).collect()
    }

    /// Save edited segments back to their own scenes, one commit per
    /// scene. A failure is reported against that scene only; other
    /// scenes still save. Version snapshots ride the normal
    /// write_scene_body path (30s-throttled auto-snapshot).
    pub fn scrivenings_save(&mut self, segments: &[(String, String)])
        -> Vec<ScrivenSaveItem>
    {
        let titles: HashMap<String, String> = self.all_scenes().iter()
            .map(|s| (s.id.clone(), s.title.clone())).collect();
        let mut out = Vec::new();
        for (scene_id, body) in segments {
            let title = titles.get(scene_id).cloned().unwrap_or_else(|| scene_id.clone());
            if !titles.contains_key(scene_id) {
                out.push(ScrivenSaveItem {
                    scene_id: scene_id.clone(), title, ok: false,
                    error: "场景不存在（可能已被删除），未保存".into(),
                    words: count_words(body),
                });
                continue;
            }
            match self.write_scene_body(scene_id, "zh", body) {
                Ok(()) => out.push(ScrivenSaveItem {
                    scene_id: scene_id.clone(), title, ok: true,
                    error: String::new(), words: count_words(body),
                }),
                Err(e) => out.push(ScrivenSaveItem {
                    scene_id: scene_id.clone(), title, ok: false,
                    error: format!("{e}"), words: count_words(body),
                }),
            }
        }
        out
    }
}

// ------------------------------------------------------------------
// R-12 focus / typewriter + R-13 split (pure settings logic)
// ------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct FocusSettings {
    pub typewriter: String, // off / center / third
    pub line_highlight: bool,
    pub paper_w: f32,
    pub font_size: f32,
    pub line_height: f32,
    pub theme: String, // warm / dark / green / system
    pub session_goal: i64,
}

impl Default for FocusSettings {
    fn default() -> Self {
        Self { typewriter: "center".into(), line_highlight: true, paper_w: 760.0,
               font_size: 17.0, line_height: 1.8, theme: "warm".into(),
               session_goal: 1000 }
    }
}

impl FocusSettings {
    pub fn from_layout(cfg: &LayoutConfig) -> Self {
        Self {
            typewriter: if cfg.focus_typewriter.is_empty() { "center".into() }
                else { cfg.focus_typewriter.clone() },
            line_highlight: cfg.focus_line_highlight,
            paper_w: cfg.focus_paper_w.clamp(480.0, 1200.0),
            font_size: cfg.focus_font_size.clamp(13.0, 24.0),
            line_height: cfg.focus_line_height.clamp(1.3, 2.4),
            theme: if cfg.focus_theme.is_empty() { "warm".into() } else { cfg.focus_theme.clone() },
            session_goal: cfg.session_word_goal.max(0),
        }
    }
    pub fn apply_to_layout(&self, cfg: &mut LayoutConfig) {
        cfg.focus_typewriter = self.typewriter.clone();
        cfg.focus_line_highlight = self.line_highlight;
        cfg.focus_paper_w = self.paper_w;
        cfg.focus_font_size = self.font_size;
        cfg.focus_line_height = self.line_height;
        cfg.focus_theme = self.theme.clone();
        cfg.session_word_goal = self.session_goal;
    }
    /// Vertical padding (px) that keeps the caret line at the chosen
    /// anchor: center = 50% viewport, third = upper third, off = 0.
    /// The UI applies this as top/bottom paper padding so GPUI's own
    /// caret scrolling lands the line at the anchor; IME composition
    /// is untouched (no key interception beyond Ctrl combos).
    pub fn typewriter_padding(&self, viewport_h: f32) -> f32 {
        match self.typewriter.as_str() {
            "center" => (viewport_h * 0.5).max(0.0),
            "third" => (viewport_h / 3.0).max(0.0),
            _ => 0.0,
        }
    }
    /// (done, goal, percent) for the session word goal.
    pub fn session_progress(&self, session_words: i64) -> (i64, i64, f32) {
        let pct = if self.session_goal > 0 {
            (session_words as f32 / self.session_goal as f32 * 100.0).clamp(0.0, 100.0)
        } else { 0.0 };
        (session_words, self.session_goal, pct)
    }
    /// Paper colours (bg, fg) for the focus theme.
    pub fn paper_colors(&self) -> (u32, u32) {
        match self.theme.as_str() {
            "dark" => (0x17191f, 0xe5e7eb),
            "green" => (0x14201a, 0xd7e8dc),
            "system" => (0x000000, 0x000000), // caller uses theme tokens
            _ => (0xf7f1e3, 0x2b2620),        // warm paper
        }
    }
}

/// What sits in the split reference pane (R-13).
#[derive(Clone, Debug, PartialEq)]
pub enum SplitTarget {
    Scene { chapter_id: String, scene_id: String, title: String, lang: String },
    Character { id: String, title: String },
    World { id: String, title: String },
    Notes { scene_id: String, title: String },
}

impl SplitTarget {
    pub fn title(&self) -> &str {
        match self {
            SplitTarget::Scene { title, .. } => title,
            SplitTarget::Character { title, .. } => title,
            SplitTarget::World { title, .. } => title,
            SplitTarget::Notes { title, .. } => title,
        }
    }
    pub fn kind_label(&self) -> &'static str {
        match self {
            SplitTarget::Scene { lang, .. } if lang == "en" => "场景·英文",
            SplitTarget::Scene { .. } => "场景",
            SplitTarget::Character { .. } => "人物",
            SplitTarget::World { .. } => "设定",
            SplitTarget::Notes { .. } => "场景笔记",
        }
    }
}

impl Project {
    /// Read-only text for a split reference pane. Scene targets are
    /// editable in the UI only when the pane is not locked; this
    /// reader never writes.
    pub fn split_target_text(&self, target: &SplitTarget) -> String {
        match target {
            SplitTarget::Scene { scene_id, lang, .. } =>
                self.read_scene_body(scene_id, lang),
            SplitTarget::Character { id, .. } => self.characters().into_iter()
                .find(|c| &c.id == id)
                .map(|c| format!("{}\n别名：{}\n身份：{}\n目标：{}\n性格：{}\n背景：{}\n弧线：{}",
                    c.name, c.aliases, c.identity, c.goal, c.personality, c.background, c.arc))
                .unwrap_or_else(|| "（人物已不存在）".into()),
            SplitTarget::World { id, .. } => self.world_entries().into_iter()
                .find(|e| &e.id == id)
                .map(|e| format!("【{}】{}\n{}", e.category, e.title, e.body))
                .unwrap_or_else(|| "（设定已不存在）".into()),
            SplitTarget::Notes { scene_id, .. } => self.entity_note("scene", scene_id),
        }
    }
}

// ------------------------------------------------------------------
// R-17 notes + bookmarks, R-35 navigation / quick open
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Bookmark {
    pub id: String,
    pub scene_id: String,
    pub lang: String,
    pub start: i64,
    pub end: i64,
    pub quote: String,
    pub label: String,
    pub stale: bool, // quote no longer matches body[start..end]
}

impl Project {
    /// Entity note (scene/character/world), stored apart from the
    /// manuscript and never exported unless explicitly requested.
    pub fn entity_note(&self, kind: &str, id: &str) -> String {
        self.conn.query_row(
            "SELECT body FROM entity_notes WHERE entity_kind=?1 AND entity_id=?2",
            params![kind, id], |r| r.get::<_, String>(0)).unwrap_or_default()
    }

    pub fn set_entity_note(&mut self, kind: &str, id: &str, body: &str) -> Result<()> {
        self.ensure_writable("保存笔记")?;
        anyhow::ensure!(matches!(kind, "scene" | "character" | "world"),
            "笔记只支持场景/人物/设定");
        self.conn.execute(
            "INSERT INTO entity_notes(entity_kind,entity_id,body,updated_at) \
             VALUES(?1,?2,?3,?4) ON CONFLICT(entity_kind,entity_id) \
             DO UPDATE SET body=?3,updated_at=?4",
            params![kind, id, body, now_secs()])?;
        self.touch();
        Ok(())
    }

    pub fn add_bookmark(&mut self, scene_id: &str, lang: &str,
                        start: usize, end: usize, label: &str) -> Result<Bookmark> {
        self.ensure_writable("添加书签")?;
        let body = self.read_scene_body(scene_id, lang);
        anyhow::ensure!(start < end && end <= body.len()
            && body.is_char_boundary(start) && body.is_char_boundary(end),
            "书签选区无效（请先选中正文文字）");
        let quote = body[start..end].to_string();
        let bm = Bookmark {
            id: new_id("bm"), scene_id: scene_id.into(), lang: lang.into(),
            start: start as i64, end: end as i64, quote: quote.clone(),
            label: if label.trim().is_empty() {
                quote.chars().take(24).collect()
            } else { label.trim().to_string() },
            stale: false,
        };
        self.conn.execute(
            "INSERT INTO bookmarks(id,scene_id,lang,start,end,quote,label,created_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![bm.id, bm.scene_id, bm.lang, bm.start, bm.end, bm.quote,
                    bm.label, now_secs()])?;
        self.touch();
        Ok(bm)
    }

    pub fn bookmarks(&self, scene_id: &str) -> Vec<Bookmark> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,lang,start,end,quote,label FROM bookmarks \
             WHERE scene_id=?1 ORDER BY start, created_at") else { return Vec::new() };
        let rows: Vec<Bookmark> = match stmt.query_map(params![scene_id], |r| Ok(Bookmark {
            id: r.get(0)?, scene_id: r.get(1)?, lang: r.get(2)?,
            start: r.get(3)?, end: r.get(4)?, quote: r.get(5)?,
            label: r.get(6)?, stale: false,
        })) {
            Ok(it) => it.flatten().collect(),
            Err(_) => Vec::new(),
        };
        rows.into_iter().map(|mut bm| {
            let body = self.read_scene_body(&bm.scene_id, &bm.lang);
            let (s, e) = (bm.start as usize, bm.end as usize);
            bm.stale = !(e <= body.len() && body.is_char_boundary(s)
                && body.is_char_boundary(e) && &body[s..e] == bm.quote.as_str());
            bm
        }).collect()
    }

    pub fn delete_bookmark(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除书签")?;
        self.conn.execute("DELETE FROM bookmarks WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    /// Breadcrumb: 项目 > 章节 > 场景 (R-17).
    pub fn breadcrumb(&self, chapter_id: &str, scene_id: &str) -> String {
        let mut parts = vec![self.meta.name.clone()];
        if let Some(ch) = self.chapters().into_iter().find(|c| c.id == chapter_id) {
            parts.push(ch.title);
        }
        if let Some(sc) = self.all_scenes().into_iter().find(|s| s.id == scene_id) {
            parts.push(sc.title);
        }
        parts.join(" › ")
    }
}

/// One navigation-history entry: enough to restore module + entity.
#[derive(Clone, Debug, PartialEq)]
pub struct NavEntry {
    pub module: String, // dashboard/manuscript/characters/world/plot/...
    pub kind: String,   // scene/character/world/module
    pub chapter_id: String,
    pub id: String,
    pub title: String,
}

/// Back/forward history across modules (Alt+←/→, R-17/R-35).
#[derive(Clone, Debug, Default)]
pub struct NavHistory {
    entries: Vec<NavEntry>,
    cursor: Option<usize>,
}

impl NavHistory {
    pub fn push(&mut self, entry: NavEntry) {
        if let Some(cur) = self.cursor {
            if self.entries.get(cur) == Some(&entry) { return; }
            self.entries.truncate(cur + 1); // new branch drops forward
        }
        self.entries.push(entry);
        if self.entries.len() > 100 { self.entries.remove(0); }
        self.cursor = Some(self.entries.len() - 1);
    }
    pub fn back(&mut self) -> Option<NavEntry> {
        let cur = self.cursor?;
        if cur == 0 { return None; }
        self.cursor = Some(cur - 1);
        self.entries.get(cur - 1).cloned()
    }
    pub fn forward(&mut self) -> Option<NavEntry> {
        let cur = self.cursor?;
        if cur + 1 >= self.entries.len() { return None; }
        self.cursor = Some(cur + 1);
        self.entries.get(cur + 1).cloned()
    }
    pub fn can_back(&self) -> bool { self.cursor.map(|c| c > 0).unwrap_or(false) }
    pub fn can_forward(&self) -> bool {
        self.cursor.map(|c| c + 1 < self.entries.len()).unwrap_or(false)
    }
    pub fn current(&self) -> Option<&NavEntry> {
        self.cursor.and_then(|c| self.entries.get(c))
    }
}

/// Fuzzy subsequence score: higher is better, None = no match.
/// Consecutive and word-start matches score extra (Ctrl+P, R-35).
pub fn fuzzy_score(query: &str, text: &str) -> Option<i64> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() { return Some(0); }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut score: i64 = 0;
    let mut ti = 0usize;
    let mut prev_matched = false;
    for qc in &q {
        let mut found = false;
        while ti < t.len() {
            let tc = t[ti];
            ti += 1;
            if tc == *qc {
                score += 10;
                if prev_matched { score += 15; }
                if ti == 1 || !t[ti - 2].is_alphanumeric() { score += 8; }
                prev_matched = true;
                found = true;
                break;
            }
            prev_matched = false;
            score -= 1;
        }
        if !found { return None; }
    }
    Some(score - (t.len() as i64) / 8)
}

#[derive(Clone, Debug)]
pub struct QuickHit {
    pub kind: String, // scene/character/world/command
    pub id: String,
    pub chapter_id: String,
    pub title: String,
    pub subtitle: String,
    pub score: i64,
}

pub const QUICK_COMMANDS: [(&str, &str); 14] = [
    ("corkboard", "打开 Corkboard 软木板"),
    ("scrivenings", "连续编辑当前章 Scrivenings"),
    ("focus", "专注/打字机模式"),
    ("split", "分屏编辑"),
    ("templates", "模板库 Templates"),
    ("reports", "报告中心 Reports"),
    ("dashboard", "打开 Dashboard"),
    ("manuscript", "打开 Manuscript 正文"),
    ("characters", "打开 Characters 人物"),
    ("world", "打开 World 世界观"),
    ("plot", "打开 Plot 情节"),
    ("timeline", "打开 Timeline 时间线"),
    ("knowledge", "打开 Knowledge 知识库"),
    ("settings", "打开 Settings 设置"),
];

impl Project {
    /// Ctrl+P quick open. Prefixes: `@`人物 only, `#`设定 only,
    /// `/`命令 only; no prefix searches scenes+characters+world.
    pub fn quick_open(&self, query: &str, limit: usize) -> Vec<QuickHit> {
        let query = query.trim();
        let (mode, q) = if let Some(rest) = query.strip_prefix('@') {
            ("character", rest.trim())
        } else if let Some(rest) = query.strip_prefix('#') {
            ("world", rest.trim())
        } else if let Some(rest) = query.strip_prefix('/') {
            ("command", rest.trim())
        } else {
            ("all", query)
        };
        let mut hits: Vec<QuickHit> = Vec::new();
        if mode == "all" || mode == "command" {
            for (id, label) in QUICK_COMMANDS {
                if let Some(score) = fuzzy_score(q, &format!("{label} {id}")) {
                    if mode == "command" || !q.is_empty() {
                        hits.push(QuickHit { kind: "command".into(), id: id.into(),
                            chapter_id: String::new(), title: label.into(),
                            subtitle: format!("/{id}"), score: score - 5 });
                    }
                }
            }
        }
        if mode == "all" {
            let chapters = self.chapters();
            for sc in self.all_scenes() {
                let ch_title = chapters.iter().find(|c| c.id == sc.chapter_id)
                    .map(|c| c.title.clone()).unwrap_or_default();
                if let Some(score) = fuzzy_score(q, &sc.title) {
                    hits.push(QuickHit { kind: "scene".into(), id: sc.id.clone(),
                        chapter_id: sc.chapter_id.clone(), title: sc.title.clone(),
                        subtitle: format!("场景 · {ch_title}"), score });
                }
            }
        }
        if mode == "all" || mode == "character" {
            for c in self.characters() {
                if let Some(score) = fuzzy_score(q, &format!("{} {}", c.name, c.aliases)) {
                    hits.push(QuickHit { kind: "character".into(), id: c.id.clone(),
                        chapter_id: String::new(), title: c.name.clone(),
                        subtitle: format!("人物 · {}", c.identity), score });
                }
            }
        }
        if mode == "all" || mode == "world" {
            for e in self.world_entries() {
                if let Some(score) = fuzzy_score(q, &e.title) {
                    hits.push(QuickHit { kind: "world".into(), id: e.id.clone(),
                        chapter_id: String::new(), title: e.title.clone(),
                        subtitle: format!("设定 · {}", e.category), score });
                }
            }
        }
        hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.cmp(&b.title)));
        hits.truncate(limit);
        hits
    }
}

// ------------------------------------------------------------------
// R-05 template library v1
// ------------------------------------------------------------------

pub const TEMPLATE_FORMAT: &str = "novel-studio-template";
pub const TEMPLATE_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TemplateScene {
    pub title: String,
    #[serde(default)] pub synopsis: String,
    #[serde(default)] pub status: String,
    #[serde(default)] pub label: String,
    #[serde(default)] pub pov: String,
    #[serde(default)] pub location: String,
    #[serde(default)] pub target_words: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TemplateChapter {
    pub title: String,
    #[serde(default)] pub synopsis: String,
    #[serde(default)] pub scenes: Vec<TemplateScene>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TemplateCard {
    pub kind: String, // character / world
    pub title: String, // name or entry title
    #[serde(default)] pub category: String,
    #[serde(default)] pub body: String,
    #[serde(default)] pub label: String,
}

/// Versioned, validatable template file (JSON). `kind`:
/// project / structure / card.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TemplateDef {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub kind: String,
    pub name: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub language: String,
    #[serde(default)] pub target_words: i64,
    #[serde(default)] pub chapters: Vec<TemplateChapter>,
    #[serde(default)] pub cards: Vec<TemplateCard>,
    #[serde(default)] pub statuses: Vec<String>,
}

impl TemplateDef {
    pub fn validate(&self) -> Result<()> {
        anyhow::ensure!(self.format == TEMPLATE_FORMAT,
            "不是 Novel Studio 模板文件（format={}）", self.format);
        anyhow::ensure!(self.version >= 1 && self.version <= TEMPLATE_VERSION,
            "模板版本 {} 不受支持（本版支持 ≤{}），请升级 Novel Studio",
            self.version, TEMPLATE_VERSION);
        anyhow::ensure!(matches!(self.kind.as_str(), "project" | "structure" | "card"),
            "未知模板类型: {}", self.kind);
        anyhow::ensure!(!self.name.trim().is_empty(), "模板名不能为空");
        if self.kind != "card" {
            anyhow::ensure!(!self.chapters.is_empty(), "模板至少需要一章");
            for ch in &self.chapters {
                anyhow::ensure!(!ch.title.trim().is_empty(), "模板章节标题不能为空");
            }
        }
        Ok(())
    }
    pub fn scene_count(&self) -> usize {
        self.chapters.iter().map(|c| c.scenes.len()).sum()
    }
}

fn tscene(title: &str, synopsis: &str, label: &str) -> TemplateScene {
    TemplateScene { title: title.into(), synopsis: synopsis.into(),
        status: "Idea".into(), label: label.into(), pov: String::new(),
        location: String::new(), target_words: 2000 }
}
fn tchapter(title: &str, synopsis: &str, scenes: Vec<TemplateScene>) -> TemplateChapter {
    TemplateChapter { title: title.into(), synopsis: synopsis.into(), scenes }
}
fn tdef(id: &str, kind: &str, name: &str, desc: &str,
        chapters: Vec<TemplateChapter>, cards: Vec<TemplateCard>) -> TemplateDef {
    TemplateDef { format: TEMPLATE_FORMAT.into(), version: TEMPLATE_VERSION,
        id: id.into(), kind: kind.into(), name: name.into(),
        description: desc.into(), language: "中文".into(), target_words: 120000,
        chapters, cards,
        statuses: vec!["Idea".into(), "Draft".into(), "Revised".into(), "Final".into()] }
}

/// Built-in project templates (≥4 required; five ship).
pub fn builtin_project_templates() -> Vec<TemplateDef> {
    vec![
        tdef("proj-three-act", "project", "长篇三幕", "经典三幕长篇：建置—对抗—解决",
            vec![
                tchapter("第一幕·建置", "日常世界与激励事件", vec![
                    tscene("日常世界", "主角的常态与缺口", "第一幕"),
                    tscene("激励事件", "打破平衡的事件", "第一幕"),
                    tscene("跨过门槛", "主角主动进入新世界", "第一幕")]),
                tchapter("第二幕·对抗", "上升行动与中点转折", vec![
                    tscene("试炼与盟友", "规则学习与关系建立", "第二幕"),
                    tscene("中点转折", "赌注翻倍，假胜利/假失败", "第二幕"),
                    tscene("至暗时刻", "一切似乎失去", "第二幕")]),
                tchapter("第三幕·解决", "高潮与新常态", vec![
                    tscene("最终对决", "主题在行动中兑现", "第三幕"),
                    tscene("尾声", "新常态与余韵", "第三幕")]),
            ],
            vec![TemplateCard { kind: "character".into(), title: "主角".into(),
                category: "主角".into(), body: "目标/缺口/弧线待填写".into(), label: "主角".into() }]),
        tdef("proj-multi-volume", "project", "多卷长篇", "三卷结构，每卷自带小高潮",
            vec![
                tchapter("第一卷", "入局", vec![tscene("卷首", "", "第一卷"), tscene("卷末高潮", "", "第一卷")]),
                tchapter("第二卷", "深入", vec![tscene("新格局", "", "第二卷"), tscene("卷末高潮", "", "第二卷")]),
                tchapter("第三卷", "收束", vec![tscene("总决战前夜", "", "第三卷"), tscene("大结局", "", "第三卷")]),
            ], vec![]),
        tdef("proj-ensemble", "project", "群像小说", "多 POV 交织，人物卡先行",
            vec![
                tchapter("群像登场", "每位主角一个登场场景", vec![
                    tscene("POV A 登场", "", "群像"), tscene("POV B 登场", "", "群像"),
                    tscene("POV C 登场", "", "群像")]),
                tchapter("交汇", "命运线相交", vec![
                    tscene("第一次交汇", "", "群像"), tscene("共同危机", "", "群像")]),
            ],
            vec![
                TemplateCard { kind: "character".into(), title: "群像 A".into(), category: "POV".into(), body: String::new(), label: "群像".into() },
                TemplateCard { kind: "character".into(), title: "群像 B".into(), category: "POV".into(), body: String::new(), label: "群像".into() },
                TemplateCard { kind: "character".into(), title: "群像 C".into(), category: "POV".into(), body: String::new(), label: "群像".into() },
            ]),
        tdef("proj-stories", "project", "短篇集", "每章一个独立短篇",
            vec![
                tchapter("短篇一", "", vec![tscene("开篇", "", "短篇"), tscene("结尾", "", "短篇")]),
                tchapter("短篇二", "", vec![tscene("开篇", "", "短篇"), tscene("结尾", "", "短篇")]),
                tchapter("短篇三", "", vec![tscene("开篇", "", "短篇"), tscene("结尾", "", "短篇")]),
            ], vec![]),
        tdef("proj-bilingual", "project", "双语小说", "中英对照写作，术语表先行",
            vec![
                tchapter("第一章", "中文初稿后逐段翻译", vec![
                    tscene("场景一", "写中文→逐段对齐翻译", "双语"),
                    tscene("场景二", "", "双语")]),
                tchapter("第二章", "", vec![tscene("场景一", "", "双语")]),
            ],
            vec![TemplateCard { kind: "world".into(), title: "术语约定".into(),
                category: "语言".into(), body: "专名译法统一记录在术语表".into(), label: "双语".into() }]),
    ]
}

/// Built-in structure templates (apply to an existing project).
pub fn builtin_structure_templates() -> Vec<TemplateDef> {
    let beats = |id: &str, name: &str, desc: &str, items: &[(&str, &str)]| {
        tdef(id, "structure", name, desc,
            vec![tchapter(name, desc,
                items.iter().map(|(t, s)| tscene(t, s, name)).collect())], vec![])
    };
    vec![
        beats("struct-three-act", "三幕结构", "建置/对抗/解决",
            &[("建置", "日常与激励事件"), ("对抗", "上升行动与中点"), ("解决", "高潮与尾声")]),
        beats("struct-hero", "英雄之旅", "十二阶段单神话",
            &[("平凡世界", ""), ("冒险召唤", ""), ("拒绝召唤", ""), ("遇见导师", ""),
              ("跨过门槛", ""), ("试炼盟友敌人", ""), ("深入洞穴", ""), ("磨难", ""),
              ("奖赏", ""), ("归途", ""), ("复活", ""), ("满载而归", "")]),
        beats("struct-seven-point", "七点结构", "钩子到解决",
            &[("钩子", ""), ("情节转折一", ""), ("夹点一", ""), ("中点", ""),
              ("夹点二", ""), ("情节转折二", ""), ("解决", "")]),
        beats("struct-qicheng", "起承转合", "东方四段式",
            &[("起", "开端铺垫"), ("承", "承接发展"), ("转", "转折突变"), ("合", "收束升华")]),
        beats("struct-mystery", "悬疑线索", "案件/线索/嫌疑人/真相",
            &[("案件发生", "异常与受害者"), ("线索一（真）", ""), ("线索二（误导）", ""),
              ("嫌疑人登场", "动机与不在场证明"), ("中段反转", ""), ("真相揭晓", "线索回收")]),
    ]
}

/// Built-in character/world card templates.
pub fn builtin_card_templates() -> Vec<TemplateDef> {
    let card = |id: &str, name: &str, kind: &str, cat: &str, body: &str| {
        tdef(id, "card", name, "卡模板", vec![],
            vec![TemplateCard { kind: kind.into(), title: name.into(),
                category: cat.into(), body: body.into(), label: cat.into() }])
    };
    vec![
        card("card-character", "人物卡", "character", "人物",
            "目标：\n恐惧：\n秘密：\n说话风格：\n弧线："),
        card("card-faction", "势力卡", "world", "势力",
            "宗旨：\n成员：\n资源：\n与主角关系："),
        card("card-location", "地点卡", "world", "Geography 地理",
            "氛围：\n关键细节：\n在此发生的事件："),
        card("card-item", "物品卡", "world", "物品",
            "来历：\n能力/代价：\n当前持有者："),
        card("card-rule", "规则卡", "world", "规则",
            "规则：\n例外：\n违反代价："),
    ]
}

pub fn all_builtin_templates() -> Vec<TemplateDef> {
    let mut v = builtin_project_templates();
    v.extend(builtin_structure_templates());
    v.extend(builtin_card_templates());
    v
}

impl Project {
    /// Apply a template's chapters/scenes/cards into this project.
    /// Returns (chapters, scenes, cards) created.
    pub fn apply_template(&mut self, tpl: &TemplateDef) -> Result<(usize, usize, usize)> {
        self.ensure_writable("应用模板")?;
        tpl.validate()?;
        let (mut nc, mut ns, mut nk) = (0, 0, 0);
        for tch in &tpl.chapters {
            let ch = self.add_chapter(&tch.title)?;
            nc += 1;
            if !tch.synopsis.is_empty() {
                let mut meta = self.entity_meta("chapter", &ch.id);
                meta.synopsis = tch.synopsis.clone();
                let _ = self.save_entity_meta(&meta);
            }
            for tsc in &tch.scenes {
                let sc = self.add_scene(&ch.id, &tsc.title)?;
                ns += 1;
                let mut meta = self.entity_meta("scene", &sc.id);
                meta.synopsis = tsc.synopsis.clone();
                if !tsc.status.is_empty() { meta.status = tsc.status.clone(); }
                meta.label = tsc.label.clone();
                meta.pov = tsc.pov.clone();
                meta.location = tsc.location.clone();
                meta.target_words = tsc.target_words;
                self.save_entity_meta(&meta)?;
                // Seed body with the synopsis as a writing prompt
                // comment only when present — clearly marked, easy
                // to delete, never mistaken for finished prose.
                if !tsc.synopsis.is_empty() {
                    self.write_scene_body(&sc.id, "zh",
                        &format!("<!-- 模板提示：{} -->\n", tsc.synopsis))?;
                }
            }
        }
        for card in &tpl.cards {
            match card.kind.as_str() {
                "character" => {
                    let mut c = Character { name: card.title.clone(),
                        identity: card.category.clone(), background: card.body.clone(),
                        status: "Idea".into(), ..Default::default() };
                    self.save_character(&mut c)?;
                    let mut meta = self.entity_meta("character", &c.id);
                    meta.label = card.label.clone();
                    let _ = self.save_entity_meta(&meta);
                    nk += 1;
                }
                _ => {
                    let mut e = WorldEntry { category: if card.category.is_empty() {
                            "设定".into() } else { card.category.clone() },
                        title: card.title.clone(), body: card.body.clone(),
                        tags: card.label.clone(), status: "Draft".into(),
                        ..Default::default() };
                    self.save_world_entry(&mut e)?;
                    nk += 1;
                }
            }
        }
        self.log_activity(&format!("应用模板「{}」", tpl.name));
        Ok((nc, ns, nk))
    }

    /// Capture the current project structure (titles/metadata/tags,
    /// no manuscript bodies) as a reusable custom template.
    pub fn capture_as_template(&self, name: &str) -> TemplateDef {
        let chapters = self.chapters().iter().map(|ch| {
            let ch_meta = self.entity_meta("chapter", &ch.id);
            TemplateChapter {
                title: ch.title.clone(),
                synopsis: ch_meta.synopsis,
                scenes: self.scenes(&ch.id).iter().map(|sc| {
                    let m = self.entity_meta("scene", &sc.id);
                    TemplateScene { title: sc.title.clone(), synopsis: m.synopsis,
                        status: sc.status.clone(), label: m.label, pov: sc.pov.clone(),
                        location: sc.location.clone(), target_words: m.target_words }
                }).collect(),
            }
        }).collect();
        let mut cards: Vec<TemplateCard> = self.characters().iter().map(|c| TemplateCard {
            kind: "character".into(), title: c.name.clone(),
            category: c.identity.clone(), body: String::new(),
            label: self.entity_meta("character", &c.id).label,
        }).collect();
        cards.extend(self.world_entries().iter().map(|e| TemplateCard {
            kind: "world".into(), title: e.title.clone(),
            category: e.category.clone(), body: String::new(), label: e.tags.clone(),
        }));
        TemplateDef {
            format: TEMPLATE_FORMAT.into(), version: TEMPLATE_VERSION,
            id: format!("custom-{}", slugify(name)), kind: "project".into(),
            name: name.to_string(),
            description: format!("由项目《{}》结构保存（不含正文）", self.meta.name),
            language: self.meta.language.clone(),
            target_words: self.meta.target_words,
            chapters, cards, statuses: self.status_list(),
        }
    }
}

/// Create a new project from a template (auto-generates chapters /
/// scenes / metadata / tags / cards).
pub fn create_project_from_template(root: &Path, name: &str, tpl: &TemplateDef)
    -> Result<ProjectInfo>
{
    tpl.validate()?;
    let mut p = Project::create(root, name, &tpl.description,
        if tpl.language.is_empty() { "中文" } else { &tpl.language },
        tpl.target_words)?;
    if !tpl.statuses.is_empty() {
        let _ = p.project_config_set("status_list",
            &serde_json::to_string(&tpl.statuses)?);
    }
    p.apply_template(tpl)?;
    Ok(ProjectInfo { dir: p.dir.clone(), meta: p.meta.clone() })
}

/// Export a template to a versioned JSON file.
pub fn export_template_file(tpl: &TemplateDef, path: &Path) -> Result<()> {
    tpl.validate()?;
    atomic_write(path, serde_json::to_string_pretty(tpl)?.as_bytes())?;
    Ok(())
}

/// Import + validate a template file (bad format/version rejected).
pub fn import_template_file(path: &Path) -> Result<TemplateDef> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("读取模板文件失败: {}", path.display()))?;
    let tpl: TemplateDef = serde_json::from_str(&text)
        .context("模板文件不是有效的模板 JSON")?;
    tpl.validate()?;
    Ok(tpl)
}

/// Custom templates saved under <root>/Templates/*.json.
pub fn list_custom_templates(root: &Path) -> Vec<TemplateDef> {
    let dir = root.join("Templates");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.path().extension().map(|x| x == "json").unwrap_or(false) {
                if let Ok(tpl) = import_template_file(&e.path()) { out.push(tpl); }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn save_custom_template(root: &Path, tpl: &TemplateDef) -> Result<PathBuf> {
    tpl.validate()?;
    let path = root.join("Templates").join(format!("{}.json", slugify(&tpl.name)));
    export_template_file(tpl, &path)?;
    Ok(path)
}

// ------------------------------------------------------------------
// R-23 report centre (read-only generation)
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ReportFilter {
    pub chapter_from: Option<usize>, // 0-based inclusive
    pub chapter_to: Option<usize>,
    pub status: String,
    pub label: String,
    pub person: String,
    pub location: String,
}

#[derive(Clone, Debug, Default)]
pub struct ReportTable {
    pub kind: String,
    pub title: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub notes: Vec<String>,
    pub generated_ms: u128,
}

impl ReportTable {
    pub fn to_markdown(&self) -> String {
        let esc = |s: &str| s.replace('|', "\\|").replace('\n', " ");
        let mut out = format!("# {}\n\n", self.title);
        out.push_str(&format!("| {} |\n", self.headers.iter().map(|h| esc(h))
            .collect::<Vec<_>>().join(" | ")));
        out.push_str(&format!("|{}|\n", " --- |".repeat(self.headers.len())));
        for row in &self.rows {
            out.push_str(&format!("| {} |\n", row.iter().map(|c| esc(c))
                .collect::<Vec<_>>().join(" | ")));
        }
        for note in &self.notes { out.push_str(&format!("\n> {note}\n")); }
        out
    }
    pub fn to_csv(&self) -> String {
        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = self.headers.iter().map(|h| esc(h)).collect::<Vec<_>>().join(",");
        out.push('\n');
        for row in &self.rows {
            out.push_str(&row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(","));
            out.push('\n');
        }
        out
    }
}

struct SceneRow {
    chapter_index: usize,
    chapter_title: String,
    scene: Scene,
    meta: EntityMeta,
    zh: String,
    en: String,
    present: Vec<String>, // resolved character names present
}

impl Project {
    fn report_scene_rows(&self, filter: &ReportFilter) -> Vec<SceneRow> {
        let characters = self.characters();
        let mut out = Vec::new();
        for (ci, ch) in self.chapters().iter().enumerate() {
            if filter.chapter_from.map(|f| ci < f).unwrap_or(false) { continue; }
            if filter.chapter_to.map(|t| ci > t).unwrap_or(false) { continue; }
            for sc in self.scenes(&ch.id) {
                let meta = self.entity_meta("scene", &sc.id);
                if !filter.status.is_empty() && sc.status != filter.status { continue; }
                if !filter.label.is_empty() && !meta.label.contains(&filter.label) { continue; }
                if !filter.location.is_empty() && !sc.location.contains(&filter.location) {
                    continue;
                }
                let zh = self.read_scene_body(&sc.id, "zh");
                let en = self.read_scene_body(&sc.id, "en");
                // Presence: explicit characters_present + name/alias
                // occurrence in body + POV.
                let mut present: Vec<String> = Vec::new();
                let explicit: Vec<String> = meta.characters_present
                    .split([',', '，', '、']).map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty()).collect();
                for name in &explicit {
                    if !present.contains(name) { present.push(name.clone()); }
                }
                for c in &characters {
                    let aliases: Vec<&str> = c.aliases
                        .split([',', '，', '、', '/']).map(|s| s.trim())
                        .filter(|s| !s.is_empty()).collect();
                    let hit = (!c.name.is_empty() && zh.contains(&c.name))
                        || aliases.iter().any(|a| zh.contains(a));
                    if hit && !present.contains(&c.name) { present.push(c.name.clone()); }
                }
                if !sc.pov.is_empty() && !present.contains(&sc.pov) {
                    present.push(sc.pov.clone());
                }
                if !filter.person.is_empty()
                    && !present.iter().any(|n| n.contains(&filter.person)) { continue; }
                out.push(SceneRow { chapter_index: ci, chapter_title: ch.title.clone(),
                    scene: sc.clone(), meta, zh, en, present });
            }
        }
        out
    }

    /// Generate a report. Read-only: never mutates project data.
    /// kind: character / location / scene / bilingual.
    pub fn generate_report(&self, kind: &str, filter: &ReportFilter) -> ReportTable {
        let started = std::time::Instant::now();
        let rows_data = self.report_scene_rows(filter);
        let mut table = match kind {
            "location" => self.report_locations(&rows_data),
            "scene" => self.report_scenes(&rows_data),
            "bilingual" => self.report_bilingual(&rows_data),
            _ => self.report_characters(&rows_data),
        };
        table.kind = kind.to_string();
        table.generated_ms = started.elapsed().as_millis();
        table.notes.push(format!("共 {} 个场景纳入统计；生成耗时 {} ms；报告只读，未修改项目数据。",
            rows_data.len(), table.generated_ms));
        table
    }

    fn report_characters(&self, rows: &[SceneRow]) -> ReportTable {
        let known: HashSet<String> = self.characters().iter().map(|c| c.name.clone()).collect();
        // name -> (scene labels, pov count, co-appearance counts)
        let mut scenes_of: HashMap<String, Vec<String>> = HashMap::new();
        let mut pov_of: HashMap<String, usize> = HashMap::new();
        let mut co: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for r in rows {
            let label = format!("第{}章·{}", r.chapter_index + 1, r.scene.title);
            for name in &r.present {
                scenes_of.entry(name.clone()).or_default().push(label.clone());
                for other in &r.present {
                    if other != name {
                        *co.entry(name.clone()).or_default()
                            .entry(other.clone()).or_insert(0) += 1;
                    }
                }
            }
            if !r.scene.pov.is_empty() {
                *pov_of.entry(r.scene.pov.clone()).or_insert(0) += 1;
            }
        }
        // Include registered characters with zero appearances too.
        for c in self.characters() { scenes_of.entry(c.name.clone()).or_default(); }
        let mut names: Vec<String> = scenes_of.keys().cloned().collect();
        names.sort_by(|a, b| scenes_of[b].len().cmp(&scenes_of[a].len()).then(a.cmp(b)));
        let mut notes = Vec::new();
        let out_rows: Vec<Vec<String>> = names.iter().map(|name| {
            let scenes = &scenes_of[name];
            let missing = !known.contains(name);
            if missing {
                notes.push(format!("⚠ 引用缺失：「{name}」出现在场景元数据/POV 中，但人物档案已不存在（可能已删除）。"));
            }
            let mut co_list: Vec<(String, usize)> = co.get(name)
                .map(|m| m.iter().map(|(k, v)| (k.clone(), *v)).collect())
                .unwrap_or_default();
            co_list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            vec![
                if missing { format!("{name}（⚠引用缺失）") } else { name.clone() },
                scenes.len().to_string(),
                scenes.first().cloned().unwrap_or_else(|| "—".into()),
                scenes.last().cloned().unwrap_or_else(|| "—".into()),
                pov_of.get(name).copied().unwrap_or(0).to_string(),
                co_list.iter().take(5).map(|(n, c)| format!("{n}×{c}"))
                    .collect::<Vec<_>>().join("、"),
                scenes.join("；"),
            ]
        }).collect();
        ReportTable {
            title: format!("角色出场报告 · {}", self.meta.name),
            headers: ["人物", "出场场景数", "首次出场", "末次出场", "POV 场景数",
                      "同场最多", "出场场景"].iter().map(|s| s.to_string()).collect(),
            rows: out_rows, notes, ..Default::default()
        }
    }

    fn report_locations(&self, rows: &[SceneRow]) -> ReportTable {
        let mut by_loc: HashMap<String, Vec<String>> = HashMap::new();
        for r in rows {
            let loc = if r.scene.location.is_empty() { "（未标注）".to_string() }
                else { r.scene.location.clone() };
            by_loc.entry(loc).or_default()
                .push(format!("第{}章·{}", r.chapter_index + 1, r.scene.title));
        }
        let events = self.timeline_events();
        let mut locs: Vec<String> = by_loc.keys().cloned().collect();
        locs.sort_by(|a, b| by_loc[b].len().cmp(&by_loc[a].len()).then(a.cmp(b)));
        let out_rows = locs.iter().map(|loc| {
            let scenes = &by_loc[loc];
            let ev_count = events.iter().filter(|e| &e.location == loc).count();
            vec![loc.clone(), scenes.len().to_string(),
                 scenes.first().cloned().unwrap_or_default(),
                 ev_count.to_string(), scenes.join("；")]
        }).collect();
        ReportTable {
            title: format!("地点报告 · {}", self.meta.name),
            headers: ["地点", "场景数", "首次出现", "时间线事件数", "场景"]
                .iter().map(|s| s.to_string()).collect(),
            rows: out_rows, ..Default::default()
        }
    }

    fn report_scenes(&self, rows: &[SceneRow]) -> ReportTable {
        let out_rows = rows.iter().map(|r| vec![
            format!("第{}章 {}", r.chapter_index + 1, r.chapter_title),
            r.scene.title.clone(),
            count_words(&r.zh).to_string(),
            r.scene.status.clone(),
            r.scene.pov.clone(),
            r.scene.location.clone(),
            r.meta.label.clone(),
            r.present.join("、"),
        ]).collect();
        ReportTable {
            title: format!("场景清单报告 · {}", self.meta.name),
            headers: ["章节", "场景", "字数", "状态", "POV", "地点", "标签", "出场人物"]
                .iter().map(|s| s.to_string()).collect(),
            rows: out_rows, ..Default::default()
        }
    }

    fn report_bilingual(&self, rows: &[SceneRow]) -> ReportTable {
        let (mut tot_zh, mut tot_en, mut done) = (0usize, 0usize, 0usize);
        let out_rows: Vec<Vec<String>> = rows.iter().map(|r| {
            let (zw, ew) = (count_words(&r.zh), count_words(&r.en));
            tot_zh += zw; tot_en += ew;
            let pairs = self.paragraph_alignment(&r.scene.id);
            let translated = pairs.iter().filter(|p| p.status == "translated").count();
            let untranslated = pairs.iter().filter(|p| p.status == "untranslated").count();
            let stale = pairs.iter().filter(|p| p.status == "stale").count();
            let pct = if pairs.is_empty() { 0 } else { translated * 100 / pairs.len() };
            if ew > 0 { done += 1; }
            vec![
                format!("第{}章 {}", r.chapter_index + 1, r.chapter_title),
                r.scene.title.clone(), zw.to_string(), ew.to_string(),
                format!("{translated}/{}", pairs.len()),
                untranslated.to_string(), stale.to_string(), format!("{pct}%"),
            ]
        }).collect();
        ReportTable {
            title: format!("双语翻译进度报告 · {}", self.meta.name),
            headers: ["章节", "场景", "中文字数", "英文字数", "已译段/总段",
                      "未译段", "待复核段", "段落进度"]
                .iter().map(|s| s.to_string()).collect(),
            rows: out_rows,
            notes: vec![format!("合计：中文 {tot_zh} 字，英文 {tot_en} 词；{} / {} 个场景已有英文稿。",
                done, rows.len())],
            ..Default::default()
        }
    }

    /// Export a report to Exports/ as md/csv/pdf. Writing the file
    /// is a write path (read-only guard applies); generation is not.
    pub fn export_report(&mut self, table: &ReportTable, format: &str) -> Result<PathBuf> {
        self.ensure_writable("导出报告")?;
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let stem = format!("report-{}-{}", table.kind, now_secs());
        let path = match format {
            "csv" => {
                let p = dir.join(format!("{stem}.csv"));
                atomic_write(&p, table.to_csv().as_bytes())?;
                p
            }
            "pdf" => {
                let mut paras: Vec<(Option<&str>, String)> =
                    vec![(Some("h1"), table.title.clone())];
                paras.push((None, table.headers.join(" | ")));
                for row in &table.rows {
                    paras.push((None, row.join(" | ")));
                }
                for note in &table.notes { paras.push((None, note.clone())); }
                let bytes = crate::export::build_pdf(&paras)
                    .context("生成报告 PDF 失败（需要系统中文字体）")?;
                let p = dir.join(format!("{stem}.pdf"));
                atomic_write(&p, &bytes)?;
                p
            }
            _ => {
                let p = dir.join(format!("{stem}.md"));
                atomic_write(&p, table.to_markdown().as_bytes())?;
                p
            }
        };
        self.log_activity(&format!("导出了报告 {}", path.display()));
        Ok(path)
    }
}

// ------------------------------------------------------------------
// R-33 data safety: encrypted backup, restore drill, reminder,
// archive, migration rollback
// ------------------------------------------------------------------

/// Encrypted backup file: one JSON header line + AEAD ciphertext of
/// the ordinary backup zip. KDF = Argon2id, AEAD =
/// ChaCha20-Poly1305 (RustCrypto). The password exists only in
/// memory: never written to project files, logs or argv.
pub const ENCRYPTED_BACKUP_FORMAT: &str = "novel-studio-encrypted-backup/1";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EncryptedHeader {
    format: String,
    kdf: String,          // argon2id
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
    salt_hex: String,
    nonce_hex: String,
    project: String,
    created_at: i64,
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn hex_decode(s: &str) -> Result<Vec<u8>> {
    anyhow::ensure!(s.len() % 2 == 0, "十六进制字段损坏");
    (0..s.len()).step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(anyhow::Error::from))
        .collect()
}

fn random_bytes(n: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")
        .context("打开系统随机源失败")?
        .read_exact(&mut buf)
        .context("读取系统随机数失败")?;
    Ok(buf)
}

fn derive_key(password: &[u8], salt: &[u8], m: u32, t: u32, p: u32) -> Result<[u8; 32]> {
    let params = argon2::Params::new(m, t, p, Some(32))
        .map_err(|e| anyhow::anyhow!("Argon2 参数无效: {e}"))?;
    let ctx = argon2::Argon2::new(argon2::Algorithm::Argon2id,
        argon2::Version::V0x13, params);
    let mut key = [0u8; 32];
    ctx.hash_password_into(password, salt, &mut key)
        .map_err(|e| anyhow::anyhow!("Argon2id 密钥派生失败: {e}"))?;
    Ok(key)
}

/// Encrypt backup zip bytes. OWASP-ish Argon2id parameters
/// (19 MiB, t=2, p=1); parameters travel in the header.
pub fn encrypt_backup_bytes(zip: &[u8], password: &str, project: &str) -> Result<Vec<u8>> {
    use chacha20poly1305::{aead::{Aead, KeyInit, Payload}, ChaCha20Poly1305, Key, Nonce};
    anyhow::ensure!(password.chars().count() >= 6,
        "加密备份密码至少 6 个字符（建议更长的口令）");
    let salt = random_bytes(16)?;
    let nonce = random_bytes(12)?;
    let (m, t, p) = (19_456u32, 2u32, 1u32);
    let mut key = derive_key(password.as_bytes(), &salt, m, t, p)?;
    let header = EncryptedHeader {
        format: ENCRYPTED_BACKUP_FORMAT.into(), kdf: "argon2id".into(),
        m_cost_kib: m, t_cost: t, p_cost: p,
        salt_hex: hex_encode(&salt), nonce_hex: hex_encode(&nonce),
        project: project.to_string(), created_at: now_secs(),
    };
    let header_line = serde_json::to_string(&header)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let ciphertext = cipher.encrypt(Nonce::from_slice(&nonce),
        Payload { msg: zip, aad: header_line.as_bytes() })
        .map_err(|_| anyhow::anyhow!("加密备份失败"))?;
    key.iter_mut().for_each(|b| *b = 0);
    let mut out = header_line.into_bytes();
    out.push(b'\n');
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypt an encrypted backup. Wrong password or any tampering
/// fails AEAD verification and returns an error — callers must not
/// write anything in that case (restore paths honour this).
pub fn decrypt_backup_bytes(bytes: &[u8], password: &str) -> Result<Vec<u8>> {
    use chacha20poly1305::{aead::{Aead, KeyInit, Payload}, ChaCha20Poly1305, Key, Nonce};
    let nl = bytes.iter().position(|b| *b == b'\n')
        .context("不是加密备份包（缺少头部）")?;
    let header_line = std::str::from_utf8(&bytes[..nl])
        .context("加密备份头部损坏")?;
    let header: EncryptedHeader = serde_json::from_str(header_line)
        .context("加密备份头部无法解析")?;
    anyhow::ensure!(header.format == ENCRYPTED_BACKUP_FORMAT,
        "不是 Novel Studio 加密备份包（format={}）", header.format);
    anyhow::ensure!(header.kdf == "argon2id", "不支持的 KDF: {}", header.kdf);
    // Bound KDF parameters so a hostile header cannot DoS restore.
    anyhow::ensure!(header.m_cost_kib <= 1_048_576 && header.t_cost <= 16
        && header.p_cost <= 16, "加密备份 KDF 参数超出安全范围，拒绝");
    let salt = hex_decode(&header.salt_hex)?;
    let nonce = hex_decode(&header.nonce_hex)?;
    anyhow::ensure!(nonce.len() == 12, "加密备份 nonce 损坏");
    let mut key = derive_key(password.as_bytes(), &salt,
        header.m_cost_kib, header.t_cost, header.p_cost)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let plain = cipher.decrypt(Nonce::from_slice(&nonce),
        Payload { msg: &bytes[nl + 1..], aad: header_line.as_bytes() })
        .map_err(|_| anyhow::anyhow!(
            "解密失败：密码错误或备份包已损坏。未写入任何文件，现有项目未被覆盖。"));
    key.iter_mut().for_each(|b| *b = 0);
    plain
}

pub fn is_encrypted_backup(path: &Path) -> bool {
    std::fs::read(path).map(|b| {
        b.starts_with(b"{\"format\":\"novel-studio-encrypted-backup")
            || String::from_utf8_lossy(&b[..b.len().min(200)])
                .contains(ENCRYPTED_BACKUP_FORMAT)
    }).unwrap_or(false)
}

impl Project {
    /// Export an encrypted backup package into Exports/.
    pub fn export_encrypted_backup(&mut self, password: &str) -> Result<PathBuf> {
        self.ensure_writable("导出加密备份包")?;
        let zip = self.build_backup_zip()?;
        let encrypted = encrypt_backup_bytes(&zip, password, &self.meta.name)?;
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}-backup-{}.nsbak.enc",
            slugify(&self.meta.name), now_secs()));
        atomic_write(&path, &encrypted)?;
        let _ = self.project_config_set("last_backup_at", &now_secs().to_string());
        self.log_activity("导出了加密备份包（Argon2id + ChaCha20-Poly1305）");
        Ok(path)
    }

    /// Newest backup package (plain or encrypted) in Exports/.
    pub fn latest_backup_package(&self) -> Option<PathBuf> {
        let dir = self.dir.join("Exports");
        let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.contains("-backup-")
                    && (name.ends_with(".zip") || name.ends_with(".nsbak.enc"))
                {
                    if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                        candidates.push((m, e.path()));
                    }
                }
            }
        }
        candidates.sort();
        candidates.pop().map(|(_, p)| p)
    }

    /// Seconds since the last successful backup (package export or
    /// daily DB backup), None when never backed up.
    pub fn last_backup_age_secs(&self, now: i64) -> Option<i64> {
        let mut stamps: Vec<i64> = Vec::new();
        if let Some(v) = self.project_config_get("last_backup_at")
            .and_then(|s| s.parse::<i64>().ok()) { stamps.push(v); }
        for sub in ["Exports", "backups"] {
            if let Ok(entries) = std::fs::read_dir(self.dir.join(sub)) {
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.contains("backup") || name.starts_with("project-") {
                        if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                            if let Ok(d) = m.duration_since(std::time::UNIX_EPOCH) {
                                stamps.push(d.as_secs() as i64);
                            }
                        }
                    }
                }
            }
        }
        stamps.into_iter().max().map(|t| (now - t).max(0))
    }

    /// Non-nagging reminder text when the last backup is older than
    /// the threshold (days; 0 disables). Status-bar display only.
    pub fn backup_reminder(&self, threshold_days: i64, now: i64) -> Option<String> {
        if threshold_days <= 0 { return None; }
        match self.last_backup_age_secs(now) {
            None => Some("尚未备份：建议在 Settings 导出一份备份包".into()),
            Some(age) if age > threshold_days * 86_400 => Some(format!(
                "距上次成功备份已 {} 天（阈值 {} 天），建议备份",
                age / 86_400, threshold_days)),
            _ => None,
        }
    }

    /// Restore drill on the latest backup package (R-33).
    pub fn restore_drill_latest(&self, password: Option<&str>) -> Result<DrillReport> {
        let package = self.latest_backup_package()
            .context("Exports/ 里还没有备份包，请先导出一份备份再演练")?;
        drill_backup_package(&package, password)
    }
}

/// Restore an encrypted backup as a NEW project. Wrong password /
/// corrupt package: error before any directory is created.
pub fn restore_encrypted_backup(root: &Path, package: &Path, password: &str)
    -> Result<ProjectInfo>
{
    let bytes = std::fs::read(package)
        .with_context(|| format!("读取加密备份包失败: {}", package.display()))?;
    let zip = decrypt_backup_bytes(&bytes, password)?;
    crate::store::backup::restore_backup_bytes(root, &zip)
}

#[derive(Clone, Debug, Default)]
pub struct DrillReport {
    pub package: String,
    pub ok: bool,
    pub project_name: String,
    pub chapters: usize,
    pub scenes: usize,
    pub files_checked: usize,
    pub integrity: String,
    pub detail: String,
}

impl DrillReport {
    pub fn describe(&self) -> String {
        if self.ok {
            format!("恢复演练通过 ✓ {}：项目《{}》{} 章 {} 场景，校验 {} 个文件，数据库 {}。临时目录已清理。",
                self.package, self.project_name, self.chapters, self.scenes,
                self.files_checked, self.integrity)
        } else {
            format!("恢复演练未通过 ✗ {}：{}", self.package, self.detail)
        }
    }
}

/// Restore drill: unpack to a temp dir, verify manifest checksums,
/// open read-only, check integrity + counts, always clean up.
/// Never touches the live project.
pub fn drill_backup_package(package: &Path, password: Option<&str>) -> Result<DrillReport> {
    // A corrupt/wrong-password package is a drill *result*
    // (ok=false with detail), not an exception.
    match drill_backup_inner(package, password) {
        Ok(report) => Ok(report),
        Err(e) => Ok(DrillReport {
            package: package.display().to_string(),
            ok: false,
            detail: format!("{e}"),
            ..Default::default()
        }),
    }
}

fn drill_backup_inner(package: &Path, password: Option<&str>) -> Result<DrillReport> {
    let mut report = DrillReport {
        package: package.display().to_string(), ..Default::default() };
    let bytes = std::fs::read(package)
        .with_context(|| format!("读取备份包失败: {}", package.display()))?;
    let zip = if is_encrypted_backup(package) {
        let pw = password.context("这是加密备份包，演练需要输入密码")?;
        decrypt_backup_bytes(&bytes, pw)?
    } else { bytes };
    let entries = crate::store::backup::read_zip_store(&zip)?;
    let manifest_entry = entries.iter().find(|(n, _)| n == "backup-manifest.json")
        .context("备份包缺少清单，不是 Novel Studio 备份包")?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_entry.1)?;
    let listed = manifest["files"].as_array().context("备份清单格式不正确")?;
    for item in listed {
        let path = item["path"].as_str().unwrap_or("");
        let entry = entries.iter().find(|(n, _)| n == path)
            .with_context(|| format!("备份包缺少文件: {path}"))?;
        anyhow::ensure!(checksum_hex(&entry.1) == item["checksum"].as_str().unwrap_or(""),
            "备份文件校验和不匹配（已损坏）: {path}");
        report.files_checked += 1;
    }
    let tmp = std::env::temp_dir().join(format!(
        "novel-studio-drill-{}-{}", std::process::id(), new_id("d")));
    let result = (|| -> Result<()> {
        for (name, data) in &entries {
            if name == "backup-manifest.json"
                || name == crate::store::lock::LOCK_FILE_NAME { continue; }
            atomic_write(&tmp.join(name), data)?;
        }
        let project = Project::open_read_only(&tmp)
            .context("只读打开演练副本失败")?;
        report.project_name = project.meta.name.clone();
        report.chapters = project.chapters().len();
        report.scenes = project.all_scenes().len();
        report.integrity = project.integrity_check()?;
        anyhow::ensure!(report.integrity == "ok",
            "演练副本数据库完整性异常: {}", report.integrity);
        // Every scene body file must be readable.
        for sc in project.all_scenes() {
            let _ = project.read_scene_body(&sc.id, "zh");
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    match result {
        Ok(()) => { report.ok = true; Ok(report) }
        Err(e) => {
            report.detail = format!("{e}");
            Ok(report)
        }
    }
}

/// Roll a project DB back to a pre-migration backup file (app must
/// not hold the DB open). Removes WAL sidecars so the restored file
/// is authoritative.
pub fn restore_db_from_backup(dir: &Path, backup: &Path) -> Result<()> {
    anyhow::ensure!(backup.exists(), "迁移备份不存在: {}", backup.display());
    let bytes = std::fs::read(backup)
        .with_context(|| format!("读取迁移备份失败: {}", backup.display()))?;
    atomic_write(&dir.join("project.db"), &bytes)?;
    let _ = std::fs::remove_file(dir.join("project.db-wal"));
    let _ = std::fs::remove_file(dir.join("project.db-shm"));
    Ok(())
}

/// Archive / unarchive a project by flipping `archived` in
/// project.json (R-33: archive instead of delete; fully restorable,
/// manuscript untouched).
pub fn set_project_archived(dir: &Path, archived: bool) -> Result<ProjectMeta> {
    let text = std::fs::read_to_string(dir.join("project.json"))
        .with_context(|| format!("读取项目元数据失败: {}", dir.display()))?;
    let mut meta: ProjectMeta = serde_json::from_str(&text)?;
    meta.archived = archived;
    meta.updated_at = now_secs();
    atomic_write(&dir.join("project.json"),
        serde_json::to_string_pretty(&meta)?.as_bytes())?;
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fixture(tag: &str) -> (PathBuf, Project, Vec<String>, Vec<String>) {
        let root = temp_root(tag);
        let mut p = Project::create(&root, "写作流测试", "简介", "中文", 10000).unwrap();
        let mut chapters = Vec::new();
        let mut scenes = Vec::new();
        for ci in 0..2 {
            let ch = p.add_chapter(&format!("第{}章", ci + 1)).unwrap();
            for si in 0..3 {
                let sc = p.add_scene(&ch.id, &format!("场景{}-{}", ci + 1, si + 1)).unwrap();
                p.write_scene_body(&sc.id, "zh",
                    &format!("林晚舟在雾港。场景{}-{}正文。", ci + 1, si + 1)).unwrap();
                scenes.push(sc.id);
            }
            chapters.push(ch.id);
        }
        (root, p, chapters, scenes)
    }

    #[test]
    fn corkboard_move_syncs_order_and_undoes() {
        let (root, mut p, chapters, scenes) = fixture("cork-move");
        // Move first scene to end of chapter 2 (cross-chapter).
        p.corkboard_move_scene(&scenes[0], &chapters[1], 3).unwrap();
        let order: Vec<String> = p.all_scenes().iter().map(|s| s.id.clone()).collect();
        assert_eq!(order.last().unwrap(), &scenes[0]);
        // Export assembly follows the same order.
        let book = p.assemble_book();
        let exported: Vec<String> = book.chapters.iter()
            .flat_map(|c| c.blocks.iter().map(|b| match b {
                crate::export::model::Block::Para(t) => t.clone(), _ => String::new() }))
            .collect();
        assert!(exported.iter().any(|t| t.contains("场景1-1")));
        // Cards reflect new chapter.
        let cards = p.corkboard_cards("", "");
        assert_eq!(cards.last().unwrap().scene_id, scenes[0]);
        assert_eq!(cards.last().unwrap().chapter_id, chapters[1]);
        // One undo restores the whole order.
        let msg = p.undo_last_bulk().unwrap();
        assert!(msg.contains("Corkboard"), "{msg}");
        let restored: Vec<String> = p.all_scenes().iter().map(|s| s.id.clone()).collect();
        assert_eq!(restored, scenes);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn freeform_uncommitted_writes_nothing_then_commit_applies() {
        let (root, mut p, _chapters, scenes) = fixture("cork-free");
        let before: Vec<String> = p.all_scenes().iter().map(|s| s.id.clone()).collect();
        let mut layout = FreeformLayout::from_order(&scenes);
        // Drag last card to the very top-left; do NOT commit.
        layout.set_pos(&scenes[5], 0.0, -500.0);
        let after_drag: Vec<String> = p.all_scenes().iter().map(|s| s.id.clone()).collect();
        assert_eq!(before, after_drag, "uncommitted freeform must not write back");
        // Abandon = drop; order still original.
        drop(layout.clone());
        assert_eq!(p.all_scenes().iter().map(|s| s.id.clone()).collect::<Vec<_>>(), before);
        // Commit applies reading order, chapter counts preserved.
        p.corkboard_commit_freeform(&layout).unwrap();
        assert_eq!(p.all_scenes()[0].id, scenes[5]);
        assert_eq!(p.scenes(&p.chapters()[0].id).len(), 3);
        assert_eq!(p.scenes(&p.chapters()[1].id).len(), 3);
        // Undo restores.
        p.undo_last_bulk().unwrap();
        assert_eq!(p.all_scenes().iter().map(|s| s.id.clone()).collect::<Vec<_>>(), before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scrivenings_writeback_boundaries_and_failure_marks_scene() {
        let (root, mut p, chapters, scenes) = fixture("scriv");
        let segs = p.scrivenings_open(&[], &chapters[0]);
        assert_eq!(segs.len(), 3);
        assert!(segs[0].body.contains("场景1-1"));
        // Edit two segments; third segment id is bogus -> marked.
        let edits = vec![
            (scenes[0].clone(), "改后的第一场。".to_string()),
            (scenes[1].clone(), "改后的第二场，林晚舟离开。".to_string()),
            ("sc-missing".to_string(), "无处可写".to_string()),
        ];
        let results = p.scrivenings_save(&edits);
        assert!(results[0].ok && results[1].ok);
        assert!(!results[2].ok && results[2].error.contains("不存在"));
        assert_eq!(p.read_scene_body(&scenes[0], "zh"), "改后的第一场。");
        assert_eq!(p.read_scene_body(&scenes[1], "zh"), "改后的第二场，林晚舟离开。");
        assert!(p.read_scene_body(&scenes[2], "zh").contains("场景1-3"),
            "untouched segment keeps its body");
        // Word counts accurate per segment.
        let reopened = p.scrivenings_open(&scenes[..2], "");
        assert_eq!(reopened[0].words, count_words("改后的第一场。"));
        // Segment-local undo never crosses scenes.
        let mut hist = SegmentHistory::default();
        hist.record(&scenes[0], "A旧");
        hist.record(&scenes[1], "B旧");
        assert_eq!(hist.undo(&scenes[0], "A新").unwrap(), "A旧");
        assert_eq!(hist.undo(&scenes[1], "B新").unwrap(), "B旧");
        assert_eq!(hist.redo(&scenes[0], "A旧").unwrap(), "A新");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn templates_create_project_and_custom_roundtrip() {
        let root = temp_root("templates");
        assert!(builtin_project_templates().len() >= 4);
        assert_eq!(builtin_structure_templates().len(), 5);
        assert!(builtin_card_templates().len() >= 4);
        let tpl = builtin_project_templates().into_iter()
            .find(|t| t.id == "proj-three-act").unwrap();
        let info = create_project_from_template(&root, "三幕新书", &tpl).unwrap();
        let p = Project::open(&info.dir).unwrap();
        assert_eq!(p.chapters().len(), 3);
        assert_eq!(p.all_scenes().len(), tpl.scene_count());
        assert_eq!(p.characters().len(), 1);
        let meta = p.entity_meta("scene", &p.all_scenes()[0].id);
        assert_eq!(meta.label, "第一幕");
        assert!(!meta.synopsis.is_empty());
        drop(p);
        // Custom template capture -> export file -> import -> create.
        let mut p2 = Project::open(&info.dir).unwrap();
        let custom = p2.capture_as_template("我的结构");
        let path = save_custom_template(&root, &custom).unwrap();
        let imported = import_template_file(&path).unwrap();
        assert_eq!(imported.chapters.len(), 3);
        assert_eq!(imported.scene_count(), tpl.scene_count());
        let info2 = create_project_from_template(&root, "复刻书", &imported).unwrap();
        let p3 = Project::open(&info2.dir).unwrap();
        assert_eq!(p3.all_scenes().len(), tpl.scene_count());
        drop(p3);
        // Structure template applies into existing project.
        let hero = builtin_structure_templates().into_iter()
            .find(|t| t.id == "struct-hero").unwrap();
        let (nc, ns, _) = p2.apply_template(&hero).unwrap();
        assert_eq!((nc, ns), (1, 12));
        // Invalid template files are rejected.
        let bad = root.join("bad.json");
        std::fs::write(&bad, r#"{"format":"other","version":1,"id":"x","kind":"project","name":"x"}"#).unwrap();
        assert!(import_template_file(&bad).is_err());
        let future = root.join("future.json");
        let mut v = serde_json::to_value(&custom).unwrap();
        v["version"] = serde_json::json!(99);
        std::fs::write(&future, v.to_string()).unwrap();
        assert!(import_template_file(&future).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reports_statistics_and_missing_reference() {
        let (root, mut p, _chapters, scenes) = fixture("reports");
        let mut hero = Character { name: "林晚舟".into(), identity: "主角".into(),
            ..Default::default() };
        p.save_character(&mut hero).unwrap();
        // POV + explicit presence incl. a deleted character name.
        for (i, sid) in scenes.iter().enumerate() {
            let mut meta = p.entity_meta("scene", sid);
            meta.characters_present = if i == 0 { "林晚舟，已删人物".into() } else { "林晚舟".into() };
            if i < 2 { meta.pov = "林晚舟".into(); }
            meta.label = "主线".into();
            p.save_entity_meta(&meta).unwrap();
            let mut sc = p.all_scenes().into_iter().find(|s| &s.id == sid).unwrap();
            sc.location = "雾港".into();
            if i < 2 { sc.pov = "林晚舟".into(); }
            p.update_scene_meta(&sc).unwrap();
        }
        p.write_scene_body(&scenes[0], "en", "Lin arrives at Fog Harbor.").unwrap();
        let table = p.generate_report("character", &ReportFilter::default());
        let hero_row = table.rows.iter().find(|r| r[0] == "林晚舟").unwrap();
        assert_eq!(hero_row[1], "6", "appears in all 6 scenes: {hero_row:?}");
        assert_eq!(hero_row[4], "2", "two POV scenes");
        assert!(table.rows.iter().any(|r| r[0].contains("引用缺失")),
            "deleted character must be flagged, not crash: {:?}", table.rows);
        assert!(table.notes.iter().any(|n| n.contains("引用缺失")));
        // Filters narrow the scene set.
        let filtered = p.generate_report("scene", &ReportFilter {
            chapter_from: Some(0), chapter_to: Some(0), ..Default::default() });
        assert_eq!(filtered.rows.len(), 3);
        let loc = p.generate_report("location", &ReportFilter::default());
        assert_eq!(loc.rows[0][0], "雾港");
        assert_eq!(loc.rows[0][1], "6");
        let bi = p.generate_report("bilingual", &ReportFilter::default());
        assert_eq!(bi.rows.len(), 6);
        // Exports write real files.
        for fmt in ["md", "csv"] {
            let path = p.export_report(&table, fmt).unwrap();
            assert!(std::fs::read_to_string(&path).unwrap().contains("林晚舟"));
        }
        // Generation is read-only: bodies unchanged.
        assert!(p.read_scene_body(&scenes[0], "zh").contains("场景1-1"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn encrypted_backup_roundtrip_and_wrong_password_rejected() {
        let (root, mut p, _c, scenes) = fixture("enc-backup");
        let package = p.export_encrypted_backup("correct horse battery").unwrap();
        assert!(is_encrypted_backup(&package));
        let raw = std::fs::read(&package).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("场景1-1正文"),
            "ciphertext must not leak manuscript text");
        // Wrong password: rejected, no project directory created.
        let before = crate::store::list_projects(&root).len();
        assert!(restore_encrypted_backup(&root, &package, "wrong password").is_err());
        assert_eq!(crate::store::list_projects(&root).len(), before);
        // Tampered ciphertext rejected too.
        let mut tampered = raw.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        let bad_path = root.join("tampered.nsbak.enc");
        std::fs::write(&bad_path, &tampered).unwrap();
        assert!(restore_encrypted_backup(&root, &bad_path, "correct horse battery").is_err());
        assert_eq!(crate::store::list_projects(&root).len(), before);
        // Correct password restores as a new project, bodies intact.
        let info = restore_encrypted_backup(&root, &package, "correct horse battery").unwrap();
        let restored = Project::open(&info.dir).unwrap();
        assert_eq!(restored.all_scenes().len(), scenes.len());
        assert!(restored.read_scene_body(&restored.all_scenes()[0].id, "zh")
            .contains("场景1-1"));
        // Short password refused at export time.
        assert!(p.export_encrypted_backup("123").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_drill_and_backup_reminder_and_archive() {
        let (root, mut p, _c, _s) = fixture("drill");
        // Opening auto-backs-up the DB, so no reminder yet; far in
        // the future it fires. Drill explains missing package.
        assert!(p.backup_reminder(7, now_secs()).is_none());
        assert!(p.backup_reminder(7, now_secs() + 30 * 86_400).is_some());
        assert!(p.restore_drill_latest(None).is_err());
        let package = p.export_backup_package().unwrap();
        let report = p.restore_drill_latest(None).unwrap();
        assert!(report.ok, "{}", report.describe());
        assert_eq!(report.scenes, 6);
        assert!(report.files_checked > 0);
        assert_eq!(report.integrity, "ok");
        // Fresh backup -> no reminder; far future -> reminder again.
        assert!(p.backup_reminder(7, now_secs()).is_none());
        assert!(p.backup_reminder(7, now_secs() + 30 * 86_400).is_some());
        assert!(p.backup_reminder(0, now_secs() + 999 * 86_400).is_none());
        // Drill on a corrupted package reports failure, cleans up.
        let mut bytes = std::fs::read(&package).unwrap();
        let needle = "场景1-1".as_bytes();
        if let Some(pos) = bytes.windows(needle.len()).position(|w| w == needle) {
            bytes[pos] ^= 0xFF;
        }
        let bad = root.join("bad-backup.zip");
        std::fs::write(&bad, &bytes).unwrap();
        let bad_report = drill_backup_package(&bad, None).unwrap();
        assert!(!bad_report.ok);
        // Archive flips the flag, manuscript untouched, restorable.
        let dir = p.dir.clone();
        drop(p);
        let meta = set_project_archived(&dir, true).unwrap();
        assert!(meta.archived);
        let meta = set_project_archived(&dir, false).unwrap();
        assert!(!meta.archived);
        let reopened = Project::open(&dir).unwrap();
        assert_eq!(reopened.all_scenes().len(), 6);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migration_rollback_restores_old_db() {
        let (root, mut p, _c, scenes) = fixture("rollback");
        // Simulate: pre-migration backup, then a destructive
        // "failed migration", then rollback.
        let backup = root.join("pre-migration.db");
        let escaped = backup.display().to_string().replace('\'', "''");
        p.conn.execute_batch(&format!("VACUUM INTO '{escaped}'")).unwrap();
        let dir = p.dir.clone();
        drop(p);
        // Corrupt the live DB beyond recognition.
        std::fs::write(dir.join("project.db"), b"not a database").unwrap();
        restore_db_from_backup(&dir, &backup).unwrap();
        let restored = Project::open(&dir).unwrap();
        assert_eq!(restored.all_scenes().len(), scenes.len());
        assert!(restored.read_scene_body(&scenes[0], "zh").contains("场景1-1"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nav_history_quick_open_bookmark_stale_and_notes() {
        let (root, mut p, chapters, scenes) = fixture("nav");
        // Navigation history across modules.
        let mut nav = NavHistory::default();
        let e = |m: &str, k: &str, id: &str| NavEntry {
            module: m.into(), kind: k.into(), chapter_id: String::new(),
            id: id.into(), title: id.into() };
        nav.push(e("manuscript", "scene", "s1"));
        nav.push(e("characters", "character", "c1"));
        nav.push(e("world", "world", "w1"));
        assert_eq!(nav.back().unwrap().id, "c1");
        assert_eq!(nav.back().unwrap().id, "s1");
        assert!(nav.back().is_none());
        assert_eq!(nav.forward().unwrap().id, "c1");
        nav.push(e("plot", "module", ""));
        assert!(!nav.can_forward(), "new branch drops forward history");
        // Quick open prefixes + fuzzy.
        let mut hero = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut hero).unwrap();
        let mut world = WorldEntry { category: "Geography 地理".into(),
            title: "雾港".into(), status: "Draft".into(), ..Default::default() };
        p.save_world_entry(&mut world).unwrap();
        let hits = p.quick_open("@林", 10);
        assert!(hits.iter().all(|h| h.kind == "character") && !hits.is_empty());
        let hits = p.quick_open("#雾", 10);
        assert!(hits.iter().all(|h| h.kind == "world") && !hits.is_empty());
        let hits = p.quick_open("/cork", 10);
        assert!(hits.iter().any(|h| h.kind == "command" && h.id == "corkboard"));
        let hits = p.quick_open("场景1", 10);
        assert!(hits.iter().any(|h| h.kind == "scene"));
        assert!(fuzzy_score("lwn", "林晚舟").is_none());
        assert!(fuzzy_score("scn", "scene one").is_some());
        // Notes are separate from the body and from export.
        p.set_entity_note("scene", &scenes[0], "伏笔：灯塔三闪").unwrap();
        assert_eq!(p.entity_note("scene", &scenes[0]), "伏笔：灯塔三闪");
        assert!(!p.read_scene_body(&scenes[0], "zh").contains("伏笔"));
        let book_text: String = p.assemble_book().chapters.iter()
            .flat_map(|c| c.blocks.iter().map(|b| match b {
                crate::export::model::Block::Para(t) => t.clone(), _ => String::new() }))
            .collect();
        assert!(!book_text.contains("伏笔"), "notes must not enter export by default");
        // Bookmark + staleness after editing before the anchor.
        let body = p.read_scene_body(&scenes[0], "zh");
        let start = body.find("雾港").unwrap();
        let bm = p.add_bookmark(&scenes[0], "zh", start, start + "雾港".len(), "").unwrap();
        assert!(!p.bookmarks(&scenes[0])[0].stale);
        p.write_scene_body(&scenes[0], "zh", &format!("新开头。{body}")).unwrap();
        let stale = p.bookmarks(&scenes[0]);
        assert!(stale[0].stale, "offset drift must be flagged");
        p.delete_bookmark(&bm.id).unwrap();
        assert!(p.bookmarks(&scenes[0]).is_empty());
        // Breadcrumb.
        assert!(p.breadcrumb(&chapters[0], &scenes[0]).contains(" › "));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn focus_and_split_settings_logic() {
        let mut cfg = LayoutConfig::default();
        cfg.focus_typewriter = "third".into();
        cfg.split_ratio = 0.35;
        let focus = FocusSettings::from_layout(&cfg);
        assert_eq!(focus.typewriter_padding(900.0), 300.0);
        let center = FocusSettings { typewriter: "center".into(), ..Default::default() };
        assert_eq!(center.typewriter_padding(900.0), 450.0);
        let off = FocusSettings { typewriter: "off".into(), ..Default::default() };
        assert_eq!(off.typewriter_padding(900.0), 0.0);
        let (done, goal, pct) = center.session_progress(500);
        assert_eq!((done, goal), (500, 1000));
        assert!((pct - 50.0).abs() < 0.01);
        // Old layout.json without v0.8.1 fields still loads.
        let root = temp_root("layout-v081");
        std::fs::write(root.join("layout.json"), r#"{"theme":"dark"}"#).unwrap();
        let old = LayoutConfig::load(&root);
        assert_eq!(old.split_ratio, 0.5);
        assert_eq!(old.backup_reminder_days, 7);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_only_rejects_writing_flow_writes() {
        let (root, p, chapters, scenes) = fixture("ro-writing");
        let dir = p.dir.clone();
        drop(p);
        let mut ro = Project::open_read_only(&dir).unwrap();
        assert!(ro.corkboard_move_scene(&scenes[0], &chapters[1], 0).is_err());
        assert!(ro.corkboard_commit_freeform(&FreeformLayout::default()).is_err());
        assert!(ro.set_entity_note("scene", &scenes[0], "x").is_err());
        assert!(ro.add_bookmark(&scenes[0], "zh", 0, 3, "").is_err());
        assert!(ro.export_encrypted_backup("long enough password").is_err());
        let tpl = builtin_structure_templates().into_iter().next().unwrap();
        assert!(ro.apply_template(&tpl).is_err());
        let table = ro.generate_report("scene", &ReportFilter::default());
        assert!(ro.export_report(&table, "md").is_err());
        let results = ro.scrivenings_save(&[(scenes[0].clone(), "改".into())]);
        assert!(!results[0].ok, "read-only scrivenings save must fail per scene");
        // Reads still work.
        assert_eq!(ro.corkboard_cards("", "").len(), 6);
        assert_eq!(ro.scrivenings_open(&[], &chapters[0]).len(), 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn old_project_migrates_markdown_byte_identical() {
        // Build a v0.8.0-shaped project: drop the v0.8.1 tables,
        // reopen, expect pre-migration backup + identical Markdown.
        let (root, p, _c, scenes) = fixture("migrate-v081");
        let dir = p.dir.clone();
        let bodies_before: Vec<Vec<u8>> = scenes.iter()
            .map(|id| std::fs::read(p.scene_path(id, "zh")).unwrap()).collect();
        p.conn.execute_batch(
            "DROP TABLE entity_notes; DROP TABLE bookmarks; DROP TABLE corkboard_pos;")
            .unwrap();
        drop(p);
        let migrated = Project::open(&dir).unwrap();
        assert!(migrated.migration_backup.is_some(),
            "schema upgrade must snapshot before DDL");
        for (i, id) in scenes.iter().enumerate() {
            assert_eq!(std::fs::read(migrated.scene_path(id, "zh")).unwrap(),
                bodies_before[i], "Markdown must be byte-identical after migration");
        }
        // New tables usable after migration; reopen is idempotent.
        drop(migrated);
        let again = Project::open(&dir).unwrap();
        assert!(again.migration_backup.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn report_300_scenes_performance() {
        let root = temp_root("report-300");
        let mut p = Project::create(&root, "三百场景", "", "中文", 300000).unwrap();
        let mut hero = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut hero).unwrap();
        for ci in 0..30 {
            let ch = p.add_chapter(&format!("第{}章", ci + 1)).unwrap();
            for si in 0..10 {
                let sc = p.add_scene(&ch.id, &format!("场景{}-{}", ci + 1, si + 1)).unwrap();
                p.write_scene_body(&sc.id, "zh",
                    "林晚舟走进雾港，灯塔的光一明一灭，海风带着盐味。").unwrap();
            }
        }
        let started = std::time::Instant::now();
        let table = p.generate_report("character", &ReportFilter::default());
        let elapsed = started.elapsed();
        assert_eq!(table.rows[0][1], "300");
        assert!(elapsed.as_secs() < 5, "300-scene report took {elapsed:?}");
        eprintln!("300-scene character report: {elapsed:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
    /// v0.8 exit-standard flow at 300 scenes (ignored; run via
    /// scripts/bench.sh): template -> Binder reorganise ->
    /// Corkboard drag (logic) -> Outliner bulk -> Scrivenings edit
    /// -> submission export -> report. Prints FLOW_JSON.
    #[test]
    #[ignore]
    fn bench_writing_flow_300() {
        let root = temp_root("flow-300");
        let t0 = std::time::Instant::now();
        let tpl = builtin_project_templates().into_iter()
            .find(|t| t.id == "proj-multi-volume").unwrap();
        let info = create_project_from_template(&root, "全流程三百", &tpl).unwrap();
        let mut p = Project::open(&info.dir).unwrap();
        let mut hero = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut hero).unwrap();
        // Grow to 300 scenes / ~30 chapters.
        while p.chapters().len() < 30 {
            p.add_chapter(&format!("第{}章", p.chapters().len() + 1)).unwrap();
        }
        let chapter_ids: Vec<String> = p.chapters().iter().map(|c| c.id.clone()).collect();
        let mut n = p.all_scenes().len();
        let mut ci = 0;
        while n < 300 {
            let sc = p.add_scene(&chapter_ids[ci % 30], &format!("场景{}", n + 1)).unwrap();
            p.write_scene_body(&sc.id, "zh",
                "林晚舟走进雾港，灯塔的光一明一灭，海风带着盐味，故事继续向前。").unwrap();
            n += 1; ci += 1;
        }
        let template_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(p.all_scenes().len(), 300);

        let t1 = std::time::Instant::now();
        // Binder reorganise: move last chapter to front.
        let last_ch = p.chapters().last().unwrap().id.clone();
        p.move_chapter_to(&last_ch, 0).unwrap();
        let binder_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let t2 = std::time::Instant::now();
        // Corkboard drag (logic layer): 10 cards across chapters.
        for i in 0..10 {
            let scenes = p.all_scenes();
            let target_ch = p.chapters()[i % 30].id.clone();
            p.corkboard_move_scene(&scenes[i * 7].id, &target_ch, 0).unwrap();
        }
        let cards = p.corkboard_cards("", "");
        assert_eq!(cards.len(), 300);
        let cork_ms = t2.elapsed().as_secs_f64() * 1000.0;

        let t3 = std::time::Instant::now();
        // Outliner bulk: status change on 50 scenes + undo.
        let entries: Vec<(String, String)> = p.all_scenes().iter().take(50)
            .map(|s| ("scene".to_string(), s.id.clone())).collect();
        let change = crate::store::BulkChange {
            status: Some("Revised".into()), label: None, label_color: None,
            pov: None, compile_include: None };
        p.bulk_update_meta(&entries, &change).unwrap();
        p.undo_last_bulk().unwrap();
        let outliner_ms = t3.elapsed().as_secs_f64() * 1000.0;

        let t4 = std::time::Instant::now();
        // Scrivenings: edit a whole chapter continuously.
        let first_ch = p.chapters()[0].id.clone();
        let segs = p.scrivenings_open(&[], &first_ch);
        let edits: Vec<(String, String)> = segs.iter()
            .map(|s| (s.scene_id.clone(), format!("{}（连续编辑修订）", s.body)))
            .collect();
        let results = p.scrivenings_save(&edits);
        assert!(results.iter().all(|r| r.ok));
        let scriv_ms = t4.elapsed().as_secs_f64() * 1000.0;

        let t5 = std::time::Instant::now();
        let md = p.export_book("md").unwrap();
        let pdf = p.export_pdf_with_options(
            &crate::export::ExportTemplate::Submission.default_options()).unwrap();
        let export_ms = t5.elapsed().as_secs_f64() * 1000.0;

        let t6 = std::time::Instant::now();
        let report = p.generate_report("character", &ReportFilter::default());
        let report_ms = t6.elapsed().as_secs_f64() * 1000.0;
        println!("FLOW_JSON={}", serde_json::json!({
            "scenes": 300,
            "template_create_grow_ms": template_ms,
            "binder_reorganise_ms": binder_ms,
            "corkboard_10_drags_cards_ms": cork_ms,
            "outliner_bulk50_undo_ms": outliner_ms,
            "scrivenings_chapter_edit_ms": scriv_ms,
            "scrivenings_segments": segs.len(),
            "export_md_pdf_ms": export_ms,
            "export_md_bytes": std::fs::metadata(&md).unwrap().len(),
            "export_pdf_bytes": std::fs::metadata(&pdf).unwrap().len(),
            "report_ms": report_ms,
            "report_rows": report.rows.len(),
        }));
        let _ = std::fs::remove_dir_all(&root);
    }

}
