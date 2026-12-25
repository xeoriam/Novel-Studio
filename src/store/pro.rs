//! v1.0 professional round: R-11 multi-timeline, R-22 screenplay
//! mode, R-26 multi-language, R-40 update/distribution helpers.
//! (R-37 accessibility/i18n lives in `crate::a11y` + `theme`.)
//!
//! Red lines: every write path goes through
//! [`Project::ensure_writable`]; new tables/columns arrive via the
//! backup-first migration in `structure.rs`; format/translation
//! checks only report — fixes and conversions require explicit
//! user confirmation; source-language edits mark translations
//! stale, never silently overwrite them; update checks are
//! manual-only (this module never touches the network).

use crate::ai::rag::content_hash;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::{Context, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

// =====================================================================
// R-11 多时间线 / 世界线
// =====================================================================

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Timeline {
    pub id: String,
    pub title: String,
    /// worldline / flashback / parallel / dream … (free label)
    pub kind: String,
    pub description: String,
    pub sort: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TimelineGroup {
    pub id: String,
    pub timeline_id: String,
    pub title: String,
    pub collapsed: bool,
    pub sort: i64,
}

/// A timeline event with its v1.0 placement: which worldline and
/// group it belongs to, absolute vs relative time, and the scenes
/// it is linked to (bidirectional with `events_for_scene`).
#[derive(Clone, Debug, Default)]
pub struct ProEvent {
    pub event: TimelineEvent,
    pub timeline_id: String,
    pub group_id: String,
    /// "absolute" (story_time label + story_sort) or "relative"
    /// (relative_label like 「三天后」 + relative_days offset).
    pub time_mode: String,
    pub relative_label: String,
    pub relative_days: f64,
    pub scene_ids: Vec<String>,
}

impl ProEvent {
    /// Display label combining both axes: absolute label plus the
    /// relative offset when present (they coexist, neither hides
    /// the other).
    pub fn time_label(&self) -> String {
        match (self.event.story_time.is_empty(), self.relative_label.is_empty()) {
            (false, false) => format!("{}（{}）", self.event.story_time, self.relative_label),
            (false, true) => self.event.story_time.clone(),
            (true, false) => self.relative_label.clone(),
            (true, true) => format!("排序 {}", self.event.story_sort),
        }
    }
}

/// Parse a relative-time label into a day offset. Understands
/// Chinese （三天后/次日/一周前/半月后…) and English (3 days later /
/// next day / two weeks before). `None` = not recognised; callers
/// keep the free-form label and the manual offset.
pub fn parse_relative_label(label: &str) -> Option<f64> {
    let s = label.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }
    let fixed: &[(&str, f64)] = &[
        ("次日", 1.0), ("翌日", 1.0), ("第二天", 1.0), ("next day", 1.0),
        ("前一天", -1.0), ("昨日", -1.0), ("昨天", -1.0), ("day before", -1.0),
        ("同日", 0.0), ("当天", 0.0), ("same day", 0.0),
        ("半月后", 15.0), ("半个月后", 15.0), ("半月前", -15.0),
    ];
    for (k, v) in fixed {
        if s.contains(k) {
            return Some(*v);
        }
    }
    let cn_num = |c: char| -> Option<f64> {
        Some(match c {
            '一' | '壹' => 1.0, '二' | '两' | '贰' => 2.0, '三' => 3.0,
            '四' => 4.0, '五' => 5.0, '六' => 6.0, '七' => 7.0,
            '八' => 8.0, '九' => 9.0, '十' => 10.0, _ => return None,
        })
    };
    let en_num = |w: &str| -> Option<f64> {
        Some(match w {
            "one" | "a" | "an" => 1.0, "two" => 2.0, "three" => 3.0,
            "four" => 4.0, "five" => 5.0, "six" => 6.0, "seven" => 7.0,
            "eight" => 8.0, "nine" => 9.0, "ten" => 10.0, _ => return None,
        })
    };
    // number (digits / Chinese numeral / English word) + unit + direction
    let mut number: Option<f64> = None;
    let mut digits = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' {
            digits.push(c);
        } else if !digits.is_empty() {
            break;
        }
    }
    if !digits.is_empty() {
        number = digits.parse().ok();
    }
    if number.is_none() {
        // 十X / X十 / X十Y Chinese compound, else single numeral.
        let chars: Vec<char> = s.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            if *c == '十' {
                let tens = if i > 0 { cn_num(chars[i - 1]).unwrap_or(1.0) } else { 1.0 };
                let ones = chars.get(i + 1).and_then(|c| cn_num(*c)).unwrap_or(0.0);
                number = Some(tens * 10.0 + ones);
                break;
            }
        }
        if number.is_none() {
            number = s.chars().find_map(cn_num);
        }
    }
    if number.is_none() {
        number = s.split(|c: char| !c.is_ascii_alphabetic())
            .find_map(en_num);
    }
    let n = number?;
    let unit_days = if s.contains('年') || s.contains("year") {
        365.0
    } else if s.contains('月') || s.contains("month") {
        30.0
    } else if s.contains('周') || s.contains("week") {
        7.0
    } else if s.contains('天') || s.contains('日') || s.contains("day") {
        1.0
    } else if s.contains('时') || s.contains("hour") {
        1.0 / 24.0
    } else {
        return None;
    };
    let sign = if s.contains('前') || s.contains("before") || s.contains("earlier")
        || s.contains("ago") {
        -1.0
    } else {
        1.0
    };
    Some(sign * n * unit_days)
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Minimal RFC-4180 CSV parser (quoted fields, embedded commas /
/// quotes / newlines) — shared by glossary import.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => in_quotes = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\r' => {}
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.into_iter().filter(|r| r.iter().any(|f| !f.trim().is_empty())).collect()
}

impl Project {
    pub fn timelines(&self) -> Vec<Timeline> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,title,kind,description,sort FROM timelines ORDER BY sort, title")
        else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(Timeline {
            id: r.get(0)?, title: r.get(1)?, kind: r.get(2)?,
            description: r.get(3)?, sort: r.get(4)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn save_timeline(&mut self, tl: &mut Timeline) -> Result<()> {
        self.ensure_writable("保存时间线")?;
        anyhow::ensure!(!tl.title.trim().is_empty(), "时间线标题不能为空");
        if tl.id.is_empty() {
            tl.id = new_id("tl");
            tl.sort = self.timelines().len() as i64;
        }
        if tl.kind.is_empty() {
            tl.kind = "worldline".into();
        }
        self.conn.execute(
            "INSERT INTO timelines(id,title,kind,description,sort,created_at,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?6) ON CONFLICT(id) DO UPDATE SET \
             title=?2,kind=?3,description=?4,sort=?5,updated_at=?6",
            params![tl.id, tl.title, tl.kind, tl.description, tl.sort, now_secs()],
        )?;
        self.touch();
        Ok(())
    }

    /// Delete a worldline. Its events are moved to another timeline
    /// (never deleted with it); deleting the last timeline refuses.
    pub fn delete_timeline(&mut self, id: &str) -> Result<String> {
        self.ensure_writable("删除时间线")?;
        let all = self.timelines();
        anyhow::ensure!(all.len() > 1, "至少保留一条时间线，不能删除最后一条");
        let target = all.iter().find(|t| t.id != id)
            .map(|t| t.id.clone()).unwrap_or_default();
        self.conn.execute(
            "UPDATE timeline_events SET timeline_id=?1, group_id='' WHERE timeline_id=?2",
            params![target, id])?;
        self.conn.execute("DELETE FROM timeline_groups WHERE timeline_id=?1", params![id])?;
        self.conn.execute("DELETE FROM timelines WHERE id=?1", params![id])?;
        if self.active_timeline_id() == id {
            let _ = self.project_config_set("active_timeline", &target);
        }
        self.touch();
        Ok(target)
    }

    pub fn active_timeline_id(&self) -> String {
        let saved = self.project_config_get("active_timeline").unwrap_or_default();
        let all = self.timelines();
        if all.iter().any(|t| t.id == saved) {
            saved
        } else {
            all.first().map(|t| t.id.clone()).unwrap_or_default()
        }
    }

    pub fn set_active_timeline(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("切换时间线")?;
        anyhow::ensure!(self.timelines().iter().any(|t| t.id == id),
            "时间线不存在: {id}");
        self.project_config_set("active_timeline", id)
    }

    pub fn timeline_groups(&self, timeline_id: &str) -> Vec<TimelineGroup> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,timeline_id,title,collapsed,sort FROM timeline_groups \
             WHERE timeline_id=?1 ORDER BY sort, title")
        else { return Vec::new() };
        let rows = stmt.query_map(params![timeline_id], |r| Ok(TimelineGroup {
            id: r.get(0)?, timeline_id: r.get(1)?, title: r.get(2)?,
            collapsed: r.get::<_, i64>(3)? != 0, sort: r.get(4)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn save_timeline_group(&mut self, g: &mut TimelineGroup) -> Result<()> {
        self.ensure_writable("保存时间线分组")?;
        anyhow::ensure!(!g.title.trim().is_empty(), "分组标题不能为空");
        if g.id.is_empty() {
            g.id = new_id("tlg");
            g.sort = self.timeline_groups(&g.timeline_id).len() as i64;
        }
        self.conn.execute(
            "INSERT INTO timeline_groups(id,timeline_id,title,collapsed,sort,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET \
             timeline_id=?2,title=?3,collapsed=?4,sort=?5,updated_at=?6",
            params![g.id, g.timeline_id, g.title, g.collapsed as i64, g.sort, now_secs()],
        )?;
        self.touch();
        Ok(())
    }

    pub fn set_group_collapsed(&mut self, group_id: &str, collapsed: bool) -> Result<()> {
        self.ensure_writable("折叠/展开时间线分组")?;
        self.conn.execute(
            "UPDATE timeline_groups SET collapsed=?1, updated_at=?2 WHERE id=?3",
            params![collapsed as i64, now_secs(), group_id])?;
        Ok(())
    }

    pub fn delete_timeline_group(&mut self, group_id: &str) -> Result<()> {
        self.ensure_writable("删除时间线分组")?;
        self.conn.execute(
            "UPDATE timeline_events SET group_id='' WHERE group_id=?1", params![group_id])?;
        self.conn.execute("DELETE FROM timeline_groups WHERE id=?1", params![group_id])?;
        self.touch();
        Ok(())
    }

    fn event_scene_links(&self) -> HashMap<String, Vec<String>> {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT event_id, scene_id FROM timeline_event_links ORDER BY scene_id") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for (e, s) in rows.flatten() {
                    map.entry(e).or_default().push(s);
                }
            }
        }
        map
    }

    /// Events of one worldline only — switching timelines never
    /// mixes another line's events (R-11 acceptance).
    pub fn pro_events(&self, timeline_id: &str) -> Vec<ProEvent> {
        self.all_pro_events().into_iter()
            .filter(|e| e.timeline_id == timeline_id).collect()
    }

    pub fn all_pro_events(&self) -> Vec<ProEvent> {
        let links = self.event_scene_links();
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,title,story_time,story_sort,duration,characters,location,\
             description,created_at,updated_at,timeline_id,group_id,\
             relative_label,relative_days,time_mode \
             FROM timeline_events ORDER BY story_sort, created_at")
        else { return Vec::new() };
        let rows = stmt.query_map([], |r| {
            let id: String = r.get(0)?;
            Ok(ProEvent {
                event: TimelineEvent {
                    id: id.clone(), title: r.get(1)?, story_time: r.get(2)?,
                    story_sort: r.get(3)?, duration: r.get(4)?,
                    characters: r.get(5)?, location: r.get(6)?,
                    description: r.get(7)?, created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                },
                timeline_id: r.get(10)?, group_id: r.get(11)?,
                relative_label: r.get(12)?, relative_days: r.get(13)?,
                time_mode: r.get(14)?,
                scene_ids: links.get(&id).cloned().unwrap_or_default(),
            })
        });
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn save_pro_event(&mut self, e: &mut ProEvent) -> Result<()> {
        self.ensure_writable("保存时间线事件")?;
        if e.timeline_id.is_empty() {
            e.timeline_id = self.active_timeline_id();
        }
        anyhow::ensure!(self.timelines().iter().any(|t| t.id == e.timeline_id),
            "事件所属时间线不存在: {}", e.timeline_id);
        // Relative label auto-derives the day offset when the user
        // did not type one; absolute story_sort stays untouched so
        // both axes coexist.
        if !e.relative_label.trim().is_empty() && e.relative_days == 0.0 {
            if let Some(days) = parse_relative_label(&e.relative_label) {
                e.relative_days = days;
            }
        }
        if e.time_mode.is_empty() {
            e.time_mode = if e.relative_label.is_empty() { "absolute" } else { "relative" }.into();
        }
        self.save_timeline_event(&mut e.event)?;
        self.conn.execute(
            "UPDATE timeline_events SET timeline_id=?1, group_id=?2, \
             relative_label=?3, relative_days=?4, time_mode=?5 WHERE id=?6",
            params![e.timeline_id, e.group_id, e.relative_label,
                    e.relative_days, e.time_mode, e.event.id])?;
        self.conn.execute(
            "DELETE FROM timeline_event_links WHERE event_id=?1", params![e.event.id])?;
        for scene_id in &e.scene_ids {
            self.conn.execute(
                "INSERT OR IGNORE INTO timeline_event_links(event_id,scene_id) VALUES(?1,?2)",
                params![e.event.id, scene_id])?;
        }
        self.touch();
        Ok(())
    }

    pub fn link_event_scene(&mut self, event_id: &str, scene_id: &str) -> Result<()> {
        self.ensure_writable("关联事件与场景")?;
        anyhow::ensure!(self.all_pro_events().iter().any(|e| e.event.id == event_id),
            "事件不存在: {event_id}");
        anyhow::ensure!(self.all_scenes().iter().any(|s| s.id == scene_id),
            "场景不存在: {scene_id}");
        self.conn.execute(
            "INSERT OR IGNORE INTO timeline_event_links(event_id,scene_id) VALUES(?1,?2)",
            params![event_id, scene_id])?;
        Ok(())
    }

    pub fn unlink_event_scene(&mut self, event_id: &str, scene_id: &str) -> Result<()> {
        self.ensure_writable("解除事件与场景关联")?;
        self.conn.execute(
            "DELETE FROM timeline_event_links WHERE event_id=?1 AND scene_id=?2",
            params![event_id, scene_id])?;
        Ok(())
    }

    /// Bidirectional: scenes linked to an event / events linked to
    /// a scene (including the legacy scenes.timeline_event_id).
    pub fn scenes_for_event(&self, event_id: &str) -> Vec<Scene> {
        let ids: HashSet<String> = self.event_scene_links()
            .get(event_id).cloned().unwrap_or_default().into_iter().collect();
        self.all_scenes().into_iter().filter(|s| ids.contains(&s.id)).collect()
    }

    pub fn events_for_scene(&self, scene_id: &str) -> Vec<ProEvent> {
        let legacy: String = self.conn.query_row(
            "SELECT timeline_event_id FROM scenes WHERE id=?1",
            params![scene_id], |r| r.get(0)).unwrap_or_default();
        self.all_pro_events().into_iter()
            .filter(|e| e.scene_ids.iter().any(|s| s == scene_id)
                || (!legacy.is_empty() && e.event.id == legacy))
            .collect()
    }

    /// Chapter—event alignment view （故事地图式）: manuscript order
    /// with the events each scene carries, for rhythm/foreshadow
    /// checks. Read-only.
    pub fn chapter_event_alignment(&self) -> Vec<(String, Vec<(Scene, Vec<ProEvent>)>)> {
        self.chapters().into_iter().map(|ch| {
            let rows = self.scenes(&ch.id).into_iter()
                .map(|sc| {
                    let evts = self.events_for_scene(&sc.id);
                    (sc, evts)
                }).collect();
            (ch.title, rows)
        }).collect()
    }

    /// Timeline report text (CSV or Markdown). Contains event,
    /// sort value, absolute + relative time, linked scenes and
    /// characters (R-11 acceptance).
    pub fn render_timeline_report(&self, timeline_id: Option<&str>, format: &str) -> String {
        let events: Vec<ProEvent> = match timeline_id {
            Some(id) => self.pro_events(id),
            None => self.all_pro_events(),
        };
        let scene_title: HashMap<String, String> = self.all_scenes().into_iter()
            .map(|s| (s.id.clone(), s.title)).collect();
        let tl_title: HashMap<String, String> = self.timelines().into_iter()
            .map(|t| (t.id.clone(), t.title)).collect();
        let group_title: HashMap<String, String> = self.timelines().iter()
            .flat_map(|t| self.timeline_groups(&t.id))
            .map(|g| (g.id.clone(), g.title)).collect();
        if format == "csv" {
            let mut out = String::from(
                "timeline,group,event,story_sort,absolute_time,relative_label,relative_days,scenes,characters,location\n");
            for e in &events {
                let scenes = e.scene_ids.iter()
                    .map(|id| scene_title.get(id).cloned().unwrap_or_else(|| id.clone()))
                    .collect::<Vec<_>>().join(";");
                out.push_str(&[
                    tl_title.get(&e.timeline_id).cloned().unwrap_or_default(),
                    group_title.get(&e.group_id).cloned().unwrap_or_default(),
                    e.event.title.clone(),
                    e.event.story_sort.to_string(),
                    e.event.story_time.clone(),
                    e.relative_label.clone(),
                    e.relative_days.to_string(),
                    scenes,
                    e.event.characters.clone(),
                    e.event.location.clone(),
                ].iter().map(|f| csv_escape(f)).collect::<Vec<_>>().join(","));
                out.push('\n');
            }
            out
        } else {
            let mut out = format!("# 时间线报告《{}》\n\n", self.meta.name);
            let mut current_tl = String::new();
            for e in &events {
                if e.timeline_id != current_tl {
                    current_tl = e.timeline_id.clone();
                    out.push_str(&format!("\n## {}\n\n",
                        tl_title.get(&current_tl).cloned().unwrap_or_else(|| current_tl.clone())));
                }
                let scenes = e.scene_ids.iter()
                    .map(|id| scene_title.get(id).cloned().unwrap_or_else(|| id.clone()))
                    .collect::<Vec<_>>().join("、");
                out.push_str(&format!(
                    "- **{}**（排序 {} · {}）人物：{} 地点：{} 关联场景：{}\n",
                    e.event.title, e.event.story_sort, e.time_label(),
                    e.event.characters, e.event.location,
                    if scenes.is_empty() { "—".into() } else { scenes }));
            }
            out
        }
    }

    pub fn export_timeline_report(
        &mut self, timeline_id: Option<&str>, format: &str,
    ) -> Result<PathBuf> {
        self.ensure_writable("导出时间线报告")?;
        let ext = if format == "csv" { "csv" } else { "md" };
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("timeline-report-{}.{ext}", now_secs()));
        atomic_write(&path, self.render_timeline_report(timeline_id, format).as_bytes())?;
        Ok(path)
    }
}

// =====================================================================
// R-22 专业剧本模式
// =====================================================================

/// Project kinds. Screenplay/stage/audio share characters, world,
/// timeline, versions and AI with novel mode — only the editor
/// element model differs.
pub const PROJECT_KINDS: [(&str, &str); 4] = [
    ("novel", "小说"), ("screenplay", "剧本"),
    ("stage", "舞台剧"), ("audio", "广播剧"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementKind {
    SceneHeading,
    Action,
    Character,
    Parenthetical,
    Dialogue,
    Transition,
}

impl ElementKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SceneHeading => "scene_heading", Self::Action => "action",
            Self::Character => "character", Self::Parenthetical => "parenthetical",
            Self::Dialogue => "dialogue", Self::Transition => "transition",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "scene_heading" => Self::SceneHeading, "character" => Self::Character,
            "parenthetical" => Self::Parenthetical, "dialogue" => Self::Dialogue,
            "transition" => Self::Transition, _ => Self::Action,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::SceneHeading => "场景头", Self::Action => "动作",
            Self::Character => "角色", Self::Parenthetical => "括号说明",
            Self::Dialogue => "对话", Self::Transition => "转场",
        }
    }
    /// Ctrl+1..6 element switching (Final Draft order).
    pub fn from_ctrl_digit(d: char) -> Option<Self> {
        Some(match d {
            '1' => Self::SceneHeading, '2' => Self::Action,
            '3' => Self::Character, '4' => Self::Parenthetical,
            '5' => Self::Dialogue, '6' => Self::Transition,
            _ => return None,
        })
    }
    /// Enter state machine: what the next element becomes.
    pub fn next_on_enter(&self) -> Self {
        match self {
            Self::SceneHeading => Self::Action,
            Self::Action => Self::Action,
            Self::Character => Self::Dialogue,
            Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Action,
            Self::Transition => Self::SceneHeading,
        }
    }
    /// Tab state machine: cycles the "who speaks next" chain.
    pub fn next_on_tab(&self) -> Self {
        match self {
            Self::Action => Self::Character,
            Self::Character => Self::Parenthetical,
            Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Character,
            Self::SceneHeading => Self::Character,
            Self::Transition => Self::SceneHeading,
        }
    }
    /// (indent columns, width columns, alignment) in a 60-column
    /// Courier page — the classic screenplay layout.
    pub fn layout(&self) -> (usize, usize, &'static str) {
        match self {
            Self::SceneHeading => (0, 60, "left"),
            Self::Action => (0, 60, "left"),
            Self::Character => (22, 30, "left"),
            Self::Parenthetical => (16, 25, "left"),
            Self::Dialogue => (10, 35, "left"),
            Self::Transition => (0, 60, "right"),
        }
    }
}

/// Auto-format one element's text: scene headings, character names
/// and transitions are upper-cased (ASCII); parentheticals get
/// their parentheses. Chinese text is untouched.
pub fn format_element_text(kind: ElementKind, text: &str) -> String {
    let t = text.trim();
    match kind {
        ElementKind::SceneHeading | ElementKind::Character | ElementKind::Transition => {
            t.to_uppercase()
        }
        ElementKind::Parenthetical => {
            let inner = t.trim_start_matches(['(', '（']).trim_end_matches([')', '）']);
            format!("({inner})")
        }
        _ => t.to_string(),
    }
}

/// Render one element as laid-out plain-text lines (wrapped to its
/// column width, indented / right-aligned per element kind).
pub fn render_element_lines(kind: ElementKind, text: &str) -> Vec<String> {
    let (indent, width, align) = kind.layout();
    let formatted = format_element_text(kind, text);
    let mut lines = Vec::new();
    for para in formatted.lines() {
        // wrap by display columns (CJK = 2)
        let mut cur = String::new();
        let mut cur_w = 0usize;
        for c in para.chars() {
            let w = if (c as u32) >= 0x1100 { 2 } else { 1 };
            if cur_w + w > width && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0;
            }
            cur.push(c);
            cur_w += w;
        }
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines.into_iter().map(|l| {
        if align == "right" {
            let w: usize = l.chars().map(|c| if (c as u32) >= 0x1100 { 2 } else { 1 }).sum();
            format!("{}{}", " ".repeat(60usize.saturating_sub(w)), l)
        } else {
            format!("{}{}", " ".repeat(indent), l)
        }
    }).collect()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScriptElement {
    pub id: String,
    pub scene_id: String,
    pub sort: i64,
    pub kind: String,
    pub text: String,
    /// Non-empty = part of a dual-dialogue pair with this group id.
    pub dual_group: String,
    pub revision_color: String,
}

impl ScriptElement {
    pub fn element_kind(&self) -> ElementKind {
        ElementKind::parse(&self.kind)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScreenplaySettings {
    pub title: String,
    pub author: String,
    pub contact: String,
    pub header: String,
    pub revision_color: String,
    pub scene_numbers_locked: bool,
    pub show_page_numbers: bool,
    pub show_scene_numbers: bool,
}

impl Default for ScreenplaySettings {
    fn default() -> Self {
        Self {
            title: String::new(), author: String::new(), contact: String::new(),
            header: String::new(), revision_color: String::new(),
            scene_numbers_locked: false, show_page_numbers: true,
            show_scene_numbers: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptIssue {
    /// undefined_character / empty_scene / inconsistent_format /
    /// consecutive_action / missing_heading / dialogue_too_long /
    /// orphan_dialogue / empty_element
    pub kind: String,
    pub message: String,
    pub scene_id: String,
    pub scene_title: String,
    pub element_id: String,
    /// Machine-applicable fix id ("" = suggestion only). Applying
    /// always requires explicit user confirmation.
    pub fix: String,
    pub fix_label: String,
}

/// One laid-out screenplay page.
#[derive(Clone, Debug)]
pub struct ScriptPage {
    pub number: usize,
    /// "1", or "1A" for revision-inserted pages.
    pub label: String,
    pub lines: Vec<String>,
}

/// Paginate laid-out elements. `scene_numbers` maps scene_id ->
/// printed number, prefixed to its first heading line. Dual
/// dialogue pairs render side by side. A heading never sits alone
/// at a page bottom (kept with the next line).
pub fn paginate_script(
    elements: &[ScriptElement],
    scene_numbers: &HashMap<String, String>,
    lines_per_page: usize,
) -> Vec<ScriptPage> {
    let lpp = lines_per_page.max(10);
    // Build display lines, merging dual-dialogue pairs.
    let mut display: Vec<(String, bool)> = Vec::new(); // (line, is_heading)
    let mut i = 0;
    while i < elements.len() {
        let el = &elements[i];
        if !el.dual_group.is_empty() {
            // collect the whole dual group (two character blocks)
            let mut j = i;
            let mut blocks: Vec<Vec<String>> = Vec::new();
            let mut cur: Vec<String> = Vec::new();
            while j < elements.len() && elements[j].dual_group == el.dual_group {
                let e = &elements[j];
                if e.element_kind() == ElementKind::Character && !cur.is_empty() {
                    blocks.push(std::mem::take(&mut cur));
                }
                let (indent, width, _) = e.element_kind().layout();
                let _ = indent;
                for l in render_element_lines(e.element_kind(), &e.text) {
                    cur.push(l.trim_start().to_string());
                    let _ = width;
                }
                j += 1;
            }
            if !cur.is_empty() {
                blocks.push(cur);
            }
            if blocks.len() >= 2 {
                let (a, b) = (&blocks[0], &blocks[1]);
                for k in 0..a.len().max(b.len()) {
                    let left = a.get(k).cloned().unwrap_or_default();
                    let right = b.get(k).cloned().unwrap_or_default();
                    display.push((format!("{left:<30} {right}"), false));
                }
            } else {
                for l in blocks.into_iter().flatten() {
                    display.push((l, false));
                }
            }
            display.push((String::new(), false));
            i = j;
            continue;
        }
        let kind = el.element_kind();
        let mut lines = render_element_lines(kind, &el.text);
        if kind == ElementKind::SceneHeading {
            if let Some(num) = scene_numbers.get(&el.scene_id) {
                if let Some(first) = lines.first_mut() {
                    *first = format!("{num}  {first}");
                }
            }
        }
        for l in lines {
            display.push((l, kind == ElementKind::SceneHeading));
        }
        display.push((String::new(), false));
        i += 1;
    }
    // Page breaks with heading keep-with-next.
    let mut pages: Vec<ScriptPage> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut idx = 0;
    while idx < display.len() {
        let (line, is_heading) = &display[idx];
        if cur.len() >= lpp
            || (*is_heading && cur.len() + 2 > lpp && !cur.is_empty())
        {
            let n = pages.len() + 1;
            pages.push(ScriptPage { number: n, label: n.to_string(), lines: std::mem::take(&mut cur) });
        }
        cur.push(line.clone());
        idx += 1;
    }
    if !cur.is_empty() || pages.is_empty() {
        let n = pages.len() + 1;
        pages.push(ScriptPage { number: n, label: n.to_string(), lines: cur });
    }
    pages
}

/// Scene numbering with locked numbers: unlocked scenes number
/// sequentially; when numbers are locked, inserted scenes between
/// locked neighbours get A/B suffixes (2A, 2B…) instead of
/// renumbering the locked ones (Final Draft behaviour).
pub fn compute_scene_numbers(
    scene_ids: &[String],
    locked: &HashMap<String, String>,
    lock_all: bool,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut next = 1i64;
    let mut last_number: Option<i64> = None;
    let mut suffix = 0u8; // 0 = none, 1 = A …
    for id in scene_ids {
        if let Some(num) = locked.get(id).filter(|n| !n.is_empty()) {
            out.push((id.clone(), num.clone()));
            if let Ok(v) = num.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<i64>() {
                last_number = Some(v);
                next = v + 1;
                suffix = 0;
            }
            continue;
        }
        if lock_all {
            if let Some(base) = last_number {
                suffix += 1;
                let letter = (b'A' + suffix - 1) as char;
                out.push((id.clone(), format!("{base}{letter}")));
                continue;
            }
        }
        out.push((id.clone(), next.to_string()));
        last_number = Some(next);
        next += 1;
        suffix = 0;
    }
    out
}

/// Parse a scene heading into (int_ext, location, day_night).
pub fn parse_scene_heading(text: &str) -> (String, String, String) {
    let t = text.trim().to_uppercase();
    let int_ext = if t.starts_with("INT./EXT") || t.starts_with("内外") {
        "INT./EXT."
    } else if t.starts_with("INT") || t.starts_with('内') {
        "INT."
    } else if t.starts_with("EXT") || t.starts_with('外') {
        "EXT."
    } else {
        ""
    }.to_string();
    let rest = t
        .trim_start_matches("INT./EXT.").trim_start_matches("INT./EXT")
        .trim_start_matches("INT.").trim_start_matches("EXT.")
        .trim_start_matches("INT").trim_start_matches("EXT")
        .trim_start_matches(['内', '外', '景', '.', '。', ' '])
        .to_string();
    let (location, day_night) = match rest.rsplit_once(['-', '—']) {
        Some((loc, dn)) => (loc.trim().to_string(), dn.trim().to_string()),
        None => (rest.trim().to_string(), String::new()),
    };
    (int_ext, location, day_night)
}

#[derive(Clone, Debug, Default)]
pub struct ProductionReport {
    pub scene_count: usize,
    pub page_count: usize,
    /// character -> dialogue element count
    pub character_dialogue: Vec<(String, usize)>,
    pub locations: Vec<(String, usize)>,
    pub int_ext: Vec<(String, usize)>,
    pub day_night: Vec<(String, usize)>,
    pub headings: Vec<(String, String, String, String)>, // number, int_ext, location, day_night
}

impl ProductionReport {
    pub fn render_markdown(&self, title: &str) -> String {
        let mut out = format!(
            "# 制作报表《{title}》\n\n场景 {} · 预计页数 {}\n\n## 角色（对话段数）\n\n",
            self.scene_count, self.page_count);
        for (name, n) in &self.character_dialogue {
            out.push_str(&format!("- {name}: {n}\n"));
        }
        out.push_str("\n## 地点\n\n");
        for (name, n) in &self.locations {
            out.push_str(&format!("- {name}: {n}\n"));
        }
        out.push_str("\n## 内外景 / 日夜\n\n");
        for (name, n) in self.int_ext.iter().chain(self.day_night.iter()) {
            out.push_str(&format!("- {name}: {n}\n"));
        }
        out.push_str("\n## 场景清单\n\n| 场景号 | 内外 | 地点 | 日夜 |\n|---|---|---|---|\n");
        for (num, ie, loc, dn) in &self.headings {
            out.push_str(&format!("| {num} | {ie} | {loc} | {dn} |\n"));
        }
        out
    }
    pub fn render_csv(&self) -> String {
        let mut out = String::from("scene_number,int_ext,location,day_night\n");
        for (num, ie, loc, dn) in &self.headings {
            out.push_str(&[num, ie, loc, dn].iter()
                .map(|f| csv_escape(f)).collect::<Vec<_>>().join(","));
            out.push('\n');
        }
        out
    }
}

impl Project {
    pub fn project_kind(&self) -> String {
        let k = self.project_config_get("project_kind").unwrap_or_default();
        if PROJECT_KINDS.iter().any(|(id, _)| *id == k) { k } else { "novel".into() }
    }

    pub fn set_project_kind(&mut self, kind: &str) -> Result<()> {
        self.ensure_writable("切换项目类型")?;
        anyhow::ensure!(PROJECT_KINDS.iter().any(|(id, _)| *id == kind),
            "未知项目类型: {kind}（可选 novel/screenplay/stage/audio）");
        self.project_config_set("project_kind", kind)
    }

    pub fn screenplay_settings(&self) -> ScreenplaySettings {
        let mut s: ScreenplaySettings = self.project_config_get("screenplay_settings")
            .and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        if s.title.is_empty() {
            s.title = self.meta.name.clone();
        }
        s
    }

    pub fn save_screenplay_settings(&mut self, s: &ScreenplaySettings) -> Result<()> {
        self.ensure_writable("保存剧本设置")?;
        self.project_config_set("screenplay_settings", &serde_json::to_string(s)?)
    }

    pub fn script_elements(&self, scene_id: &str) -> Vec<ScriptElement> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,sort,kind,text,dual_group,revision_color \
             FROM screenplay_elements WHERE scene_id=?1 ORDER BY sort, id")
        else { return Vec::new() };
        let rows = stmt.query_map(params![scene_id], |r| Ok(ScriptElement {
            id: r.get(0)?, scene_id: r.get(1)?, sort: r.get(2)?,
            kind: r.get(3)?, text: r.get(4)?, dual_group: r.get(5)?,
            revision_color: r.get(6)?,
        }));
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    /// All elements in manuscript scene order (shared structure
    /// with novel mode: same chapters/scenes).
    pub fn all_script_elements(&self) -> Vec<ScriptElement> {
        self.all_scenes().iter()
            .flat_map(|sc| self.script_elements(&sc.id)).collect()
    }

    pub fn save_script_element(&mut self, el: &mut ScriptElement) -> Result<()> {
        self.ensure_writable("保存剧本元素")?;
        let kind = ElementKind::parse(&el.kind);
        el.kind = kind.as_str().into();
        el.text = format_element_text(kind, &el.text);
        if el.id.is_empty() {
            el.id = new_id("el");
            el.sort = self.script_elements(&el.scene_id).len() as i64;
        }
        self.conn.execute(
            "INSERT INTO screenplay_elements(id,scene_id,sort,kind,text,dual_group,revision_color,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(id) DO UPDATE SET \
             scene_id=?2,sort=?3,kind=?4,text=?5,dual_group=?6,revision_color=?7,updated_at=?8",
            params![el.id, el.scene_id, el.sort, el.kind, el.text,
                    el.dual_group, el.revision_color, now_secs()],
        )?;
        self.touch();
        Ok(())
    }

    pub fn add_script_element(
        &mut self, scene_id: &str, kind: ElementKind, text: &str,
    ) -> Result<ScriptElement> {
        let mut el = ScriptElement {
            scene_id: scene_id.into(), kind: kind.as_str().into(),
            text: text.into(), ..Default::default()
        };
        self.save_script_element(&mut el)?;
        Ok(el)
    }

    pub fn delete_script_element(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("删除剧本元素")?;
        self.conn.execute("DELETE FROM screenplay_elements WHERE id=?1", params![id])?;
        self.touch();
        Ok(())
    }

    pub fn reorder_script_elements(&mut self, scene_id: &str, ids: &[String]) -> Result<()> {
        self.ensure_writable("剧本元素排序")?;
        for (i, id) in ids.iter().enumerate() {
            self.conn.execute(
                "UPDATE screenplay_elements SET sort=?1 WHERE id=?2 AND scene_id=?3",
                params![i as i64, id, scene_id])?;
        }
        Ok(())
    }

    /// Mark two consecutive character blocks as dual dialogue
    /// (rendered side by side), or clear with an empty group.
    pub fn set_dual_dialogue(&mut self, element_ids: &[String], group: &str) -> Result<()> {
        self.ensure_writable("设置双人对话")?;
        for id in element_ids {
            self.conn.execute(
                "UPDATE screenplay_elements SET dual_group=?1 WHERE id=?2",
                params![group, id])?;
        }
        Ok(())
    }

    pub fn locked_scene_numbers(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT scene_id, scene_number FROM screenplay_scenes WHERE locked=1") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for (k, v) in rows.flatten() {
                    map.insert(k, v);
                }
            }
        }
        map
    }

    pub fn scene_numbers(&self) -> Vec<(String, String)> {
        let ids: Vec<String> = self.all_scenes().iter().map(|s| s.id.clone()).collect();
        compute_scene_numbers(&ids, &self.locked_scene_numbers(),
            self.screenplay_settings().scene_numbers_locked)
    }

    /// Lock the current numbering (subsequent inserts get A/B
    /// pages/numbers), or unlock one scene.
    pub fn lock_scene_numbers(&mut self) -> Result<Vec<(String, String)>> {
        self.ensure_writable("锁定场景号")?;
        let numbers = self.scene_numbers();
        for (scene_id, num) in &numbers {
            self.conn.execute(
                "INSERT INTO screenplay_scenes(scene_id,scene_number,locked,updated_at) \
                 VALUES(?1,?2,1,?3) ON CONFLICT(scene_id) DO UPDATE SET \
                 scene_number=?2,locked=1,updated_at=?3",
                params![scene_id, num, now_secs()])?;
        }
        let mut s = self.screenplay_settings();
        s.scene_numbers_locked = true;
        self.save_screenplay_settings(&s)?;
        Ok(numbers)
    }

    pub fn unlock_scene_number(&mut self, scene_id: &str) -> Result<()> {
        self.ensure_writable("解锁场景号")?;
        self.conn.execute(
            "UPDATE screenplay_scenes SET locked=0 WHERE scene_id=?1", params![scene_id])?;
        Ok(())
    }

    pub fn set_scene_revision_color(&mut self, scene_id: &str, color: &str) -> Result<()> {
        self.ensure_writable("设置场景修订色")?;
        self.conn.execute(
            "INSERT INTO screenplay_scenes(scene_id,revision_color,updated_at) \
             VALUES(?1,?2,?3) ON CONFLICT(scene_id) DO UPDATE SET \
             revision_color=?2,updated_at=?3",
            params![scene_id, color, now_secs()])?;
        Ok(())
    }

    /// Format Assistant: report-only checks (≥5 error classes).
    /// Nothing is modified; fixes need explicit confirmation via
    /// [`Project::apply_script_fix`].
    pub fn format_assistant(&self) -> Vec<ScriptIssue> {
        let mut issues = Vec::new();
        let known: HashSet<String> = self.characters().iter()
            .flat_map(|c| {
                let mut names = vec![c.name.to_uppercase()];
                names.extend(c.aliases.split(['/', '、', ',', '，'])
                    .map(|a| a.trim().to_uppercase()).filter(|a| !a.is_empty()));
                names
            }).collect();
        for scene in self.all_scenes() {
            let els = self.script_elements(&scene.id);
            let push = |issues: &mut Vec<ScriptIssue>, kind: &str, msg: String,
                        el_id: &str, fix: &str, fix_label: &str| {
                issues.push(ScriptIssue {
                    kind: kind.into(), message: msg,
                    scene_id: scene.id.clone(), scene_title: scene.title.clone(),
                    element_id: el_id.into(), fix: fix.into(),
                    fix_label: fix_label.into(),
                });
            };
            if els.is_empty() {
                if self.project_kind() != "novel" {
                    push(&mut issues, "empty_scene",
                        format!("场景「{}」没有任何剧本元素", scene.title), "", "", "");
                }
                continue;
            }
            let has_heading = els.iter()
                .any(|e| e.element_kind() == ElementKind::SceneHeading);
            if !has_heading {
                push(&mut issues, "missing_heading",
                    format!("场景「{}」缺少场景头（INT./EXT. 地点 - 日/夜）", scene.title),
                    &els[0].id, "insert_heading", "在开头插入场景头");
            }
            let mut action_run = 0usize;
            let mut action_run_first = String::new();
            let mut prev_kind: Option<ElementKind> = None;
            for (idx, el) in els.iter().enumerate() {
                let kind = el.element_kind();
                if el.text.trim().is_empty() {
                    push(&mut issues, "empty_element",
                        format!("场景「{}」有空{}元素", scene.title, kind.label()),
                        &el.id, "delete_empty", "删除空元素");
                }
                match kind {
                    ElementKind::SceneHeading => {
                        let (ie, _, dn) = parse_scene_heading(&el.text);
                        if ie.is_empty() || dn.is_empty() {
                            push(&mut issues, "inconsistent_format",
                                format!("场景头「{}」格式不完整（应为 INT./EXT. 地点 - 日/夜）", el.text),
                                &el.id, "", "");
                        }
                        if el.text != el.text.to_uppercase() {
                            push(&mut issues, "inconsistent_format",
                                format!("场景头「{}」未大写", el.text),
                                &el.id, "uppercase", "改为大写");
                        }
                        // empty scene: heading with nothing after it
                        let rest_has_content = els[idx + 1..].iter().any(|e| {
                            matches!(e.element_kind(),
                                ElementKind::Action | ElementKind::Dialogue)
                                && !e.text.trim().is_empty()
                        });
                        if !rest_has_content {
                            push(&mut issues, "empty_scene",
                                format!("场景头「{}」之后没有动作或对话（空场景）", el.text),
                                &el.id, "", "");
                        }
                    }
                    ElementKind::Character => {
                        let name = el.text.trim().to_uppercase();
                        if !known.is_empty() && !known.contains(&name) {
                            push(&mut issues, "undefined_character",
                                format!("角色「{}」未在人物档案中定义", el.text),
                                &el.id, "add_character", "加入人物档案");
                        }
                        if el.text != el.text.to_uppercase() {
                            push(&mut issues, "inconsistent_format",
                                format!("角色名「{}」未大写", el.text),
                                &el.id, "uppercase", "改为大写");
                        }
                    }
                    ElementKind::Dialogue => {
                        if !matches!(prev_kind,
                            Some(ElementKind::Character) | Some(ElementKind::Parenthetical)
                            | Some(ElementKind::Dialogue)) {
                            push(&mut issues, "orphan_dialogue",
                                "对话前没有角色名（孤儿对话）".into(),
                                &el.id, "", "");
                        }
                        if el.text.chars().count() > 220 {
                            push(&mut issues, "dialogue_too_long",
                                format!("对话过长（{} 字，建议拆分或加括号说明）",
                                    el.text.chars().count()),
                                &el.id, "split_dialogue", "在句中拆为两段");
                        }
                    }
                    ElementKind::Action => {
                        if action_run == 0 {
                            action_run_first = el.id.clone();
                        }
                        action_run += 1;
                        if action_run == 4 {
                            push(&mut issues, "consecutive_action",
                                "连续 4 段以上动作描写，建议合并或插入对话/转场".into(),
                                &action_run_first, "merge_action", "合并连续动作段");
                        }
                    }
                    _ => {}
                }
                if kind != ElementKind::Action {
                    action_run = 0;
                }
                prev_kind = Some(kind);
            }
        }
        issues
    }

    /// Apply one Format Assistant fix. `confirmed` must be true —
    /// the assistant never edits on its own.
    pub fn apply_script_fix(&mut self, issue: &ScriptIssue, confirmed: bool) -> Result<()> {
        self.ensure_writable("应用剧本格式修复")?;
        anyhow::ensure!(confirmed, "格式修复需要用户确认后才能应用（未修改任何内容）");
        anyhow::ensure!(!issue.fix.is_empty(), "该问题只有建议、没有一键修复");
        let scene_id = issue.scene_id.clone();
        let mut els = self.script_elements(&scene_id);
        match issue.fix.as_str() {
            "uppercase" => {
                if let Some(el) = els.iter_mut().find(|e| e.id == issue.element_id) {
                    el.text = el.text.to_uppercase();
                    let mut el = el.clone();
                    self.save_script_element(&mut el)?;
                }
            }
            "delete_empty" => self.delete_script_element(&issue.element_id)?,
            "insert_heading" => {
                let scene = self.all_scenes().into_iter()
                    .find(|s| s.id == scene_id);
                let loc = scene.as_ref().map(|s| s.location.clone())
                    .filter(|l| !l.is_empty()).unwrap_or_else(|| "未定地点".into());
                let mut el = ScriptElement {
                    scene_id: scene_id.clone(), sort: -1,
                    kind: "scene_heading".into(),
                    text: format!("INT. {loc} - DAY"), ..Default::default()
                };
                self.save_script_element(&mut el)?;
                let ids: Vec<String> = std::iter::once(el.id.clone())
                    .chain(els.iter().map(|e| e.id.clone())).collect();
                self.reorder_script_elements(&scene_id, &ids)?;
            }
            "add_character" => {
                if let Some(el) = els.iter().find(|e| e.id == issue.element_id) {
                    let mut c = Character { name: el.text.trim().into(), ..Default::default() };
                    self.save_character(&mut c)?;
                }
            }
            "merge_action" => {
                let start = els.iter().position(|e| e.id == issue.element_id)
                    .context("找不到要合并的动作段")?;
                let mut merged = els[start].text.clone();
                let mut remove = Vec::new();
                for el in &els[start + 1..] {
                    if el.element_kind() != ElementKind::Action {
                        break;
                    }
                    merged.push('\n');
                    merged.push_str(&el.text);
                    remove.push(el.id.clone());
                }
                let mut first = els[start].clone();
                first.text = merged;
                self.save_script_element(&mut first)?;
                for id in remove {
                    self.delete_script_element(&id)?;
                }
            }
            "split_dialogue" => {
                if let Some(pos) = els.iter().position(|e| e.id == issue.element_id) {
                    let text = els[pos].text.clone();
                    let mid = text.char_indices().nth(text.chars().count() / 2)
                        .map(|(i, _)| i).unwrap_or(text.len() / 2);
                    let split_at = text[..mid].rfind(['。', '！', '？', '.', '!', '?'])
                        .map(|i| i + text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1))
                        .unwrap_or(mid);
                    let (a, b) = text.split_at(split_at);
                    let mut first = els[pos].clone();
                    first.text = a.trim().into();
                    self.save_script_element(&mut first)?;
                    let mut second = ScriptElement {
                        scene_id: scene_id.clone(), kind: "dialogue".into(),
                        text: b.trim().into(), ..Default::default()
                    };
                    self.save_script_element(&mut second)?;
                    els = self.script_elements(&scene_id);
                    let mut ids: Vec<String> = els.iter()
                        .filter(|e| e.id != second.id).map(|e| e.id.clone()).collect();
                    let at = ids.iter().position(|id| *id == first.id)
                        .map(|i| i + 1).unwrap_or(ids.len());
                    ids.insert(at, second.id.clone());
                    self.reorder_script_elements(&scene_id, &ids)?;
                }
            }
            other => anyhow::bail!("未知修复类型: {other}"),
        }
        Ok(())
    }

    pub fn production_report(&self) -> ProductionReport {
        let numbers: HashMap<String, String> = self.scene_numbers().into_iter().collect();
        let elements = self.all_script_elements();
        let pages = paginate_script(&elements, &numbers, 55);
        let mut report = ProductionReport {
            scene_count: self.all_scenes().len(),
            page_count: pages.len(),
            ..Default::default()
        };
        let mut dialogue: HashMap<String, usize> = HashMap::new();
        let mut current_character = String::new();
        let mut locations: HashMap<String, usize> = HashMap::new();
        let mut int_ext: HashMap<String, usize> = HashMap::new();
        let mut day_night: HashMap<String, usize> = HashMap::new();
        for el in &elements {
            match el.element_kind() {
                ElementKind::Character => current_character = el.text.trim().into(),
                ElementKind::Dialogue => {
                    if !current_character.is_empty() {
                        *dialogue.entry(current_character.clone()).or_default() += 1;
                    }
                }
                ElementKind::SceneHeading => {
                    let (ie, loc, dn) = parse_scene_heading(&el.text);
                    *locations.entry(loc.clone()).or_default() += 1;
                    if !ie.is_empty() {
                        *int_ext.entry(ie.clone()).or_default() += 1;
                    }
                    if !dn.is_empty() {
                        *day_night.entry(dn.clone()).or_default() += 1;
                    }
                    report.headings.push((
                        numbers.get(&el.scene_id).cloned().unwrap_or_default(),
                        ie, loc, dn));
                }
                _ => {}
            }
        }
        let sorted = |m: HashMap<String, usize>| {
            let mut v: Vec<(String, usize)> = m.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            v
        };
        report.character_dialogue = sorted(dialogue);
        report.locations = sorted(locations);
        report.int_ext = sorted(int_ext);
        report.day_night = sorted(day_night);
        report
    }

    pub fn export_production_report(&mut self, format: &str) -> Result<PathBuf> {
        self.ensure_writable("导出制作报表")?;
        let report = self.production_report();
        let (ext, text) = if format == "csv" {
            ("csv", report.render_csv())
        } else {
            ("md", report.render_markdown(&self.meta.name))
        };
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("production-report-{}.{ext}", now_secs()));
        atomic_write(&path, text.as_bytes())?;
        Ok(path)
    }

    /// Full screenplay plain text with title page, headers, page
    /// numbers and scene numbers — the exact layout the PDF export
    /// is built from (pagination verified in tests).
    pub fn render_screenplay_text(&self) -> String {
        let s = self.screenplay_settings();
        let numbers: HashMap<String, String> = if s.show_scene_numbers {
            self.scene_numbers().into_iter().collect()
        } else {
            HashMap::new()
        };
        let pages = paginate_script(&self.all_script_elements(), &numbers, 55);
        let mut out = String::new();
        // Title page
        out.push_str(&format!("\n\n\n{:^60}\n\n{:^60}\n\n{:^60}\n\n{:^60}\n",
            s.title.to_uppercase(), "编剧 Written by", s.author, s.contact));
        out.push_str("\n\u{c}\n"); // form feed = page break
        for page in &pages {
            if !s.header.is_empty() {
                out.push_str(&format!("{}\n", s.header));
            }
            if s.show_page_numbers {
                out.push_str(&format!("{:>60}\n", format!("{}.", page.label)));
            }
            for line in &page.lines {
                out.push_str(line);
                out.push('\n');
            }
            out.push_str("\n\u{c}\n");
        }
        out
    }

    /// Export the screenplay as a basic-layout PDF (title page,
    /// Courier-style columns via the text layout, page numbers,
    /// scene numbers). Built fully in memory first; a failure
    /// leaves the project untouched.
    pub fn export_screenplay_pdf(&mut self) -> Result<PathBuf> {
        self.ensure_writable("导出剧本 PDF")?;
        let text = self.render_screenplay_text();
        let paras: Vec<(Option<&str>, String)> = text.lines()
            .map(|l| (None, if l == "\u{c}" { String::new() } else { l.to_string() }))
            .collect();
        let bytes = crate::export::build_pdf(&paras)
            .context("剧本 PDF 生成失败（原项目未修改）")?;
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("screenplay-{}.pdf", now_secs()));
        atomic_write(&path, &bytes)?;
        Ok(path)
    }

    /// Novel scene -> screenplay elements draft. Heuristic and
    /// explicitly a draft: quoted paragraphs become dialogue,
    /// everything else action, a heading is synthesised from the
    /// scene location. Requires confirmation; refuses to overwrite
    /// existing elements unless `replace` is set.
    pub fn convert_scene_to_script(
        &mut self, scene_id: &str, confirmed: bool, replace: bool,
    ) -> Result<usize> {
        self.ensure_writable("小说场景转剧本")?;
        anyhow::ensure!(confirmed, "小说转剧本需要用户确认（未修改任何内容）");
        let existing = self.script_elements(scene_id);
        anyhow::ensure!(existing.is_empty() || replace,
            "该场景已有 {} 个剧本元素；确认替换后重试", existing.len());
        if replace {
            for el in &existing {
                self.delete_script_element(&el.id)?;
            }
        }
        let scene = self.all_scenes().into_iter().find(|s| s.id == scene_id)
            .context("场景不存在")?;
        let loc = if scene.location.is_empty() { "未定地点".into() } else { scene.location.clone() };
        self.add_script_element(scene_id, ElementKind::SceneHeading,
            &format!("INT. {loc} - DAY"))?;
        let body = self.read_scene_body(scene_id, "zh");
        let mut count = 1;
        for para in body.split("\n\n").map(|p| p.trim()).filter(|p| !p.is_empty()) {
            let quoted = (para.starts_with('“') && para.ends_with('”'))
                || (para.starts_with('「') && para.ends_with('」'))
                || (para.starts_with('"') && para.ends_with('"'));
            if quoted {
                self.add_script_element(scene_id, ElementKind::Character, "未定角色")?;
                self.add_script_element(scene_id, ElementKind::Dialogue,
                    para.trim_matches(['“', '”', '「', '」', '"']))?;
                count += 2;
            } else {
                self.add_script_element(scene_id, ElementKind::Action, para)?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// Screenplay elements -> novel scene body (Markdown). The
    /// previous body is snapshotted by write_scene_body first.
    pub fn convert_script_to_novel(&mut self, scene_id: &str, confirmed: bool) -> Result<()> {
        self.ensure_writable("剧本转小说场景")?;
        anyhow::ensure!(confirmed, "剧本转小说需要用户确认（未修改任何内容）");
        let els = self.script_elements(scene_id);
        anyhow::ensure!(!els.is_empty(), "该场景没有剧本元素可转换");
        let mut out = String::new();
        for el in &els {
            match el.element_kind() {
                ElementKind::SceneHeading => out.push_str(&format!("【{}】\n\n", el.text)),
                ElementKind::Character => out.push_str(&format!("{}：", el.text)),
                ElementKind::Parenthetical => out.push_str(&format!("{} ", el.text)),
                ElementKind::Dialogue => out.push_str(&format!("“{}”\n\n", el.text)),
                ElementKind::Transition => out.push_str(&format!("（{}）\n\n", el.text)),
                ElementKind::Action => out.push_str(&format!("{}\n\n", el.text)),
            }
        }
        self.write_scene_body(scene_id, "zh", out.trim())
    }
}

// =====================================================================
// R-26 多语言扩展（源语言 + 1..N 目标语言，不写死中英）
// =====================================================================

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProjectLanguage {
    pub code: String,
    /// source / target
    pub role: String,
    pub label: String,
    pub sort: i64,
    /// Acceptable target/source character ratio band (0 = unset).
    pub ratio_min: f64,
    pub ratio_max: f64,
    /// fullwidth / halfwidth / … punctuation profile label.
    pub punctuation: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranslationRow {
    pub scene_id: String,
    pub chapter_title: String,
    pub scene_title: String,
    pub lang: String,
    /// translated / untranslated / review / stale
    pub status: String,
    pub source_chars: usize,
    pub target_chars: usize,
    pub ratio: f64,
    pub ratio_ok: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TranslationDashboard {
    pub lang: String,
    pub rows: Vec<TranslationRow>,
    pub translated: usize,
    pub untranslated: usize,
    pub review: usize,
    pub stale: usize,
}

#[derive(Clone, Debug, Default)]
pub struct GlossaryEntry {
    pub term: Term,
    pub aliases: String,
    pub pos: String,
    pub case_rule: String,
    pub plural_rule: String,
    pub forbidden: String,
    pub example: String,
    /// (lang, translation, aliases, forbidden, example)
    pub translations: Vec<(String, String, String, String, String)>,
}

/// Punctuation localisation hints (report-only): fullwidth profile
/// expects ，。！？；： and 「」/“”; halfwidth expects ,.!?;: and "".
pub fn punctuation_hints(text: &str, profile: &str) -> Vec<String> {
    let mut hints = Vec::new();
    if profile == "fullwidth" {
        for (half, full) in [(',', '，'), ('.', '。'), ('!', '！'), ('?', '？'),
                             (';', '；'), (':', '：')] {
            // halfwidth punctuation between CJK chars
            let chars: Vec<char> = text.chars().collect();
            let bad = chars.windows(2).any(|w| {
                w[0] as u32 >= 0x4E00 && w[1] == half
            });
            if bad {
                hints.push(format!("中文语境出现半角「{half}」，建议全角「{full}」"));
            }
        }
        if text.contains('"') {
            hints.push("出现直引号 \"，中文建议用“”或「」".into());
        }
    } else if profile == "halfwidth" {
        for full in ['，', '。', '！', '？', '；', '：', '“', '”', '「', '」'] {
            if text.contains(full) {
                hints.push(format!("半角标点语境出现全角「{full}」，建议转换"));
            }
        }
    }
    hints
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&gt;", ">").replace("&lt;", "<")
        .replace("&amp;", "&")
}

impl Project {
    pub fn languages(&self) -> Vec<ProjectLanguage> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT code,role,label,sort,ratio_min,ratio_max,punctuation \
             FROM project_languages ORDER BY sort, code")
        else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(ProjectLanguage {
            code: r.get(0)?, role: r.get(1)?, label: r.get(2)?,
            sort: r.get(3)?, ratio_min: r.get(4)?, ratio_max: r.get(5)?,
            punctuation: r.get(6)?,
        }));
        let mut langs: Vec<ProjectLanguage> = match rows {
            Ok(it) => it.flatten().collect(), Err(_) => Vec::new(),
        };
        if langs.is_empty() {
            // Read-only open of a pre-v1.0 database: legacy pair.
            langs = vec![
                ProjectLanguage { code: "zh".into(), role: "source".into(),
                    label: "中文".into(), punctuation: "fullwidth".into(), ..Default::default() },
                ProjectLanguage { code: "en".into(), role: "target".into(),
                    label: "English".into(), sort: 1, ratio_min: 0.4, ratio_max: 3.0,
                    punctuation: "halfwidth".into() },
            ];
        }
        langs
    }

    pub fn source_language(&self) -> String {
        self.languages().iter().find(|l| l.role == "source")
            .map(|l| l.code.clone()).unwrap_or_else(|| "zh".into())
    }

    pub fn target_languages(&self) -> Vec<ProjectLanguage> {
        self.languages().into_iter().filter(|l| l.role != "source").collect()
    }

    pub fn save_language(&mut self, lang: &ProjectLanguage) -> Result<()> {
        self.ensure_writable("保存项目语言")?;
        let code = lang.code.trim().to_lowercase();
        anyhow::ensure!(!code.is_empty()
            && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "语言代码只能含字母/数字/连字符: {}", lang.code);
        if lang.role == "source" {
            self.conn.execute(
                "UPDATE project_languages SET role='target' WHERE role='source'", [])?;
        }
        let sort = if lang.sort == 0 && code != self.source_language() {
            self.languages().len() as i64
        } else {
            lang.sort
        };
        self.conn.execute(
            "INSERT INTO project_languages(code,role,label,sort,ratio_min,ratio_max,punctuation,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(code) DO UPDATE SET \
             role=?2,label=?3,sort=?4,ratio_min=?5,ratio_max=?6,punctuation=?7,updated_at=?8",
            params![code, lang.role, lang.label, sort, lang.ratio_min,
                    lang.ratio_max, lang.punctuation, now_secs()],
        )?;
        // Body folder for the new language; existing zh/en bodies
        // are never touched when a third language is added.
        let _ = std::fs::create_dir_all(
            self.scene_path("placeholder", &code).parent()
                .map(|p| p.to_path_buf()).unwrap_or_default());
        self.touch();
        Ok(())
    }

    pub fn delete_language(&mut self, code: &str, confirmed: bool) -> Result<()> {
        self.ensure_writable("删除项目语言")?;
        anyhow::ensure!(confirmed, "删除语言需要用户确认（未修改任何内容）");
        anyhow::ensure!(code != self.source_language(), "不能删除源语言");
        anyhow::ensure!(self.target_languages().len() > 1,
            "至少保留一种目标语言");
        self.conn.execute("DELETE FROM project_languages WHERE code=?1", params![code])?;
        self.conn.execute("DELETE FROM translation_state WHERE lang=?1", params![code])?;
        // Body files are kept on disk (recoverable), only the
        // language registration is removed.
        self.touch();
        Ok(())
    }

    /// Write a target-language body and stamp the translation state
    /// with the current source hash. Later source edits make the
    /// row `stale`/`review` — the target is never overwritten.
    pub fn write_translation(&mut self, scene_id: &str, lang: &str, body: &str) -> Result<()> {
        self.ensure_writable("保存译文")?;
        self.write_scene_body(scene_id, lang, body)?;
        let source = self.read_scene_body(scene_id, &self.source_language());
        self.conn.execute(
            "INSERT INTO translation_state(scene_id,lang,status,source_hash,target_hash,updated_at) \
             VALUES(?1,?2,'translated',?3,?4,?5) ON CONFLICT(scene_id,lang) DO UPDATE SET \
             status='translated',source_hash=?3,target_hash=?4,updated_at=?5",
            params![scene_id, lang, content_hash(&source), content_hash(body), now_secs()],
        )?;
        Ok(())
    }

    pub fn mark_translation_review(&mut self, scene_id: &str, lang: &str) -> Result<()> {
        self.ensure_writable("标记译文待复核")?;
        self.conn.execute(
            "INSERT INTO translation_state(scene_id,lang,status,updated_at) \
             VALUES(?1,?2,'review',?3) ON CONFLICT(scene_id,lang) DO UPDATE SET \
             status='review',updated_at=?3",
            params![scene_id, lang, now_secs()])?;
        Ok(())
    }

    pub fn mark_translation_reviewed(&mut self, scene_id: &str, lang: &str) -> Result<()> {
        self.ensure_writable("标记译文已复核")?;
        let source = self.read_scene_body(scene_id, &self.source_language());
        let target = self.read_scene_body(scene_id, lang);
        self.conn.execute(
            "INSERT INTO translation_state(scene_id,lang,status,source_hash,target_hash,updated_at) \
             VALUES(?1,?2,'translated',?3,?4,?5) ON CONFLICT(scene_id,lang) DO UPDATE SET \
             status='translated',source_hash=?3,target_hash=?4,updated_at=?5",
            params![scene_id, lang, content_hash(&source), content_hash(&target), now_secs()],
        )?;
        Ok(())
    }

    /// Derived status: empty target = untranslated; stored review
    /// flag = review; source hash drift since translation = stale
    /// （待复核/过期）; otherwise translated. Legacy en bodies with
    /// no state row count as translated until the source changes
    /// after a state row exists.
    pub fn translation_status(&self, scene_id: &str, lang: &str) -> String {
        let target = self.read_scene_body(scene_id, lang);
        if target.trim().is_empty() {
            return "untranslated".into();
        }
        let row: Option<(String, String)> = self.conn.query_row(
            "SELECT status, source_hash FROM translation_state \
             WHERE scene_id=?1 AND lang=?2",
            params![scene_id, lang], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        match row {
            Some((status, _)) if status == "review" => "review".into(),
            Some((_, stored_hash)) if !stored_hash.is_empty() => {
                let source = self.read_scene_body(scene_id, &self.source_language());
                if content_hash(&source) != stored_hash {
                    "stale".into()
                } else {
                    "translated".into()
                }
            }
            _ => "translated".into(),
        }
    }

    pub fn translation_dashboard(
        &self, lang: &str, chapter_id: Option<&str>,
    ) -> TranslationDashboard {
        let source_code = self.source_language();
        let lang_cfg = self.languages().into_iter().find(|l| l.code == lang);
        let (ratio_min, ratio_max) = lang_cfg.as_ref()
            .map(|l| (l.ratio_min, l.ratio_max)).unwrap_or((0.0, 0.0));
        let mut dash = TranslationDashboard { lang: lang.into(), ..Default::default() };
        for ch in self.chapters() {
            if let Some(want) = chapter_id {
                if ch.id != want {
                    continue;
                }
            }
            for sc in self.scenes(&ch.id) {
                let source = self.read_scene_body(&sc.id, &source_code);
                let target = self.read_scene_body(&sc.id, lang);
                let status = self.translation_status(&sc.id, lang);
                match status.as_str() {
                    "translated" => dash.translated += 1,
                    "review" => dash.review += 1,
                    "stale" => dash.stale += 1,
                    _ => dash.untranslated += 1,
                }
                let sc_chars = source.chars().count();
                let tc_chars = target.chars().count();
                let ratio = if sc_chars > 0 {
                    tc_chars as f64 / sc_chars as f64
                } else { 0.0 };
                let ratio_ok = tc_chars == 0 || ratio_max <= 0.0
                    || (ratio >= ratio_min && ratio <= ratio_max);
                dash.rows.push(TranslationRow {
                    scene_id: sc.id.clone(), chapter_title: ch.title.clone(),
                    scene_title: sc.title.clone(), lang: lang.into(), status,
                    source_chars: sc_chars, target_chars: tc_chars, ratio, ratio_ok,
                });
            }
        }
        dash
    }

    // ---- glossary extension ----

    pub fn glossary(&self) -> Vec<GlossaryEntry> {
        self.terms().into_iter().map(|term| {
            let ext: (String, String, String, String, String, String) = self.conn.query_row(
                "SELECT aliases,pos,case_rule,plural_rule,forbidden,example \
                 FROM terms WHERE id=?1", params![term.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            ).unwrap_or_default();
            let mut translations = Vec::new();
            if let Ok(mut stmt) = self.conn.prepare(
                "SELECT lang,translation,aliases,forbidden,example \
                 FROM term_translations WHERE term_id=?1 ORDER BY lang") {
                if let Ok(rows) = stmt.query_map(params![term.id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?, r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?))
                }) {
                    translations = rows.flatten().collect();
                }
            }
            GlossaryEntry {
                term, aliases: ext.0, pos: ext.1, case_rule: ext.2,
                plural_rule: ext.3, forbidden: ext.4, example: ext.5,
                translations,
            }
        }).collect()
    }

    pub fn save_glossary_entry(&mut self, entry: &mut GlossaryEntry) -> Result<()> {
        self.ensure_writable("保存术语")?;
        self.save_term(&mut entry.term)?;
        self.conn.execute(
            "UPDATE terms SET aliases=?1,pos=?2,case_rule=?3,plural_rule=?4,\
             forbidden=?5,example=?6 WHERE id=?7",
            params![entry.aliases, entry.pos, entry.case_rule, entry.plural_rule,
                    entry.forbidden, entry.example, entry.term.id])?;
        for (lang, translation, aliases, forbidden, example) in &entry.translations {
            self.conn.execute(
                "INSERT INTO term_translations(term_id,lang,translation,aliases,forbidden,example,updated_at) \
                 VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(term_id,lang) DO UPDATE SET \
                 translation=?3,aliases=?4,forbidden=?5,example=?6,updated_at=?7",
                params![entry.term.id, lang, translation, aliases, forbidden,
                        example, now_secs()])?;
        }
        self.touch();
        Ok(())
    }

    /// Glossary CSV: one row per term, translation columns per
    /// target language (`en`, `en_aliases`, …). Round-trips.
    pub fn export_glossary_csv(&self) -> String {
        let targets: Vec<String> = self.target_languages().iter()
            .map(|l| l.code.clone()).collect();
        let mut header = vec!["zh".into(), "en".into(), "category".into(),
            "note".into(), "aliases".into(), "pos".into(), "case_rule".into(),
            "plural_rule".into(), "forbidden".into(), "example".into()];
        for code in &targets {
            if code != "en" {
                header.push(code.clone());
                header.push(format!("{code}_aliases"));
                header.push(format!("{code}_forbidden"));
                header.push(format!("{code}_example"));
            }
        }
        let mut out = header.join(",") + "\n";
        for e in self.glossary() {
            let mut row = vec![e.term.zh.clone(), e.term.en.clone(),
                e.term.category.clone(), e.term.note.clone(), e.aliases.clone(),
                e.pos.clone(), e.case_rule.clone(), e.plural_rule.clone(),
                e.forbidden.clone(), e.example.clone()];
            for code in &targets {
                if code == "en" {
                    continue;
                }
                let t = e.translations.iter().find(|(l, ..)| l == code);
                row.push(t.map(|x| x.1.clone()).unwrap_or_default());
                row.push(t.map(|x| x.2.clone()).unwrap_or_default());
                row.push(t.map(|x| x.3.clone()).unwrap_or_default());
                row.push(t.map(|x| x.4.clone()).unwrap_or_default());
            }
            out.push_str(&row.iter().map(|f| csv_escape(f)).collect::<Vec<_>>().join(","));
            out.push('\n');
        }
        out
    }

    /// Import glossary CSV (upsert by zh+category). Returns
    /// (added, updated). Unknown language columns are registered
    /// as target languages so a third language survives the trip.
    pub fn import_glossary_csv(&mut self, text: &str) -> Result<(usize, usize)> {
        self.ensure_writable("导入术语表 CSV")?;
        let rows = parse_csv(text);
        anyhow::ensure!(rows.len() >= 2, "术语 CSV 至少需要表头 + 一行数据");
        let header = &rows[0];
        let col = |name: &str| header.iter().position(|h| h.trim() == name);
        let zh_col = col("zh").context("术语 CSV 缺少 zh 列")?;
        // register extra language columns
        let known = ["zh", "en", "category", "note", "aliases", "pos",
                     "case_rule", "plural_rule", "forbidden", "example"];
        let mut extra_langs: Vec<String> = Vec::new();
        for h in header {
            let h = h.trim();
            if !known.contains(&h)
                && !h.ends_with("_aliases") && !h.ends_with("_forbidden")
                && !h.ends_with("_example")
                && !self.languages().iter().any(|l| l.code == h) {
                extra_langs.push(h.to_string());
            }
        }
        for code in &extra_langs {
            self.save_language(&ProjectLanguage {
                code: code.clone(), role: "target".into(), label: code.clone(),
                ..Default::default()
            })?;
        }
        let (mut added, mut updated) = (0, 0);
        for row in &rows[1..] {
            let get = |name: &str| col(name)
                .and_then(|i| row.get(i)).cloned().unwrap_or_default();
            let zh = row.get(zh_col).cloned().unwrap_or_default();
            if zh.trim().is_empty() {
                continue;
            }
            let category = get("category");
            let existing = self.glossary().into_iter()
                .find(|e| e.term.zh == zh && e.term.category == category);
            let mut entry = existing.clone().unwrap_or_default();
            entry.term.zh = zh;
            entry.term.en = get("en");
            entry.term.category = category;
            entry.term.note = get("note");
            entry.aliases = get("aliases");
            entry.pos = get("pos");
            entry.case_rule = get("case_rule");
            entry.plural_rule = get("plural_rule");
            entry.forbidden = get("forbidden");
            entry.example = get("example");
            for lang in self.target_languages() {
                if lang.code == "en" {
                    continue;
                }
                let translation = get(&lang.code);
                if translation.is_empty() && col(&lang.code).is_none() {
                    continue;
                }
                entry.translations.retain(|(l, ..)| l != &lang.code);
                entry.translations.push((lang.code.clone(), translation,
                    get(&format!("{}_aliases", lang.code)),
                    get(&format!("{}_forbidden", lang.code)),
                    get(&format!("{}_example", lang.code))));
            }
            self.save_glossary_entry(&mut entry)?;
            if existing.is_some() { updated += 1; } else { added += 1; }
        }
        Ok((added, updated))
    }

    /// TMX 1.4 export: one <tu> per term, <tuv> per language,
    /// glossary metadata in <prop> elements. Round-trips with
    /// [`Project::import_glossary_tmx`].
    pub fn export_glossary_tmx(&self) -> String {
        let source = self.source_language();
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <tmx version=\"1.4\"><header creationtool=\"Novel Studio\" \
             segtype=\"sentence\" o-tmf=\"NovelStudio\" adminlang=\"zh\" \
             srclang=\"");
        out.push_str(&xml_escape(&source));
        out.push_str("\" datatype=\"PlainText\"/><body>\n");
        for e in self.glossary() {
            out.push_str("<tu>");
            for (prop, val) in [("category", &e.term.category), ("note", &e.term.note),
                                ("aliases", &e.aliases), ("pos", &e.pos),
                                ("case_rule", &e.case_rule),
                                ("plural_rule", &e.plural_rule),
                                ("forbidden", &e.forbidden), ("example", &e.example)] {
                if !val.is_empty() {
                    out.push_str(&format!(
                        "<prop type=\"{prop}\">{}</prop>", xml_escape(val)));
                }
            }
            out.push_str(&format!(
                "<tuv xml:lang=\"{}\"><seg>{}</seg></tuv>",
                xml_escape(&source), xml_escape(&e.term.zh)));
            if !e.term.en.is_empty() || source != "en" {
                out.push_str(&format!(
                    "<tuv xml:lang=\"en\"><seg>{}</seg></tuv>", xml_escape(&e.term.en)));
            }
            for (lang, translation, aliases, forbidden, example) in &e.translations {
                out.push_str(&format!(
                    "<tuv xml:lang=\"{}\"><seg>{}</seg>",
                    xml_escape(lang), xml_escape(translation)));
                for (prop, val) in [("aliases", aliases), ("forbidden", forbidden),
                                    ("example", example)] {
                    if !val.is_empty() {
                        out.push_str(&format!(
                            "<prop type=\"{prop}\">{}</prop>", xml_escape(val)));
                    }
                }
                out.push_str("</tuv>");
            }
            out.push_str("</tu>\n");
        }
        out.push_str("</body></tmx>\n");
        out
    }

    pub fn import_glossary_tmx(&mut self, text: &str) -> Result<(usize, usize)> {
        self.ensure_writable("导入术语表 TMX")?;
        anyhow::ensure!(text.contains("<tmx"), "不是 TMX 文件（缺少 <tmx>）");
        let source = self.source_language();
        let (mut added, mut updated) = (0, 0);
        for tu in text.split("<tu>").skip(1) {
            let tu = tu.split("</tu>").next().unwrap_or("");
            let prop = |name: &str| -> String {
                let marker = format!("<prop type=\"{name}\">");
                tu.split(&marker).nth(1)
                    .and_then(|rest| rest.split("</prop>").next())
                    .map(|v| xml_unescape(v.trim())).unwrap_or_default()
            };
            // tuv blocks: (lang, seg, block)
            let mut tuvs: Vec<(String, String, String)> = Vec::new();
            for block in tu.split("<tuv ").skip(1) {
                let lang = block.split("xml:lang=\"").nth(1)
                    .and_then(|r| r.split('"').next()).unwrap_or("").to_string();
                let seg = block.split("<seg>").nth(1)
                    .and_then(|r| r.split("</seg>").next())
                    .map(|v| xml_unescape(v)).unwrap_or_default();
                tuvs.push((lang, seg, block.to_string()));
            }
            let zh = tuvs.iter().find(|(l, ..)| l == &source)
                .map(|(_, s, _)| s.clone()).unwrap_or_default();
            if zh.trim().is_empty() {
                continue;
            }
            let category = prop("category");
            let existing = self.glossary().into_iter()
                .find(|e| e.term.zh == zh && e.term.category == category);
            let mut entry = existing.clone().unwrap_or_default();
            entry.term.zh = zh;
            entry.term.category = category;
            entry.term.note = prop("note");
            entry.aliases = prop("aliases");
            entry.pos = prop("pos");
            entry.case_rule = prop("case_rule");
            entry.plural_rule = prop("plural_rule");
            entry.forbidden = prop("forbidden");
            entry.example = prop("example");
            for (lang, seg, block) in &tuvs {
                if lang == &source {
                    continue;
                }
                if lang == "en" {
                    entry.term.en = seg.clone();
                    continue;
                }
                if !self.languages().iter().any(|l| &l.code == lang) {
                    self.save_language(&ProjectLanguage {
                        code: lang.clone(), role: "target".into(),
                        label: lang.clone(), ..Default::default()
                    })?;
                }
                let bprop = |name: &str| -> String {
                    let marker = format!("<prop type=\"{name}\">");
                    block.split(&marker).nth(1)
                        .and_then(|rest| rest.split("</prop>").next())
                        .map(|v| xml_unescape(v.trim())).unwrap_or_default()
                };
                entry.translations.retain(|(l, ..)| l != lang);
                entry.translations.push((lang.clone(), seg.clone(),
                    bprop("aliases"), bprop("forbidden"), bprop("example")));
            }
            self.save_glossary_entry(&mut entry)?;
            if existing.is_some() { updated += 1; } else { added += 1; }
        }
        Ok((added, updated))
    }

    /// Multi-language export keeping scene-ID alignment markers.
    /// layout: side_by_side （左右对照） / stacked （上下对照） /
    /// separate （分册， two files).
    pub fn export_multilingual(
        &mut self, lang: &str, layout: &str,
    ) -> Result<Vec<PathBuf>> {
        self.ensure_writable("导出多语言对照")?;
        let source_code = self.source_language();
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let stamp = now_secs();
        let mut source_doc = format!("# {} ({source_code})\n\n", self.meta.name);
        let mut target_doc = format!("# {} ({lang})\n\n", self.meta.name);
        let mut combined = format!("# {} ({source_code} / {lang})\n\n", self.meta.name);
        for ch in self.chapters() {
            source_doc.push_str(&format!("\n## {}\n\n", ch.title));
            target_doc.push_str(&format!("\n## {}\n\n", ch.title));
            combined.push_str(&format!("\n## {}\n\n", ch.title));
            for sc in self.scenes(&ch.id) {
                let src = self.read_scene_body(&sc.id, &source_code);
                let tgt = self.read_scene_body(&sc.id, lang);
                source_doc.push_str(&format!(
                    "<!-- scene:{} -->\n### {}\n\n{}\n\n", sc.id, sc.title, src));
                target_doc.push_str(&format!(
                    "<!-- scene:{} -->\n### {}\n\n{}\n\n", sc.id, sc.title, tgt));
                match layout {
                    "stacked" => combined.push_str(&format!(
                        "<!-- scene:{} -->\n### {}\n\n{}\n\n---\n\n{}\n\n",
                        sc.id, sc.title, src, tgt)),
                    _ => {
                        // side by side: paragraph pairs in a table
                        combined.push_str(&format!(
                            "<!-- scene:{} -->\n### {}\n\n| {source_code} | {lang} |\n|---|---|\n",
                            sc.id, sc.title));
                        let sp: Vec<&str> = src.split("\n\n").collect();
                        let tp: Vec<&str> = tgt.split("\n\n").collect();
                        for i in 0..sp.len().max(tp.len()) {
                            let a = sp.get(i).copied().unwrap_or("")
                                .replace('|', "\\|").replace('\n', " ");
                            let b = tp.get(i).copied().unwrap_or("")
                                .replace('|', "\\|").replace('\n', " ");
                            combined.push_str(&format!("| {a} | {b} |\n"));
                        }
                        combined.push('\n');
                    }
                }
            }
        }
        if layout == "separate" {
            let p1 = dir.join(format!("multilingual-{source_code}-{stamp}.md"));
            let p2 = dir.join(format!("multilingual-{lang}-{stamp}.md"));
            atomic_write(&p1, source_doc.as_bytes())?;
            atomic_write(&p2, target_doc.as_bytes())?;
            Ok(vec![p1, p2])
        } else {
            let p = dir.join(format!("multilingual-{layout}-{lang}-{stamp}.md"));
            atomic_write(&p, combined.as_bytes())?;
            Ok(vec![p])
        }
    }
}

// =====================================================================
// R-40 手动更新检查 / 校验 / 升级前备份（不后台联网）
// =====================================================================

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub min_schema: u32,
}

#[derive(Clone, Debug)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub notes: String,
    pub url: String,
    pub sha256: String,
    pub guidance: String,
}

pub fn parse_semver(v: &str) -> (u64, u64, u64) {
    let v = v.trim().trim_start_matches('v');
    let mut parts = v.split(['.', '-']).map(|p| p.parse::<u64>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// Manual update check against a manifest the user fetched /
/// pointed at. This function performs NO network access — the UI
/// only calls it on explicit user action with manifest text, and
/// the default state is "never checked".
pub fn check_update_manifest(current: &str, manifest_json: &str) -> Result<UpdateCheck> {
    let m: UpdateManifest = serde_json::from_str(manifest_json)
        .context("更新清单不是有效的 JSON（需要 version/url/sha256/notes）")?;
    anyhow::ensure!(!m.version.is_empty(), "更新清单缺少 version");
    let available = parse_semver(&m.version) > parse_semver(current);
    let guidance = if available {
        format!(
            "发现新版本 {}。升级前：1) 在应用内点「升级前备份」生成迁移快照；\
             2) 下载后核对 SHA256{}；3) 保留旧版本包以便回滚（解压旧包覆盖安装即可，\
             用户数据在 ~/NovelStudio 不受影响）；4) 变更说明见下。\
             本应用不会在后台联网或自动安装。",
            m.version,
            if m.sha256.is_empty() { "（清单未提供，请从发布页核对）".into() }
            else { format!(" 应为 {}", m.sha256) })
    } else {
        format!("已是最新版本（当前 {current}，清单版本 {}）。", m.version)
    };
    Ok(UpdateCheck {
        current: current.into(), latest: m.version, available,
        notes: m.notes, url: m.url, sha256: m.sha256, guidance,
    })
}

/// SHA-256 (FIPS 180-4), pure Rust — update-package verification
/// without a new dependency.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
        0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18)
                ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19)
                ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch)
                .wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

pub fn verify_file_sha256(path: &std::path::Path, expected: &str) -> Result<bool> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("读取待校验文件失败: {}", path.display()))?;
    Ok(sha256_hex(&bytes).eq_ignore_ascii_case(expected.trim()))
}

impl Project {
    /// Pre-update backup + migration snapshot: VACUUM INTO
    /// backups/pre-update-<version>-<ts>.db and an update_log row,
    /// so an upgrade can always roll back to this exact database.
    pub fn prepare_update_backup(&mut self, to_version: &str) -> Result<PathBuf> {
        self.ensure_writable("升级前备份")?;
        let backup_dir = self.dir.join("backups");
        std::fs::create_dir_all(&backup_dir)?;
        let safe: String = to_version.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-').collect();
        let path = backup_dir.join(format!("pre-update-{safe}-{}.db", now_secs()));
        let escaped = path.display().to_string().replace('\'', "''");
        self.conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))
            .context("升级前备份失败（原库未修改）")?;
        self.conn.execute(
            "INSERT INTO update_log(id,created_at,from_version,to_version,backup_path,note) \
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![new_id("upd"), now_secs(), crate::doctor::VERSION,
                    to_version, path.display().to_string(),
                    format!("schema v{}", self.schema_version)])?;
        Ok(path)
    }

    pub fn update_log(&self) -> Vec<(i64, String, String, String)> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT created_at,from_version,to_version,backup_path \
             FROM update_log ORDER BY created_at DESC")
        else { return Vec::new() };
        let rows = stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        });
        match rows { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-pro-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn project_with_scene(tag: &str) -> (PathBuf, Project, Scene) {
        let root = temp_root(tag);
        let mut p = Project::create(&root, "专业化测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "开场").unwrap();
        (root, p, sc)
    }

    #[test]
    fn relative_label_parsing() {
        assert_eq!(parse_relative_label("三天后"), Some(3.0));
        assert_eq!(parse_relative_label("次日"), Some(1.0));
        assert_eq!(parse_relative_label("两周前"), Some(-14.0));
        assert_eq!(parse_relative_label("一个月后"), Some(30.0));
        assert_eq!(parse_relative_label("十二天后"), Some(12.0));
        assert_eq!(parse_relative_label("3 days later"), Some(3.0));
        assert_eq!(parse_relative_label("two weeks before"), Some(-14.0));
        assert_eq!(parse_relative_label("很久以后"), None);
    }

    #[test]
    fn dual_timeline_switching_does_not_mix() {
        let (root, mut p, sc) = project_with_scene("tl-dual");
        let main = p.active_timeline_id();
        assert_eq!(main, "tl-main");
        let mut alt = Timeline { title: "平行世界线".into(), ..Default::default() };
        p.save_timeline(&mut alt).unwrap();
        let mut e1 = ProEvent {
            event: TimelineEvent { title: "主线事件".into(), story_sort: 1.0, ..Default::default() },
            timeline_id: main.clone(), scene_ids: vec![sc.id.clone()],
            ..Default::default()
        };
        p.save_pro_event(&mut e1).unwrap();
        let mut e2 = ProEvent {
            event: TimelineEvent { title: "支线事件".into(), story_sort: 1.0, ..Default::default() },
            timeline_id: alt.id.clone(),
            relative_label: "三天后".into(), ..Default::default()
        };
        p.save_pro_event(&mut e2).unwrap();
        // switching shows only that line's events
        p.set_active_timeline(&alt.id).unwrap();
        let shown = p.pro_events(&p.active_timeline_id());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].event.title, "支线事件");
        assert_eq!(shown[0].relative_days, 3.0);
        p.set_active_timeline(&main).unwrap();
        assert_eq!(p.pro_events(&main).len(), 1);
        // bidirectional scene link
        assert_eq!(p.scenes_for_event(&e1.event.id)[0].id, sc.id);
        assert_eq!(p.events_for_scene(&sc.id)[0].event.title, "主线事件");
        // report contains event/sort/scene/characters
        let csv = p.render_timeline_report(None, "csv");
        assert!(csv.contains("主线事件") && csv.contains("开场"));
        let md = p.render_timeline_report(Some(&alt.id), "md");
        assert!(md.contains("支线事件") && !md.contains("主线事件"));
        // groups + collapse
        let mut g = TimelineGroup {
            timeline_id: main.clone(), title: "第一幕".into(), ..Default::default()
        };
        p.save_timeline_group(&mut g).unwrap();
        p.set_group_collapsed(&g.id, true).unwrap();
        assert!(p.timeline_groups(&main)[0].collapsed);
        // alignment view
        let align = p.chapter_event_alignment();
        assert_eq!(align[0].1[0].1.len(), 1);
        // deleting a line moves its events, never deletes them
        let moved_to = p.delete_timeline(&alt.id).unwrap();
        assert_eq!(moved_to, main);
        assert_eq!(p.pro_events(&main).len(), 2);
        assert!(p.delete_timeline(&main).is_err(), "last timeline protected");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn element_state_machine_and_autoformat() {
        assert_eq!(ElementKind::Character.next_on_enter(), ElementKind::Dialogue);
        assert_eq!(ElementKind::Dialogue.next_on_enter(), ElementKind::Action);
        assert_eq!(ElementKind::Transition.next_on_enter(), ElementKind::SceneHeading);
        assert_eq!(ElementKind::Action.next_on_tab(), ElementKind::Character);
        assert_eq!(ElementKind::from_ctrl_digit('1'), Some(ElementKind::SceneHeading));
        assert_eq!(ElementKind::from_ctrl_digit('6'), Some(ElementKind::Transition));
        assert_eq!(format_element_text(ElementKind::Character, "alice"), "ALICE");
        assert_eq!(format_element_text(ElementKind::SceneHeading, "int. 厨房 - night"),
            "INT. 厨房 - NIGHT");
        assert_eq!(format_element_text(ElementKind::Parenthetical, "低声"), "(低声)");
        let lines = render_element_lines(ElementKind::Character, "alice");
        assert!(lines[0].starts_with(&" ".repeat(22)));
        let lines = render_element_lines(ElementKind::Transition, "cut to:");
        assert!(lines[0].ends_with("CUT TO:") && lines[0].len() == 60);
    }

    #[test]
    fn format_assistant_finds_five_error_classes_and_fixes_need_confirm() {
        let (root, mut p, sc) = project_with_scene("script-check");
        p.set_project_kind("screenplay").unwrap();
        let mut c = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        // missing heading + undefined character + orphan/long dialogue
        p.add_script_element(&sc.id, ElementKind::Dialogue, "没有角色的对话").unwrap();
        p.add_script_element(&sc.id, ElementKind::Character, "陌生人").unwrap();
        p.add_script_element(&sc.id, ElementKind::Dialogue, &"长".repeat(300)).unwrap();
        for i in 0..4 {
            p.add_script_element(&sc.id, ElementKind::Action, &format!("动作{i}")).unwrap();
        }
        let issues = p.format_assistant();
        let kinds: HashSet<&str> = issues.iter().map(|i| i.kind.as_str()).collect();
        for want in ["missing_heading", "undefined_character", "orphan_dialogue",
                     "dialogue_too_long", "consecutive_action"] {
            assert!(kinds.contains(want), "missing {want}: {kinds:?}");
        }
        // fix without confirmation refuses and changes nothing
        let fixable = issues.iter().find(|i| i.fix == "insert_heading").unwrap().clone();
        assert!(p.apply_script_fix(&fixable, false).is_err());
        assert!(p.script_elements(&sc.id).iter()
            .all(|e| e.element_kind() != ElementKind::SceneHeading));
        p.apply_script_fix(&fixable, true).unwrap();
        assert_eq!(p.script_elements(&sc.id)[0].element_kind(), ElementKind::SceneHeading);
        // add_character fix registers the undefined character
        let issues = p.format_assistant();
        let add = issues.iter().find(|i| i.fix == "add_character").unwrap().clone();
        p.apply_script_fix(&add, true).unwrap();
        assert!(p.characters().iter().any(|c| c.name == "陌生人"));
        // empty scene detection
        let ch = p.chapters()[0].clone();
        let sc2 = p.add_scene(&ch.id, "空场").unwrap();
        p.add_script_element(&sc2.id, ElementKind::SceneHeading, "EXT. 码头 - DAY").unwrap();
        assert!(p.format_assistant().iter().any(|i| i.kind == "empty_scene"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn screenplay_pagination_scene_numbers_and_dual_dialogue() {
        let (root, mut p, sc) = project_with_scene("script-page");
        p.set_project_kind("screenplay").unwrap();
        p.add_script_element(&sc.id, ElementKind::SceneHeading, "int. 厨房 - night").unwrap();
        let a = p.add_script_element(&sc.id, ElementKind::Character, "alice").unwrap();
        let ad = p.add_script_element(&sc.id, ElementKind::Dialogue, "你来了。").unwrap();
        let b = p.add_script_element(&sc.id, ElementKind::Character, "bob").unwrap();
        let bd = p.add_script_element(&sc.id, ElementKind::Dialogue, "我来了。").unwrap();
        p.set_dual_dialogue(&[a.id, ad.id, b.id, bd.id], "dual-1").unwrap();
        for i in 0..80 {
            p.add_script_element(&sc.id, ElementKind::Action,
                &format!("动作段落 {i}，人物走动。")).unwrap();
        }
        let numbers: HashMap<String, String> = p.scene_numbers().into_iter().collect();
        assert_eq!(numbers[&sc.id], "1");
        let pages = paginate_script(&p.all_script_elements(), &numbers, 55);
        assert!(pages.len() >= 3, "80 action beats paginate: {}", pages.len());
        let text = p.render_screenplay_text();
        assert!(text.contains("INT. 厨房 - NIGHT"), "heading uppercased");
        assert!(text.contains("1  INT."), "scene number prefixed");
        assert!(text.contains("ALICE") && text.contains("BOB"));
        // dual dialogue side by side on one line
        assert!(pages.iter().flat_map(|pg| &pg.lines)
            .any(|l| l.contains("ALICE") && l.contains("BOB")));
        // PDF export produces a real PDF
        let pdf = p.export_screenplay_pdf().unwrap();
        let bytes = std::fs::read(&pdf).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        // production report
        let report = p.production_report();
        assert_eq!(report.headings.len(), 1);
        assert_eq!(report.headings[0].2, "厨房");
        assert!(report.character_dialogue.iter().any(|(n, _)| n == "ALICE"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn locked_scene_numbers_get_ab_suffixes() {
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let locked: HashMap<String, String> =
            [("a".into(), "1".into()), ("c".into(), "2".into())].into_iter().collect();
        let nums = compute_scene_numbers(&ids, &locked, true);
        assert_eq!(nums[1].1, "1A", "inserted scene between locked 1 and 2");
        assert_eq!(nums[2].1, "2");
    }

    #[test]
    fn novel_script_conversion_needs_confirm() {
        let (root, mut p, sc) = project_with_scene("convert");
        p.write_scene_body(&sc.id, "zh", "雨下了一夜。\n\n“你来了。”").unwrap();
        assert!(p.convert_scene_to_script(&sc.id, false, false).is_err());
        assert!(p.script_elements(&sc.id).is_empty());
        let n = p.convert_scene_to_script(&sc.id, true, false).unwrap();
        assert!(n >= 4);
        assert!(p.convert_scene_to_script(&sc.id, true, false).is_err(),
            "refuses overwrite without replace");
        assert!(p.convert_script_to_novel(&sc.id, false).is_err());
        p.convert_script_to_novel(&sc.id, true).unwrap();
        assert!(p.read_scene_body(&sc.id, "zh").contains("你来了"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn third_language_preserves_bilingual_data() {
        let (root, mut p, sc) = project_with_scene("lang3");
        p.write_scene_body(&sc.id, "zh", "灯塔的光。").unwrap();
        p.write_translation(&sc.id, "en", "The lighthouse light.").unwrap();
        assert_eq!(p.translation_status(&sc.id, "en"), "translated");
        // add Japanese as third language
        p.save_language(&ProjectLanguage {
            code: "ja".into(), role: "target".into(), label: "日本語".into(),
            ratio_min: 0.5, ratio_max: 2.0, punctuation: "fullwidth".into(),
            ..Default::default()
        }).unwrap();
        assert_eq!(p.read_scene_body(&sc.id, "zh"), "灯塔的光。");
        assert_eq!(p.read_scene_body(&sc.id, "en"), "The lighthouse light.");
        assert_eq!(p.translation_status(&sc.id, "ja"), "untranslated");
        p.write_translation(&sc.id, "ja", "灯台の光。").unwrap();
        assert_eq!(p.translation_status(&sc.id, "ja"), "translated");
        // source edit marks targets stale, never overwrites them
        p.write_scene_body(&sc.id, "zh", "灯塔的光，一明一灭。").unwrap();
        assert_eq!(p.translation_status(&sc.id, "en"), "stale");
        assert_eq!(p.read_scene_body(&sc.id, "en"), "The lighthouse light.");
        p.mark_translation_reviewed(&sc.id, "en").unwrap();
        assert_eq!(p.translation_status(&sc.id, "en"), "translated");
        let dash = p.translation_dashboard("ja", None);
        assert_eq!(dash.rows.len(), 1);
        // multilingual export keeps scene id alignment
        let files = p.export_multilingual("ja", "side_by_side").unwrap();
        let text = std::fs::read_to_string(&files[0]).unwrap();
        assert!(text.contains(&format!("<!-- scene:{} -->", sc.id)));
        let files = p.export_multilingual("ja", "separate").unwrap();
        assert_eq!(files.len(), 2);
        // punctuation hints
        assert!(!punctuation_hints("他来了,真的。", "fullwidth").is_empty());
        assert!(!punctuation_hints("Hello，world", "halfwidth").is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn glossary_csv_tmx_roundtrip() {
        let (root, mut p, _sc) = project_with_scene("glossary");
        p.save_language(&ProjectLanguage {
            code: "ja".into(), role: "target".into(), label: "日本語".into(),
            ..Default::default()
        }).unwrap();
        let mut entry = GlossaryEntry {
            term: Term { zh: "雾港".into(), en: "Fog Harbor".into(),
                         category: "地名".into(), note: "主场景".into(),
                         ..Default::default() },
            aliases: "雾之港".into(), pos: "专有名词".into(),
            case_rule: "首字母大写".into(), plural_rule: "不可数".into(),
            forbidden: "Fog Port".into(), example: "雾港的清晨。".into(),
            translations: vec![("ja".into(), "霧港".into(), "".into(),
                                "霧の港".into(), "霧港の朝。".into())],
        };
        p.save_glossary_entry(&mut entry).unwrap();
        let csv = p.export_glossary_csv();
        let tmx = p.export_glossary_tmx();
        // import into a fresh project: everything survives
        let root2 = temp_root("glossary2");
        let mut p2 = Project::create(&root2, "导入测试", "", "中文", 0).unwrap();
        let (added, _) = p2.import_glossary_csv(&csv).unwrap();
        assert_eq!(added, 1);
        let g = p2.glossary();
        assert_eq!(g[0].term.en, "Fog Harbor");
        assert_eq!(g[0].forbidden, "Fog Port");
        assert_eq!(g[0].translations[0].1, "霧港");
        assert!(p2.languages().iter().any(|l| l.code == "ja"),
            "third language registered from CSV columns");
        let root3 = temp_root("glossary3");
        let mut p3 = Project::create(&root3, "TMX测试", "", "中文", 0).unwrap();
        p3.import_glossary_tmx(&tmx).unwrap();
        let g3 = p3.glossary();
        assert_eq!(g3[0].term.zh, "雾港");
        assert_eq!(g3[0].case_rule, "首字母大写");
        assert_eq!(g3[0].translations[0].3, "霧の港");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
        let _ = std::fs::remove_dir_all(&root3);
    }

    #[test]
    fn sha256_and_update_check() {
        assert_eq!(sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let check = check_update_manifest("0.9.2",
            r#"{"version":"1.0.0","url":"https://example.invalid/x.tar.gz","sha256":"abc","notes":"专业化"}"#)
            .unwrap();
        assert!(check.available);
        assert!(check.guidance.contains("不会在后台联网"));
        let same = check_update_manifest("1.0.0", r#"{"version":"1.0.0"}"#).unwrap();
        assert!(!same.available);
    }

    #[test]
    fn pre_update_backup_and_readonly_guard_cover_new_paths() {
        let (root, mut p, sc) = project_with_scene("update-backup");
        let backup = p.prepare_update_backup("1.0.0").unwrap();
        assert!(backup.exists());
        assert_eq!(p.update_log().len(), 1);
        assert_eq!(p.schema_version, crate::store::structure::SCHEMA_VERSION);
        let dir = p.dir.clone();
        drop(p);
        let mut ro = Project::open_read_only(&dir).unwrap();
        let mut tl = Timeline { title: "x".into(), ..Default::default() };
        assert!(ro.save_timeline(&mut tl).is_err());
        assert!(ro.set_project_kind("screenplay").is_err());
        assert!(ro.add_script_element(&sc.id, ElementKind::Action, "x").is_err());
        assert!(ro.write_translation(&sc.id, "en", "x").is_err());
        assert!(ro.save_language(&ProjectLanguage {
            code: "ja".into(), role: "target".into(), ..Default::default()
        }).is_err());
        assert!(ro.prepare_update_backup("1.0.0").is_err());
        assert!(ro.export_timeline_report(None, "csv").is_err());
        assert!(ro.export_multilingual("en", "stacked").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn downgrade_open_is_readonly_with_notice() {
        let (root, mut p, _sc) = project_with_scene("downgrade");
        // Simulate a database stamped by a newer Novel Studio.
        p.conn.execute(
            "UPDATE project_config SET value='999' WHERE key='schema_version'", [])
            .unwrap();
        let dir = p.dir.clone();
        drop(p);
        let mut p2 = Project::open(&dir).unwrap();
        assert!(p2.downgrade_read_only);
        assert!(p2.is_read_only());
        assert_eq!(p2.schema_version, 999);
        assert!(p2.integrity_note.contains("只读"));
        let err = p2.set_project_kind("screenplay").unwrap_err();
        assert!(err.to_string().contains("降级保护"), "{err}");
        // data still readable
        assert_eq!(p2.chapters().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
