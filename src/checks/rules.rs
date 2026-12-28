//! Pure consistency rules (no DB access): translation, timeline,
//! glossary and scene-dependency checks. Report-only, never auto-fix.

use crate::checks::feedback::CheckRuleConfig;
use crate::store::types::*;
use crate::store::util::*;

/// Pure core of translation-quality checks for one scene (v0.4.0):
/// returns (kind, message) pairs. Report-only.
#[allow(dead_code)] // default-config wrapper, re-exported via store
pub fn translation_issues_for_scene(zh: &str, en: &str) -> Vec<(String, String)> {
    translation_issues_for_scene_cfg(zh, en, &CheckRuleConfig::default())
}

/// Configurable variant (v0.7.0): ratio bounds / minimum length /
/// paragraph-difference threshold come from the project rule config.
pub fn translation_issues_for_scene_cfg(
    zh: &str,
    en: &str,
    cfg: &CheckRuleConfig,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let zh_w = count_words(zh);
    let en_w = count_words(en);
    if zh_w > 0 && en.trim().is_empty() {
        out.push(("en-missing".into(), format!("中文 {zh_w} 字，英文版为空（未翻译）")));
        return out;
    }
    if en_w > 0 && zh.trim().is_empty() {
        out.push(("zh-missing".into(), format!("英文 {en_w} 词，中文版为空")));
        return out;
    }
    if zh_w >= cfg.ratio_min_zh_words && en_w > 0 {
        let ratio = en_w as f64 / zh_w as f64;
        if !(cfg.ratio_min..=cfg.ratio_max).contains(&ratio) {
            out.push(("ratio".into(),
                format!("中英字数比异常：中文 {zh_w} 字 / 英文 {en_w} 词（比值 {ratio:.2}，设定范围 {:.2}–{:.2}），可能漏译或多译", cfg.ratio_min, cfg.ratio_max)));
        }
    }
    let cjk_in_en = cjk_char_count(en);
    if cjk_in_en > 0 {
        let sample: String = en.chars().filter(|c| is_cjk(*c)).take(12).collect();
        out.push(("cjk-in-en".into(),
            format!("英文版残留 {cjk_in_en} 个中文字符（如「{sample}」）")));
    }
    let zh_nums = extract_numbers(zh);
    let en_nums = extract_numbers(en);
    if zh_nums != en_nums && (!zh_nums.is_empty() || !en_nums.is_empty()) {
        out.push(("numbers".into(),
            format!("数字不一致：中文 [{}] / 英文 [{}]",
                zh_nums.join(", "), en_nums.join(", "))));
    }
    let zh_paras = zh.split("\n\n").filter(|p| !p.trim().is_empty()).count();
    let en_paras = en.split("\n\n").filter(|p| !p.trim().is_empty()).count();
    if zh_paras >= 3 && en_paras > 0 && zh_paras.abs_diff(en_paras) >= cfg.para_diff_threshold {
        out.push(("paragraphs".into(),
            format!("段落数差异较大：中文 {zh_paras} 段 / 英文 {en_paras} 段")));
    }
    out
}

/// Report-only timeline conflict rules (pure, unit-tested):
/// same story_sort cluster, same story_time label with different sort,
/// same character at two locations at the same story time, event
/// characters not present in the character list, duplicate title+sort.
#[allow(dead_code)] // default-config wrapper, re-exported via store
pub fn timeline_issues_for(events: &[TimelineEvent], characters: &[Character]) -> Vec<TimelineIssue> {
    timeline_issues_for_cfg(events, characters, &CheckRuleConfig::default())
}

/// Configurable variant (v0.7.0): story-sort values within
/// `timeline_time_tolerance` count as the same story time.
pub fn timeline_issues_for_cfg(
    events: &[TimelineEvent],
    characters: &[Character],
    cfg: &CheckRuleConfig,
) -> Vec<TimelineIssue> {
    let mut issues = Vec::new();
    // same sort cluster
    for i in 0..events.len() {
        for j in (i + 1)..events.len() {
            let (a, b) = (&events[i], &events[j]);
            if (a.story_sort - b.story_sort).abs() <= cfg.timeline_time_tolerance {
                if a.title == b.title {
                    issues.push(TimelineIssue { kind: "duplicate".into(),
                        message: format!("事件「{}」重复出现（相同标题与故事时间排序值 {}）", a.title, a.story_sort),
                        event_ids: vec![a.id.clone(), b.id.clone()] });
                } else {
                    issues.push(TimelineIssue { kind: "same-time".into(),
                        message: format!("「{}」与「{}」故事时间排序值相同（{}），请确认先后顺序", a.title, b.title, a.story_sort),
                        event_ids: vec![a.id.clone(), b.id.clone()] });
                }
                // same character, different location, same time
                if !a.location.trim().is_empty() && !b.location.trim().is_empty()
                    && a.location.trim() != b.location.trim() {
                    let canon = |n: &str| -> String {
                        characters.iter()
                            .find(|c| c.name == n || split_names(&c.aliases).iter().any(|a| a == n))
                            .map(|c| c.name.clone()).unwrap_or_else(|| n.to_string())
                    };
                    for name in split_names(&a.characters) {
                        if split_names(&b.characters).iter().any(|x| canon(x) == canon(&name)) {
                            issues.push(TimelineIssue { kind: "character-two-places".into(),
                                message: format!("人物「{name}」在同一故事时间出现在两个地点：「{}」（{}）与「{}」（{}）", a.title, a.location, b.title, b.location),
                                event_ids: vec![a.id.clone(), b.id.clone()] });
                        }
                    }
                }
            }
            if !a.story_time.trim().is_empty() && a.story_time.trim() == b.story_time.trim()
                && (a.story_sort - b.story_sort).abs() > cfg.timeline_time_tolerance {
                issues.push(TimelineIssue { kind: "label-sort-mismatch".into(),
                    message: format!("「{}」与「{}」故事时间标签相同（{}）但排序值不同（{} / {}）", a.title, b.title, a.story_time, a.story_sort, b.story_sort),
                    event_ids: vec![a.id.clone(), b.id.clone()] });
            }
        }
    }
    // unknown characters
    if !characters.is_empty() {
        let known: Vec<String> = characters.iter()
            .flat_map(|c| std::iter::once(c.name.clone()).chain(split_names(&c.aliases))).collect();
        for e in events {
            for name in split_names(&e.characters) {
                if !known.contains(&name) {
                    issues.push(TimelineIssue { kind: "unknown-character".into(),
                        message: format!("事件「{}」关联人物「{name}」不在人物档案中", e.title),
                        event_ids: vec![e.id.clone()] });
                }
            }
            if e.story_time.trim().is_empty() {
                issues.push(TimelineIssue { kind: "missing-story-time".into(),
                    message: format!("事件「{}」未填写 Story Time", e.title),
                    event_ids: vec![e.id.clone()] });
            }
        }
    }
    issues
}

/// Pure core of the consistency check for a single scene: returns the
/// terms whose Chinese form appears in `zh_body` while their English
/// rendering is absent from `en_body` (case-insensitive). Terms with an
/// empty Chinese or English form are skipped.
pub fn terms_missing_in_english<'a>(
    zh_body: &str,
    en_body: &str,
    terms: &'a [Term],
) -> Vec<&'a Term> {
    terms
        .iter()
        .filter(|t| !t.zh.trim().is_empty() && !t.en.trim().is_empty())
        .filter(|t| zh_body.contains(t.zh.trim()))
        // v2.0.0: accept English word forms (plural/possessive/
        // tense) so "lighthouses" satisfies "lighthouse".
        .filter(|t| !crate::v2::term_present(en_body, t.en.trim()))
        .collect()
}

/// Detect dependency cycles among (from,to) edges. Returns one cycle
/// path (scene ids) if found. Report-only.
pub fn find_dep_cycle(edges: &[(String, String)]) -> Option<Vec<String>> {
    fn dfs(
        node: &str,
        edges: &[(String, String)],
        stack: &mut Vec<String>,
        done: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        if let Some(pos) = stack.iter().position(|n| n == node) {
            let mut cycle = stack[pos..].to_vec();
            cycle.push(node.to_string());
            return Some(cycle);
        }
        if done.iter().any(|n| n == node) {
            return None;
        }
        stack.push(node.to_string());
        for (f, t) in edges {
            if f == node {
                if let Some(c) = dfs(t, edges, stack, done) {
                    return Some(c);
                }
            }
        }
        stack.pop();
        done.push(node.to_string());
        None
    }
    let mut nodes: Vec<String> = Vec::new();
    for (f, t) in edges {
        if !nodes.contains(f) { nodes.push(f.clone()); }
        if !nodes.contains(t) { nodes.push(t.clone()); }
    }
    let mut done = Vec::new();
    for n in &nodes {
        let mut stack = Vec::new();
        if let Some(c) = dfs(n, edges, &mut stack, &mut done) {
            return Some(c);
        }
    }
    None
}
