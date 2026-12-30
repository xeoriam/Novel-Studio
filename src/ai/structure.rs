//! v3.3.0 structure-scene AI (characters / plot / material /
//! world / timeline): deterministic context assembly, action
//! prompts and the single-field fix anchor. Pure and
//! unit-tested; the UI layer (`src/ui/struct_ai.rs`) only
//! renders and executes, reusing the v3.2 scene panel
//! mechanism (`ContextItem`, shown-before-sending context,
//! in-place Diff, degraded note) — not a second system.
//!
//! Red lines kept here: checks are report-first (【问题】
//! citing context numbers); the optional 【建议】 is one
//! field's revised full text and is only ever written after
//! Diff confirmation with the field anchor re-verified
//! (drift = refuse). Assembly never invents content — scene
//! bodies enter as labelled excerpts, never fake summaries —
//! and every context item carries its source. The target
//! object itself is named by the user (like the v3.2
//! selection) and shown separately; everything assembled
//! around it is project-level for the AI read scope, so
//! out-of-scope items default to NOT included and ticking
//! one is the user's per-generation consent.

use anyhow::{Result, bail};

use super::depth::AiReadScope;
use super::rag::content_hash;
use super::scene::{ContextItem, ContextKind, context_block, scope_rank};

// ---------------------------------------------------------- actions

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructAction {
    CharacterCheck,
    PlotCheck,
    MaterialSummary,
    WorldCheck,
    TimelineCheck,
}

impl StructAction {
    pub const ALL: [StructAction; 5] = [
        Self::CharacterCheck,
        Self::PlotCheck,
        Self::MaterialSummary,
        Self::WorldCheck,
        Self::TimelineCheck,
    ];
    pub fn from_command(id: &str) -> Option<Self> {
        match id {
            "ai-char-check" => Some(Self::CharacterCheck),
            "ai-plot-check" => Some(Self::PlotCheck),
            "ai-material-summary" => Some(Self::MaterialSummary),
            "ai-world-check" => Some(Self::WorldCheck),
            "ai-timeline-check" => Some(Self::TimelineCheck),
            _ => None,
        }
    }
    pub fn command_id(self) -> &'static str {
        match self {
            Self::CharacterCheck => "ai-char-check",
            Self::PlotCheck => "ai-plot-check",
            Self::MaterialSummary => "ai-material-summary",
            Self::WorldCheck => "ai-world-check",
            Self::TimelineCheck => "ai-timeline-check",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::CharacterCheck => "AI 人物一致性检查",
            Self::PlotCheck => "AI 情节逻辑检查",
            Self::MaterialSummary => "AI 素材摘要",
            Self::WorldCheck => "AI 设定冲突检查",
            Self::TimelineCheck => "AI 时间线检查",
        }
    }
    /// ai_history kind (existing column, new values only).
    pub fn history_kind(self) -> &'static str {
        match self {
            Self::CharacterCheck => "struct-character",
            Self::PlotCheck => "struct-plot",
            Self::MaterialSummary => "struct-material",
            Self::WorldCheck => "struct-world",
            Self::TimelineCheck => "struct-timeline",
        }
    }
    pub fn prompt_id(self) -> &'static str {
        self.history_kind()
    }
    pub fn from_history_kind(kind: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.history_kind() == kind)
    }
    pub fn instruction(self) -> &'static str {
        match self {
            Self::CharacterCheck => {
                "对照出场场景、人物关系与相关设定，检查人物档案内部及与正文是否一致"
            }
            Self::PlotCheck => "对照场景链、依赖与节拍，检查情节因果、冲突推进与逻辑断裂",
            Self::MaterialSummary => "为素材卡写要点摘要并注明出处，不编造素材没有的内容",
            Self::WorldCheck => "对照其他设定条目与正文，检查世界观条目之间的冲突",
            Self::TimelineCheck => "对照相邻事件与人物档案，检查事件顺序、时长与人物地点一致性",
        }
    }
    /// What the report section is called in the panel.
    pub fn report_label(self) -> &'static str {
        match self {
            Self::MaterialSummary => "素材摘要报告（带出处；确认建议才写入摘要字段）",
            _ => "检查报告（只报告，确认建议才改字段）",
        }
    }
}

// ---------------------------------------------------------- inputs

/// One scene in book order, as assembly sees it.
#[derive(Clone, Debug, Default)]
pub struct SceneSnap {
    pub id: String,
    pub title: String,
    pub pov: String,
    pub location: String,
    pub conflict: String,
    /// Explicit characters-present names.
    pub present: Vec<String>,
    pub synopsis: String,
    pub body: String,
}

#[derive(Clone, Debug, Default)]
pub struct BeatSnap {
    pub id: String,
    pub title: String,
    pub body: String,
    pub act: String,
    pub point: String,
    /// Scene ids assigned to this beat.
    pub scene_ids: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct EventSnap {
    pub id: String,
    pub title: String,
    pub story_time: String,
    pub story_sort: f64,
    pub duration: String,
    pub characters: String,
    pub location: String,
    pub description: String,
}

#[derive(Clone, Debug, Default)]
pub struct MaterialSnap {
    pub id: String,
    pub title: String,
    pub kind_label: String,
    pub excerpt: String,
    pub source: String,
    pub tags: Vec<String>,
    /// Resolved link labels, e.g. 人物·林晚舟 / 场景·防波堤.
    pub link_labels: Vec<String>,
}

/// Project snapshot for assembly, gathered by the UI. Plain
/// data so assembly stays pure/testable.
#[derive(Clone, Debug, Default)]
pub struct StructInputs {
    /// Target object id (excluded from its own context).
    pub target_id: String,
    /// Target display name/title (matching key).
    pub target_name: String,
    /// Target aliases / tags / category, for matching.
    pub target_aliases: String,
    /// (id, name, aliases, profile summary line)
    pub characters: Vec<(String, String, String, String)>,
    /// (id, title, category, tags, body)
    pub world: Vec<(String, String, String, String, String)>,
    /// (zh, en, category)
    pub terms: Vec<(String, String, String)>,
    /// (from_name, to_name, kind, description)
    pub relations: Vec<(String, String, String, String)>,
    /// Scenes in book order.
    pub scenes: Vec<SceneSnap>,
    /// (from_scene_id, to_scene_id, kind, description)
    pub scene_deps: Vec<(String, String, String, String)>,
    pub beats: Vec<BeatSnap>,
    /// (from_beat_id, to_beat_id, kind, description)
    pub beat_links: Vec<(String, String, String, String)>,
    /// Timeline events (any order; assembly sorts by story_sort).
    pub events: Vec<EventSnap>,
    pub materials: Vec<MaterialSnap>,
    /// (title, snippet, kind) lexical-retrieval citations.
    pub citations: Vec<(String, String, String)>,
}

fn clip(text: &str, max_chars: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= max_chars {
        return t.to_string();
    }
    let mut out: String = t.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn split_names(raw: &str) -> Vec<String> {
    raw.split(['、', ',', '，', ';', '；', ' '])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Does `text` mention any of `names` (non-empty)?
fn mentions(text: &str, names: &[String]) -> bool {
    names.iter().any(|n| !n.is_empty() && text.contains(n.as_str()))
}

struct Assembler {
    scope: AiReadScope,
    items: Vec<ContextItem>,
    titles: Vec<String>,
}

impl Assembler {
    fn push(&mut self, kind: ContextKind, title: String, body: String, source: String) {
        if body.trim().is_empty() || self.titles.contains(&title) {
            return;
        }
        self.titles.push(title.clone());
        // Everything assembled around the target is project
        // level: default-included only when the read scope
        // already allows it (R-30, same rule as v3.2).
        let included = scope_rank(self.scope) >= scope_rank(kind.min_scope());
        self.items.push(ContextItem { kind, title, body, source, included });
    }

    fn citations(&mut self, inputs: &StructInputs) {
        let mut n = 0;
        for (title, snippet, kind) in &inputs.citations {
            if n >= 3 {
                break;
            }
            if title == &inputs.target_name || self.titles.contains(title) {
                continue;
            }
            n += 1;
            self.push(
                ContextKind::Citation,
                title.clone(),
                clip(snippet, 240),
                format!("检索引用[{n}] {kind}「{title}」"),
            );
        }
    }

    fn terms_mentioning(&mut self, inputs: &StructInputs, haystack: &str) {
        let mut n = 0;
        for (zh, en, category) in &inputs.terms {
            if n >= 4 {
                break;
            }
            if !zh.trim().is_empty() && haystack.contains(zh.as_str()) {
                n += 1;
                self.push(
                    ContextKind::Term,
                    zh.clone(),
                    format!("{zh} → {en}（{category}）"),
                    "术语表".to_string(),
                );
            }
        }
    }

    fn characters_mentioning(&mut self, inputs: &StructInputs, names: &[String], cap: usize) {
        let mut n = 0;
        for (id, name, aliases, profile) in &inputs.characters {
            if n >= cap {
                break;
            }
            if id == &inputs.target_id {
                continue;
            }
            let mut keys = vec![name.clone()];
            keys.extend(split_names(aliases));
            if mentions(&inputs.target_name, &keys)
                || names.iter().any(|t| mentions(t, &keys))
            {
                n += 1;
                self.push(
                    ContextKind::Character,
                    name.clone(),
                    clip(profile, 220),
                    format!("人物卡「{name}」"),
                );
            }
        }
    }

    fn world_mentioning(&mut self, inputs: &StructInputs, texts: &[String], cap: usize) {
        let mut n = 0;
        for (id, title, _cat, tags, body) in &inputs.world {
            if n >= cap {
                break;
            }
            if id == &inputs.target_id || title.trim().is_empty() {
                continue;
            }
            let mut keys = vec![title.clone()];
            keys.extend(split_names(tags).into_iter().filter(|t| t.chars().count() >= 2));
            if texts.iter().any(|t| mentions(t, &keys)) {
                n += 1;
                self.push(
                    ContextKind::World,
                    title.clone(),
                    clip(body, 300),
                    format!("设定条目「{title}」"),
                );
            }
        }
    }

    fn scene_item(&mut self, sc: &SceneSnap, why: &str) {
        let mut parts = Vec::new();
        if !sc.pov.trim().is_empty() {
            parts.push(format!("POV：{}", sc.pov.trim()));
        }
        if !sc.location.trim().is_empty() {
            parts.push(format!("地点：{}", sc.location.trim()));
        }
        if !sc.conflict.trim().is_empty() {
            parts.push(format!("冲突：{}", sc.conflict.trim()));
        }
        if !sc.synopsis.trim().is_empty() {
            parts.push(format!("梗概：{}", clip(&sc.synopsis, 200)));
        } else if !sc.body.trim().is_empty() {
            // Excerpt, labelled as such — never a fake summary.
            parts.push(format!("正文摘录（非 AI 摘要）：{}", clip(&sc.body, 220)));
        }
        if parts.is_empty() {
            parts.push("（暂无元数据、梗概与正文）".to_string());
        }
        self.push(
            ContextKind::PlotScene,
            sc.title.clone(),
            parts.join("；"),
            format!("场景《{}》（{why}）", sc.title),
        );
    }
}

/// Assemble the context list for one structure AI action.
/// Deterministic, capped, de-duplicated; defaults follow the
/// project's AI read scope.
pub fn assemble_structure_context(
    action: StructAction,
    inputs: &StructInputs,
    scope: AiReadScope,
) -> Vec<ContextItem> {
    let mut a = Assembler { scope, items: Vec::new(), titles: Vec::new() };
    let name = inputs.target_name.trim().to_string();
    let mut self_names = vec![name.clone()];
    self_names.extend(split_names(&inputs.target_aliases));

    match action {
        StructAction::CharacterCheck => {
            // Structured relations involving this character.
            let mut n = 0;
            for (from, to, kind, desc) in &inputs.relations {
                if n >= 6 {
                    break;
                }
                if from == &name || to == &name {
                    n += 1;
                    a.push(
                        ContextKind::Relation,
                        format!("{from}—{to}"),
                        format!("{from} 与 {to}：{kind}{}",
                            if desc.trim().is_empty() {
                                String::new()
                            } else {
                                format!("（{}）", clip(desc, 160))
                            }),
                        "人物关系表".to_string(),
                    );
                }
            }
            // Appearance scenes: name/alias in body, POV or the
            // explicit present list.
            let mut n = 0;
            for sc in &inputs.scenes {
                if n >= 4 {
                    break;
                }
                if mentions(&sc.body, &self_names)
                    || mentions(&sc.pov, &self_names)
                    || sc.present.iter().any(|p| self_names.contains(p))
                {
                    n += 1;
                    a.scene_item(sc, "出场场景");
                }
            }
            // World entries mentioning the character, terms, cites.
            let texts: Vec<String> = inputs
                .world
                .iter()
                .map(|(_, t, _, _, b)| format!("{t} {b}"))
                .collect();
            let mut n = 0;
            for (i, (id, title, _c, _t, body)) in inputs.world.iter().enumerate() {
                if n >= 3 {
                    break;
                }
                if id != &inputs.target_id && mentions(&texts[i], &self_names) {
                    n += 1;
                    a.push(
                        ContextKind::World,
                        title.clone(),
                        clip(body, 300),
                        format!("设定条目「{title}」"),
                    );
                }
            }
            a.terms_mentioning(inputs, &name);
        }
        StructAction::PlotCheck => {
            // Scene target: chain neighbours + deps + beats.
            // Beat target: flow-line neighbours + assigned scenes.
            if let Some(pos) = inputs.scenes.iter().position(|s| s.id == inputs.target_id) {
                if pos > 0 {
                    let prev = inputs.scenes[pos - 1].clone();
                    a.scene_item(&prev, "场景链前一场景");
                }
                if pos + 1 < inputs.scenes.len() {
                    let next = inputs.scenes[pos + 1].clone();
                    a.scene_item(&next, "场景链后一场景");
                }
                let title_of = |id: &str| {
                    inputs.scenes.iter().find(|s| s.id == id)
                        .map(|s| s.title.clone()).unwrap_or_else(|| id.to_string())
                };
                let mut n = 0;
                for (from, to, kind, desc) in &inputs.scene_deps {
                    if n >= 4 {
                        break;
                    }
                    if from == &inputs.target_id || to == &inputs.target_id {
                        n += 1;
                        a.push(
                            ContextKind::PlotScene,
                            format!("依赖 {}→{}", title_of(from), title_of(to)),
                            format!("{} ─{kind}→ {}{}",
                                title_of(from), title_of(to),
                                if desc.trim().is_empty() {
                                    String::new()
                                } else {
                                    format!("（{}）", clip(desc, 160))
                                }),
                            "情节依赖表".to_string(),
                        );
                    }
                }
                let mut n = 0;
                for beat in &inputs.beats {
                    if n >= 3 {
                        break;
                    }
                    if beat.scene_ids.contains(&inputs.target_id) {
                        n += 1;
                        a.push(
                            ContextKind::Beat,
                            beat.title.clone(),
                            format!("{} / {}：{}",
                                beat.act, beat.point, clip(&beat.body, 220)),
                            format!("Beat「{}」", beat.title),
                        );
                    }
                }
                let sc = &inputs.scenes[pos];
                let mut texts = vec![sc.body.clone(), sc.conflict.clone(), sc.location.clone()];
                texts.extend(sc.present.clone());
                a.characters_mentioning(inputs, &texts, 4);
                a.world_mentioning(inputs, &texts, 3);
            } else if let Some(beat) =
                inputs.beats.iter().find(|b| b.id == inputs.target_id)
            {
                let title_of = |id: &str| {
                    inputs.beats.iter().find(|b| b.id == id)
                        .map(|b| b.title.clone()).unwrap_or_else(|| id.to_string())
                };
                let mut n = 0;
                for (from, to, kind, desc) in &inputs.beat_links {
                    if n >= 4 {
                        break;
                    }
                    let other = if from == &inputs.target_id {
                        Some(to)
                    } else if to == &inputs.target_id {
                        Some(from)
                    } else {
                        None
                    };
                    if let Some(other) = other {
                        if let Some(ob) = inputs.beats.iter().find(|b| &b.id == other) {
                            n += 1;
                            a.push(
                                ContextKind::Beat,
                                ob.title.clone(),
                                format!("Flow Line：{} ─{kind}→ {}{}；{} / {}：{}",
                                    title_of(from), title_of(to),
                                    if desc.trim().is_empty() {
                                        String::new()
                                    } else {
                                        format!("（{}）", clip(desc, 120))
                                    },
                                    ob.act, ob.point, clip(&ob.body, 200)),
                                format!("Beat「{}」", ob.title),
                            );
                        }
                    }
                }
                let mut n = 0;
                for sid in &beat.scene_ids {
                    if n >= 3 {
                        break;
                    }
                    if let Some(sc) = inputs.scenes.iter().find(|s| &s.id == sid) {
                        n += 1;
                        let sc = sc.clone();
                        a.scene_item(&sc, "Beat 关联场景");
                    }
                }
                let texts = vec![beat.body.clone(), beat.title.clone()];
                a.characters_mentioning(inputs, &texts, 3);
                a.world_mentioning(inputs, &texts, 2);
            }
        }
        StructAction::MaterialSummary => {
            // Linked entities first (bidirectional links), then
            // same-tag materials, then mentioned people/world.
            if let Some(mat) = inputs.materials.iter().find(|m| m.id == inputs.target_id) {
                for label in mat.link_labels.iter().take(4) {
                    a.push(
                        ContextKind::Material,
                        label.clone(),
                        format!("素材双向链接：{label}"),
                        format!("素材卡「{}」链接", mat.title),
                    );
                }
                let mut n = 0;
                for other in &inputs.materials {
                    if n >= 3 {
                        break;
                    }
                    if other.id != inputs.target_id
                        && other.tags.iter().any(|t| mat.tags.contains(t))
                    {
                        n += 1;
                        a.push(
                            ContextKind::Material,
                            other.title.clone(),
                            format!("[{}] {}（出处：{}）",
                                other.kind_label,
                                clip(&other.excerpt, 200),
                                other.source),
                            format!("同标签素材卡「{}」", other.title),
                        );
                    }
                }
                let texts = vec![mat.excerpt.clone(), mat.title.clone()];
                a.characters_mentioning(inputs, &texts, 3);
                a.world_mentioning(inputs, &texts, 3);
            }
        }
        StructAction::WorldCheck => {
            // Same category / shared tags / mutual mentions.
            let target = inputs.world.iter().find(|(id, ..)| id == &inputs.target_id);
            let (tcat, ttags, tbody) = target
                .map(|(_, _, c, t, b)| (c.clone(), split_names(t), b.clone()))
                .unwrap_or_default();
            let mut scored: Vec<(usize, usize)> = Vec::new();
            for (i, (id, title, cat, tags, body)) in inputs.world.iter().enumerate() {
                if id == &inputs.target_id {
                    continue;
                }
                let mut score = 0;
                if !tcat.is_empty() && cat == &tcat {
                    score += 2;
                }
                let otags = split_names(tags);
                score += otags.iter().filter(|t| ttags.contains(t)).count();
                if mentions(body, &self_names) || mentions(&tbody, &[title.clone()]) {
                    score += 3;
                }
                if score > 0 {
                    scored.push((score, i));
                }
            }
            scored.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
            for (_, i) in scored.into_iter().take(4) {
                let (_, title, cat, _t, body) = &inputs.world[i];
                a.push(
                    ContextKind::World,
                    title.clone(),
                    format!("[{cat}] {}", clip(body, 300)),
                    format!("设定条目「{title}」"),
                );
            }
            // Scenes mentioning the entry.
            let mut n = 0;
            for sc in &inputs.scenes {
                if n >= 3 {
                    break;
                }
                if mentions(&sc.body, &self_names) || mentions(&sc.location, &self_names) {
                    n += 1;
                    a.scene_item(sc, "提及该设定的场景");
                }
            }
            a.characters_mentioning(inputs, &[tbody.clone(), name.clone()], 3);
            a.terms_mentioning(inputs, &format!("{name} {tbody}"));
        }
        StructAction::TimelineCheck => {
            let mut events: Vec<&EventSnap> = inputs.events.iter().collect();
            events.sort_by(|x, y| {
                x.story_sort.partial_cmp(&y.story_sort)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(x.title.cmp(&y.title))
            });
            if let Some(pos) = events.iter().position(|e| e.id == inputs.target_id) {
                let target = events[pos].clone();
                let people = split_names(&target.characters);
                // Sorting neighbours (±2).
                for (i, e) in events.iter().enumerate() {
                    if i != pos && i.abs_diff(pos) <= 2 {
                        a.push(
                            ContextKind::Event,
                            e.title.clone(),
                            event_line(e),
                            format!("相邻事件「{}」", e.title),
                        );
                    }
                }
                // Same-character / same-location events further away.
                let mut n = 0;
                for (i, e) in events.iter().enumerate() {
                    if n >= 4 {
                        break;
                    }
                    if i == pos || i.abs_diff(pos) <= 2 {
                        continue;
                    }
                    let epeople = split_names(&e.characters);
                    let same_person = epeople.iter().any(|p| people.contains(p));
                    let same_place = !target.location.trim().is_empty()
                        && e.location.trim() == target.location.trim();
                    if same_person || same_place {
                        n += 1;
                        a.push(
                            ContextKind::Event,
                            e.title.clone(),
                            event_line(e),
                            format!("{}事件「{}」",
                                if same_person { "同人物" } else { "同地点" },
                                e.title),
                        );
                    }
                }
                // Involved character profiles.
                let mut n = 0;
                for (_id, cname, aliases, profile) in &inputs.characters {
                    if n >= 4 {
                        break;
                    }
                    let mut keys = vec![cname.clone()];
                    keys.extend(split_names(aliases));
                    if people.iter().any(|p| keys.contains(p)) {
                        n += 1;
                        a.push(
                            ContextKind::Character,
                            cname.clone(),
                            clip(profile, 220),
                            format!("人物卡「{cname}」"),
                        );
                    }
                }
                // Scenes at the same location.
                if !target.location.trim().is_empty() {
                    let mut n = 0;
                    for sc in &inputs.scenes {
                        if n >= 2 {
                            break;
                        }
                        if sc.location.trim() == target.location.trim() {
                            n += 1;
                            a.scene_item(sc, "同地点场景");
                        }
                    }
                }
            }
        }
    }
    a.citations(inputs);
    a.items
}

fn event_line(e: &EventSnap) -> String {
    format!(
        "故事时间 {}（排序 {}）· 时长 {} · 人物 {} · 地点 {}：{}",
        if e.story_time.trim().is_empty() { "未定" } else { e.story_time.trim() },
        e.story_sort,
        if e.duration.trim().is_empty() { "未填" } else { e.duration.trim() },
        if e.characters.trim().is_empty() { "未填" } else { e.characters.trim() },
        if e.location.trim().is_empty() { "未填" } else { e.location.trim() },
        clip(&e.description, 200),
    )
}

// ---------------------------------------------------------- prompts

/// Build the full prompt for one structure action. Templates
/// are also registered in `prompts::PROMPT_TEMPLATES` for
/// versioning. `fix_field` is the single field the optional
/// 【建议】 may revise (full revised text, Diff-confirmed).
pub fn structure_prompt(
    action: StructAction,
    target_title: &str,
    target_text: &str,
    fix_field: &str,
    items: &[ContextItem],
) -> String {
    let context = context_block(items);
    let head = match action {
        StructAction::CharacterCheck => format!(
            "你是小说人物一致性检查助手。对照上下文（出场场景、人物关系、相关设定），检查下面这张人物档案内部、以及档案与正文出场/关系/设定之间是否矛盾。只依据档案与上下文，不要编造没有的情节。"
        ),
        StructAction::PlotCheck => format!(
            "你是小说情节逻辑检查助手。对照上下文（场景链前后、情节依赖、节拍、出场人物与设定），检查下面这个情节卡的因果是否成立、冲突是否推进、与前后链是否断裂。只依据情节卡与上下文，不要编造没有的情节。"
        ),
        StructAction::MaterialSummary => format!(
            "你是小说素材整理助手。为下面这张素材卡写要点摘要：只依据素材本身与上下文，不编造素材没有的内容；摘要末尾注明出处（素材的来源行原样保留）。"
        ),
        StructAction::WorldCheck => format!(
            "你是小说世界观一致性检查助手。对照上下文（其他设定条目、提及该设定的场景、相关人物），检查下面这条设定与其他条目及正文之间是否冲突。只依据条目与上下文，不要编造没有的设定。"
        ),
        StructAction::TimelineCheck => format!(
            "你是小说时间线检查助手。对照上下文（相邻事件、同人物/同地点事件、人物档案），检查下面这个事件的顺序、时长、人物与地点是否一致（例如同一人物同一时间出现在两地、时长与相邻事件重叠）。只依据事件与上下文，不要编造没有的时间。"
        ),
    };
    let report_hint = if action == StructAction::MaterialSummary {
        "（要点摘要，逐条列出，每条注明依据的上下文编号或素材本身；末尾一行「出处：…」原样保留素材来源）"
    } else {
        "（逐条列出问题，每条注明依据的上下文编号；没有问题就只写「未发现问题」）"
    };
    format!(
        "{head}\n\n上下文：\n{context}\n\n检查对象「{target_title}」：\n{target_text}\n\n严格按下面格式输出，不要加其他内容：\n【问题】\n{report_hint}\n【建议】\n（可选的最小修改：给出修订后的「{fix_field}」全文，只改有问题处；无需修改就只写「无需修改」。建议不会自动生效，须经作者 Diff 确认）"
    )
}

// ---------------------------------------------------------- fix anchor

/// Anchor for the optional single-field fix: the field's
/// exact text at generation time. Accepting re-reads the
/// field and refuses on drift, so a suggestion can never
/// overwrite edits made while it was being generated.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldAnchor {
    /// Object kind tag: character/scene/beat/material/world/event.
    pub object_kind: String,
    pub object_id: String,
    pub field_label: String,
    pub original: String,
    pub hash: String,
}

impl FieldAnchor {
    pub fn capture(
        object_kind: &str,
        object_id: &str,
        field_label: &str,
        original: &str,
    ) -> Self {
        Self {
            object_kind: object_kind.to_string(),
            object_id: object_id.to_string(),
            field_label: field_label.to_string(),
            original: original.to_string(),
            hash: content_hash(original),
        }
    }

    pub fn still_matches(&self, current: &str) -> bool {
        current == self.original && content_hash(current) == self.hash
    }

    /// Verify before writing `suggestion` into the field.
    pub fn verify(&self, current: &str, suggestion: &str) -> Result<()> {
        if suggestion.trim().is_empty() {
            bail!("无可采纳的修改建议（报告型结果，关闭即可，未改任何数据）");
        }
        if !self.still_matches(current) {
            bail!(
                "「{}」已在生成建议后被修改，锚点对不上（防覆盖新编辑）：已拒绝写入，请重新检查再生成",
                self.field_label
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> StructInputs {
        StructInputs {
            target_id: "c1".into(),
            target_name: "林晚舟".into(),
            target_aliases: "晚舟".into(),
            characters: vec![
                ("c1".into(), "林晚舟".into(), "晚舟".into(), "守塔人，状态：在职".into()),
                ("c2".into(), "沈遥".into(), "".into(), "记者".into()),
                ("c3".into(), "无关人物".into(), "".into(), "不应带入".into()),
            ],
            world: vec![
                ("w1".into(), "雾港".into(), "地理".into(), "港口".into(),
                 "雾港终年有雾，林晚舟守着灯塔。".into()),
                ("w2".into(), "无关设定".into(), "地理".into(), "".into(), "不应带入".into()),
            ],
            terms: vec![("林晚舟".into(), "Lin Wanzhou".into(), "人名".into())],
            relations: vec![
                ("林晚舟".into(), "沈遥".into(), "亦师亦友".into(), "旧识".into()),
                ("沈遥".into(), "无关人物".into(), "对手".into(), "".into()),
            ],
            scenes: vec![
                SceneSnap {
                    id: "s1".into(), title: "防波堤".into(), pov: "林晚舟".into(),
                    location: "雾港".into(), conflict: "去留".into(),
                    present: vec!["沈遥".into()], synopsis: String::new(),
                    body: "晚舟站在防波堤上，雾钟敲了三下。".into(),
                },
                SceneSnap {
                    id: "s2".into(), title: "无关场景".into(), ..Default::default()
                },
            ],
            citations: vec![
                ("林晚舟".into(), "与目标同名引用".into(), "character".into()),
                ("潮汐表".into(), "子时涨潮".into(), "world".into()),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn character_assembly_hits_and_scope() {
        let items = assemble_structure_context(
            StructAction::CharacterCheck, &sample(), AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"林晚舟—沈遥"), "{titles:?}");
        assert!(titles.contains(&"防波堤") && titles.contains(&"雾港"));
        assert!(titles.contains(&"潮汐表"));
        assert!(!titles.contains(&"无关场景") && !titles.contains(&"无关设定"));
        // target itself and same-name citation are not duplicated
        assert_eq!(items.iter().filter(|i| i.title == "林晚舟").count(), 1);
        let scene = items.iter().find(|i| i.title == "防波堤").unwrap();
        assert!(scene.body.contains("摘录（非 AI 摘要）"), "{}", scene.body);
        assert!(items.iter().all(|i| i.included && !i.source.is_empty()));
        // Default scope (selection only): shown, not included.
        let items = assemble_structure_context(
            StructAction::CharacterCheck, &sample(), AiReadScope::Selection);
        assert!(!items.is_empty() && items.iter().all(|i| !i.included));
        assert_eq!(context_block(&items), "（无额外上下文：仅依据目标文本本身）");
    }

    #[test]
    fn plot_world_timeline_material_assembly() {
        // Plot: scene target pulls chain neighbours + dep + beat.
        let mut inp = sample();
        inp.target_id = "s1".into();
        inp.target_name = "防波堤".into();
        inp.target_aliases = String::new();
        inp.scenes.push(SceneSnap {
            id: "s3".into(), title: "灯塔夜话".into(), pov: "沈遥".into(),
            body: "沈遥登上灯塔。".into(), ..Default::default()
        });
        inp.scene_deps = vec![("s1".into(), "s3".into(), "因果".into(), "雾钟引来沈遥".into())];
        inp.beats = vec![BeatSnap {
            id: "b1".into(), title: "激励事件".into(), body: "雾钟异常".into(),
            act: "第一幕".into(), point: "激励事件".into(),
            scene_ids: vec!["s1".into()],
        }];
        let items = assemble_structure_context(
            StructAction::PlotCheck, &inp, AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"无关场景"), "next neighbour: {titles:?}");
        assert!(titles.iter().any(|t| t.contains("灯塔夜话")), "dep target: {titles:?}");
        assert!(titles.iter().any(|t| t.starts_with("依赖")), "{titles:?}");
        assert!(titles.contains(&"激励事件"), "{titles:?}");
        // Beat target pulls flow-line neighbour + assigned scene.
        inp.target_id = "b1".into();
        inp.target_name = "激励事件".into();
        inp.beats.push(BeatSnap {
            id: "b2".into(), title: "中点".into(), body: "真相揭开".into(),
            act: "第二幕".into(), point: "中点".into(), scene_ids: vec![],
        });
        inp.beat_links = vec![("b1".into(), "b2".into(), "因果".into(), "".into())];
        let items = assemble_structure_context(
            StructAction::PlotCheck, &inp, AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"中点") && titles.contains(&"防波堤"), "{titles:?}");

        // World: same-category + mentioning scenes.
        let mut inp = sample();
        inp.target_id = "w1".into();
        inp.target_name = "雾港".into();
        inp.target_aliases = "港口".into();
        inp.world.push(("w3".into(), "灯塔".into(), "地理".into(), "".into(),
                        "雾港的灯塔由守塔人维护。".into()));
        let items = assemble_structure_context(
            StructAction::WorldCheck, &inp, AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"灯塔"), "{titles:?}");
        assert!(titles.contains(&"防波堤"), "scene at location: {titles:?}");

        // Timeline: neighbours + same person far event + profile.
        let mut inp = sample();
        inp.target_id = "e2".into();
        inp.target_name = "雾钟三响".into();
        inp.events = (0..6).map(|i| EventSnap {
            id: format!("e{i}"), title: format!("事件{i}"),
            story_time: format!("第{}日", i + 1), story_sort: i as f64,
            duration: "一夜".into(),
            characters: if i % 2 == 0 { "林晚舟".into() } else { "沈遥".into() },
            location: "雾港".into(), description: "描述".into(),
        }).collect();
        inp.events[2].title = "雾钟三响".into();
        let items = assemble_structure_context(
            StructAction::TimelineCheck, &inp, AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"事件1") && titles.contains(&"事件3"), "{titles:?}");
        assert!(titles.contains(&"事件4"), "same person: {titles:?}");
        assert!(titles.contains(&"林晚舟"), "profile: {titles:?}");
        assert!(!titles.contains(&"雾钟三响"), "target excluded: {titles:?}");

        // Material: links + same-tag + mentioned character.
        let mut inp = sample();
        inp.target_id = "m1".into();
        inp.target_name = "潮汐笔记".into();
        inp.materials = vec![
            MaterialSnap {
                id: "m1".into(), title: "潮汐笔记".into(), kind_label: "笔记".into(),
                excerpt: "林晚舟记录的潮汐表".into(), source: "笔记".into(),
                tags: vec!["潮汐".into()],
                link_labels: vec!["人物·林晚舟".into()],
            },
            MaterialSnap {
                id: "m2".into(), title: "港口志".into(), kind_label: "PDF".into(),
                excerpt: "雾港旧志".into(), source: "/tmp/港口志.pdf".into(),
                tags: vec!["潮汐".into()], link_labels: vec![],
            },
            MaterialSnap {
                id: "m3".into(), title: "无关素材".into(), kind_label: "笔记".into(),
                excerpt: "x".into(), source: "笔记".into(),
                tags: vec!["其他".into()], link_labels: vec![],
            },
        ];
        let items = assemble_structure_context(
            StructAction::MaterialSummary, &inp, AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"人物·林晚舟") && titles.contains(&"港口志"), "{titles:?}");
        assert!(!titles.contains(&"无关素材"), "{titles:?}");
    }

    #[test]
    fn prompts_carry_context_fix_field_and_source() {
        let items = assemble_structure_context(
            StructAction::CharacterCheck, &sample(), AiReadScope::Project);
        let p = structure_prompt(
            StructAction::CharacterCheck, "林晚舟", "档案：守塔人", "人际关系", &items);
        assert!(p.contains("【问题】") && p.contains("【建议】"));
        assert!(p.contains("修订后的「人际关系」全文"));
        assert!(p.contains("人物关系表") && p.contains("未发现问题"));
        let m = structure_prompt(
            StructAction::MaterialSummary, "潮汐笔记",
            "正文…\n出处：https://example.com/tide", "摘要", &[]);
        assert!(m.contains("出处") && m.contains("（无额外上下文"));
        assert!(m.contains("https://example.com/tide"));
        for a in StructAction::ALL {
            assert_eq!(StructAction::from_command(a.command_id()), Some(a));
            assert_eq!(StructAction::from_history_kind(a.history_kind()), Some(a));
        }
    }

    #[test]
    fn field_anchor_drift_refused() {
        let anchor = FieldAnchor::capture("world", "w1", "设定正文", "雾港终年有雾。");
        assert!(anchor.still_matches("雾港终年有雾。"));
        assert!(anchor.verify("雾港终年有雾。", "雾港终年有雾，雾钟守夜。").is_ok());
        // Edited while generating: refuse, never overwrite.
        let err = anchor.verify("雾港晴空万里。", "建议").unwrap_err();
        assert!(format!("{err}").contains("防覆盖"), "{err}");
        // Empty suggestion is report-only.
        assert!(anchor.verify("雾港终年有雾。", "  ").is_err());
        // Empty original field (e.g. material summary) anchors too.
        let empty = FieldAnchor::capture("material", "m1", "摘要", "");
        assert!(empty.verify("", "摘要文本\n出处：笔记").is_ok());
        assert!(empty.verify("作者刚写的摘要", "AI 摘要").is_err());
    }
}
