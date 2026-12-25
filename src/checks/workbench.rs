//! Check workbench (v0.9.1 R-25): rule catalogue with
//! description/severity/scope/threshold/example, new typed
//! rules, issue detail enrichment, grouping, batch feedback,
//! report export, run history with before/after comparison, and
//! a cancellable all-rules runner (logic layer; progress via
//! callback, cancel via AtomicBool checked between families and
//! per scene in the new rules).
//!
//! Local rules and AI checks are kept separate: AI issues carry
//! `source="ai"` plus model/confidence/citation labels, and when
//! no model is connected the AI section reports unavailable —
//! never fabricated findings. Suggestions are copyable text
//! only; nothing here modifies the manuscript.

use crate::checks::feedback::*;
use crate::store::editing::{annotation_status_label, normalize_punctuation, snippet};
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::Result;
use rusqlite::params;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuleDef {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub severity: &'static str, // info / warning / error
    pub scope: &'static str,
    pub threshold: &'static str,
    pub example: &'static str,
}

pub const RULE_CATALOG: &[RuleDef] = &[
    RuleDef { id: "term", label: "术语一致性", severity: "warning", scope: "全项目场景",
        description: "中文正文出现术语时，英文正文应出现对应译名。",
        threshold: "术语表驱动，无数值阈值",
        example: "中文有「雾港」但英文未见 Fog Harbor" },
    RuleDef { id: "translation", label: "翻译质量", severity: "warning", scope: "场景",
        description: "中英字数比、漏译侧、中文残留、数字/段落不一致。",
        threshold: "字数比 0.3–2.5（可配）、段落差阈值（可配）",
        example: "英文只有中文的 10%" },
    RuleDef { id: "character", label: "人物一致性", severity: "warning", scope: "场景/人物",
        description: "别名冲突/混用、年龄提及、已故失踪出场、POV 未建档。",
        threshold: "年龄容差（可配）",
        example: "档案 17 岁，正文称 19 岁" },
    RuleDef { id: "world", label: "世界观冲突", severity: "warning", scope: "设定/场景",
        description: "重名、非法状态、过期设定被引用、Confirmed 被否定、未知引用。",
        threshold: "过期引用开关（可配）",
        example: "引用 Deprecated 设定「旧灯塔」" },
    RuleDef { id: "timeline", label: "时间线冲突", severity: "warning", scope: "事件",
        description: "同排序值、标签排序矛盾、同人同时两地、未知人物。",
        threshold: "时间容差（可配）",
        example: "同一人物同一时间在两地" },
    RuleDef { id: "dep", label: "情节依赖", severity: "error", scope: "场景依赖图",
        description: "依赖成环、前置场景排在后置之后。",
        threshold: "无",
        example: "A 前置于 B 但排在 B 后" },
    RuleDef { id: "synopsis", label: "场景缺摘要", severity: "info", scope: "场景",
        description: "有正文的场景应有摘要（Synopsis），便于大纲/卡片浏览。",
        threshold: "正文字数下限（可配，默认 50）",
        example: "场景「抵达」2000 字但摘要为空" },
    RuleDef { id: "annotation", label: "未解决批注", severity: "info", scope: "场景/项目",
        description: "状态为待处理（open）的批注线程。",
        threshold: "无",
        example: "「意象呼应」批注仍待处理" },
    RuleDef { id: "untranslated", label: "未翻译场景", severity: "info", scope: "场景",
        description: "中文有正文但英文为空（双语项目）。",
        threshold: "中文最少字数（可配，默认 20）",
        example: "场景「第一封信」未译" },
    RuleDef { id: "entity-ref", label: "实体引用失效", severity: "warning", scope: "场景",
        description: "@人物/#设定 指向不存在实体、批注/书签锚点失效、时间线/出场人物引用悬空。",
        threshold: "无",
        example: "正文 @不存在的人" },
    RuleDef { id: "foreshadow", label: "伏笔未回收", severity: "info", scope: "项目",
        description: "伏笔标记仍 open、伏笔依赖目标场景不存在或无正文、正文[伏笔]多于[回收]。",
        threshold: "无",
        example: "伏笔「三张船票」未回收" },
    RuleDef { id: "duplicate-para", label: "重复段落", severity: "warning", scope: "项目",
        description: "相同段落（归一化空白后）在项目中出现多次。",
        threshold: "段落最少字数（可配，默认 30）",
        example: "同一段描写在两章重复" },
    RuleDef { id: "punctuation", label: "标点/格式异常", severity: "info", scope: "场景",
        description: "引号/书名号不配对、中文后半角标点、重复标点、全角数字混排。",
        threshold: "单场景异常处数下限（可配，默认 1）",
        example: "《雾港来信 缺右书名号" },
];

pub fn rule_def(id: &str) -> Option<&'static RuleDef> {
    RULE_CATALOG.iter().find(|r| r.id == id)
}

pub fn severity_label(s: &str) -> &'static str {
    match s { "error" => "错误", "warning" => "警告", _ => "提示" }
}

#[derive(Clone, Debug, Default)]
pub struct WorkIssue {
    pub issue: CheckIssue,
    pub severity: String,
    pub excerpt: String,
    pub basis: String,
    pub entities: Vec<String>,
    pub suggestion: String, // copyable only, never auto-applied
    pub source: String,     // local / ai
    pub model: String,
    pub confidence: String, // "" = 未提供
    pub citations: String,
    pub chapter_title: String,
    pub scene_title: String,
}

fn suggestion_for(kind: &str) -> &'static str {
    match kind {
        "missing-synopsis" => "为该场景补一句话摘要（Inspector 元数据），便于大纲浏览。",
        "unresolved-annotation" => "处理该批注后将其状态改为已解决/不处理，或回复说明。",
        "untranslated-scene" => "翻译该场景英文版，或在检查规则中关闭未翻译检查。",
        "entity-ref-stale" => "修正引用名称，或为被引用实体建档；锚点失效可重新定位。",
        "foreshadow-open" => "安排回收场景并标记已回收，或删除该伏笔标记。",
        "duplicate-paragraph" => "确认是有意复沓还是误粘贴；误粘贴请手动删除一处。",
        "punctuation-anomaly" => "可用编辑工作台「标点规范化」预览后一键修正（有快照）。",
        "term" => "在英文正文补上术语译名，或更新术语表译名。",
        "alias-mixed" => "统一该场景中的人物称呼（姓名或别名）。",
        "age-mismatch" => "核对档案年龄与正文年龄，改其一。",
        "status-appears" => "确认是回忆/提及，或更新人物档案状态。",
        "pov-unknown" => "为 POV 人物建档，或修正 POV 名称。",
        _ => "查看出处片段后手动处理；检查不会自动改稿。",
    }
}

impl Project {
    /// New typed rules (R-25). `cancel` is checked per scene.
    pub fn workbench_new_issues(&self, cancel: &AtomicBool) -> Vec<CheckIssue> {
        let cfg = self.check_rule_config();
        let mut issues: Vec<CheckIssue> = Vec::new();
        let mut push = |rule: &str, kind: &str, message: String,
                        ch: &str, sc: &str, tk: &str, tid: &str| {
            issues.push(CheckIssue { rule: rule.into(), kind: kind.into(), message,
                chapter_id: ch.into(), scene_id: sc.into(),
                target_kind: tk.into(), target_id: tid.into() });
        };
        let scenes = self.scene_bodies();
        let characters = self.characters();
        let world = self.world_entries();
        let known_chars: Vec<String> = characters.iter()
            .flat_map(|c| std::iter::once(c.name.clone())
                .chain(split_names(&c.aliases))).collect();
        let known_world: Vec<String> = world.iter().map(|e| e.title.clone()).collect();
        let event_ids: Vec<String> = self.timeline_events().iter()
            .map(|e| e.id.clone()).collect();
        // duplicate paragraphs across the project
        let mut para_seen: HashMap<String, (String, String, String)> = HashMap::new();
        for (ch, sc, zh, en) in &scenes {
            if cancel.load(Ordering::SeqCst) { return issues; }
            let meta = self.entity_meta("scene", &sc.id);
            let zh_words = count_words(zh);
            if cfg.synopsis_enabled && zh_words >= cfg.synopsis_min_words
                && meta.synopsis.trim().is_empty() {
                push("synopsis", "missing-synopsis",
                    format!("「{} / {}」{} 字但场景摘要为空", ch.title, sc.title, zh_words),
                    &ch.id, &sc.id, "scene", &sc.id);
            }
            if cfg.untranslated_enabled && zh_words >= cfg.untranslated_min_words
                && en.trim().is_empty() {
                push("untranslated", "untranslated-scene",
                    format!("「{} / {}」中文 {} 字，英文未翻译", ch.title, sc.title, zh_words),
                    &ch.id, &sc.id, "scene", &sc.id);
            }
            if cfg.entity_ref_enabled {
                for m in extract_mentions(zh, '@') {
                    if !known_chars.contains(&m) {
                        push("entity-ref", "entity-ref-stale",
                            format!("「{} / {}」引用了不存在的人物「@{m}」",
                                    ch.title, sc.title),
                            &ch.id, &sc.id, "scene", &sc.id);
                    }
                }
                for m in extract_mentions(zh, '#') {
                    if !known_world.contains(&m) {
                        push("entity-ref", "entity-ref-stale",
                            format!("「{} / {}」引用了不存在的设定「#{m}」",
                                    ch.title, sc.title),
                            &ch.id, &sc.id, "scene", &sc.id);
                    }
                }
                if !meta.timeline_event_id.is_empty()
                    && !event_ids.contains(&meta.timeline_event_id) {
                    push("entity-ref", "entity-ref-stale",
                        format!("「{} / {}」关联的时间线事件已不存在",
                                ch.title, sc.title),
                        &ch.id, &sc.id, "scene", &sc.id);
                }
                for name in split_names(&meta.characters_present) {
                    if !known_chars.contains(&name) {
                        push("entity-ref", "entity-ref-stale",
                            format!("「{} / {}」出场人物「{name}」不在人物档案中",
                                    ch.title, sc.title),
                            &ch.id, &sc.id, "scene", &sc.id);
                    }
                }
                for ann in self.annotations(&sc.id) {
                    if ann.stale {
                        push("entity-ref", "entity-ref-stale",
                            format!("「{} / {}」批注「{}」锚点失效（引文已不在原位置）",
                                    ch.title, sc.title, snippet(&ann.quote, 16)),
                            &ch.id, &sc.id, "scene", &sc.id);
                    }
                }
            }
            if cfg.punctuation_enabled && !zh.trim().is_empty() {
                let report = normalize_punctuation(zh);
                let repeated = zh.matches("。。").count() + zh.matches("，，").count()
                    + zh.matches("！！").count();
                let total = report.unpaired.len() + report.width_issues.len() + repeated;
                if total >= cfg.punctuation_min_issues && total > 0 {
                    let mut parts = report.unpaired.clone();
                    parts.extend(report.width_issues.clone());
                    if repeated > 0 { parts.push(format!("重复标点 {repeated} 处")); }
                    push("punctuation", "punctuation-anomaly",
                        format!("「{} / {}」标点/格式异常：{}",
                                ch.title, sc.title, parts.join("；")),
                        &ch.id, &sc.id, "scene", &sc.id);
                }
            }
            if cfg.duplicate_para_enabled {
                for para in split_paragraphs(zh) {
                    let norm: String = para.chars()
                        .filter(|c| !c.is_whitespace()).collect();
                    if norm.chars().count() < cfg.duplicate_min_chars { continue; }
                    let key = crate::ai::rag::content_hash(&norm);
                    match para_seen.get(&key) {
                        Some((pch, psc, _)) if psc != &sc.id => {
                            push("duplicate-para", "duplicate-paragraph",
                                format!("重复段落：「{}」同时出现在「{pch}」与「{} / {}」",
                                        snippet(&para, 24), ch.title, sc.title),
                                &ch.id, &sc.id, "scene", &sc.id);
                        }
                        Some(_) => {}
                        None => {
                            para_seen.insert(key, (format!("{} / {}", ch.title, sc.title),
                                                   sc.id.clone(), para));
                        }
                    }
                }
            }
        }
        if cfg.annotation_enabled {
            for t in self.annotation_threads(None) {
                if t.status == "open" {
                    push("annotation", "unresolved-annotation",
                        format!("「{} / {}」批注待处理（{}）：「{}」{}",
                                t.chapter_title, t.scene_title,
                                annotation_status_label(&t.status),
                                snippet(&t.annotation.quote, 16),
                                snippet(&t.annotation.note, 24)),
                        &t.chapter_id, &t.annotation.scene_id,
                        "annotation", &t.annotation.id);
                }
            }
        }
        if cfg.foreshadow_enabled {
            let all = self.all_scenes();
            for mark in self.foreshadow_marks() {
                if mark.status == "open" {
                    let scene_title = all.iter().find(|s| s.id == mark.scene_id)
                        .map(|s| s.title.clone()).unwrap_or_else(|| "（场景已删）".into());
                    push("foreshadow", "foreshadow-open",
                        format!("伏笔「{}」（埋于「{scene_title}」）尚未回收", mark.label),
                        "", &mark.scene_id, "foreshadow", &mark.id);
                }
            }
            for dep in self.scene_deps() {
                if dep.kind.contains("伏笔") {
                    let target_ok = all.iter().any(|s| s.id == dep.to_scene)
                        && !self.read_scene_body(&dep.to_scene, "zh").trim().is_empty();
                    if !target_ok {
                        push("foreshadow", "foreshadow-open",
                            format!("伏笔依赖「{}」的目标场景不存在或无正文，尚未回收",
                                    if dep.description.is_empty() { &dep.kind }
                                    else { &dep.description }),
                            "", &dep.from_scene, "scene-deps", &dep.id);
                    }
                }
            }
            let (mut planted, mut paid) = (0usize, 0usize);
            for (_ch, _sc, zh, _en) in &scenes {
                planted += zh.matches("[伏笔]").count() + zh.matches("【伏笔】").count();
                paid += zh.matches("[回收]").count() + zh.matches("【回收】").count();
            }
            if planted > paid {
                push("foreshadow", "foreshadow-open",
                    format!("正文伏笔标记 {planted} 处、回收标记 {paid} 处，差 {} 处未回收",
                            planted - paid),
                    "", "", "project", "foreshadow-markers");
            }
        }
        issues
    }

    fn enrich_issue(&self, issue: CheckIssue) -> WorkIssue {
        let cfg = self.check_rule_config();
        let rule_id = if issue.rule.is_empty() {
            rule_of_kind(&issue.kind).to_string()
        } else { issue.rule.clone() };
        let def = rule_def(&rule_id);
        let severity = cfg.severity_overrides.get(&rule_id).cloned()
            .unwrap_or_else(|| def.map(|d| d.severity.to_string())
                .unwrap_or_else(|| "info".into()));
        let scenes = self.all_scenes();
        let scene = scenes.iter().find(|s| s.id == issue.scene_id);
        let chapter_title = scene
            .and_then(|sc| self.chapters().into_iter()
                .find(|c| c.id == sc.chapter_id).map(|c| c.title))
            .unwrap_or_default();
        let scene_title = scene.map(|s| s.title.clone()).unwrap_or_default();
        // excerpt: scene body around a quoted fragment, else head
        let excerpt = if issue.scene_id.is_empty() {
            String::new()
        } else {
            let body = self.read_scene_body(&issue.scene_id, "zh");
            let quoted = issue.message.split('「').nth(1)
                .and_then(|s| s.split('」').next()).unwrap_or("");
            match body.find(quoted).filter(|_| quoted.chars().count() >= 2) {
                Some(pos) => {
                    let start = body[..pos].char_indices().rev().nth(30)
                        .map(|(i, _)| i).unwrap_or(0);
                    let end = body[pos..].char_indices().nth(60)
                        .map(|(i, _)| pos + i).unwrap_or(body.len());
                    snippet(&body[start..end], 100)
                }
                None => snippet(&body, 100),
            }
        };
        let mut entities: Vec<String> = Vec::new();
        if !issue.target_kind.is_empty() && !issue.target_id.is_empty() {
            entities.push(format!("{}:{}", issue.target_kind, issue.target_id));
        }
        WorkIssue {
            severity,
            basis: def.map(|d| format!("{}（作用域：{}；阈值：{}）",
                d.description, d.scope, d.threshold)).unwrap_or_default(),
            suggestion: suggestion_for(&issue.kind).to_string(),
            source: "local".into(), model: String::new(),
            confidence: String::new(), citations: String::new(),
            chapter_title, scene_title, excerpt, entities, issue,
        }
    }

    /// Run every enabled local rule family. Progress callback
    /// receives (done_families, total_families, label); cancel
    /// stops between families (and per scene in new rules) and
    /// returns what was collected with `cancelled=true`.
    pub fn run_all_checks(&self, cancel: &AtomicBool,
                          progress: &mut dyn FnMut(usize, usize, &str))
        -> (Vec<WorkIssue>, u128, bool) {
        let started = Instant::now();
        let families: Vec<(&str, Box<dyn Fn(&Project) -> Vec<CheckIssue>>)> = vec![
            ("术语一致性", Box::new(|p: &Project| p.term_consistency_issues()
                .iter().map(term_issue_to_check).collect())),
            ("翻译质量", Box::new(|p: &Project| p.translation_quality_issues())),
            ("人物一致性", Box::new(|p: &Project| p.character_consistency_issues())),
            ("世界观冲突", Box::new(|p: &Project| p.world_conflict_issues())),
            ("时间线冲突", Box::new(|p: &Project| p.timeline_issues()
                .iter().map(timeline_issue_to_check).collect())),
            ("情节依赖", Box::new(|p: &Project| p.scene_dep_issues()
                .iter().map(|m| dep_issue_to_check(m)).collect())),
        ];
        let total = families.len() + 1;
        let mut raw: Vec<CheckIssue> = Vec::new();
        let mut cancelled = false;
        for (i, (label, f)) in families.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) { cancelled = true; break; }
            progress(i, total, label);
            raw.extend(f(self));
        }
        if !cancelled {
            progress(families.len(), total, "工作台新规则");
            raw.extend(self.workbench_new_issues(cancel));
            cancelled = cancel.load(Ordering::SeqCst);
        }
        progress(total, total, "完成");
        // de-duplicate identical findings (translation family
        // re-includes term issues by design)
        let mut seen: Vec<String> = Vec::new();
        raw.retain(|i| {
            let fp = issue_key(i).fingerprint;
            if seen.contains(&fp) { false } else { seen.push(fp); true }
        });
        let visible = self.visible_issues(raw);
        let issues = visible.into_iter().map(|i| self.enrich_issue(i)).collect();
        (issues, started.elapsed().as_millis(), cancelled)
    }

    /// Batch feedback: ignore-once / ignore-kind / false-positive
    /// for many issues at once. Returns rows written.
    pub fn batch_check_feedback(&mut self, issues: &[CheckIssue],
                                kind: FeedbackKind, note: &str) -> Result<usize> {
        self.ensure_writable("批量处理检查问题")?;
        let now = now_secs();
        let mut n = 0;
        for issue in issues {
            self.add_check_feedback(issue, kind, note, now)?;
            n += 1;
        }
        Ok(n)
    }

    /// Cancel ignore/false-positive for many issues (取消忽略).
    pub fn batch_cancel_feedback(&mut self, issues: &[CheckIssue]) -> Result<usize> {
        self.ensure_writable("取消忽略检查问题")?;
        let fps: Vec<String> = issues.iter()
            .map(|i| issue_key(i).fingerprint).collect();
        let mut n = 0;
        for fb in self.check_feedbacks() {
            if fps.contains(&fb.fingerprint) {
                if self.delete_check_feedback(&fb.id)? { n += 1; }
            }
        }
        Ok(n)
    }

    pub fn check_report_markdown(&self, issues: &[WorkIssue],
                                 group_by: &str) -> String {
        let mut out = format!("# 检查报告 · 《{}》\n\n共 {} 条（本地规则 {} · AI {}）\n\n",
            self.meta.name, issues.len(),
            issues.iter().filter(|i| i.source == "local").count(),
            issues.iter().filter(|i| i.source == "ai").count());
        for (group, items) in group_work_issues(issues, group_by) {
            out.push_str(&format!("## {group}（{}）\n\n", items.len()));
            for w in items {
                out.push_str(&format!(
                    "- [{}] {}{}\n  - 出处：{}\n  - 依据：{}\n  - 建议（仅供复制，不自动改稿）：{}\n",
                    severity_label(&w.severity), w.issue.message,
                    if w.source == "ai" {
                        format!("（AI · {} · 置信度 {}）", w.model,
                                if w.confidence.is_empty() { "未提供" } else { &w.confidence })
                    } else { String::new() },
                    if w.excerpt.is_empty() { "—".into() } else { w.excerpt.clone() },
                    w.basis, w.suggestion));
            }
            out.push('\n');
        }
        out
    }

    pub fn export_check_report(&mut self, issues: &[WorkIssue],
                               group_by: &str) -> Result<std::path::PathBuf> {
        self.ensure_writable("导出检查报告")?;
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}-检查报告.md", slugify(&self.meta.name)));
        atomic_write(&path, self.check_report_markdown(issues, group_by).as_bytes())?;
        Ok(path)
    }

    /// Persist a run summary for before/after comparison.
    pub fn save_check_run(&mut self, issues: &[WorkIssue],
                          duration_ms: u128, note: &str) -> Result<String> {
        self.ensure_writable("保存检查历史")?;
        let mut by_rule: HashMap<String, usize> = HashMap::new();
        let mut by_chapter: HashMap<String, usize> = HashMap::new();
        for w in issues {
            *by_rule.entry(w.issue.rule.clone()).or_insert(0) += 1;
            let ch = if w.chapter_title.is_empty() { "（项目级）".into() }
                     else { w.chapter_title.clone() };
            *by_chapter.entry(ch).or_insert(0) += 1;
        }
        let id = new_id("chk");
        self.conn.execute(
            "INSERT INTO check_runs(id,created_at,total,by_rule,by_chapter,duration_ms,note) \
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![id, now_secs(), issues.len() as i64,
                    serde_json::to_string(&by_rule)?,
                    serde_json::to_string(&by_chapter)?,
                    duration_ms as i64, note])?;
        Ok(id)
    }

    pub fn check_runs(&self, limit: usize) -> Vec<CheckRunSummary> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,created_at,total,by_rule,by_chapter,duration_ms,note \
             FROM check_runs ORDER BY created_at DESC, rowid DESC LIMIT ?1") else {
            return Vec::new() };
        match stmt.query_map(params![limit as i64], |r| Ok(CheckRunSummary {
            id: r.get(0)?, created_at: r.get(1)?, total: r.get(2)?,
            by_rule: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
            by_chapter: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
            duration_ms: r.get(5)?, note: r.get(6)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CheckRunSummary {
    pub id: String,
    pub created_at: i64,
    pub total: i64,
    pub by_rule: HashMap<String, usize>,
    pub by_chapter: HashMap<String, usize>,
    pub duration_ms: i64,
    pub note: String,
}

impl CheckRunSummary {
    pub fn describe(&self) -> String {
        format!("{} · 共 {} 条 · {}ms{}", format_time(self.created_at),
                self.total, self.duration_ms,
                if self.note.is_empty() { String::new() }
                else { format!(" · {}", self.note) })
    }
}

/// Compare two runs: (rule, before, after, delta) sorted by rule.
pub fn compare_check_runs(before: &CheckRunSummary, after: &CheckRunSummary)
    -> Vec<(String, usize, usize, i64)> {
    let mut rules: Vec<String> = before.by_rule.keys()
        .chain(after.by_rule.keys()).cloned().collect();
    rules.sort();
    rules.dedup();
    rules.into_iter().map(|r| {
        let b = before.by_rule.get(&r).copied().unwrap_or(0);
        let a = after.by_rule.get(&r).copied().unwrap_or(0);
        (r, b, a, a as i64 - b as i64)
    }).collect()
}

/// Group issues by rule family or chapter (stable order).
pub fn group_work_issues<'a>(issues: &'a [WorkIssue], group_by: &str)
    -> Vec<(String, Vec<&'a WorkIssue>)> {
    let mut groups: Vec<(String, Vec<&WorkIssue>)> = Vec::new();
    for w in issues {
        let key = if group_by == "chapter" {
            if w.chapter_title.is_empty() { "（项目级）".into() }
            else { w.chapter_title.clone() }
        } else {
            rule_label(&w.issue.rule).to_string()
        };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(w),
            None => groups.push((key, vec![w])),
        }
    }
    groups
}

/// Parse AI deep-check output into separate AI issues. Lines
/// starting with `-`/`·`/digit become findings; confidence is
/// read from a trailing （置信度 x）when present, else 未提供.
/// This never invents findings from empty/unavailable output.
pub fn parse_ai_check_issues(text: &str, model: &str, citations: &str)
    -> Vec<WorkIssue> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim().trim_start_matches(['-', '·', '*']).trim();
        if t.chars().count() < 6 { continue; }
        if t.starts_with("未发现") || t.starts_with("没有发现") { continue; }
        let confidence = t.split("置信度").nth(1)
            .map(|s| s.trim_matches(|c: char| "：:）) ".contains(c))
                .chars().take(8).collect::<String>())
            .unwrap_or_default();
        out.push(WorkIssue {
            issue: CheckIssue { rule: "ai".into(), kind: "ai-check".into(),
                message: t.to_string(), ..Default::default() },
            severity: "info".into(), excerpt: String::new(),
            basis: "AI 深度检查（与本地规则分离显示，仅供参考）".into(),
            entities: Vec::new(),
            suggestion: "人工核对后再决定是否修改；AI 建议不自动改稿。".into(),
            source: "ai".into(), model: model.into(), confidence,
            citations: citations.into(),
            chapter_title: String::new(), scene_title: String::new(),
        });
    }
    out
}

pub fn ai_check_unavailable_note(connected: bool, model: &str) -> String {
    if connected && !model.is_empty() {
        format!("AI 检查可用（模型 {model}），结果与本地规则分离显示并标注模型/置信度/引用。")
    } else {
        "AI 检查不可用：未连接 Ollama 或未选择模型。本地规则检查照常运行，不伪造 AI 结果。".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn catalog_covers_all_rules_with_metadata() {
        assert_eq!(RULE_CATALOG.len(), 13);
        for r in RULE_CATALOG {
            assert!(!r.description.is_empty() && !r.scope.is_empty()
                && !r.threshold.is_empty() && !r.example.is_empty(), "{}", r.id);
            assert!(matches!(r.severity, "info" | "warning" | "error"));
        }
        for id in ["synopsis", "annotation", "untranslated", "entity-ref",
                   "foreshadow", "duplicate-para", "punctuation"] {
            assert!(rule_def(id).is_some(), "{id}");
        }
    }

    #[test]
    fn new_rules_fire_and_group_report_history() {
        let root = temp_root("workbench");
        let mut p = Project::create(&root, "工作台", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let s1 = p.add_scene(&ch.id, "抵达").unwrap();
        let s2 = p.add_scene(&ch.id, "离港").unwrap();
        let long_para = "雾从海面上漫过来，灯塔的光一明一灭，船票在口袋里发烫，他望着防波堤尽头的人影久久没有说话。";
        p.write_scene_body(&s1.id, "zh",
            &format!("{long_para}\n\n他遇见了@不存在的人，看见#不存在的设定。《雾港来信没有右书名号,真的。")).unwrap();
        p.write_scene_body(&s2.id, "zh", long_para).unwrap(); // duplicate para
        // unresolved annotation + foreshadow mark
        let body = p.read_scene_body(&s1.id, "zh");
        let pos = body.find("灯塔").unwrap();
        p.add_annotation(&s1.id, "zh", pos, pos + 6, "待确认意象").unwrap();
        p.add_foreshadow_mark(&s1.id, "三张船票", "").unwrap();
        let cancel = AtomicBool::new(false);
        let (issues, ms, cancelled) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        assert!(!cancelled);
        let kinds: Vec<&str> = issues.iter().map(|w| w.issue.kind.as_str()).collect();
        for expect in ["missing-synopsis", "untranslated-scene", "entity-ref-stale",
                       "unresolved-annotation", "foreshadow-open",
                       "duplicate-paragraph", "punctuation-anomaly"] {
            assert!(kinds.contains(&expect), "missing {expect}: {kinds:?}");
        }
        assert!(issues.iter().all(|w| w.source == "local"
            && !w.basis.is_empty() && !w.suggestion.is_empty()));
        // grouping both ways + report
        assert!(!group_work_issues(&issues, "rule").is_empty());
        assert!(!group_work_issues(&issues, "chapter").is_empty());
        let report = p.check_report_markdown(&issues, "rule");
        assert!(report.contains("检查报告") && report.contains("不自动改稿"));
        // history save + compare
        p.save_check_run(&issues, ms, "第一次").unwrap();
        let runs = p.check_runs(5);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].total as usize, issues.len());
        let cmp = compare_check_runs(&runs[0], &runs[0]);
        assert!(cmp.iter().all(|(_, _, _, d)| *d == 0));
        // batch ignore then cancel-ignore
        let raw: Vec<CheckIssue> = issues.iter().map(|w| w.issue.clone()).collect();
        p.batch_check_feedback(&raw[..2], FeedbackKind::FalsePositive, "误报").unwrap();
        let (issues2, _, _) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        assert_eq!(issues2.len(), issues.len() - 2);
        p.batch_cancel_feedback(&raw[..2]).unwrap();
        let (issues3, _, _) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        assert_eq!(issues3.len(), issues.len());
        // rule switch off removes the family
        let mut cfg = p.check_rule_config();
        cfg.foreshadow_enabled = false;
        cfg.severity_overrides.insert("synopsis".into(), "error".into());
        p.save_check_rule_config(&cfg).unwrap();
        let (issues4, _, _) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        assert!(!issues4.iter().any(|w| w.issue.rule == "foreshadow"));
        assert!(issues4.iter().filter(|w| w.issue.rule == "synopsis")
            .all(|w| w.severity == "error"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn run_all_checks_cancellable_and_ai_separation() {
        let root = temp_root("workbench-cancel");
        let mut p = Project::create(&root, "取消", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "雾港。").unwrap();
        let cancel = AtomicBool::new(true);
        let (_issues, _ms, cancelled) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        assert!(cancelled);
        // AI parsing: separate source, confidence, no fabrication
        let ai = parse_ai_check_issues(
            "- 人物年龄前后矛盾（置信度 0.8）\n- 未发现其他问题\n短", "qwen3:4b", "[1] 人物档案");
        assert_eq!(ai.len(), 1);
        assert_eq!(ai[0].source, "ai");
        assert_eq!(ai[0].model, "qwen3:4b");
        assert!(ai[0].confidence.contains("0.8"));
        assert!(ai_check_unavailable_note(false, "").contains("不可用"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[ignore = "bench: run via scripts/bench.sh"]
    fn bench_checks_300() {
        let root = temp_root("bench-checks");
        let mut p = Project::create(&root, "检查基准", "", "中文", 0).unwrap();
        for c in 0..30 {
            let ch = p.add_chapter(&format!("第{}章", c + 1)).unwrap();
            for s in 0..10 {
                let sc = p.add_scene(&ch.id, &format!("场景{}", s + 1)).unwrap();
                let body = format!("雾港的雾从海面上漫过来，林晚舟望着灯塔。{}",
                                   "海浪拍打着防波堤，船票在口袋里。".repeat(40));
                p.write_scene_body(&sc.id, "zh", &body).unwrap();
            }
        }
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let (issues, ms, cancelled) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        let wall = started.elapsed().as_millis();
        println!("CHECKS_JSON={{\"scenes\":300,\"issues\":{},\"run_ms\":{},\"wall_ms\":{},\"cancelled\":{}}}",
                 issues.len(), ms, wall, cancelled);
        assert!(!cancelled);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod bench_tiers {
    use crate::store::editing::FindQuery;
    use crate::store::Project;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    fn rss_kb() -> u64 {
        std::fs::read_to_string("/proc/self/status").ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse::<u64>().ok()))
            .unwrap_or(0)
    }

    /// R-38 four-tier datasets: 1万/10万/30万/50万字.
    /// Prints TIER_JSON lines (trend output) with budgets.
    #[test]
    #[ignore = "bench: run via scripts/bench.sh"]
    fn bench_tiers_4scale() {
        let tiers = [
            (10_000usize, 10usize, 3usize),
            (100_000, 80, 20),
            (300_000, 300, 60),
            (500_000, 500, 80),
        ];
        for (chars, scenes, characters) in tiers {
            let root: PathBuf = std::env::temp_dir().join(format!(
                "novel-studio-bench-tier-{chars}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let started = Instant::now();
            let mut p = Project::create(&root, "基准", "", "中文", 0).unwrap();
            for i in 0..characters {
                let mut c = crate::store::Character {
                    name: format!("人物{i}"), ..Default::default() };
                let _ = p.save_character(&mut c);
            }
            let per_scene = chars / scenes.max(1);
            let para = "雾港的雾从海面上漫过来，林晚舟望着灯塔，三张船票在口袋里发烫。";
            let reps = (per_scene / para.chars().count()).max(1);
            let body = para.repeat(reps);
            let mut scene_ids = Vec::new();
            let chapters = (scenes / 10).max(1);
            for c in 0..chapters {
                let ch = p.add_chapter(&format!("第{}章", c + 1)).unwrap();
                for _ in 0..(scenes / chapters) {
                    let sc = p.add_scene(&ch.id, "场景").unwrap();
                    p.write_scene_body(&sc.id, "zh", &body).unwrap();
                    scene_ids.push(sc.id);
                }
            }
            let gen_ms = started.elapsed().as_millis();
            let dir = p.dir.clone();
            drop(p);
            let t = Instant::now();
            let mut p = Project::open(&dir).unwrap();
            let open_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let hits = p.search("灯塔").len();
            let search_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let query = FindQuery { pattern: "灯塔|船票".into(), regex: true,
                scope: "project".into(), lang: "zh".into(), ..Default::default() };
            let matches = p.find_matches(&query, None, None).unwrap().len();
            let regex_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let cancel = AtomicBool::new(false);
            let (issues, _ms, _) = p.run_all_checks(&cancel, &mut |_, _, _| {});
            let checks_ms = t.elapsed().as_millis();
            let t = Instant::now();
            let doc = p.assemble_book_scoped(None, false);
            let export_ms = t.elapsed().as_millis();
            let t = Instant::now();
            if let Some(first) = scene_ids.first() {
                let b = p.read_scene_body(first, "zh");
                p.write_scene_body(first, "zh", &format!("{b}。")).unwrap();
            }
            let autosave_ms = t.elapsed().as_millis();
            let t = Instant::now();
            for id in scene_ids.iter().take(20) {
                let _ = p.read_scene_body(id, "zh").len();
            }
            let switch_ms = t.elapsed().as_millis();
            println!("TIER_JSON={{\"chars\":{},\"scenes\":{},\"characters\":{},\
                      \"gen_ms\":{},\"open_ms\":{},\"search_ms\":{},\"search_hits\":{},\
                      \"regex_ms\":{},\"regex_matches\":{},\"checks_ms\":{},\"issues\":{},\
                      \"export_assemble_ms\":{},\"export_chapters\":{},\
                      \"autosave_ms\":{},\"switch20_ms\":{},\"rss_kb\":{},\
                      \"budgets\":{{\"open\":2000,\"search\":1000,\"regex\":2000,\
                      \"checks\":10000,\"export\":10000}}}}",
                     chars, scene_ids.len(), characters, gen_ms, open_ms,
                     search_ms, hits, regex_ms, matches, checks_ms,
                     issues.len(), export_ms, doc.chapters.len(),
                     autosave_ms, switch_ms, rss_kb());
            assert!(open_ms < 2000, "open budget tier {chars}: {open_ms}ms");
            assert!(search_ms < 1000, "search budget tier {chars}");
            assert!(regex_ms < 2000, "regex budget tier {chars}");
            drop(p);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// R-15: regex find over exactly 200 scenes.
    #[test]
    #[ignore = "bench: run via scripts/bench.sh"]
    fn bench_find_regex_200() {
        let root: PathBuf = std::env::temp_dir().join(format!(
            "novel-studio-bench-regex200-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut p = Project::create(&root, "正则基准", "", "中文", 0).unwrap();
        for c in 0..20 {
            let ch = p.add_chapter(&format!("第{}章", c + 1)).unwrap();
            for s in 0..10 {
                let sc = p.add_scene(&ch.id, &format!("场景{}", s + 1)).unwrap();
                let body = format!("第{}次靠岸，雾港灯塔亮了{}次。{}",
                    s + 1, c + 1,
                    "海浪拍打着防波堤，林晚舟望着雾里的人影。".repeat(30));
                p.write_scene_body(&sc.id, "zh", &body).unwrap();
            }
        }
        let query = FindQuery { pattern: r"第\d+次|灯塔亮了\d+次".into(),
            regex: true, scope: "project".into(), lang: "zh".into(),
            ..Default::default() };
        let mut times = Vec::new();
        let mut matches = 0;
        for _ in 0..5 {
            let t = Instant::now();
            matches = p.find_matches(&query, None, None).unwrap().len();
            times.push(t.elapsed().as_millis());
        }
        times.sort();
        println!("REGEX200_JSON={{\"scenes\":200,\"matches\":{},\
                  \"median_ms\":{},\"runs_ms\":{:?}}}", matches, times[2], times);
        assert_eq!(matches, 400);
        let _ = std::fs::remove_dir_all(&root);
    }
}
