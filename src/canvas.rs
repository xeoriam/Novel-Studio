//! v2.2.0 material-accumulation canvas + journey review logic
//! (docs/V2.2.0-工程指导.md). Pure, testable view models over
//! existing Research items — no new tables, no schema change.
//! Flexnote (closed-source) inspired the mechanism only:
//! infinite-canvas cards, tag database, highlight-to-card,
//! bidirectional links. No code/assets copied.

use std::collections::HashMap;

/// Parse a comma/space separated tag string into clean tags.
pub fn parse_tags(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in raw.split([',', '，', '、', ';', '；']) {
        let t = t.trim().trim_start_matches('#').trim();
        if !t.is_empty() && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "note" => "笔记",
        "image" => "图片",
        "pdf" => "PDF",
        "link" => "网页链接",
        "snapshot" => "网页剪藏",
        "file" => "附件",
        _ => "素材",
    }
}

/// One material card: view model over a ResearchItem.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialCard {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub excerpt: String,
    pub source: String,
    pub tags: Vec<String>,
    pub links: Vec<String>,
    pub compile_include: bool,
    pub updated_at: i64,
}

pub fn card_excerpt(summary: &str, body: &str, max_chars: usize) -> String {
    let raw = if summary.trim().is_empty() { body } else { summary };
    let flat: String = raw
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '>', '-', '*', ' ']))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut out: String = flat.chars().take(max_chars).collect();
    if flat.chars().count() > max_chars {
        out.push('…');
    }
    out
}

pub fn card_source(kind: &str, url: &str, path: &str) -> String {
    if !url.trim().is_empty() {
        return url.trim().to_string();
    }
    if !path.trim().is_empty() {
        return path.trim().to_string();
    }
    kind_label(kind).to_string()
}

/// Tag database: tag -> card count, most-used first.
pub fn tag_database(cards: &[MaterialCard]) -> Vec<(String, usize)> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for c in cards {
        for t in &c.tags {
            *counts.entry(t.clone()).or_default() += 1;
        }
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Filter cards by tag / kind / keyword (all optional, AND).
pub fn filter_cards<'a>(
    cards: &'a [MaterialCard],
    tag: Option<&str>,
    kind: Option<&str>,
    query: &str,
) -> Vec<&'a MaterialCard> {
    let q = query.trim().to_lowercase();
    cards
        .iter()
        .filter(|c| tag.is_none_or(|t| c.tags.iter().any(|x| x == t)))
        .filter(|c| kind.is_none_or(|k| c.kind == k))
        .filter(|c| {
            q.is_empty()
                || c.title.to_lowercase().contains(&q)
                || c.excerpt.to_lowercase().contains(&q)
                || c.tags.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .collect()
}

/// Default grid slot for a card without a saved position.
pub fn grid_slot(index: usize) -> (f32, f32) {
    let col = (index % 4) as f32;
    let row = (index / 4) as f32;
    (24.0 + col * 252.0, 24.0 + row * 168.0)
}

/// Resolve card positions: saved wins, else grid slot by order.
pub fn resolve_positions(
    cards: &[MaterialCard],
    saved: &HashMap<String, [f32; 2]>,
) -> Vec<(String, f32, f32)> {
    cards
        .iter()
        .enumerate()
        .map(|(i, c)| match saved.get(&c.id) {
            Some([x, y]) => (c.id.clone(), *x, *y),
            None => {
                let (x, y) = grid_slot(i);
                (c.id.clone(), x, y)
            }
        })
        .collect()
}

/// Highlight-to-card payload: title/body/tags for the new card.
/// Source attribution is always kept; the source card is untouched.
pub fn highlight_card_fields(
    source_title: &str,
    source_url: &str,
    page: Option<i64>,
    text: &str,
    source_tags: &[String],
) -> (String, String, String, String) {
    let where_ = match page {
        Some(p) => format!("《{source_title}》第 {p} 页"),
        None if !source_url.trim().is_empty() => {
            format!("《{source_title}》（{}）", source_url.trim())
        }
        None => format!("《{source_title}》"),
    };
    let title = match page {
        Some(p) => format!("摘录 · {source_title} p.{p}"),
        None => format!("摘录 · {source_title}"),
    };
    let body = format!(
        "> {}\n\n—— 摘自{where_}（素材画布高亮成卡，原素材未修改）\n",
        text.trim().replace('\n', "\n> ")
    );
    let mut tags = vec!["摘录".to_string()];
    for t in source_tags {
        if !tags.contains(t) {
            tags.push(t.clone());
        }
    }
    (title, body, tags.join(","), format!("摘自{where_}"))
}

/// Toggle one bidirectional link (`character:<id>` etc.).
/// Returns the new link list; pure so UI/store share the rule.
pub fn toggle_link(links: &[String], link: &str) -> Vec<String> {
    if links.iter().any(|l| l == link) {
        links.iter().filter(|l| *l != link).cloned().collect()
    } else {
        let mut out = links.to_vec();
        out.push(link.to_string());
        out
    }
}

/// Reverse lookup: cards linked to one entity.
pub fn cards_for_entity<'a>(cards: &'a [MaterialCard], link: &str) -> Vec<&'a MaterialCard> {
    cards
        .iter()
        .filter(|c| c.links.iter().any(|l| l == link))
        .collect()
}

// ---------------------------------------------------------- journey

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JourneyLane {
    Structure,
    Snapshot,
    Milestone,
    Words,
}

impl JourneyLane {
    pub fn label(self) -> &'static str {
        match self {
            JourneyLane::Structure => "章节场景",
            JourneyLane::Snapshot => "快照",
            JourneyLane::Milestone => "里程碑",
            JourneyLane::Words => "字数历程",
        }
    }
    pub fn row(self) -> usize {
        match self {
            JourneyLane::Structure => 0,
            JourneyLane::Snapshot => 1,
            JourneyLane::Milestone => 2,
            JourneyLane::Words => 3,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JourneyEvent {
    pub lane: JourneyLane,
    pub at: i64,
    pub title: String,
    pub detail: String,
    /// Jump target: ("scene", id) / ("snapshot", version_id) / none.
    pub target_kind: String,
    pub target_id: String,
}

impl Default for JourneyLane {
    fn default() -> Self {
        JourneyLane::Structure
    }
}

/// Sort events by time and map timestamps to x positions across
/// `width` world units (min gap enforced so labels stay readable).
pub fn layout_journey(events: &[JourneyEvent], width: f32) -> Vec<(usize, f32)> {
    if events.is_empty() {
        return Vec::new();
    }
    let min_at = events.iter().map(|e| e.at).min().unwrap_or(0);
    let max_at = events.iter().map(|e| e.at).max().unwrap_or(0);
    let span = (max_at - min_at).max(1) as f32;
    let mut order: Vec<usize> = (0..events.len()).collect();
    order.sort_by_key(|&i| events[i].at);
    let mut out = vec![(0usize, 0f32); events.len()];
    let mut last_x = -60.0f32;
    for &i in &order {
        let mut x = 24.0 + (events[i].at - min_at) as f32 / span * width.max(1.0);
        if x < last_x + 56.0 {
            x = last_x + 56.0;
        }
        last_x = x;
        out[i] = (i, x);
    }
    out
}

/// Cumulative word curve points (date, cumulative) from daily deltas.
pub fn cumulative_words(days: &[(String, i64)]) -> Vec<(String, i64)> {
    let mut acc = 0i64;
    days.iter()
        .map(|(d, delta)| {
            acc += delta;
            (d.clone(), acc)
        })
        .collect()
}


// ---------- v4.1.0 project canvas + desk inbox (pure logic) ----------

/// Node kinds on the whole-project canvas.
pub const PROJECT_NODE_KINDS: [(&str, &str); 6] = [
    ("scene", "场景"), ("character", "人物"), ("world", "设定"),
    ("beat", "情节"), ("event", "事件"), ("material", "素材"),
];

pub fn project_kind_label(kind: &str) -> &'static str {
    PROJECT_NODE_KINDS.iter().find(|(k, _)| *k == kind)
        .map(|(_, l)| *l).unwrap_or("对象")
}

/// One node on the whole-project canvas: view model over existing
/// scene/character/world/beat/event/research data. No new tables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectNode {
    /// "kind:id" unique key (also the layout position key).
    pub key: String,
    pub kind: String,
    pub id: String,
    pub title: String,
    pub excerpt: String,
    /// Reference line (连线即引用): related object names.
    pub refs: String,
}

pub fn filter_project_nodes<'a>(
    nodes: &'a [ProjectNode], kind: Option<&str>, query: &str,
) -> Vec<&'a ProjectNode> {
    let q = query.trim().to_lowercase();
    nodes.iter()
        .filter(|n| kind.is_none_or(|k| n.kind == k))
        .filter(|n| q.is_empty()
            || n.title.to_lowercase().contains(&q)
            || n.excerpt.to_lowercase().contains(&q)
            || n.refs.to_lowercase().contains(&q))
        .collect()
}

/// Default layout: one column per kind, stacked by order within
/// the kind. Deterministic; saved positions always win.
pub fn project_node_positions(
    nodes: &[ProjectNode], saved: &HashMap<String, [f32; 2]>,
) -> Vec<(String, f32, f32)> {
    let mut per_kind: HashMap<&str, usize> = HashMap::new();
    nodes.iter().map(|n| {
        let col = PROJECT_NODE_KINDS.iter()
            .position(|(k, _)| *k == n.kind).unwrap_or(0) as f32;
        let row = { let r = per_kind.entry(n.kind.as_str()).or_default();
                    let v = *r; *r += 1; v } as f32;
        match saved.get(&n.key) {
            Some([x, y]) => (n.key.clone(), *x, *y),
            None => (n.key.clone(), 24.0 + col * 252.0, 24.0 + row * 132.0),
        }
    }).collect()
}

/// Desk-inbox tag marking unfiled captures (research_items reuse).
pub const INBOX_TAG: &str = "案头收件";

/// Rule-based filing suggestion for an inbox capture. Local
/// keyword heuristic only — not AI; the user always confirms.
pub fn suggest_inbox_target(title: &str, body: &str) -> &'static str {
    let text = format!("{title} {body}");
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&["人物", "角色", "主角", "配角", "反派", "性格", "外貌", "身世"]) {
        "character"
    } else if has(&["设定", "世界观", "规则", "魔法", "科技", "地理", "势力", "制度", "种族"]) {
        "world"
    } else if has(&["情节", "转折", "伏笔", "高潮", "冲突", "节拍", "大纲", "主线", "支线"]) {
        "beat"
    } else if has(&["场景", "对话", "开场", "结尾", "他说", "她说", "走进", "望着"]) {
        "scene"
    } else {
        "material"
    }
}

pub fn inbox_target_label(target: &str) -> &'static str {
    match target {
        "character" => "人物档案", "world" => "世界观条目",
        "scene" => "新场景", "beat" => "情节 Beat",
        _ => "保留为素材",
    }
}

/// Title for a capture: explicit title, else first body line.
pub fn inbox_title(title: &str, body: &str) -> String {
    let t = title.trim();
    if !t.is_empty() { return t.chars().take(60).collect(); }
    let first = body.lines().map(str::trim).find(|l| !l.is_empty())
        .unwrap_or("未命名灵感");
    first.trim_start_matches(['#', '>', '-', '*', ' '])
        .chars().take(60).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, tags: &str) -> MaterialCard {
        MaterialCard {
            id: id.into(),
            kind: "note".into(),
            title: format!("卡{id}"),
            tags: parse_tags(tags),
            ..Default::default()
        }
    }

    #[test]
    fn tags_parse_and_database_counts() {
        assert_eq!(parse_tags("雾港， #灯塔、雾港; 海"), vec!["雾港", "灯塔", "海"]);
        let cards = vec![card("1", "雾港,灯塔"), card("2", "雾港")];
        assert_eq!(
            tag_database(&cards),
            vec![("雾港".to_string(), 2), ("灯塔".to_string(), 1)]
        );
        assert_eq!(filter_cards(&cards, Some("灯塔"), None, "").len(), 1);
        assert_eq!(filter_cards(&cards, None, Some("pdf"), "").len(), 0);
        assert_eq!(filter_cards(&cards, None, None, "卡2").len(), 1);
    }

    #[test]
    fn positions_saved_wins_else_grid() {
        let cards = vec![card("1", ""), card("2", "")];
        let saved = HashMap::from([("2".to_string(), [500.0, 300.0])]);
        let pos = resolve_positions(&cards, &saved);
        assert_eq!(pos[0], ("1".to_string(), 24.0, 24.0));
        assert_eq!(pos[1], ("2".to_string(), 500.0, 300.0));
    }

    #[test]
    fn highlight_fields_keep_attribution() {
        let (title, body, tags, summary) = highlight_card_fields(
            "雾港志", "", Some(12), "灯塔三闪。", &["雾港".into()],
        );
        assert_eq!(title, "摘录 · 雾港志 p.12");
        assert!(body.contains("摘自《雾港志》第 12 页"));
        assert_eq!(tags, "摘录,雾港");
        assert!(summary.contains("第 12 页"));
        let (_, body2, _, _) =
            highlight_card_fields("网页", "https://example.com/a", None, "x", &[]);
        assert!(body2.contains("https://example.com/a"));
    }

    #[test]
    fn links_toggle_and_reverse_lookup() {
        let links = toggle_link(&[], "character:c1");
        assert_eq!(links, vec!["character:c1"]);
        assert!(toggle_link(&links, "character:c1").is_empty());
        let mut c = card("1", "");
        c.links = links;
        assert_eq!(cards_for_entity(&[c], "character:c1").len(), 1);
    }

    #[test]
    fn journey_layout_sorted_min_gap_and_cumulative() {
        let ev = vec![
            JourneyEvent { at: 100, ..Default::default() },
            JourneyEvent { at: 100, ..Default::default() },
            JourneyEvent { at: 200, ..Default::default() },
        ];
        let pos = layout_journey(&ev, 800.0);
        assert!(pos[1].1 - pos[0].1 >= 56.0);
        assert!(pos[2].1 > pos[1].1);
        assert_eq!(
            cumulative_words(&[("d1".into(), 100), ("d2".into(), -20)]),
            vec![("d1".to_string(), 100), ("d2".to_string(), 80)]
        );
    }

    #[test]
    fn project_nodes_filter_layout_and_inbox_rules() {
        let nodes: Vec<ProjectNode> = (0..300).map(|i| ProjectNode {
            key: format!("scene:s{i}"), kind: "scene".into(),
            id: format!("s{i}"), title: format!("场景{i}"),
            excerpt: String::new(), refs: String::new(),
        }).collect();
        assert_eq!(filter_project_nodes(&nodes, Some("scene"), "").len(), 300);
        assert_eq!(filter_project_nodes(&nodes, Some("character"), "").len(), 0);
        assert_eq!(filter_project_nodes(&nodes, None, "场景29").len(), 11);
        let saved = HashMap::from([("scene:s1".to_string(), [9.0, 8.0])]);
        let pos = project_node_positions(&nodes, &saved);
        assert_eq!(pos[1], ("scene:s1".to_string(), 9.0, 8.0));
        assert!(pos[2].2 > pos[0].2);
        assert_eq!(suggest_inbox_target("新人物", "性格孤僻"), "character");
        assert_eq!(suggest_inbox_target("魔法规则", ""), "world");
        assert_eq!(suggest_inbox_target("伏笔", "第三幕回收"), "beat");
        assert_eq!(suggest_inbox_target("", "他走进雾港，望着灯塔"), "scene");
        assert_eq!(suggest_inbox_target("摘抄", "一句好话"), "material");
        assert_eq!(inbox_title("", "# 雾港来信\n正文"), "雾港来信");
        assert_eq!(inbox_title("  ", "  "), "未命名灵感");
    }
}
