//! Project-level consistency checks built on the pure rules.

use crate::store::project::Project;
use crate::checks::rules::*;
use crate::store::types::*;
use crate::store::util::*;
use std::collections::HashMap;

impl Project {
    /// Scan every scene's zh/en bodies against the glossary and report
    /// inconsistencies. Report-only: never writes to the manuscript.
    pub fn term_consistency_issues(&self) -> Vec<TermIssue> {
        if !self.check_rule_config().term_enabled {
            return Vec::new();
        }
        let terms = self.terms();
        let mut issues = Vec::new();
        if terms.is_empty() {
            return issues;
        }
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                let zh = self.read_scene_body(&sc.id, "zh");
                if zh.trim().is_empty() {
                    continue;
                }
                let en = self.read_scene_body(&sc.id, "en");
                for t in terms_missing_in_english(&zh, &en, &terms) {
                    issues.push(TermIssue {
                        chapter_title: ch.title.clone(),
                        scene_id: sc.id.clone(),
                        scene_title: sc.title.clone(),
                        term_zh: t.zh.clone(),
                        term_en: t.en.clone(),
                    });
                }
            }
        }
        issues
    }

    // ---- search / stats / export / import ----
}

impl Project {
    pub fn timeline_issues(&self) -> Vec<TimelineIssue> {
        let cfg = self.check_rule_config();
        if !cfg.timeline_enabled {
            return Vec::new();
        }
        timeline_issues_for_cfg(&self.timeline_events(), &self.characters(), &cfg)
    }

    /// Events grouped by associated character (multi-lane substitute:
    /// grouped list, documented as such; drag/zoom lanes are later).
    pub fn timeline_lanes(&self) -> Vec<(String, Vec<TimelineEvent>)> {
        let mut lanes: Vec<(String, Vec<TimelineEvent>)> = Vec::new();
        for e in self.timeline_events() {
            let names = split_names(&e.characters);
            if names.is_empty() {
                match lanes.iter_mut().find(|(n, _)| n == "未关联人物") {
                    Some((_, v)) => v.push(e),
                    None => lanes.push(("未关联人物".into(), vec![e])),
                }
            } else {
                for name in names {
                    match lanes.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, v)) => v.push(e.clone()),
                        None => lanes.push((name, vec![e.clone()])),
                    }
                }
            }
        }
        lanes
    }

    // ---- entity references (v0.3.0) ----
}

impl Project {
    /// Character consistency rules (local, deterministic, report-only):
    /// alias collisions, name+alias mixed in one scene, age mentions that
    /// disagree with the profile, deceased/missing characters appearing,
    /// POV names missing from the character list.
    pub fn character_consistency_issues(&self) -> Vec<CheckIssue> {
        let cfg = self.check_rule_config();
        if !cfg.character_enabled {
            return Vec::new();
        }
        let chars = self.characters();
        let scenes = self.scene_bodies();
        let mut issues = Vec::new();
        let mut issue = |kind: &str, message: String, ch: &str, sc: &str, tk: &str, tid: &str| {
            issues.push(CheckIssue { rule: "character".into(), kind: kind.into(), message,
                chapter_id: ch.into(), scene_id: sc.into(),
                target_kind: tk.into(), target_id: tid.into() });
        };
        // alias collisions: alias == another character's name or alias
        for (i, a) in chars.iter().enumerate() {
            for alias in split_names(&a.aliases) {
                for (j, b) in chars.iter().enumerate() {
                    if i == j { continue; }
                    if alias == b.name || split_names(&b.aliases).contains(&alias) {
                        issue("alias-collision",
                            format!("别名冲突：「{alias}」同时属于「{}」与「{}」，正文提及无法区分", a.name, b.name),
                            "", "", "character", &a.id);
                    }
                }
            }
        }
        let known: Vec<String> = chars.iter()
            .flat_map(|c| std::iter::once(c.name.clone()).chain(split_names(&c.aliases))).collect();
        for (ch, sc, zh, _en) in &scenes {
            // POV not in character list
            let pov = sc.pov.trim();
            if !pov.is_empty() && !chars.is_empty() && !known.iter().any(|n| n == pov) {
                issue("pov-unknown",
                    format!("「{} / {}」POV「{pov}」不在人物档案中", ch.title, sc.title),
                    &ch.id, &sc.id, "scene", &sc.id);
            }
            for c in &chars {
                let name_count = count_occurrences(zh, &c.name);
                let aliases = split_names(&c.aliases);
                let alias_count: usize = aliases.iter()
                    .map(|a| count_alias_occurrences(zh, &c.name, a)).sum();
                if name_count > 0 && alias_count > 0 {
                    issue("alias-mixed",
                        format!("「{} / {}」同时使用姓名「{}」与别名（{}），请确认称呼是否统一",
                            ch.title, sc.title, c.name, aliases.join("、")),
                        &ch.id, &sc.id, "character", &c.id);
                }
                // age mention: <name>…<digits>岁 within a short window
                if let Ok(profile_age) = c.age.trim().parse::<i64>() {
                    for name in std::iter::once(&c.name).chain(aliases.iter()) {
                        let mut start = 0;
                        while let Some(pos) = zh[start..].find(name.as_str()) {
                            let after = &zh[start + pos + name.len()..];
                            let window: String = after.chars().take(14).collect();
                            if let Some(sui) = window.find('岁') {
                                let digits: String = window[..sui].chars()
                                    .filter(|x| x.is_ascii_digit()).collect();
                                if let Ok(mentioned) = digits.parse::<i64>() {
                                    if (mentioned - profile_age).abs() > cfg.age_tolerance && (1..=150).contains(&mentioned) {
                                        issue("age-mismatch",
                                            format!("「{} / {}」正文称「{}」{mentioned} 岁，与档案年龄 {profile_age} 不一致",
                                                ch.title, sc.title, c.name),
                                            &ch.id, &sc.id, "character", &c.id);
                                    }
                                }
                            }
                            start += pos + name.len();
                        }
                    }
                }
                // deceased / missing status but appears in scene
                let st = c.status.trim();
                if (st.contains("死亡") || st.contains("已故") || st.contains("失踪"))
                    && (name_count + alias_count) > 0 {
                    issue("status-appears",
                        format!("「{} / {}」人物「{}」档案状态为「{st}」却在场景中出现，请确认是回忆/提及还是状态需更新",
                            ch.title, sc.title, c.name),
                        &ch.id, &sc.id, "character", &c.id);
                }
            }
        }
        issues
    }

    /// Worldbuilding conflict rules (report-only): duplicate titles with
    /// differing status, invalid status values, Deprecated/Conflicted
    /// entries still referenced by scenes, Confirmed entries negated in
    /// scene text, and @/# references to unknown entities in entry bodies.
    pub fn world_conflict_issues(&self) -> Vec<CheckIssue> {
        let cfg = self.check_rule_config();
        if !cfg.world_enabled {
            return Vec::new();
        }
        let entries = self.world_entries();
        let chars = self.characters();
        let scenes = self.scene_bodies();
        let mut issues = Vec::new();
        let mut issue = |kind: &str, message: String, ch: &str, sc: &str, tk: &str, tid: &str| {
            issues.push(CheckIssue { rule: "world".into(), kind: kind.into(), message,
                chapter_id: ch.into(), scene_id: sc.into(),
                target_kind: tk.into(), target_id: tid.into() });
        };
        for (i, a) in entries.iter().enumerate() {
            if !matches!(a.status.as_str(), "Draft" | "Confirmed" | "Deprecated" | "Conflicted") {
                issue("invalid-status",
                    format!("设定「{}」状态「{}」不在 Draft/Confirmed/Deprecated/Conflicted 之内", a.title, a.status),
                    "", "", "world", &a.id);
            }
            for b in entries.iter().skip(i + 1) {
                if a.title.trim() == b.title.trim() && !a.title.trim().is_empty() {
                    issue("duplicate-title",
                        format!("设定重名：「{}」有两条（{} / {}，状态 {} / {}），引用无法区分",
                            a.title, a.category, b.category, a.status, b.status),
                        "", "", "world", &a.id);
                }
            }
            // unknown @character / #world references inside entry body+tags
            let text = format!("{} {}", a.body, a.tags);
            let known_chars: Vec<String> = chars.iter()
                .flat_map(|c| std::iter::once(c.name.clone()).chain(split_names(&c.aliases))).collect();
            for m in extract_mentions(&text, '@') {
                if !known_chars.contains(&m) {
                    issue("unknown-ref",
                        format!("设定「{}」引用了不存在的人物「@{m}」", a.title),
                        "", "", "world", &a.id);
                }
            }
            let known_world: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
            for m in extract_mentions(&text, '#') {
                if !known_world.contains(&m.as_str()) {
                    issue("unknown-ref",
                        format!("设定「{}」引用了不存在的设定/地点「#{m}」", a.title),
                        "", "", "world", &a.id);
                }
            }
        }
        for (ch, sc, zh, _en) in &scenes {
            for e in &entries {
                if e.title.trim().is_empty() || !zh.contains(e.title.trim()) { continue; }
                if cfg.world_stale_enabled
                    && matches!(e.status.as_str(), "Deprecated" | "Conflicted") {
                    issue("stale-ref",
                        format!("「{} / {}」引用了状态为 {} 的设定「{}」，请确认是否仍有效",
                            ch.title, sc.title, e.status, e.title),
                        &ch.id, &sc.id, "world", &e.id);
                }
                if e.status == "Confirmed" {
                    // negation words shortly before the title mention
                    let mut start = 0;
                    while let Some(pos) = zh[start..].find(e.title.trim()) {
                        let abs = start + pos;
                        let before: String = zh[..abs].chars().rev().take(8).collect::<String>()
                            .chars().rev().collect();
                        if ["没有", "不存在", "从未", "并非", "不是"].iter().any(|w| before.contains(w)) {
                            issue("negated-confirmed",
                                format!("「{} / {}」正文在「{}」前出现否定表述（…{before}{}），与该设定 Confirmed 状态可能矛盾",
                                    ch.title, sc.title, e.title, e.title),
                                &ch.id, &sc.id, "world", &e.id);
                            break;
                        }
                        start = abs + e.title.trim().len();
                    }
                }
            }
        }
        issues
    }

    /// Bilingual translation quality (report-only): per-scene ratio /
    /// missing side / CJK residue / numbers / paragraphs, plus glossary
    /// term inconsistencies reusing the v0.2.0 check.
    pub fn translation_quality_issues(&self) -> Vec<CheckIssue> {
        let cfg = self.check_rule_config();
        let mut issues = Vec::new();
        if cfg.translation_enabled {
        for (ch, sc, zh, en) in self.scene_bodies() {
            for (kind, message) in translation_issues_for_scene_cfg(&zh, &en, &cfg) {
                issues.push(CheckIssue { rule: "translation".into(), kind,
                    message: format!("「{} / {}」{message}", ch.title, sc.title),
                    chapter_id: ch.id.clone(), scene_id: sc.id.clone(),
                    target_kind: "scene".into(), target_id: sc.id.clone() });
            }
        }
        }
        for t in self.term_consistency_issues() {
            issues.push(CheckIssue { rule: "term".into(), kind: "term".into(),
                message: format!("「{} / {}」术语「{}」英文未见「{}」",
                    t.chapter_title, t.scene_title, t.term_zh, t.term_en),
                chapter_id: String::new(), scene_id: t.scene_id.clone(),
                target_kind: "term".into(),
                target_id: format!("{}:{}", t.scene_id, t.term_zh) });
        }
        issues
    }

    // ---- detailed statistics (v0.4.0) ----
}

impl Project {
    /// Report-only: dependency cycle + order violations (a prerequisite
    /// scene that comes after its dependent in reading order).
    pub fn scene_dep_issues(&self) -> Vec<String> {
        if !self.check_rule_config().dep_enabled {
            return Vec::new();
        }
        let deps = self.scene_deps();
        let edges: Vec<(String, String)> = deps.iter()
            .map(|d| (d.from_scene.clone(), d.to_scene.clone())).collect();
        let scenes = self.all_scenes();
        let title = |id: &str| scenes.iter().find(|s| s.id == id)
            .map(|s| s.title.clone()).unwrap_or_else(|| id.to_string());
        let mut out = Vec::new();
        if let Some(cycle) = find_dep_cycle(&edges) {
            out.push(format!("依赖成环：{}",
                cycle.iter().map(|id| title(id)).collect::<Vec<_>>().join(" → ")));
        }
        let order: HashMap<String, usize> = scenes.iter().enumerate()
            .map(|(i, s)| (s.id.clone(), i)).collect();
        for d in &deps {
            if let (Some(&a), Some(&b)) = (order.get(&d.from_scene), order.get(&d.to_scene)) {
                if a > b {
                    out.push(format!("顺序矛盾：「{}」是「{}」的前置，但排在它后面",
                        title(&d.from_scene), title(&d.to_scene)));
                }
            }
        }
        out
    }

    // ---- world links / graph (v0.5.0) ----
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

    fn term(zh: &str, en: &str) -> Term {
        Term {
            zh: zh.into(),
            en: en.into(),
            ..Default::default()
        }
    }

    #[test]
    fn term_check_flags_missing_translation() {
        let terms = vec![term("雾港", "Fog Harbor"), term("灯塔", "lighthouse")];
        let missing = terms_missing_in_english(
            "雾港的灯塔亮了。",
            "The boats of Fog Harbor dock at dawn.",
            &terms,
        );
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].zh, "灯塔");
    }

    #[test]
    fn term_check_ok_when_translation_present() {
        let terms = vec![term("雾港", "Fog Harbor"), term("林晚舟", "Lin Wanzhou")];
        // case-insensitive English match; term absent from zh is not reported
        let missing = terms_missing_in_english(
            "林晚舟抵达雾港。",
            "lin wanzhou arrived in FOG HARBOR.",
            &terms,
        );
        assert!(missing.is_empty());
        assert!(terms_missing_in_english("无关正文。", "", &terms).is_empty());
    }

    #[test]
    fn term_check_empty_glossary() {
        assert!(terms_missing_in_english("雾港的灯塔。", "", &[]).is_empty());
        // blank zh/en entries are skipped, never reported
        let terms = vec![term("", "x"), term("雾港", "  ")];
        assert!(terms_missing_in_english("雾港。", "", &terms).is_empty());
    }

    #[test]
    fn term_crud_and_project_check() {
        let root = temp_root("terms");
        let mut p = Project::create(&root, "术语测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟站在雾港的灯塔下。")
            .unwrap();
        p.write_scene_body(&sc.id, "en", "Lin Wanzhou stood in Fog Harbor.")
            .unwrap();
        assert!(p.term_consistency_issues().is_empty()); // empty glossary

        let mut t = term("灯塔", "lighthouse");
        t.category = "专名".into();
        p.save_term(&mut t).unwrap();
        let mut t2 = term("雾港", "Fog Harbor");
        p.save_term(&mut t2).unwrap();
        let issues = p.term_consistency_issues();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].scene_title, "抵达");
        assert_eq!(issues[0].term_en, "lighthouse");
        // report-only: bodies unchanged
        assert_eq!(
            p.read_scene_body(&sc.id, "en"),
            "Lin Wanzhou stood in Fog Harbor."
        );

        t.en = "the lighthouse".into();
        p.save_term(&mut t).unwrap();
        assert_eq!(p.terms().len(), 2);
        p.delete_term(&t.id).unwrap();
        assert_eq!(p.terms().len(), 1);
        assert!(p.term_consistency_issues().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn timeline_conflict_rules() {
        let chars = vec![Character { name: "林晚舟".into(), aliases: "晚舟".into(), ..Default::default() }];
        let ev = |title: &str, label: &str, sort: f64, who: &str, loc: &str| TimelineEvent {
            id: title.into(), title: title.into(), story_time: label.into(),
            story_sort: sort, characters: who.into(), location: loc.into(), ..Default::default()
        };
        let events = vec![
            ev("抵达", "第一天", 1.0, "林晚舟", "防波堤"),
            ev("登塔", "第一天", 1.0, "晚舟", "灯塔"),       // same time, two places
            ev("旧事", "第一天", 0.5, "陌生人", "档案室"),    // label/sort mismatch + unknown char
        ];
        let issues = timeline_issues_for(&events, &chars);
        let kinds: Vec<&str> = issues.iter().map(|i| i.kind.as_str()).collect();
        assert!(kinds.contains(&"same-time"), "{kinds:?}");
        assert!(kinds.contains(&"character-two-places"), "{kinds:?}");
        assert!(kinds.contains(&"label-sort-mismatch"), "{kinds:?}");
        assert!(kinds.contains(&"unknown-character"), "{kinds:?}");
        // clean timeline: no issues
        let clean = vec![ev("抵达", "第一天", 1.0, "林晚舟", "防波堤"),
                         ev("登塔", "第二天", 2.0, "林晚舟", "灯塔")];
        assert!(timeline_issues_for(&clean, &chars).is_empty());
    }

    #[test]
    fn character_consistency_rules() {
        let root = temp_root("charcheck");
        let mut p = Project::create(&root, "人物检查", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let mut sc = p.add_scene(&ch.id, "景").unwrap();
        sc.pov = "陌生人".into();
        p.update_scene_meta(&sc).unwrap();
        p.write_scene_body(&sc.id, "zh",
            "林晚舟今年31岁，晚舟望着海面。老陈推门进来。").unwrap();
        let mut a = Character { name: "林晚舟".into(), aliases: "晚舟".into(),
            age: "27".into(), status: "活跃".into(), ..Default::default() };
        p.save_character(&mut a).unwrap();
        let mut b = Character { name: "老陈".into(), aliases: "晚舟".into(),
            age: "63".into(), status: "已故".into(), ..Default::default() };
        p.save_character(&mut b).unwrap();
        let issues = p.character_consistency_issues();
        let kinds: Vec<&str> = issues.iter().map(|i| i.kind.as_str()).collect();
        assert!(kinds.contains(&"alias-collision"), "{kinds:?}");
        assert!(kinds.contains(&"alias-mixed"), "{kinds:?}");
        assert!(kinds.contains(&"age-mismatch"), "{kinds:?}");
        assert!(kinds.contains(&"status-appears"), "{kinds:?}");
        assert!(kinds.contains(&"pov-unknown"), "{kinds:?}");
        // clean project: no issues
        let root2 = temp_root("charcheck-clean");
        let mut p2 = Project::create(&root2, "干净", "", "中文", 0).unwrap();
        let ch2 = p2.add_chapter("章").unwrap();
        let sc2 = p2.add_scene(&ch2.id, "景").unwrap();
        p2.write_scene_body(&sc2.id, "zh", "林晚舟望着海面。").unwrap();
        let mut c2 = Character { name: "林晚舟".into(), aliases: "晚舟".into(),
            age: "27".into(), status: "活跃".into(), ..Default::default() };
        p2.save_character(&mut c2).unwrap();
        assert!(p2.character_consistency_issues().is_empty());
        // alias that is a substring of the name is not alias usage
        assert_eq!(count_alias_occurrences("林晚舟望着海面。", "林晚舟", "晚舟"), 0);
        assert_eq!(count_alias_occurrences("林晚舟与晚舟。", "林晚舟", "晚舟"), 1);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn world_conflict_rules() {
        let root = temp_root("worldcheck");
        let mut p = Project::create(&root, "世界检查", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh",
            "这里没有雾中人，守夜人公会的人也不见了。").unwrap();
        for (cat, title, body, status) in [
            ("Rules 规则", "雾中人", "雾里的人影。", "Confirmed"),
            ("Rules 规则", "雾中人", "另一条同名设定，引用 @不存在的人 与 #不存在的地点。", "Draft"),
            ("Organizations 组织", "守夜人公会", "古老组织。", "Deprecated"),
            ("Geography 地理", "雾港", "港口。", "Weird"),
        ] {
            let mut e = WorldEntry { category: cat.into(), title: title.into(),
                body: body.into(), status: status.into(), ..Default::default() };
            p.save_world_entry(&mut e).unwrap();
        }
        let issues = p.world_conflict_issues();
        let kinds: Vec<&str> = issues.iter().map(|i| i.kind.as_str()).collect();
        assert!(kinds.contains(&"duplicate-title"), "{kinds:?}");
        assert!(kinds.contains(&"invalid-status"), "{kinds:?}");
        assert!(kinds.contains(&"stale-ref"), "{kinds:?}");
        assert!(kinds.contains(&"negated-confirmed"), "{kinds:?}");
        assert_eq!(kinds.iter().filter(|k| **k == "unknown-ref").count(), 2, "{kinds:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn translation_quality_rules() {
        // pure scene checks
        let kinds = |zh: &str, en: &str| translation_issues_for_scene(zh, en)
            .iter().map(|x| x.0.clone()).collect::<Vec<_>>();
        assert!(kinds("中文正文。", "").contains(&"en-missing".to_string()));
        assert!(kinds("", "English body.").contains(&"zh-missing".to_string()));
        assert!(kinds("她数了数船票，一共3张，日期是昨天和明天，雾已经三年没有散过了，灯塔的光一明一灭。",
                       "She counted the tickets. There were 5 tickets in her pocket, dated yesterday and tomorrow, and the fog had not lifted.")
            .contains(&"numbers".to_string()));
        assert!(kinds("雾港的灯塔。", "The lighthouse of 雾港.").contains(&"cjk-in-en".to_string()));
        assert_eq!(extract_numbers("3张票，2.5海里"), vec!["3".to_string(), "2.5".to_string()]);
        assert!(kinds("雾港。", "Fog Harbor.").is_empty());
        // project level incl. glossary term reuse
        let root = temp_root("transcheck");
        let mut p = Project::create(&root, "翻译检查", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭。").unwrap();
        let mut t = Term { zh: "灯塔".into(), en: "lighthouse".into(), ..Default::default() };
        p.save_term(&mut t).unwrap();
        let issues = p.translation_quality_issues();
        assert!(issues.iter().any(|i| i.kind == "en-missing"));
        assert!(issues.iter().any(|i| i.kind == "term"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rule_switches_and_thresholds_take_effect() {
        use crate::checks::feedback::CheckRuleConfig;
        let root = temp_root("rule-config-effect");
        let mut p = Project::create(&root, "规则开关", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        // zh long, en very short -> ratio issue; term missing in en
        let zh = "林晚舟站在雾港的灯塔下望着远海，".repeat(4);
        p.write_scene_body(&sc.id, "zh", &zh).unwrap();
        p.write_scene_body(&sc.id, "en", "Lin stood there.").unwrap();
        let mut t = Term { zh: "灯塔".into(), en: "lighthouse".into(), ..Default::default() };
        p.save_term(&mut t).unwrap();
        let mut a = Character { name: "林晚舟".into(), age: "27".into(),
            status: "活跃".into(), ..Default::default() };
        p.save_character(&mut a).unwrap();
        p.write_scene_body(&sc.id, "zh", &format!("{zh}林晚舟今年31岁。")).unwrap();

        let kinds = |v: &[CheckIssue]| v.iter().map(|i| i.kind.clone()).collect::<Vec<_>>();
        assert!(kinds(&p.translation_quality_issues()).contains(&"ratio".to_string()));
        assert!(kinds(&p.translation_quality_issues()).contains(&"term".to_string()));
        assert!(kinds(&p.character_consistency_issues()).contains(&"age-mismatch".to_string()));

        // widen ratio bounds + raise min length: ratio issue gone
        let mut cfg = CheckRuleConfig::default();
        cfg.ratio_min = 0.0;
        cfg.ratio_max = 100.0;
        p.save_check_rule_config(&cfg).unwrap();
        assert!(!kinds(&p.translation_quality_issues()).contains(&"ratio".to_string()));
        // term switch off: term issue gone from both surfaces
        cfg.term_enabled = false;
        p.save_check_rule_config(&cfg).unwrap();
        assert!(p.term_consistency_issues().is_empty());
        assert!(!kinds(&p.translation_quality_issues()).contains(&"term".to_string()));
        // translation switch off (term back on): only term remains
        cfg.term_enabled = true;
        cfg.translation_enabled = false;
        p.save_check_rule_config(&cfg).unwrap();
        assert_eq!(kinds(&p.translation_quality_issues()), vec!["term".to_string()]);
        // character switch off / age tolerance covers 31 vs 27
        cfg.character_enabled = false;
        p.save_check_rule_config(&cfg).unwrap();
        assert!(p.character_consistency_issues().is_empty());
        cfg.character_enabled = true;
        cfg.age_tolerance = 5;
        p.save_check_rule_config(&cfg).unwrap();
        assert!(!kinds(&p.character_consistency_issues()).contains(&"age-mismatch".to_string()));
        // world / timeline / dep switches
        cfg.world_enabled = false;
        cfg.timeline_enabled = false;
        cfg.dep_enabled = false;
        p.save_check_rule_config(&cfg).unwrap();
        assert!(p.world_conflict_issues().is_empty());
        assert!(p.timeline_issues().is_empty());
        assert!(p.scene_dep_issues().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn timeline_time_tolerance_threshold() {
        use crate::checks::feedback::CheckRuleConfig;
        let chars: Vec<Character> = Vec::new();
        let ev = |title: &str, sort: f64| TimelineEvent {
            id: title.into(), title: title.into(), story_sort: sort,
            story_time: title.into(), ..Default::default()
        };
        let events = vec![ev("甲", 1.0), ev("乙", 1.4)];
        // default tolerance 0: different sorts, no same-time issue
        assert!(timeline_issues_for(&events, &chars).is_empty());
        let mut cfg = CheckRuleConfig::default();
        cfg.timeline_time_tolerance = 0.5;
        let issues = timeline_issues_for_cfg(&events, &chars, &cfg);
        assert!(issues.iter().any(|i| i.kind == "same-time"), "{issues:?}");
    }
}
